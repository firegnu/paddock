//! A swarm of more than one table can hold (DESIGN §13 P5-279): ranch splits it into groups, each
//! with a lead and a board of its own, and once they are done their leads meet under a head lead,
//! who writes the one conclusion. `show` of the whole tells how each of these parts stands
//! ([`Group`]); what was said in one is read by the part's own number, `270102-1/g2`. Only whether
//! ranch tells of groups decides: paddock neither splits them itself nor makes up a name.
//!
//! In their meeting the head lead can ask the user, or the controller who suggested the swarm
//! ([`Question`]), and send a group back to what it came to; meanwhile the leads wait ([`Waits`],
//! P5-279b).
use crate::swarm::{self, Member, PHASES, Step, Swarm, Tone};
use serde::Deserialize;

/// The leads' meeting, after the swarm's number as a group's own `g1` is.
pub const TOP: &str = "top";
/// The one that runs the meeting, as ranch names it.
pub const HEAD: &str = "总组长";
/// The same one where it is told of.
const THE_HEAD: &str = "The head lead";
/// How long ranch lets the leads meet, in minutes, until their board says so itself.
pub const MEETING: f64 = 15.0;

/// What the groups are called; one after these goes by ranch's own name for it.
const NAMES: [&str; 12] = [
    "Group 1", "Group 2", "Group 3", "Group 4", "Group 5", "Group 6", "Group 7", "Group 8",
    "Group 9", "Group 10", "Group 11", "Group 12",
];

/// `g2`: the second group, or in the leads' meeting whoever speaks for it.
pub fn number(id: &str) -> Option<usize> {
    let digits = id.strip_prefix('g')?;
    let all = digits.bytes().all(|b| b.is_ascii_digit());
    digits.parse().ok().filter(|n| all && *n > 0)
}

/// The group `id` as it is called on the page.
pub fn name(id: &str) -> Option<&'static str> {
    NAMES.get(number(id)? - 1).copied()
}

/// A part of a swarm, `g2` or `top`, as it is called.
pub fn part_name(part: &str) -> &str {
    match part {
        TOP => "Leads",
        group => swarm::name(group),
    }
}

/// What the head lead asked, as `show` of the whole swarm tells of it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Question {
    /// Its number among the questions, which is not that of its message on the leads' board.
    pub n: usize,
    pub text: String,
    /// The controller it is for, by its name in corral; the user's without.
    pub to: Option<String>,
    /// `waiting`, `answered`, or `expired` once the leads went on without an answer.
    pub state: String,
    /// In Unix seconds: when they do. None where nothing waits for the answer (P5-274b).
    pub expires_at: Option<f64>,
    /// `用户`, or the controller.
    pub answered_by: Option<String>,
}

impl Question {
    pub fn waits(&self) -> bool {
        self.state == "waiting"
    }
}

/// What the leads' meeting waits for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Waits<'a> {
    /// The user's answer.
    User(&'a Question),
    /// The answer of the controller of this name; the user can give it too.
    Controller(&'a str),
    /// What the group of this name comes to now.
    Group(&'a str),
}

impl Waits<'_> {
    pub fn words(self) -> String {
        match self {
            Waits::User(_) => "Waiting for your answer".into(),
            Waits::Controller(name) | Waits::Group(name) => format!("Waiting for {name}"),
        }
    }
}

/// One of the groups, or the leads' meeting, as `show` of the whole swarm tells of it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Group {
    /// `270102-1/g1`.
    pub id: String,
    pub phase: String,
    pub end_reason: Option<String>,
    pub postman: String,
    /// In Unix seconds.
    pub started_at: f64,
    pub ended_at: Option<f64>,
    /// The number of the last message on its board.
    pub last_n: usize,
    pub has_conclusion: bool,
    pub members: Vec<Member>,
}

impl Group {
    /// `g1` or `top`.
    pub fn part(&self) -> &str {
        self.id.rsplit('/').next().unwrap_or_default()
    }

    pub fn name(&self) -> &str {
        part_name(self.part())
    }

