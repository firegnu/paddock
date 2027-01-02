//! How a task is split among several agents, as its task file has it (DESIGN §13 P5-274): the
//! section `## 拆法`, a sentence of why if there is one, then a block of JSON, which is what
//! `ranch swarm build` takes. Nothing of it is paddock's own: a field ranch adds later is kept and
//! handed on, and what is not understood is said so and left alone. The dialog takes the section
//! out of the body to edit it ([`take`]) and puts it back when it saves ([`Held::put`]); a plan
//! nobody changed goes back to the letter.
use crate::swarm_roster::Choice;
use serde_json::{Map, Value, json};
use std::ops::{Range, RangeInclusive};

pub const HEADING: &str = "## 拆法";
/// How long ranch lets it go on when the plan does not say, in minutes; how far − and + go and
/// how much they take off or add.
pub const USUAL_MINUTES: u64 = 60;
pub const MINUTES: RangeInclusive<u64> = 15..=240;
pub const MINUTES_STEP: u64 = 15;

/// Where the section is in a body, in bytes: all of it, what stands before its JSON, and the JSON;
/// none without one. `open` where the block never ends.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Section {
    range: Range<usize>,
    json: Option<Range<usize>>,
    why: Range<usize>,
    open: bool,
}

/// A line that opens a block of code, or could close one: its character, how many, and what follows.
fn fence(line: &str) -> Option<(char, usize, &str)> {
    let inner = line.trim_start_matches(' ');
    if line.len() - inner.len() > 3 {
        return None;
    }
    let mark = inner.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let count = inner.chars().take_while(|c| *c == mark).count();
    let info = inner[count..].trim();
    (count >= 3 && !(mark == '`' && info.contains('`'))).then_some((mark, count, info))
}

fn heading(line: &str) -> bool {
    line.starts_with("## ") || line.starts_with("# ")
}

/// The lines of `text` as they are, each with where it starts.
fn lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut at = 0;
    text.split_inclusive('\n').map(move |line| {
        at += line.len();
        (at - line.len(), line)
    })
}

/// The headings of sections in `body`, those in blocks of code left out, each with where it starts.
fn headings(body: &str) -> Vec<(usize, &str)> {
    let mut open: Option<(char, usize)> = None;
    let mut found = Vec::new();
    for (at, line) in lines(body) {
        match (open, fence(line)) {
            (Some((mark, count)), Some((other, more, ""))) if mark == other && more >= count => {
                open = None;
            }
            (Some(_), _) => {}
            (None, Some((mark, count, _))) => open = Some((mark, count)),
            (None, None) if heading(line) => found.push((at, line.trim_end())),
            (None, None) => {}
        }
    }
    found
}

/// The first `## 拆法` in `body`.
fn find(body: &str) -> Option<Section> {
    let all = headings(body);
    let nth = all.iter().position(|(_, line)| *line == HEADING)?;
    let start = all[nth].0;
    let mut end = all.get(nth + 1).map_or(body.len(), |(at, _)| *at);
    let (mut json, mut closing) = (None, None);
    let first = start
        + body[start..]
            .find('\n')
            .map_or(body.len() - start, |at| at + 1);
    let mut why = first..end;
    let mut from = 0;
    for (at, line) in lines(&body[first..end]) {
        match (closing, fence(line)) {
            (None, Some((mark, count, info))) => {
                closing = Some((mark, count));
                if json.is_none() && (info.is_empty() || info.eq_ignore_ascii_case("json")) {
                    from = first + at + line.len();
                    why.end = first + at;
                    json = Some(from..end);
                }
            }
            (Some((mark, count)), Some((other, more, ""))) if mark == other && more >= count => {
                closing = None;
                if let Some(json) = json.as_mut().filter(|json| json.start == from && from > 0) {
                    json.end = first + at;
                    from = 0;
                }
            }
            _ => {}
        }
    }
    // A block that never ends would have all the sections after it: they are not the plan's.
    let open = closing.is_some();
    if open {
        let next = lines(&body[first..end]).find(|(_, line)| heading(line));
        if let Some((at, _)) = next {
            end = first + at;
            why.end = why.end.min(end);
            json = json.map(|json| json.start.min(end)..json.end.min(end));
        }
    }
    Some(Section {
        range: start..end,
        json,
        why,
        open,
    })
}

