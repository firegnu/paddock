//! Who is to write instead of whom the lead put into its plan (DESIGN §13 P5-285), until it is sent
//! back to the lead: another kind for all that one of them writes, or for one part alone, which goes
//! before that. Only the kind is picked. The lead says who that is in its next plan.
use crate::{
    swarm::{Member, Swarm, kind},
    swarm_build::Job,
};
use std::collections::BTreeMap;

/// Whose place is taken: a writer's, by their id, or that of who writes the part of this number.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Whose {
    Writer(String),
    Part(usize),
}

/// A line of what was picked: who it was, and the name of who it is now. For a part that stays as
/// it is, though the rest of its writer's goes to somebody else, the two are the same.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub whose: Whose,
    pub was: String,
    pub now: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picks {
    /// The kinds, by the writer's id and by the part's number.
    writers: BTreeMap<String, String>,
    parts: BTreeMap<usize, String>,
}

/// Those the plan has.
pub fn writers(swarm: &Swarm) -> impl Iterator<Item = &Member> {
    swarm.writers().filter(|member| member.here())
}

fn numbers(parts: &[usize]) -> String {
    let parts: Vec<_> = parts.iter().map(usize::to_string).collect();
    parts.join("、")
}

impl Picks {
    /// The kind that writes what is left to the writer `id`.
    pub fn of_writer<'a>(&'a self, id: &'a str) -> &'a str {
        self.writers
            .get(id)
            .map_or_else(|| kind(id), String::as_str)
    }

    /// The kind that writes `job`; none while nobody does.
    pub fn of_part<'a>(&'a self, job: &'a Job) -> Option<&'a str> {
        let id = job.member.as_deref()?;
        let own = self.parts.get(&job.n).map(String::as_str);
        Some(own.unwrap_or_else(|| self.of_writer(id)))
    }

    /// The parts that go where the writer `id` goes: those nobody was picked for alone.
    pub fn left(&self, swarm: &Swarm, id: &str) -> Vec<usize> {
        let own = swarm.jobs.iter();
        let own = own.filter(|job| job.member.as_deref() == Some(id));
        let left = own.filter(|job| !self.parts.contains_key(&job.n));
        left.map(|job| job.n).collect()
    }

    /// `kind` is to write what `whose` does. What it would be without that is no pick.
    pub fn pick(&mut self, swarm: &Swarm, whose: &Whose, to: &str) {
        match whose {
            Whose::Writer(id) if kind(id) == to => drop(self.writers.remove(id)),
            Whose::Writer(id) => drop(self.writers.insert(id.clone(), to.to_owned())),
            Whose::Part(n) => drop(self.parts.insert(*n, to.to_owned())),
        }
        let writers = &self.writers;
        self.parts.retain(|n, to| {
            let id = swarm.job(*n).and_then(|job| job.member.as_deref());
            id.is_some_and(|id| writers.get(id).map_or(kind(id), String::as_str) != to)
        });
    }

    /// The name of who takes the place of the writer `id`, if anybody does: as ranch would call
    /// them, the second of a kind `codex-2`.
    pub fn instead(&self, swarm: &Swarm, id: &str) -> Option<String> {
        let goes = |id: &str| self.writers.contains_key(id) && !self.left(swarm, id).is_empty();
        let all = || writers(swarm).map(|member| member.id.as_str());
        let mut names: Vec<String> = all().filter(|id| !goes(id)).map(str::to_owned).collect();
        for other in all().filter(|id| goes(id)) {
            let to = self.of_writer(other);
            let numbered = (2..).map(|n| format!("{to}-{n}"));
            let mut free = [to.to_owned()].into_iter().chain(numbered);
            let name = free.find(|name| !names.contains(name))?;
            if other == id {
                return Some(name);
            }
            names.push(name);
        }
        None
    }

    /// All that is not as in the plan, the writers first.
    pub fn changes(&self, swarm: &Swarm) -> Vec<Change> {
        let whole = writers(swarm).filter_map(|member| {
            Some(Change {
                whose: Whose::Writer(member.id.clone()),
                was: member.id.clone(),
                now: self.instead(swarm, &member.id)?,
            })
        });
        let parts = self.parts.iter().filter_map(|(n, to)| {
            let was = swarm.job(*n)?.member.clone()?;
            let stays = kind(&was) == to;
            // With none of the rest gone, one that stays is nothing to speak of.
            if stays && self.instead(swarm, &was).is_none() {
                return None;
            }
            Some(Change {
                whose: Whose::Part(*n),
                now: if stays { was.clone() } else { to.clone() },
                was,
            })
        });
        whole.chain(parts).collect()
    }