    fn meets(&self) -> bool {
        self.part() == TOP
    }

    pub fn closed(&self) -> bool {
        self.phase == "closed"
    }

    /// Neither ended nor closed.
    pub fn live(&self) -> bool {
        !self.closed() && self.phase != "ended"
    }

    /// Over, and without a conclusion.
    pub fn fruitless(&self) -> bool {
        !self.live() && !self.has_conclusion
    }

    /// The seats round its table: the lead's first.
    pub fn seats(&self) -> Vec<&Member> {
        let (mut seats, others): (Vec<_>, Vec<_>) =
            self.members.iter().partition(|member| member.leader());
        seats.extend(others);
        seats
    }

    pub fn tone(&self, member: &Member) -> Tone {
        member.tone(self.live(), self.closed())
    }

    /// How many of its agents ranch opened so far, and of how many; none once it is through them.
    pub fn opening(&self) -> Option<(usize, usize)> {
        opening(&self.members).filter(|_| self.live())
    }

    /// How far it is, for the middle of its table.
    pub fn stage(&self) -> &str {
        match self.phase.as_str() {
            _ if self.fruitless() => "",
            _ if !self.live() => "Done",
            _ if self.opening().is_some() => "Opening",
            phase => phase_name(phase),
        }
    }

    /// How much of its time is gone, `minutes` in all; nothing for one that came to nothing.
    pub fn gone(&self, minutes: f64, now: f64) -> f32 {
        if !self.live() {
            return if self.has_conclusion { 1.0 } else { 0.0 };
        }
        if minutes <= 0.0 || self.opening().is_some() {
            return 0.0;
        }
        ((now - self.started_at) / 60.0 / minutes).clamp(0.0, 1.0) as f32
    }

    /// The line under its table: who it is at, or how it ended.
    pub fn says(&self) -> (String, Tone) {
        if !self.live() {
            return match (self.has_conclusion, self.meets()) {
                (true, false) => ("Conclusion ready".into(), Tone::Good),
                (true, true) => ("Finished".into(), Tone::Good),
                _ => ("Did not finish".into(), Tone::Bad),
            };
        }
        if self.postman == "lost" {
            return ("Not running".into(), Tone::Bad);
        }
        if let Some(stuck) = self.members.iter().find(|member| member.stuck()) {
            return (format!("{} needs you", stuck.name()), Tone::Wait);
        }
        if let Some((opened, all)) = self.opening() {
            return (format!("Opening {opened} of {all}"), Tone::Plain);
        }
        let thinking: Vec<_> = self.members.iter().filter(|m| m.thinking()).collect();
        let others = self.members.iter().filter(|m| !m.leader()).count();
        let words = match thinking.as_slice() {
            [] => return ("Waiting".into(), Tone::Plain),
            [lead] if lead.leader() && self.phase == "concluding" => {
                format!("{} is writing the draft", lead.name())
            }
            [lead] if lead.leader() && self.phase == "revising" => {
                format!("{} is writing the final", lead.name())
            }
            [one] => format!("{} is thinking", one.name()),
            all if all.len() == others && !all.iter().any(|m| m.leader()) => {
                "Everyone is thinking".into()
            }
            all => format!("{} are thinking", all.len()),
        };
        (words, Tone::Work)
    }

    /// Who of it is not there, while the others go on: could not be opened, stopped or quit.
    pub fn lacks(&self) -> Option<String> {
        let out = |member: &&Member| matches!(member.state.as_str(), "failed" | "gone");
        let out: Vec<_> = self.members.iter().filter(out).collect();
        match out.as_slice() {
            _ if !self.live() => None,
            [] => None,
            [one] => Some(format!("{} failed", one.name())),
            all => Some(format!("{} failed", all.len())),
        }
    }

    /// Why it came to nothing, in a sentence.
    pub fn why_none(&self) -> String {
        why_none(self.end_reason.as_deref(), &self.members)
    }

