//! Who wrote when in a swarm that writes its task, and who said what to whom (DESIGN §13 P5-283):
//! its timeline, from when the first part was begun. A lane for each of them, a [`Bar`] for each
//! time somebody wrote a part, as ranch wrote them down (`parts[].runs`, R99), and an [`Arrow`] for
//! each message. Where ranch wrote none down nothing is made up: [`Swarm::timed`] says so, and the
//! page is as it was before. `swarm_time_draw.rs` draws it.
use crate::swarm::{LEADER, Mark, Member, Message, Scope, Swarm, USER, marks_in};
use crate::swarm_build::{Job, Run, noted};

/// How a time somebody wrote a part stands, or ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Writing,
    /// Handed in, and not looked at yet.
    Sent,
    /// The lead took it in.
    Taken,
    /// Any other end: sent back, left, dropped, stopped.
    Ended,
}

/// A time somebody wrote a part; or one the lead had it before them. In seconds on the timeline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    /// The part's number, and which of its runs; no part for all of it, which the lead checks last.
    pub part: usize,
    pub run: usize,
    pub from: f64,
    pub to: f64,
    pub how: How,
}

/// The line of one of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lane {
    /// As ranch calls them.
    pub id: String,
    /// The user or who started it: they only speak, or are spoken to.
    pub talks: bool,
    pub bars: Vec<Bar>,
}

/// A message: from a lane to those it names, none for one to nobody.
#[derive(Clone, Debug, PartialEq)]
pub struct Arrow {
    pub n: usize,
    pub at: f64,
    pub from: usize,
    pub to: Vec<usize>,
}

impl Arrow {
    /// The first lane it touches, and the last.
    pub fn lanes(&self) -> (usize, usize) {
        let ends = self.to.iter().chain([&self.from]);
        let first = ends.clone().min().copied().unwrap_or_default();
        (first, ends.max().copied().unwrap_or_default())
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Timeline {
    /// When the first part was begun, in Unix seconds, and how long ago that was or how long it
    /// all took.
    pub from: f64,
    pub length: f64,
    /// The lead's is the first.
    pub lanes: Vec<Lane>,
    pub arrows: Vec<Arrow>,
}

/// A line of the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    /// The message at this place.
    Said(usize),
    /// What the lead did with a part that was handed in, by the part's place and the run's. Ranch
    /// writes no message of it, as it does of all else that is done.
    Done(usize, usize),
}

impl Run {
    fn how(&self, live: bool) -> How {
        match (self.result.as_deref(), self.ended_at, self.submitted_at) {
            (Some("collected"), ..) => How::Taken,
            (Some(_), ..) | (_, Some(_), _) => How::Ended,
            _ if !live => How::Ended,
            (.., Some(_)) => How::Sent,
            _ => How::Writing,
        }
    }

    /// When it was written until, `till` while it is.
    fn wrote_to(&self, till: f64) -> f64 {
        let to = self.submitted_at.or(self.ended_at).unwrap_or(till);
        to.max(self.started_at)
    }
}

impl Job {
    /// Each time somebody wrote it, as far as ranch wrote it down.
    pub fn runs(&self) -> &[Run] {
        self.runs.as_deref().unwrap_or_default()
    }

    /// For how many seconds it was written, by all who did, until `till`.
    pub fn wrote(&self, till: f64) -> Option<f64> {
        let wrote = self.runs().iter();
        let wrote = wrote.map(|run| run.wrote_to(till) - run.started_at);
        (!self.runs().is_empty()).then(|| wrote.sum())
    }

    fn begun(&self) -> bool {
        self.branch.is_some()
    }
}

impl Swarm {
    /// Whether it is known who wrote when. Not of one from before R99, nor with an older ranch; one
    /// just started, which nobody writes yet, is none of those.
    pub fn timed(&self) -> bool {
        if !self.builds() || self.phase == "planning" {
            return false;
        }
        let fresh = |job: &Job| job.runs.is_some() && !job.begun();
        self.jobs.iter().any(|job| !job.runs().is_empty())
            || self.live() && self.jobs.iter().all(fresh)
    }