    /// What the lead is told, in its language: `changes`, and what the user has to say besides.
    pub fn words(&self, swarm: &Swarm, besides: &str) -> String {
        let changes = self.changes(swarm);
        let lines = changes.iter().map(|change| {
            let was = &change.was;
            match &change.whose {
                Whose::Writer(id) => format!(
                    "{was} 换成 {} 这一家，手上的第 {} 件一起换",
                    self.of_writer(id),
                    numbers(&self.left(swarm, id))
                ),
                Whose::Part(n) if change.now == *was => format!("第 {n} 件还是 {was} 写"),
                Whose::Part(n) => format!("第 {n} 件原来是 {was} 写，换成 {} 这一家", change.now),
            }
        });
        let lines: Vec<_> = lines.collect();
        let alone = (changes.iter())
            .any(|change| matches!(change.whose, Whose::Part(_)) && change.now != change.was);
        let whom = match alone {
            true => "只换一件的，交给场上已有的同一家还是新开一个，由组长定。",
            false => "",
        };
        format!("换写的人：{}。{whom}其余不变。{besides}", lines.join("；"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// codex writes 1 and 4, claude 3 and 5, claude-2 2.
    fn plan() -> Swarm {
        let parts = ["codex", "claude-2", "claude", "codex", "claude"];
        let parts = parts.iter().enumerate();
        let parts: Vec<_> = parts
            .map(|(i, member)| json!({"n": i + 1, "member": member, "state": "waiting"}))
            .collect();
        let members = ["codex", "claude", "claude-2", "组长"];
        let members = members.map(|id| {
            json!({"id": id, "state": "waiting",
            "role": if id == "组长" { "leader" } else { "member" }})
        });
        let plan = json!({"id": "a-1", "mode": "build", "phase": "planning", "parts": parts,
            "members": members, "ask": {"n": 1, "kind": "plan"}});
        serde_json::from_value(plan).unwrap()
    }

    fn picked(picks: &[(Whose, &str)]) -> Picks {
        let mut all = Picks::default();
        for (whose, to) in picks {
            all.pick(&plan(), whose, to);
        }
        all
    }

    fn writer(id: &str) -> Whose {
        Whose::Writer(id.into())
    }

    fn lines(picks: &Picks) -> Vec<String> {
        let changes = picks.changes(&plan()).into_iter();
        let lines = changes.map(|change| match change.whose {
            Whose::Writer(_) => format!("{} → {}", change.was, change.now),
            Whose::Part(n) => format!("{n}: {} → {}", change.was, change.now),
        });
        lines.collect()
    }

    #[test]
    fn a_part_alone_goes_before_all_of_a_writers() {
        let picks = picked(&[(Whose::Part(3), "agy"), (writer("claude"), "pi")]);
        assert_eq!(lines(&picks), ["claude → pi", "3: claude → agy"]);
        assert_eq!(picks.left(&plan(), "claude"), [5]);
        // Another of its writer's kind, or the same as the rest: nothing was picked for it.
        let picks = picked(&[(Whose::Part(3), "pi"), (writer("claude"), "pi")]);
        assert_eq!(lines(&picks), ["claude → pi"]);
        assert_eq!(picks.left(&plan(), "claude"), [3, 5]);
        // All of it picked by its parts, nothing goes with the writer.
        let both = [(writer("claude"), "pi"), (Whose::Part(3), "agy")];
        let picks = picked(&[both[0].clone(), both[1].clone(), (Whose::Part(5), "agy")]);
        assert_eq!(lines(&picks), ["3: claude → agy", "5: claude → agy"]);
    }

    #[test]
    fn back_to_who_it_was_is_no_change() {
        let back = [(writer("claude-2"), "pi"), (writer("claude-2"), "claude")];
        assert_eq!(picked(&back), Picks::default());
        assert_eq!(picked(&[(Whose::Part(1), "codex")]), Picks::default());
        // A part can stay with who has it while the rest goes.
        let mut picks = picked(&[(writer("claude"), "pi"), (Whose::Part(3), "claude")]);
        assert_eq!(lines(&picks), ["claude → pi", "3: claude → claude"]);
        let words = picks.words(&plan(), "");
        assert!(words.contains("手上的第 5 件一起换；第 3 件还是 claude 写。其余不变。"));
        picks.pick(&plan(), &Whose::Part(5), "claude");
        assert_eq!(lines(&picks), [""; 0], "all of it stays");
        picks.pick(&plan(), &writer("claude"), "claude");
        assert_eq!(picks, Picks::default());
    }

    #[test]
    fn who_comes_has_a_name_of_their_own() {
        let picks = picked(&[(writer("claude-2"), "codex"), (writer("claude"), "codex")]);
        assert_eq!(lines(&picks), ["claude → codex-2", "claude-2 → codex-3"]);
        let swapped = picked(&[(writer("claude"), "codex"), (writer("codex"), "claude")]);
        assert_eq!(lines(&swapped), ["codex → claude", "claude → codex"]);
        // The lead is told the kind alone: what they are called is for it to say.
        let words = picks.words(&plan(), "快一点");
        assert_eq!(
            words,
            "换写的人：claude 换成 codex 这一家，手上的第 3、5 件一起换；\
                claude-2 换成 codex 这一家，手上的第 2 件一起换。其余不变。快一点"
        );
    }
}