    /// `member` as it is called from outside the part: `codex in Group 2`.
    fn called(&self, member: &Member) -> String {
        match (self.meets(), member.leader()) {
            (true, true) => THE_HEAD.into(),
            (true, false) => format!("{}’s lead", member.name()),
            (false, true) => format!("{}’s lead", self.name()),
            (false, false) => format!("{} in {}", member.name(), self.name()),
        }
    }

    /// As its own board would be told of while nothing was said there yet, so that its page need
    /// not wait for that to be read.
    pub fn alone(&self, whole: &Swarm) -> Option<Swarm> {
        (self.live() && self.last_n == 0).then(|| Swarm {
            id: self.id.clone(),
            topic: whole.topic.clone(),
            cwd: whole.cwd.clone(),
            task: whole.task.clone(),
            phase: self.phase.clone(),
            postman: self.postman.clone(),
            started_at: self.started_at,
            elapsed: whole.elapsed,
            minutes: whole.minutes,
            turns: whole.turns,
            members: self.members.clone(),
            ..Swarm::default()
        })
    }
}

fn phase_name(phase: &str) -> &str {
    let known = PHASES.iter().find(|(known, _)| *known == phase);
    known.map_or(phase, |(_, name)| name)
}

fn opening(members: &[Member]) -> Option<(usize, usize)> {
    let opened = members.iter().filter(|m| !m.unopened()).count();
    (opened < members.len()).then_some((opened, members.len()))
}

impl Swarm {
    /// Whether it was split. A part of it is not itself.
    pub fn grouped(&self) -> bool {
        self.groups.is_some()
    }

    pub fn groups(&self) -> &[Group] {
        self.groups.as_deref().unwrap_or_default()
    }

    /// Its groups, and the leads' meeting once there is one.
    pub fn parts(&self) -> impl Iterator<Item = &Group> {
        self.groups().iter().chain(&self.meeting)
    }

    /// Which part of a swarm this is, `g1` or `top`; none for a whole one.
    pub fn part(&self) -> Option<&str> {
        self.id.split_once('/').map(|(_, part)| part)
    }

    /// How many of its agents are open so far, for a part; a whole one's are, once it is there.
    pub fn opening(&self) -> Option<(usize, usize)> {
        let part = self.live() && self.part().is_some();
        opening(&self.members).filter(|_| part)
    }

    /// The head lead while there is no meeting for them to be a member of.
    pub fn head_apart(&self) -> Option<&Member> {
        self.head.as_ref().filter(|_| self.meeting.is_none())
    }

    /// Whether the agent `name` takes part.
    pub fn has(&self, name: &str) -> bool {
        let parts = self.parts().flat_map(|part| &part.members);
        let all = self.members.iter().chain(parts).chain(self.head_apart());
        all.into_iter().any(|m| m.agent == name)
    }

    /// Everybody in what goes on now, each as it is called from outside its group: a lead whose
    /// group is done counts in the meeting only.
    pub fn at_it(&self) -> Vec<(String, &Member)> {
        let own = self.members.iter().map(|m| (m.name().to_owned(), m));
        let parts = self.parts().filter(|part| part.live());
        let parts = parts.flat_map(|part| part.members.iter().map(|m| (part.called(m), m)));
        let head = self.head_apart().filter(|_| self.live());
        let head = head.map(|head| (THE_HEAD.to_owned(), head));
        own.chain(parts).chain(head).collect()
    }

    /// What of the head lead's can be answered now, the one waited for first: until the final
    /// version is being written, those not answered in time too, and in a follow-up again.
    pub fn open_questions(&self) -> Vec<&Question> {
        if self.builds() {
            let all = self.questions.iter().flatten();
            let takes = self.live() && !self.lost();
            return all.filter(|one| takes && one.waits()).collect();
        }
        let meeting = self.meeting.as_ref();
        let takes = self.live()
            && !self.lost()
            && meeting.is_some_and(|meeting| meeting.live() && meeting.phase != "revising");
        let all = self.questions.iter().flatten().filter(|_| takes);
        let mut open: Vec<_> = all
            .filter(|question| matches!(question.state.as_str(), "waiting" | "expired"))
            .collect();
        open.sort_by_key(|question| !question.waits());
        open
    }