/// The plan's JSON in `body` as it stands there, to hand to ranch.
pub fn json_in(body: &str) -> Result<&str, String> {
    let section =
        find(body).ok_or_else(|| format!("There is no \u{201c}{HEADING}\u{201d} section"))?;
    if section.open {
        return Err(format!(
            "A ``` block in \u{201c}{HEADING}\u{201d} isn\u{2019}t closed"
        ));
    }
    let json = section
        .json
        .ok_or_else(|| format!("There is no ```json block in \u{201c}{HEADING}\u{201d}"))?;
    Ok(&body[json])
}

/// How many parts the plan in `body` has; none without the section.
pub fn parts_in(body: &str) -> Option<Result<usize, String>> {
    find(body)?;
    Some(json_in(body).and_then(Plan::read).map(|plan| plan.count()))
}

/// A section taken out of its body, to be put back.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Held {
    /// The section as it was; empty for a plan that is new.
    raw: String,
    json: Range<usize>,
    /// What its JSON was read as; none when it could not be.
    was: Option<Plan>,
    /// Whether a blank line, or nothing, was before it.
    spaced: bool,
    /// How many sections were before it, and the heading right after it.
    nth: usize,
    next: Option<String>,
    /// Why it is split this way.
    pub why: String,
}

/// Takes the section out of `body`, leaving the rest as it is: with its plan, or why that cannot be
/// read. None without one.
pub fn take(body: &str) -> Option<(String, Held, Result<Plan, String>)> {
    let section = find(body)?;
    let plan = json_in(body).and_then(Plan::read);
    let Range { start, end } = section.range;
    let all = headings(body);
    let json = section.json.unwrap_or(end..end);
    let held = Held {
        raw: body[start..end].to_owned(),
        json: json.start - start..json.end - start,
        was: plan.clone().ok(),
        spaced: start == 0 || body[..start].ends_with("\n\n"),
        nth: all.iter().filter(|(at, _)| *at < start).count(),
        next: body[end..]
            .lines()
            .next()
            .map(|line| line.trim_end().to_owned()),
        why: body[section.why].trim().to_owned(),
    };
    Some((format!("{}{}", &body[..start], &body[end..]), held, plan))
}

impl Held {
    /// Whether there is a plan to go with it: one that could not be read has none.
    pub fn read(&self) -> bool {
        self.raw.is_empty() || self.was.is_some()
    }

    /// Whether the file had the section, rather than a plan that is new.
    pub fn was_there(&self) -> bool {
        !self.raw.is_empty()
    }

    /// Where in `rest`, which may have been edited meanwhile, the section was.
    fn place(&self, rest: &str) -> usize {
        let all = headings(rest);
        let same = |(_, line): &&(usize, &str)| Some(*line) == self.next.as_deref();
        let nth = all.get(self.nth);
        let found = nth.filter(same).or_else(|| all.iter().find(same)).or(nth);
        found.map_or(rest.len(), |(at, _)| *at)
    }

    /// `rest` with the section back in it, saying `plan`, or as it was without one. Refused where
    /// it would not be read back as that.
    pub fn put(&self, rest: &str, plan: Option<&Plan>) -> Result<String, String> {
        if headings(rest).iter().any(|(_, line)| *line == HEADING) {
            return Err(format!(
                "The text in Write has a \u{201c}{HEADING}\u{201d} section too. Take it out there"
            ));
        }
        let mut section = match plan {
            Some(plan) if self.raw.is_empty() => {
                format!("{HEADING}\n\n```json\n{}\n```\n", plan.json())
            }
            Some(plan) if self.was.as_ref() != Some(plan) => {
                let Range { start, end } = self.json;
                format!(
                    "{}{}\n{}",
                    &self.raw[..start],
                    plan.json(),
                    &self.raw[end..]
                )
            }
            _ => self.raw.clone(),
        };
        let at = self.place(rest);
        let (before, after) = rest.split_at(at);
        let mut whole = before.to_owned();
        if at == rest.len() {
            let apart = if self.spaced || self.raw.is_empty() {
                "\n\n"
            } else {
                "\n"
            };
            while !whole.is_empty() && !whole.ends_with(apart) {
                whole.push('\n');
            }
        }
        if !after.is_empty() && self.next.is_none() {
            while !section.ends_with("\n\n") {
                section.push('\n');
            }
        }
        whole.push_str(&section);
        whole.push_str(after);
        let back = json_in(&whole).and_then(Plan::read);
        match plan {
            Some(plan) if back.as_ref() != Ok(plan) => Err(format!(
                "\u{201c}{HEADING}\u{201d} can\u{2019}t be put back in the file: is a ``` block open in Write?"
            )),
            _ => Ok(whole),
        }
    }