    /// Until when its timeline goes: `now`, or its end.
    pub fn till(&self, now: f64) -> f64 {
        match self.live() {
            true => now,
            false => self.ended_at.unwrap_or(now),
        }
    }

    /// For how many minutes it was written in all; none where that is not known of every part.
    pub fn wrote(&self, now: f64) -> Option<u64> {
        let till = self.till(now);
        let begun = self.jobs.iter().filter(|job| job.begun());
        let wrote: Option<Vec<f64>> = begun.map(|job| job.wrote(till)).collect();
        let wrote: f64 = wrote.filter(|all| !all.is_empty())?.iter().sum();
        Some(((wrote / 60.0).round() as u64).max(1))
    }

    /// Those `message` is to, by their names in it.
    pub fn whom(&self, message: &Message) -> Vec<&str> {
        let scope = Scope {
            members: &self.members,
            user: true,
            ..Scope::default()
        };
        let mut whom: Vec<&str> = Vec::new();
        for (range, mark) in marks_in(&message.text, scope) {
            let name = &message.text[range.start + 1..range.end];
            let found = match name {
                USER => Some(USER),
                _ => self.member(name).map(|member| member.id.as_str()),
            };
            if let Some(id) = found.filter(|_| mark == Mark::Name)
                && id != message.from
                && !whom.contains(&id)
            {
                whom.push(id);
            }
        }
        whom
    }

    pub fn timeline(&self, now: f64) -> Timeline {
        let till = self.till(now);
        let runs = || self.jobs.iter().flat_map(|job| job.runs());
        let from = runs().map(|run| run.started_at).fold(till, f64::min);
        let said = || self.messages.iter().filter(|message| !noted(message));
        let lane = |id: &str, talks| Lane {
            id: id.to_owned(),
            talks,
            bars: Vec::new(),
        };
        let mut lanes = vec![lane(LEADER, false)];
        // Who is no member: the user, also where they are only spoken to, and who started it.
        for message in said() {
            let from = Some(message.from.as_str()).filter(|from| self.member(from).is_none());
            let to = self.whom(message).into_iter().find(|id| *id == USER);
            for id in from.into_iter().chain(to) {
                if !lanes.iter().any(|lane| lane.id == id) {
                    lanes.push(lane(id, true));
                }
            }
        }
        // One who left stays for what they did.
        let here = |member: &&Member| match self.live() {
            true => member.here(),
            false => member.state != "dismissed",
        };
        let did = |id: &str| {
            runs().any(|run| run.member == id) || said().any(|message| message.from == id)
        };
        let writers = self.writers();
        let writers = writers.filter(|member| here(member) || did(&member.id));
        lanes.extend(writers.map(|member| lane(&member.id, false)));

        let at = |time: f64| (time.min(till) - from).max(0.0);
        for job in &self.jobs {
            for (i, run) in job.runs().iter().enumerate() {
                let ended = match run.how(self.live()) {
                    How::Writing | How::Sent => till,
                    _ => run.ended_at.unwrap_or(till),
                };
                let bar = |from: f64| Bar {
                    part: job.n,
                    run: i,
                    from: at(from),
                    to: at(ended),
                    how: run.how(self.live()),
                };
                if let Some(lane) = lanes.iter_mut().find(|lane| lane.id == run.member) {
                    lane.bars.push(bar(run.started_at));
                }
                lanes[0].bars.extend(run.submitted_at.map(bar));
            }
        }
        // With all of them in, it has the whole of it.
        let whole = self.phase == "finishing" || self.end_reason.as_deref() == Some("done");
        let last = runs().filter_map(|run| run.ended_at).fold(from, f64::max);
        if whole && till > last {
            lanes[0].bars.push(Bar {
                part: 0,
                run: 0,
                from: at(last),
                to: at(till),
                how: if self.live() { How::Sent } else { How::Taken },
            });
        }
        let place = |id: &str| lanes.iter().position(|lane| lane.id == id);
        let arrows = said().filter_map(|message| {
            Some(Arrow {
                n: message.n,
                at: at(message.at),
                from: place(&message.from)?,
                to: self.whom(message).into_iter().filter_map(place).collect(),
            })
        });
        let arrows = arrows.collect();
        Timeline {
            from,
            length: till - from,
            lanes,
            arrows,
        }
    }