    /// What its leads wait for; nothing while they talk, and in one that writes, where the others
    /// go on meanwhile.
    pub fn waits(&self) -> Option<Waits<'_>> {
        if self.builds() {
            return None;
        }
        let open = self.open_questions();
        let mut open = open.into_iter().filter(|question| question.waits());
        // The user's own first.
        let first = open.clone().find(|question| question.to.is_none());
        if let Some(question) = first.or_else(|| open.next()) {
            return Some(match &question.to {
                None => Waits::User(question),
                Some(name) => Waits::Controller(name),
            });
        }
        let group = self
            .waiting_for
            .as_deref()
            .filter(|id| number(id).is_some());
        let group = group.filter(|_| self.live() && !self.lost());
        group.map(|id| Waits::Group(swarm::name(id)))
    }

    /// What is kept once the user saw the question that waits for them: apart from the keys of
    /// its ends ([`Swarm::read_key`]), which an older paddock knows too.
    pub fn question_key(&self) -> Option<String> {
        match self.waits()? {
            Waits::User(question) => Some(format!("{}?{}", self.id, question.n)),
            _ => None,
        }
    }

    /// What the Inbox says of the question that waits for the user.
    pub(crate) fn question_notice(&self) -> Option<String> {
        match self.waits()? {
            Waits::User(question) => Some(format!("{THE_HEAD} asks: {}", question.text.trim())),
            _ => None,
        }
    }

    /// The group this is the board of, when the head lead sent it back to what it came to.
    pub(crate) fn sent_back(&self) -> Option<&str> {
        let group = self.part().filter(|part| *part != TOP)?;
        (self.follow_ups() > 0).then(|| swarm::name(group))
    }

    /// The names the agents ranch could not end are called by: `codex in Group 2`.
    pub fn called(&self, agents: &[String]) -> String {
        if !self.grouped() {
            return swarm::called(agents, &self.members);
        }
        let name = |agent: &String| {
            let mut parts = self.parts();
            let found = parts.find_map(|part| {
                let member = part.members.iter().find(|m| m.agent == *agent)?;
                Some(part.called(member))
            });
            let head = self.head_apart().filter(|head| head.agent == *agent);
            let found = found.or(head.map(|_| THE_HEAD.into()));
            found.unwrap_or_else(|| agent.clone())
        };
        agents.iter().map(name).collect::<Vec<_>>().join(", ")
    }

    /// How a split one stands while it goes on: those the user is to see to, and the rest.
    pub(crate) fn split_now(&self) -> (String, String, Tone) {
        let plain = |words: &str| (String::new(), words.to_owned(), Tone::Work);
        let waits = self.waits();
        // Before those that are stuck: it is not waited for as long.
        if let Some(Waits::User(_)) = waits {
            let asks = " has a question for you";
            return (THE_HEAD.into(), asks.into(), Tone::Wait);
        }
        if let Some((name, _)) = self.at_it().into_iter().find(|(_, m)| m.stuck()) {
            return (name, " needs you".into(), Tone::Wait);
        }
        match waits {
            Some(Waits::Controller(name)) => return plain(&format!("Waiting for {name}")),
            Some(Waits::Group(name)) => return plain(&format!("{name} is talking again")),
            _ => {}
        }
        if self.meeting.is_some() {
            return plain("The leads are meeting");
        }
        let groups = self.groups();
        if groups.iter().any(|group| group.opening().is_some()) {
            return plain(OPENING);
        }
        let left = groups.iter().filter(|group| group.live()).count();
        let still = if left < groups.len() { "still " } else { "" };
        match left {
            0 => plain("The leads are about to meet"),
            1 => plain(&format!("1 group {still}talking")),
            left => plain(&format!("{left} groups {still}talking")),
        }
    }

    /// What the middle of a table says while nobody spoke: in a part that came to nothing, why.
    pub fn unsaid(&self) -> String {
        match self.part().is_some() && !self.live() && !self.concluded() {
            true => why_none(self.end_reason.as_deref(), &self.members),
            false => "Each answers on its own first.".into(),
        }
    }

    /// The tones of its parts, for the one that matters most.
    pub(crate) fn split_tones(&self) -> Vec<Tone> {
        let parts = self.parts().filter(|_| !self.closed());
        let tones = parts.flat_map(|part| part.members.iter().map(|m| part.tone(m)));
        let head = self.head_apart().map(|head| self.tone(head));
        let asks = matches!(self.waits(), Some(Waits::User(_))).then_some(Tone::Wait);
        tones.chain(head).chain(asks).collect()
    }

    pub(crate) fn split_steps(&self) -> Vec<Step> {
        let names = ["Groups", "Leads’ meeting", "Finished"].map(str::to_owned);
        let [groups, meeting, finished] = names;
        if !self.live() {
            let done = self.reason() == Some("done");
            let end = Step::End(self.why().to_owned(), done);
            let met = self.meeting.is_some().then_some(meeting);
            let was = [Some(groups), met].into_iter().flatten();
            return was.filter(|_| done).map(Step::Was).chain([end]).collect();
        }
        match self.phase.as_str() {
            "groups" => vec![Step::Now(groups), Step::Next(meeting), Step::Next(finished)],
            "meeting" => vec![Step::Was(groups), Step::Now(meeting), Step::Next(finished)],
            other => vec![Step::Now(other.to_owned())],
        }
    }

    /// How far `part` is, for the middle of its table: the leads' wait for a group in two lines.
    pub fn stage_of(&self, part: &Group) -> String {
        match self.waits().filter(|_| part.meets()) {
            Some(Waits::Group(name)) => format!("Waiting for\n{name}"),
            _ => part.stage().into(),
        }
    }

    /// The line under the table of `part`: [`Group::says`], or whom the leads wait for.
    pub fn says_of(&self, part: &Group) -> (String, Tone) {
        let own = part.says();
        match self.waits().filter(|_| part.meets()) {
            Some(waits @ Waits::User(_)) => (waits.words(), Tone::Wait),
            _ if own.1 == Tone::Wait => own,
            Some(waits @ Waits::Controller(_)) => (waits.words(), Tone::Plain),
            Some(Waits::Group(name)) => (format!("{name} is talking again"), Tone::Plain),
            None => own,
        }
    }

    /// Why a split one has no conclusion. Ranch does not say who was lost when the leads never
    /// met, so neither does this.
    pub(crate) fn split_why_none(&self) -> String {
        let why = match (self.end_reason.as_deref(), &self.meeting) {
            (Some("stopped"), _) => "You stopped it before it had one.",
            (Some("timeout"), _) => "Time ran out before the head lead handed one in.",
            (Some("failed"), Some(_)) => "The leads’ meeting couldn’t go on.",
            (Some("failed"), None) => "The swarm couldn’t go on, so the leads never met.",
            (Some(other), _) => other,
            (None, _) => "",
        };
        // Each group's is on its own page.
        let some = self.groups().iter().any(|group| group.has_conclusion);
        let more = match some {
            true => " What its groups came to is still there to read.",
            false if self.groups().iter().all(|group| !group.live()) => {
                " None of its groups came to a conclusion."
            }
            false => "",
        };
        format!("{why}{more}").trim().to_owned()
    }

    /// Whether any part of a split one can still be told something.
    pub(crate) fn split_takes_words(&self) -> bool {
        let open = |part: &Group| part.live() && part.phase != "revising";
        match &self.meeting {
            Some(meeting) => open(meeting),
            None => self.groups().iter().any(open),
        }
    }

    /// The line under the leads' table before they meet.
    pub fn meets_when(&self) -> String {
        let mut left = self.groups().iter().filter(|group| group.live());
        match (left.next(), left.next()) {
            _ if !self.live() => "They did not meet".into(),
            (Some(last), None) => format!("Starts when {} is done", last.name()),
            (None, _) => "About to start".into(),
            _ => "Meets when every group is done".into(),
        }
    }

    /// The leads' board as it is shown: a group's conclusion in short, as it is whole on the
    /// group's own page, and the groups by the names they have here.
    pub fn shorten(&mut self) {
        if self.part() != Some(TOP) {
            return;
        }
        for message in &mut self.messages {
            message.text = match message.role.as_str() {
                "conclusion" => excerpt(&message.text),
                _ => named(&message.text),
            };
        }
    }
}