    /// `rest` as it is without the section, no blank line left at its end.
    pub fn gone(&self, rest: &str) -> String {
        match &self.next {
            None if !self.raw.is_empty() && rest.ends_with("\n\n") => {
                format!("{}\n", rest.trim_end_matches('\n'))
            }
            _ => rest.to_owned(),
        }
    }
}

/// Whose model and effort: a part's, or the lead's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Who {
    Part(usize),
    Lead,
}

/// What `ranch swarm build` takes, all of it as written; the parts are counted from 0 here and from
/// 1 in `after`.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    root: Map<String, Value>,
}

/// A part nobody has filled in.
fn blank() -> Value {
    json!({"title": "", "kind": "codex", "effort": "high", "files": []})
}

fn text<'a>(of: &'a Map<String, Value>, key: &str) -> &'a str {
    of.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// Puts `value` under `key`, nothing there when it is none or empty.
fn put(of: &mut Map<String, Value>, key: &str, value: Option<&str>) {
    match value.filter(|value| !value.is_empty()) {
        Some(value) => drop(of.insert(key.to_owned(), json!(value))),
        None => drop(of.remove(key)),
    }
}

/// On one line, as a person would write it.
fn inline(value: &Value) -> String {
    match value {
        Value::Object(of) => {
            let fields: Vec<String> = of.iter().map(|(key, value)| field(key, value)).collect();
            format!("{{{}}}", fields.join(", "))
        }
        Value::Array(all) => {
            let all: Vec<String> = all.iter().map(inline).collect();
            format!("[{}]", all.join(", "))
        }
        other => other.to_string(),
    }
}

fn field(key: &str, value: &Value) -> String {
    format!("{}: {}", json!(key), inline(value))
}

/// The fields of `of`, those of `first` before the rest.
fn fields(of: &Map<String, Value>, first: &[&str]) -> Vec<String> {
    let known = first.iter().filter_map(|key| Some((*key, of.get(*key)?)));
    let rest = of.iter().map(|(key, value)| (key.as_str(), value));
    let rest = rest.filter(|(key, _)| !first.contains(key));
    known
        .chain(rest)
        .map(|(key, value)| field(key, value))
        .collect()
}

impl Plan {
    /// Two parts to fill in.
    pub fn new() -> Plan {
        let Value::Object(root) = json!({"minutes": USUAL_MINUTES, "parts": [blank(), blank()]})
        else {
            unreachable!()
        };
        Plan { root }
    }

    /// Reads it, or says what of it is not as ranch has it. Fields it does not know stay.
    pub fn read(json: &str) -> Result<Plan, String> {
        let root: Value = serde_json::from_str(json)
            .map_err(|error| format!("Its JSON can\u{2019}t be read: {error}"))?;
        let Value::Object(root) = root else {
            return Err("Its JSON isn\u{2019}t an object".into());
        };
        let wrong =
            |place: &str, key: &str, what: &str| format!("{place}{key} isn\u{2019}t {what}");
        let strings = |of: &Map<String, Value>, place: &str, keys: &[&str]| {
            let bad = keys
                .iter()
                .find(|key| !matches!(of.get(**key), None | Some(Value::Null | Value::String(_))));
            bad.map_or(Ok(()), |key| Err(wrong(place, key, "text")))
        };
        if !matches!(root.get("minutes"), None | Some(Value::Null))
            && root["minutes"].as_u64().is_none()
        {
            return Err(wrong("", "minutes", "a whole number"));
        }
        match root.get("leader") {
            None | Some(Value::Null) => {}
            Some(Value::Object(leader)) => {
                strings(leader, "The leader\u{2019}s ", &["model", "effort"])?
            }
            Some(_) => return Err(wrong("", "leader", "an object")),
        }
        let Some(Value::Array(parts)) = root.get("parts") else {
            return Err("It has no list of parts".into());
        };
        for (at, part) in parts.iter().enumerate() {
            let place = format!("Part {}\u{2019}s ", at + 1);
            let Value::Object(part) = part else {
                return Err(format!("Part {} isn\u{2019}t an object", at + 1));
            };
            strings(
                part,
                &place,
                &["title", "detail", "kind", "model", "effort"],
            )?;
            let list = |key: &str, good: fn(&Value) -> bool| match part.get(key) {
                None | Some(Value::Null) => true,
                Some(Value::Array(all)) => all.iter().all(good),
                Some(_) => false,
            };
            if !list("files", Value::is_string) {
                return Err(wrong(&place, "files", "a list of paths"));
            }
            if !list("after", Value::is_u64) {
                return Err(wrong(&place, "after", "a list of parts\u{2019} numbers"));
            }
        }
        Ok(Plan { root })
    }