    /// The board's lines, in the order things happened.
    pub fn lines(&self) -> Vec<Line> {
        if !self.timed() {
            return (0..self.messages.len()).map(Line::Said).collect();
        }
        let mut done: Vec<(f64, Line)> = Vec::new();
        for (i, job) in self.jobs.iter().enumerate() {
            for (j, run) in job.runs().iter().enumerate() {
                let how = run.result.as_deref();
                let by_lead = matches!(how, Some("collected" | "returned" | "conflict"));
                done.extend(
                    run.ended_at
                        .filter(|_| by_lead)
                        .map(|at| (at, Line::Done(i, j))),
                );
            }
        }
        done.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut done = done.into_iter().peekable();
        let mut lines = Vec::new();
        for (i, message) in self.messages.iter().enumerate() {
            while let Some((_, line)) = done.next_if(|(at, _)| *at <= message.at) {
                lines.push(line);
            }
            lines.push(Line::Said(i));
        }
        lines.extend(done.map(|(_, line)| line));
        lines
    }
}

/// How long the track of a timeline of `length` seconds is, and how far apart its lines are, with
/// no more than `most` of them: it stays as it is for a while as time goes on.
pub fn axis(length: f64, most: usize) -> (f64, f64) {
    const LENGTHS: [f64; 10] = [
        10.0, 15.0, 20.0, 30.0, 45.0, 60.0, 90.0, 120.0, 180.0, 240.0,
    ];
    const STEPS: [f64; 8] = [2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 240.0];
    let minutes = length / 60.0 * 1.04;
    let long = LENGTHS.into_iter().find(|long| *long >= minutes);
    let long = long.unwrap_or_else(|| (minutes / 120.0).ceil() * 120.0);
    let least = long / most.max(1) as f64;
    let step = STEPS.into_iter().find(|step| *step >= least);
    let step = step.unwrap_or_else(|| (least / 240.0).ceil() * 240.0);
    (long * 60.0, step * 60.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    /// One that began at 1000, with these parts' branch and `runs`.
    fn swarm(phase: &str, parts: &[(&str, Value)]) -> Swarm {
        let parts: Vec<Value> = (parts.iter().enumerate())
            .map(|(i, (branch, runs))| {
                let branch = (!branch.is_empty()).then_some(branch);
                let mut part = json!({"n": i + 1, "title": "A", "member": "codex",
                    "state": "working", "branch": branch});
                if *runs != json!("none") {
                    part["runs"] = runs.clone();
                }
                part
            })
            .collect();
        let member =
            |id: &str, role: &str, state: &str| json!({"id": id, "role": role, "state": state});
        serde_json::from_value(json!({"id": "a-1", "mode": "build", "phase": phase,
            "parts": parts, "ended_at": null, "members": [member("组长", "leader", "waiting"),
                member("codex", "member", "dismissed"), member("pi", "member", "thinking"),
                member("agy", "member", "dismissed")]}))
        .unwrap()
    }

    fn run(member: &str, from: f64, sent: Option<f64>, ended: Option<(f64, &str)>) -> Value {
        json!({"member": member, "started_at": from, "submitted_at": sent,
            "ended_at": ended.map(|(at, _)| at), "result": ended.map(|(_, how)| how)})
    }

    #[test]
    fn a_part_sent_back_and_handed_on_has_a_bar_for_each_time() {
        let runs = json!([
            run("codex", 1000.0, Some(1100.0), Some((1130.0, "returned"))),
            run("codex", 1130.0, None, Some((1200.0, "left"))),
            run("pi", 1260.0, None, None),
        ]);
        let other = json!([
            run("pi", 1010.0, Some(1050.0), None),
            run("pi", 1060.0, None, Some((1070.0, "eclipse")))
        ]);
        let now = swarm("building", &[("b.1", runs), ("b.2", other)]);
        let line = now.timeline(1300.0);
        assert_eq!((line.from, line.length), (1000.0, 300.0));
        // codex left and keeps its line, for it wrote; agy did not.
        let ids: Vec<_> = line.lanes.iter().map(|lane| lane.id.as_str()).collect();
        assert_eq!(ids, [LEADER, "codex", "pi"]);
        let bars = |lane: usize| -> Vec<_> {
            let bars = line.lanes[lane].bars.iter();
            bars.map(|bar| (bar.part, bar.from, bar.to, bar.how))
                .collect()
        };
        assert_eq!(
            bars(1),
            [(1, 0.0, 130.0, How::Ended), (1, 130.0, 200.0, How::Ended)]
        );
        // What is not over goes on until now; an end that is not known here is one.
        assert_eq!(
            bars(2),
            [
                (1, 260.0, 300.0, How::Writing),
                (2, 10.0, 300.0, How::Sent),
                (2, 60.0, 70.0, How::Ended),
            ]
        );
        // The lead has it from when it is handed in.
        assert_eq!(
            bars(0),
            [(1, 100.0, 130.0, How::Ended), (2, 50.0, 300.0, How::Sent)]
        );
        // Only what was written counts, not what the lead took to look at it.
        assert_eq!(now.jobs[0].wrote(1300.0), Some(100.0 + 70.0 + 40.0));
        assert_eq!(now.jobs[1].wrote(1300.0), Some(40.0 + 10.0));
        assert_eq!(now.wrote(1300.0), Some(4));
    }

    #[test]
    fn one_without_times_is_told_from_one_just_started() {
        let (none, empty) = (json!("none"), json!([]));
        let timed = |phase: &str, parts: &[(&str, Value)]| swarm(phase, parts).timed();
        // From before, or with a ranch that says nothing of it.
        assert!(!timed("closed", &[("b.1", empty.clone())]));
        assert!(!timed(
            "building",
            &[("b.1", empty.clone()), ("", empty.clone())]
        ));
        assert!(!timed("building", &[("b.1", none.clone())]));
        assert!(!timed("building", &[("", none)]));
        // Nobody wrote before it was over.
        assert!(!timed("ended", &[("", empty.clone())]));
        assert!(!timed("planning", &[("", empty.clone())]));
        // Nobody writes yet.
        assert!(timed("building", &[("", empty.clone())]));
        let ran = json!([run("pi", 1000.0, None, None)]);
        assert!(timed("building", &[("b.1", ran.clone())]));
        // Begun under the older ranch, and gone on with under this: no sum that leaves some out.
        let both = swarm("building", &[("b.1", empty), ("b.2", ran)]);
        assert!(both.timed());
        assert_eq!(
            (both.jobs[0].wrote(1060.0), both.wrote(1060.0)),
            (None, None)
        );
    }

    #[test]
    fn what_is_to_the_user_points_at_them_though_they_said_nothing() {
        let ran = json!([run("pi", 1000.0, None, None)]);
        let mut now = swarm("building", &[("b.1", ran)]);
        let said = |n: usize, from: &str, text: &str| json!({"n": n, "from": from, "role": "member", "at": 1000.0 + n as f64, "text": text});
        let mut lines = |said: Value| {
            now.messages = serde_json::from_value(said).unwrap();
            let line = now.timeline(1100.0);
            let ids: Vec<_> = line.lanes.into_iter().map(|lane| lane.id).collect();
            let to: Vec<_> = line.arrows.into_iter().map(|arrow| arrow.to).collect();
            (ids, to)
        };
        let (ids, to) = lines(json!([
            said(1, "pi", "@组长 好了"),
            said(2, LEADER, "@用户 加了一个人，@pi 接着写"),
        ]));
        assert_eq!(ids, [LEADER, "用户", "pi"]);
        assert_eq!(to, [vec![0], vec![1, 2]]);
        // One line for them, however often they are named or speak; none when they are not.
        let (ids, to) = lines(json!([
            said(1, LEADER, "@用户 看一下"),
            said(2, "用户", "@用户 是我，@组长 可以"),
        ]));
        assert_eq!((ids.len(), to), (3, vec![vec![1], vec![0]]));
        let (ids, _) = lines(json!([said(1, LEADER, "用户要的是这个")]));
        assert_eq!(ids, [LEADER, "pi"]);
    }
}