/// Why a group with `members` has no conclusion, by ranch's `reason`.
fn why_none(reason: Option<&str>, members: &[Member]) -> String {
    let out = |member: &&Member| matches!(member.state.as_str(), "failed" | "gone");
    let out = members.iter().filter(out).count();
    match reason {
        Some("stopped") => "You stopped it.".into(),
        Some("timeout") => "It ran out of time.".into(),
        Some("failed") | None if out == 1 => "1 of its agents failed.".into(),
        Some("failed") | None if out > 1 => format!("{out} of its agents failed."),
        Some("failed") | None => "It couldn’t go on.".into(),
        Some(other) => format!("{other}."),
    }
}

/// How a split one stands while some of its agents are not there yet.
pub(crate) const OPENING: &str = "Opening the agents";

/// How much of a group's conclusion the leads' board shows, in letters.
const EXCERPT: usize = 120;

/// The beginning of `text`, its Markdown read, in one paragraph: what is under its first heading.
fn excerpt(text: &str) -> String {
    use crate::markdown::Block;
    let blocks = crate::markdown::blocks(text);
    let heading = |block: &Block| matches!(block, Block::Heading(..));
    let first: Vec<Block> = blocks
        .iter()
        .skip_while(|block| heading(block))
        .take_while(|block| !heading(block))
        .cloned()
        .collect();
    let blocks = if first.is_empty() { blocks } else { first };
    let pieces = crate::chat_text::pieces(&blocks).into_iter();
    let words: Vec<String> = pieces
        .map(|(piece, _)| piece.trim().to_owned())
        .filter(|piece| !piece.is_empty())
        .collect();
    let words = words.join(" ");
    match words.char_indices().nth(EXCERPT) {
        Some((at, _)) => format!("{}…", words[..at].trim_end()),
        None => words,
    }
}