    /// Laid out as the convention has it: a part on two lines.
    pub fn json(&self) -> String {
        let mut head = self.root.clone();
        head.remove("parts");
        let mut head = fields(&head, &["minutes", "leader"]).join(", ");
        if !head.is_empty() {
            head.push_str(", ");
        }
        let parts: Vec<String> = self
            .parts()
            .iter()
            .filter_map(Value::as_object)
            .map(|part| {
                let (mut what, mut rest) = (part.clone(), part.clone());
                what.retain(|key, _| matches!(key.as_str(), "title" | "detail"));
                rest.retain(|key, _| !matches!(key.as_str(), "title" | "detail"));
                let what = fields(&what, &["title", "detail"]).join(", ");
                let order = ["kind", "model", "effort", "files", "after"];
                let rest = fields(&rest, &order).join(", ");
                let between = if what.is_empty() || rest.is_empty() {
                    ""
                } else {
                    ",\n   "
                };
                format!("  {{{what}{between}{rest}}}")
            })
            .collect();
        format!("{{{head}\"parts\": [\n{}\n]}}", parts.join(",\n"))
    }

    fn parts(&self) -> &[Value] {
        let parts = self.root.get("parts").and_then(Value::as_array);
        parts.map_or(&[], Vec::as_slice)
    }

    fn parts_mut(&mut self) -> &mut Vec<Value> {
        let parts = self.root.entry("parts").or_insert_with(|| json!([]));
        parts.as_array_mut().expect("read as a list")
    }

    fn part(&self, at: usize) -> &Map<String, Value> {
        self.parts()[at].as_object().expect("read as an object")
    }

    fn part_mut(&mut self, at: usize) -> &mut Map<String, Value> {
        self.parts_mut()[at]
            .as_object_mut()
            .expect("read as an object")
    }

    pub fn count(&self) -> usize {
        self.parts().len()
    }

    pub fn title(&self, at: usize) -> &str {
        text(self.part(at), "title")
    }

    pub fn set_title(&mut self, at: usize, title: &str) {
        self.part_mut(at).insert("title".into(), json!(title));
    }

    pub fn detail(&self, at: usize) -> &str {
        text(self.part(at), "detail")
    }

    pub fn set_detail(&mut self, at: usize, detail: &str) {
        put(self.part_mut(at), "detail", Some(detail));
    }

    /// The lead is a Claude Code.
    pub fn kind(&self, who: Who) -> &str {
        match who {
            Who::Part(at) => text(self.part(at), "kind"),
            Who::Lead => "claude",
        }
    }

    /// Another kind, with its own model and effort.
    pub fn set_kind(&mut self, at: usize, kind: &str) {
        if self.kind(Who::Part(at)) != kind {
            let part = self.part_mut(at);
            part.insert("kind".into(), json!(kind));
            part.remove("model");
            part.remove("effort");
        }
    }

    pub fn choice(&self, who: Who) -> Choice {
        let of = match who {
            Who::Part(at) => Some(self.part(at)),
            Who::Lead => self.root.get("leader").and_then(Value::as_object),
        };
        let said = |key| of.map(|of| text(of, key)).filter(|said| !said.is_empty());
        Choice {
            model: said("model").map(str::to_owned),
            effort: said("effort").map(str::to_owned),
        }
    }

    pub fn set_choice(&mut self, who: Who, choice: &Choice) {
        if self.choice(who) == *choice {
            return;
        }
        let of = match who {
            Who::Part(at) => self.part_mut(at),
            Who::Lead => {
                let leader = self.root.entry("leader").or_insert(Value::Null);
                if !leader.is_object() {
                    *leader = json!({});
                }
                leader.as_object_mut().expect("just made one")
            }
        };
        put(of, "model", choice.model.as_deref());
        put(of, "effort", choice.effort.as_deref());
        if who == Who::Lead && of.is_empty() {
            self.root.remove("leader");
        }
    }