/// `@g2` as `@Group 2`, and `g1 #7` as `Group 1 #7`.
fn named(text: &str) -> String {
    let more = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '/' | '.');
    let (mut out, mut from) = (String::new(), 0);
    for (at, _) in text.match_indices('g') {
        let before = text[..at].chars().next_back();
        let digits = text[at + 1..].bytes().take_while(u8::is_ascii_digit);
        let end = at + 1 + digits.count();
        let after = text[end..].trim_start_matches(' ').strip_prefix('#');
        let cites = after.is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit()));
        let whole = !before.is_some_and(more) && !text[end..].starts_with(more);
        let named = name(&text[at..end]).filter(|_| whole && (before == Some('@') || cites));
        if let Some(name) = named {
            out.extend([&text[from..at], name]);
            from = end;
        }
    }
    out + &text[from..]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::swarm::{Mark, Scope, marks_in};
    use serde_json::{Value, json};

    fn members(of: &[(&str, &str)], part: &str) -> Value {
        let all = of.iter().map(|(id, state)| {
            let role = if id.ends_with("组长") {
                "leader"
            } else {
                "member"
            };
            json!({"id": id, "role": role, "kind": "claude", "state": state, "problem": null,
                "agent": format!("swarm/270102-1/{part}/{id}")})
        });
        all.collect()
    }

    /// A group's phase, whether it has a conclusion, and its members with their states.
    type Of<'a> = (&'a str, bool, &'a [(&'a str, &'a str)]);

    /// A whole as `show` tells of it: what ranch leaves out of a split one is left out here too.
    fn whole(phase: &str, groups: &[Of], with: Value) -> Swarm {
        let groups = groups.iter().enumerate().map(|(at, (phase, done, of))| {
            let part = format!("g{}", at + 1);
            json!({"id": format!("270102-1/{part}"), "phase": phase, "postman": "running",
                "end_reason": null, "started_at": 0.0, "ended_at": null, "last_n": 3,
                "has_conclusion": done, "members": members(of, &part)})
        });
        let groups: Vec<Value> = groups.collect();
        let mut whole = json!({"id": "270102-1", "topic": "t", "cwd": "/d", "phase": phase,
            "end_reason": null, "postman": "running", "conclusion": null, "round": 1,
            "minutes": 20, "groups": groups, "meeting": null});
        for (key, value) in with.as_object().into_iter().flatten() {
            whole[key] = value.clone();
        }
        serde_json::from_value(whole).unwrap()
    }

    const TALK: &[(&str, &str)] = &[("claude", "thinking"), ("组长", "waiting")];
    const STUCK: &[(&str, &str)] = &[("claude", "needs_you"), ("组长", "waiting")];
    const OPENS: &[(&str, &str)] = &[("claude", "waiting"), ("组长", "starting")];
    const QUIET: &[(&str, &str)] = &[("claude", "waiting"), ("组长", "waiting")];

    /// What the row, the large words and the task's card say on the way.
    #[test]
    fn a_split_one_says_where_it_is() {
        let talks = ("discussing", false, TALK);
        let done = ("ended", true, QUIET);
        let says = |swarm: &Swarm| {
            let (who, rest, _) = swarm.headline();
            (swarm.summary().0, who + &rest)
        };
        let at = |groups: &[_]| says(&whole("groups", groups, json!({})));
        let both = |line: &str| (line.to_owned(), format!("{line}."));
        let opens = ("first_round", false, OPENS);
        let opening = (OPENING.to_owned(), "Opening the agents…".to_owned());
        assert_eq!(at(&[talks, opens]), opening);
        assert_eq!(at(&[talks, talks]), both("2 groups talking"));
        assert_eq!(at(&[talks, done, done]), both("1 group still talking"));
        assert_eq!(at(&[done, done]), both("The leads are about to meet"));
        let stuck = ("discussing", false, STUCK);
        assert_eq!(at(&[talks, stuck]), both("claude in Group 2 needs you"));
        // One whose group is over waits for nobody.
        let over = ("ended", true, STUCK);
        assert_eq!(at(&[talks, over]), both("1 group still talking"));

        let meets = |state: &str| {
            let of = members(&[("g1", state), ("总组长", "waiting")], "top");
            let meeting = json!({"id": "270102-1/top", "phase": "discussing", "last_n": 2,
                "postman": "running", "members": of});
            whole(
                "meeting",
                &[over, done],
                json!({"meeting": meeting, "task": "P1"}),
            )
        };
        assert_eq!(says(&meets("thinking")), both("The leads are meeting"));
        assert_eq!(says(&meets("needs_you")), both("Group 1’s lead needs you"));
        assert_eq!(
            meets("needs_you").talk().unwrap().words,
            "Group 1’s lead needs you"
        );
    }

    /// It ended before the leads met: what each group came to can be read, and who was lost is not
    /// guessed at. Nothing more can be asked of one that has a conclusion.
    #[test]
    fn a_split_one_ends_as_ranch_says() {
        let done = ("ended", true, QUIET);
        let none = ("ended", false, QUIET);
        let failed = json!({"end_reason": "failed"});
        let (strong, rest) = whole("ended", &[done, none], failed.clone()).over();
        assert_eq!(strong, "No conclusion.");
        assert_eq!(
            rest,
            " The swarm couldn’t go on, so the leads never met. \
             What its groups came to is still there to read."
        );
        let (_, rest) = whole("ended", &[none, none], failed).over();
        assert!(rest.ends_with("None of its groups came to a conclusion."));

        let end = json!({"end_reason": "done", "conclusion": "So."});
        let mut swarm = whole("ended", &[done, none], end);
        assert!(!swarm.takes_question());
        swarm.listed = 19;
        assert_eq!(swarm.over().1, " Its 19 agents are still open.");
        assert!(swarm.closes().starts_with("Closes its 19 agents."));
        // Only one had a conclusion, so that is the whole's: there was no meeting.
        let steps = [
            Step::Was("Groups".into()),
            Step::End("Finished".into(), true),
        ];
        assert_eq!(swarm.steps(), steps);
        let part: Swarm = serde_json::from_value(json!({"id": "270102-1/g1", "phase": "ended",
            "round": 1, "conclusion": "So."}))
        .unwrap();
        assert!(!part.takes_question());
        let none: Swarm = serde_json::from_value(json!({"id": "270102-1/g1", "phase": "ended",
            "end_reason": "stopped"}))
        .unwrap();
        assert_eq!(none.unsaid(), "You stopped it.");
        assert_eq!(part.headline().1, "Group 1 is done.");
    }

    /// Numbers lead to the board they are of, and only to messages that are there.
    #[test]
    fn a_number_is_of_the_board_it_names() {
        let scope = Scope {
            last: 4,
            groups: &[9, 2],
            ..Scope::default()
        };
        let found = |text: &str| -> Vec<(String, Mark)> {
            let marks = marks_in(text, scope).into_iter();
            marks
                .map(|(at, mark)| (text[at].to_owned(), mark))
                .collect()
        };
        assert_eq!(
            found("见 g1 #9、Group 2 #1 和 #4；g2 #3、g7 #1、png1 #2"),
            [
                ("g1 #9".into(), Mark::Elsewhere(1, 9)),
                ("Group 2 #1".into(), Mark::Elsewhere(2, 1)),
                ("#4".into(), Mark::Message(4)),
                // Not one of theirs: the number alone is of this board.
                ("#3".into(), Mark::Message(3)),
                ("#1".into(), Mark::Message(1)),
                ("#2".into(), Mark::Message(2)),
            ]
        );
    }

    /// The leads' board calls the groups by their names and has their conclusions in short.
    #[test]
    fn the_leads_board_is_in_short() {
        let long = format!("## Title\n\n{}\n\n## Next\n\nMore.", "word ".repeat(60));
        let said = |from: &str, role: &str, text: &str| json!({"n": 1, "from": from, "role": role, "at": 0.0, "text": text});
        let messages = json!([
            said("g1", "conclusion", &long),
            said("g2", "member", "@g1 说的 g1 #3 对，@g12x、png1 不算"),
        ]);
        let board = |id: &str| -> Swarm {
            let mut swarm: Swarm =
                serde_json::from_value(json!({"id": id, "messages": messages})).unwrap();
            swarm.shorten();
            swarm
        };
        let top = board("270102-1/top");
        assert!(top.messages[0].text.starts_with("word word"));
        assert!(top.messages[0].text.ends_with("word…"));
        assert_eq!(
            top.messages[1].text,
            "@Group 1 说的 Group 1 #3 对，@g12x、png1 不算"
        );
        assert_eq!(board("270102-1/g1").messages[0].text, long);
    }

    /// Until ranch tells of it: agents of the same name are each in their own group.
    #[test]
    fn agents_are_told_apart_by_their_groups() {
        let agent = |name: &str, group: Option<&str>| {
            let mut labels = serde_json::Map::new();
            labels.extend(group.map(|group| ("group".to_owned(), json!(group))));
            crate::corral::Agent {
                name: format!("swarm/270102-1/{name}"),
                labels,
                ..Default::default()
            }
        };
        let agents = [
            agent("g2/leader", Some("g2")),
            agent("g1/claude", Some("g1")),
            agent("g2/claude", Some("g2")),
            agent("top/leader", Some("top")),
        ];
        let swarm = Swarm::of_agents("270102-1", agents.iter());
        let groups: Vec<_> = swarm
            .groups()
            .iter()
            .map(|g| (g.part(), g.members.len()))
            .collect();
        assert_eq!(groups, [("g1", 1), ("g2", 2)]);
        assert!(swarm.members.is_empty() && swarm.groups()[1].members[1].leader());
        let one = Swarm::of_agents("1", [agent("claude", None)].iter());
        assert!(!one.grouped() && one.members.len() == 1);
    }
}