    pub fn files(&self, at: usize) -> Vec<&str> {
        let files = self.part(at).get("files").and_then(Value::as_array);
        files
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect()
    }

    fn set_files(&mut self, at: usize, files: Vec<String>) {
        self.part_mut(at).insert("files".into(), json!(files));
    }

    pub fn add_file(&mut self, at: usize, file: &str) {
        let mut files: Vec<String> = self.files(at).into_iter().map(str::to_owned).collect();
        if !files.iter().any(|own| own == file) {
            files.push(file.to_owned());
            self.set_files(at, files);
        }
    }

    pub fn remove_file(&mut self, at: usize, file: &str) {
        let files = self.files(at).into_iter().filter(|own| *own != file);
        let files = files.map(str::to_owned).collect();
        self.set_files(at, files);
    }

    /// The numbers, from 1, of the parts it waits for.
    pub fn after(&self, at: usize) -> Vec<usize> {
        let after = self.part(at).get("after").and_then(Value::as_array);
        let numbers = after.into_iter().flatten().filter_map(Value::as_u64);
        numbers.map(|n| n as usize).collect()
    }

    /// Nothing written where it waits for none.
    fn set_after(&mut self, at: usize, mut after: Vec<usize>) {
        after.sort_unstable();
        after.dedup();
        let part = self.part_mut(at);
        match after.is_empty() {
            true => drop(part.remove("after")),
            false => drop(part.insert("after".into(), json!(after))),
        }
    }

    /// Has it wait for the part numbered `n`, or not any more.
    pub fn wait(&mut self, at: usize, n: usize, on: bool) {
        let mut after = self.after(at);
        after.retain(|own| *own != n);
        if on {
            after.push(n);
        }
        self.set_after(at, after);
    }

    /// Whether the part numbered `one` waits for that numbered `other`, straight or through others.
    pub fn waits(&self, one: usize, other: usize) -> bool {
        let (mut left, mut seen) = (vec![one], Vec::new());
        while let Some(n) = left.pop() {
            if (1..=self.count()).contains(&n) && !seen.contains(&n) {
                seen.push(n);
                let after = self.after(n - 1);
                if after.contains(&other) {
                    return true;
                }
                left.extend(after);
            }
        }
        false
    }

    pub fn add_part(&mut self) {
        self.parts_mut().push(blank());
    }

    /// Takes a part out; those that waited for it no longer do, and those after it move up.
    pub fn remove_part(&mut self, at: usize) {
        self.parts_mut().remove(at);
        let gone = at + 1;
        for other in 0..self.count() {
            let after = self.after(other);
            if after.iter().any(|n| *n >= gone) {
                let after = after.into_iter().filter(|n| *n != gone);
                let after = after.map(|n| if n > gone { n - 1 } else { n }).collect();
                self.set_after(other, after);
            }
        }
    }

    pub fn minutes(&self) -> u64 {
        let minutes = self.root.get("minutes").and_then(Value::as_u64);
        minutes.unwrap_or(USUAL_MINUTES)
    }

    pub fn set_minutes(&mut self, minutes: u64) {
        self.root.insert("minutes".into(), json!(minutes));
    }

    /// Whether every part says what ranch needs of it: until then there is nothing to check.
    pub fn filled(&self) -> bool {
        (0..self.count()).all(|at| {
            !self.title(at).trim().is_empty()
                && !self.kind(Who::Part(at)).is_empty()
                && !self.files(at).is_empty()
        })
    }
}

impl Default for Plan {
    fn default() -> Plan {
        Plan::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECTION: &str = r#"## 拆法
存网页和切换可以分开写，所以 2 等 1。

```json
{"minutes": 60, "mood": {"b": 1, "a": [true, null]}, "parts": [
  {"title": "存", "detail": "按 agent 查找", "colour": "red",
   "kind": "claude", "model": "opus[1m]", "effort": "high", "files": ["a.rs"]},
  {"title": "中间", "kind": "agy", "files": ["b.rs"], "after": [1]},
  {"title": "切换", "kind": "codex", "effort":   "high",
   "files": ["c.rs", "src/"], "after": [1, 2]}
]}
```

后面还有一句。

"#;

    fn body() -> String {
        format!(
            "## 要做的\n````markdown\n## 拆法\n```json\n{{}}\n```\n````\n~~~\n# 标题\n~~~\n\n{SECTION}## 不做\n- 无\n"
        )
    }

    #[test]
    fn only_the_plan_changes_and_nothing_when_it_does_not() {
        let whole = body();
        let (rest, held, plan) = take(&whole).unwrap();
        let mut plan = plan.unwrap();
        assert!(!rest.contains("2 等 1") && rest.contains("````markdown\n## 拆法"));
        assert_eq!(held.why, "存网页和切换可以分开写，所以 2 等 1。");
        assert_eq!((plan.count(), plan.after(2)), (3, vec![1, 2]));
        assert_eq!(held.put(&rest, Some(&plan)).unwrap(), whole);

        plan.set_kind(1, "pi");
        let after = held.put(&rest, Some(&plan)).unwrap();
        let (one, other) = (
            whole.find("{\"minutes").unwrap(),
            whole.find("\n```\n\n后面").unwrap(),
        );
        assert_eq!(after[..one], whole[..one]);
        assert!(after.ends_with(&whole[other..]));
        // What paddock does not know of is still there.
        for kept in [
            r#""mood": {"b": 1, "a": [true, null]}"#,
            r#""colour": "red""#,
        ] {
            assert!(after.contains(kept), "{after}");
        }
        // The rest was edited meanwhile: it goes where it was.
        let edited = rest
            .replace("- 无", "- 有")
            .replace("## 要做的", "## 新\nx\n\n## 要做的");
        let after = held.put(&edited, Some(&plan)).unwrap();
        assert!(after.contains("\n\n后面还有一句。\n\n## 不做\n- 有\n"));
        assert_eq!(take(&after).unwrap().0, edited);
        // At the end of a file.
        for last in [SECTION.trim_end(), SECTION] {
            let whole = format!("## 要做的\n- x\n\n{last}");
            let (rest, held, plan) = take(&whole).unwrap();
            assert_eq!(held.put(&rest, Some(&plan.unwrap())).unwrap(), whole);
            assert_eq!(held.gone(&rest), "## 要做的\n- x\n");
        }
    }

    #[test]
    fn a_plan_that_cannot_be_read_stays_as_it_is() {
        let bad = |json: &str| format!("## a\n\n## 拆法\n```json\n{json}\n```\n## b\n");
        for json in [
            "{\"parts\": [",
            "[]",
            "{}",
            "{\"parts\": [{\"title\": 3}]}",
            "{\"parts\": [{\"files\": \"a.rs\"}]}",
            "{\"parts\": [], \"minutes\": 2.5}",
            "{\"parts\": [], \"leader\": \"me\"}",
        ] {
            let whole = bad(json);
            let (rest, held, plan) = take(&whole).unwrap();
            assert!(plan.is_err(), "{json}");
            assert_eq!(rest, "## a\n\n## b\n");
            assert_eq!(held.put(&rest, None).unwrap(), whole);
        }
        // Never closed: the sections after it are not taken with it.
        let open = "## 拆法\n```json\n{\"parts\": []}\n\n## b\n- b\n";
        let (rest, held, plan) = take(open).unwrap();
        assert_eq!((&*rest, plan.is_err()), ("## b\n- b\n", true));
        assert_eq!(held.put(&rest, None).unwrap(), open);
        assert!(take("## 拆 法\n").is_none());
    }

    #[test]
    fn a_part_taken_out_has_the_others_renumbered() {
        let (_, _, plan) = take(SECTION).unwrap();
        let mut plan = plan.unwrap();
        plan.add_part();
        plan.wait(3, 3, true);
        assert!(plan.waits(4, 1) && !plan.waits(1, 4));
        plan.remove_part(1);
        let after: Vec<_> = (0..3).map(|at| plan.after(at)).collect();
        assert_eq!(after, [vec![], vec![1], vec![2]]);
        assert_eq!(plan.title(1), "切换");
        plan.remove_part(0);
        assert_eq!((plan.after(0), plan.after(1)), (vec![], vec![1]));
        assert!(!plan.json().contains("[]}"), "{}", plan.json());
    }
}
