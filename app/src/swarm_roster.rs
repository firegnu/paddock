//! Who takes part in a swarm (DESIGN §13 P5-275): one line for each setup, its kind, model and
//! effort and how many of it, and the leader's model and effort. It is plain data, which the
//! dialog shows and changes and [`crate::swarm::start_on`] hands to ranch; what may be chosen comes
//! from `ranch swarm kinds` and `ranch swarm models`, never from a copy here. An older ranch has
//! neither: then it is the four kinds it always had, one of each, with nothing to choose.
//!
//! What a kind uses when nothing is chosen is read from Claude Code's and Codex's own settings,
//! only the model and the effort, and only to be shown.
use crate::{
    models::{List, Lists},
    swarm::{self, Refusal},
};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::{collections::HashMap, path::Path, sync::atomic::AtomicBool, time::Duration};

/// Ranch gives a kind 15 seconds to list its models.
const LISTING: Duration = Duration::from_secs(20);
/// Efforts that are not offered: the two dearest, and the one with which Codex goes on to work
/// nobody asked for.
const LEFT_OUT: [&str; 3] = ["max", "ultra", "persistent"];
/// The kinds a ranch without `swarm kinds` takes, and how many of them.
const OLD_KINDS: [&str; 4] = ["claude", "codex", "agy", "canter"];
const OLD_RANGE: (usize, usize) = (2, 4);

/// A model and an effort; none is the kind's own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    pub model: Option<String>,
    pub effort: Option<String>,
}

impl Choice {
    fn is_default(&self) -> bool {
        self.model.is_none() && self.effort.is_none()
    }

    /// As ranch's roster has it, what is not chosen left out.
    fn json(&self) -> Map<String, Value> {
        let fields = [("model", &self.model), ("effort", &self.effort)];
        let chosen = fields.into_iter().filter_map(|(key, value)| {
            let value = value.as_deref()?;
            Some((key.to_owned(), json!(value)))
        });
        chosen.collect()
    }
}

/// A line of the roster: so many of a kind, set up alike.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub kind: String,
    pub choice: Choice,
    pub count: usize,
}

impl From<&str> for Row {
    /// One of `kind`, as it is set to run itself.
    fn from(kind: &str) -> Row {
        Row {
            kind: kind.to_owned(),
            choice: Choice::default(),
            count: 1,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Roster {
    pub rows: Vec<Row>,
    pub leader: Choice,
}

impl Default for Roster {
    fn default() -> Roster {
        Roster {
            rows: ["claude", "codex", "agy"].map(Row::from).to_vec(),
            leader: Choice::default(),
        }
    }
}

impl Roster {
    /// How many take part, the leader left out.
    pub fn count(&self) -> usize {
        self.rows.iter().map(|row| row.count).sum()
    }
}

/// How a roster is handed to ranch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Handed {
    /// `--with claude,codex`: one of each, all with their own settings. Every ranch takes it.
    With(String),
    /// `--roster`, its JSON.
    Roster(String),
}

impl Handed {
    pub fn of(rows: &[Row], leader: &Choice) -> Handed {
        let kinds: Vec<&str> = rows.iter().map(|row| row.kind.as_str()).collect();
        let once = (1..kinds.len()).all(|at| !kinds[..at].contains(&kinds[at]));
        let plain = |row: &Row| row.count == 1 && row.choice.is_default();
        if once && leader.is_default() && rows.iter().all(plain) {
            return Handed::With(kinds.join(","));
        }
        let members = rows.iter().map(|row| {
            let mut member = row.choice.json();
            member.insert("kind".into(), json!(row.kind));
            if row.count != 1 {
                member.insert("count".into(), json!(row.count));
            }
            Value::Object(member)
        });
        let mut roster = Map::new();
        roster.insert("members".into(), members.collect());
        if !leader.is_default() {
            roster.insert("leader".into(), Value::Object(leader.json()));
        }
        Handed::Roster(Value::Object(roster).to_string())
    }
}

/// A kind ranch can start.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Kind {
    pub kind: String,
    /// None when it takes no effort of its own.
    pub efforts: Option<Vec<String>>,
    /// Whether ranch can list its models.
    #[serde(default)]
    pub model_list: bool,
}

/// `ranch swarm kinds`.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Kinds {
    pub min: usize,
    /// The most at one table, and the most in all where ranch can split them into groups (P5-279).
    pub max: usize,
    #[serde(default)]
    pub grouped_max: Option<usize>,
    /// How many can write a task together and for how long; none with a ranch that cannot run that
    /// yet (P5-274, ranch R98).
    #[serde(default)]
    pub build: Option<Value>,
    /// Whether the head lead can ask a controller, named with `--advisor` (P5-279b).
    #[serde(default)]
    pub advisor: bool,
    pub kinds: Vec<Kind>,
}

/// Asks ranch what can take part.
pub fn kinds(program: &str, cancel: &AtomicBool) -> Result<Kinds, Refusal> {
    swarm::call(program, &["kinds"], swarm::TIMEOUT, cancel)
}

/// Whether ranch can have several agents write a task together, by what it said of its kinds, or
/// why not (P5-274).
pub fn builds(said: Result<Kinds, Refusal>) -> Result<(), String> {
    match said {
        Ok(kinds) if kinds.build.is_some() => Ok(()),
        Err(refusal) if !refusal.no_swarm() => Err(format!(
            "ranch can\u{2019}t be asked now: {}",
            refusal.message
        )),
        _ => Err(
            "This ranch can\u{2019}t have a swarm write a task yet. Install a newer ranch.".into(),
        ),
    }
}

/// A model that can be picked from a list, and the efforts it takes: none when that is not known,
/// and the kind's hold.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Model {
    pub id: String,
    pub efforts: Option<Vec<String>>,
}

/// Asks ranch which models `kind` has.
pub fn models(program: &str, kind: &str, cancel: &AtomicBool) -> Result<Vec<Model>, Refusal> {
    #[derive(Deserialize)]
    struct Models {
        models: Vec<Model>,
    }
    let all = swarm::call(program, &["models", kind], LISTING, cancel);
    all.map(|all: Models| all.models)
}

/// What is known of a kind's models.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Listed {
    /// Ranch is being asked.
    Asking,
    There(Vec<Model>),
    /// Why there are none; a name can be typed all the same.
    Failed(String),
}

/// What can be chosen: what ranch said of itself and of its kinds' models, with New Agent's lists
/// for the two it has none of.
#[derive(Clone, Debug, Default)]
pub struct Offer {
    /// None until ranch answered.
    kinds: Option<Result<Kinds, Refusal>>,
    models: HashMap<String, Listed>,
}

impl Offer {
    /// Takes in what ranch said of its kinds; what it said before stands when it fails now.
    pub fn take_kinds(&mut self, said: Result<Kinds, Refusal>) {
        if said.is_ok() || !self.known() {
            self.kinds = Some(said);
        }
    }

    /// New Agent's lists, for Claude Code and Codex.
    pub fn take_lists(&mut self, lists: &Lists) {
        let models = |list: &List| {
            let models = list.models.iter().map(|model| Model {
                id: model.name.clone(),
                efforts: Some(model.efforts.clone()),
            });
            Listed::There(models.collect())
        };
        self.models.insert("claude".into(), models(&lists.claude));
        self.models.insert("codex".into(), models(&lists.codex));
    }

    pub fn set_models(&mut self, kind: &str, listed: Listed) {
        self.models.insert(kind.to_owned(), listed);
    }

    /// Whether ranch said what there is to choose.
    pub fn known(&self) -> bool {
        matches!(self.kinds, Some(Ok(_)))
    }

    /// Why nothing but the kinds can be chosen; none while that is not known yet.
    pub fn refused(&self) -> Option<&Refusal> {
        self.kinds.as_ref()?.as_ref().err()
    }

    /// The fewest and the most that can take part.
    pub fn range(&self) -> (usize, usize) {
        match &self.kinds {
            Some(Ok(kinds)) => (kinds.min, kinds.grouped_max.unwrap_or(kinds.max)),
            _ => OLD_RANGE,
        }
    }

    /// Whether ranch would split so many into groups.
    pub fn splits(&self, count: usize) -> bool {
        match &self.kinds {
            Some(Ok(kinds)) => kinds.grouped_max.is_some() && count > kinds.max,
            _ => false,
        }
    }

    /// Whether ranch is to be told whom the head lead of so many can ask.
    pub fn takes_advisor(&self, count: usize) -> bool {
        self.splits(count) && matches!(&self.kinds, Some(Ok(kinds)) if kinds.advisor)
    }

    /// The kinds of which another line can be added to `rows`: with an older ranch, those not in
    /// it yet.
    pub fn free(&self, rows: &[Row]) -> Vec<&str> {
        match &self.kinds {
            Some(Ok(kinds)) => kinds.kinds.iter().map(|kind| kind.kind.as_str()).collect(),
            Some(Err(_)) => {
                let mut kinds = OLD_KINDS.to_vec();
                kinds.retain(|kind| rows.iter().all(|row| row.kind != *kind));
                kinds
            }
            None => Vec::new(),
        }
    }

    fn kind(&self, kind: &str) -> Option<&Kind> {
        let Some(Ok(kinds)) = &self.kinds else {
            return None;
        };
        kinds.kinds.iter().find(|one| one.kind == kind)
    }

    /// The models known of `kind`; none for one that has no list.
    pub fn listed(&self, kind: &str) -> Option<&Listed> {
        self.models.get(kind)
    }

    /// Whether ranch is still to be asked for the models of `kind`, or again after it failed.
    pub fn to_ask(&self, kind: &str) -> bool {
        let lists = self.kind(kind).is_some_and(|kind| kind.model_list);
        lists && matches!(self.listed(kind), None | Some(Listed::Failed(_)))
    }

    /// The efforts there are for `kind` with `model`, those of [`LEFT_OUT`] not among them; empty
    /// when there is nothing to choose.
    pub fn efforts(&self, kind: &str, model: Option<&str>) -> Vec<&str> {
        let own = self.kind(kind).and_then(|kind| kind.efforts.as_ref());
        let listed = match self.listed(kind) {
            Some(Listed::There(models)) => models.iter().find(|one| Some(one.id.as_str()) == model),
            _ => None,
        };
        let narrowed = listed.and_then(|model| model.efforts.as_ref());
        // Ranch goes by the kind's: one only the model has would be refused.
        let efforts = own.into_iter().flatten();
        efforts
            .filter(|effort| narrowed.is_none_or(|all| all.contains(effort)))
            .map(String::as_str)
            .filter(|effort| !LEFT_OUT.contains(effort))
            .collect()
    }

    /// Why `roster` could not be set up here: an effort that is not offered, and as far as ranch
    /// said what can take part, a kind, an effort or a number it does not take. None when nothing
    /// is known against it (P5-277).
    pub fn refuses(&self, roster: &Roster) -> Option<String> {
        let rows = roster.rows.iter();
        let setups = rows.map(|row| (row.kind.as_str(), &row.choice));
        let setups: Vec<_> = setups.chain([("claude", &roster.leader)]).collect();
        let mut efforts = setups.iter().filter_map(|(_, c)| c.effort.as_deref());
        if let Some(effort) = efforts.find(|effort| LEFT_OUT.contains(effort)) {
            return Some(format!("effort {effort} cannot be chosen for a swarm"));
        }
        if !self.known() {
            return None;
        }
        let (least, most) = self.range();
        let count = roster.count();
        if !(least..=most).contains(&count) {
            return Some(format!("{count} agents, not from {least} to {most}"));
        }
        setups.into_iter().find_map(|(kind, choice)| {
            if self.kind(kind).is_none() {
                let kinds = self.free(&[]).join(", ");
                return Some(format!("ranch has no kind {kind}; it has {kinds}"));
            }
            let (model, effort) = (choice.model.as_deref(), choice.effort.as_deref()?);
            let efforts = self.efforts(kind, model);
            let whose = model.unwrap_or(kind);
            match efforts.is_empty() {
                _ if efforts.contains(&effort) => None,
                true => Some(format!("{whose} has no effort to choose, not {effort}")),
                false => Some(format!(
                    "{whose} has no effort {effort}; it has {}",
                    efforts.join(", ")
                )),
            }
        })
    }

    /// What was chosen in `roster` elsewhere and cannot be seen here goes back to the default, so
    /// that what starts is what shows (P5-277).
    pub fn fit(&self, roster: &mut Roster) {
        match &self.kinds {
            None => {}
            Some(Ok(_)) => {
                for row in &mut roster.rows {
                    self.settle(&row.kind, &mut row.choice);
                }
                self.settle("claude", &mut roster.leader);
            }
            Some(Err(_)) => {
                for row in &mut roster.rows {
                    (row.choice, row.count) = (Choice::default(), 1);
                }
                roster.leader = Choice::default();
            }
        }
    }

    /// Another model for `choice`, of `kind`: its effort goes back to the default when this model
    /// does not take it.
    pub fn set_model(&self, kind: &str, choice: &mut Choice, model: Option<String>) {
        choice.model = model;
        self.settle(kind, choice);
    }

    /// Drops an effort the model chosen turns out not to take.
    pub fn settle(&self, kind: &str, choice: &mut Choice) {
        let efforts = self.efforts(kind, choice.model.as_deref());
        if !(choice.effort.as_deref()).is_none_or(|effort| efforts.contains(&effort)) {
            choice.effort = None;
        }
    }
}

/// What Claude Code and Codex use when nothing is chosen, as far as their own settings say.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Defaults {
    claude: Choice,
    codex: Choice,
}

impl Defaults {
    /// Reads the model and the effort from the settings of both under `home`, and nothing else of
    /// them. What is missing or cannot be read is not known.
    pub fn read(home: &Path) -> Defaults {
        let text = |path: &str| std::fs::read_to_string(home.join(path)).unwrap_or_default();
        let said = |value: Option<&str>| {
            let value = value.map(str::trim).filter(|value| !value.is_empty());
            value.map(str::to_owned)
        };
        let claude: Value =
            serde_json::from_str(&text(".claude/settings.json")).unwrap_or_default();
        let codex: toml::Table = text(".codex/config.toml").parse().unwrap_or_default();
        let claude = |key| said(claude.get(key).and_then(Value::as_str));
        let codex = |key| said(codex.get(key).and_then(toml::Value::as_str));
        Defaults {
            claude: Choice {
                model: claude("model"),
                effort: claude("effortLevel"),
            },
            codex: Choice {
                model: codex("model"),
                effort: codex("model_reasoning_effort"),
            },
        }
    }

    fn of(&self, kind: &str) -> Option<&Choice> {
        match kind {
            "claude" => Some(&self.claude),
            "codex" => Some(&self.codex),
            _ => None,
        }
    }

    /// The model `kind` uses when none is chosen.
    pub fn model(&self, kind: &str) -> Option<&str> {
        self.of(kind)?.model.as_deref()
    }

    pub fn effort(&self, kind: &str) -> Option<&str> {
        self.of(kind)?.effort.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer() -> Offer {
        let mut offer = Offer::default();
        let kinds = json!({"ok": true, "min": 2, "max": 10, "kinds": [
            {"kind": "claude", "efforts": ["low", "high", "xhigh", "max"], "model_list": false},
            {"kind": "codex", "efforts": ["low", "high", "ultra", "persistent"], "model_list": false},
            {"kind": "agy", "efforts": null, "model_list": true},
            {"kind": "omp", "efforts": ["low", "high", "persistent", "auto"], "model_list": true}]});
        offer.take_kinds(Ok(serde_json::from_value(kinds).unwrap()));
        offer.take_lists(&Lists::default());
        offer
    }

    fn model(id: &str, efforts: Option<&[&str]>) -> Model {
        Model {
            id: id.into(),
            efforts: efforts.map(|all| all.iter().map(|one| (*one).to_owned()).collect()),
        }
    }

    #[test]
    fn a_roster_says_only_what_was_chosen() {
        let usual = Roster::default();
        let handed = |roster: &Roster| Handed::of(&roster.rows, &roster.leader);
        assert_eq!(handed(&usual), Handed::With("claude,codex,agy".into()));

        let json = |roster: &Roster| match handed(roster) {
            Handed::Roster(json) => serde_json::from_str::<Value>(&json).unwrap(),
            other => panic!("{other:?}"),
        };
        let opus = Choice {
            model: Some("opus[1m]".into()),
            effort: Some("high".into()),
        };
        let mut two = Row::from("claude");
        (two.choice, two.count) = (opus.clone(), 2);
        let mut sonnet = Row::from("claude");
        sonnet.choice.model = Some("sonnet".into());
        let mut chosen = Roster {
            rows: vec![two, sonnet, "codex".into()],
            leader: opus,
        };
        assert_eq!(chosen.count(), 4);
        assert_eq!(
            json(&chosen),
            json!({"members": [
                {"kind": "claude", "model": "opus[1m]", "effort": "high", "count": 2},
                {"kind": "claude", "model": "sonnet"},
                {"kind": "codex"}],
            "leader": {"model": "opus[1m]", "effort": "high"}})
        );
        // Two lines of a kind are more than `--with` can say, though nothing is chosen in them.
        chosen.leader = Choice::default();
        chosen.rows = vec!["claude".into(), "claude".into()];
        assert_eq!(
            json(&chosen),
            json!({"members": [{"kind": "claude"}, {"kind": "claude"}]})
        );
    }

    #[test]
    fn an_effort_the_model_does_not_take_goes_back_to_the_default() {
        let mut offer = offer();
        assert_eq!(offer.efforts("claude", None), ["low", "high", "xhigh"]);
        assert_eq!(offer.efforts("codex", None), ["low", "high"]);
        assert_eq!(offer.efforts("omp", None), ["low", "high", "auto"]);
        assert!(offer.efforts("agy", None).is_empty());

        offer.set_models(
            "omp",
            Listed::There(vec![
                model("flash", Some(&["low", "max"])),
                model("fixed", Some(&[])),
                model("plain", None),
            ]),
        );
        let mut choice = Choice {
            model: None,
            effort: Some("high".into()),
        };
        // Any of the kind's for a model it is not known of, or that was typed.
        for name in ["plain", "typed/by-hand"] {
            offer.set_model("omp", &mut choice, Some(name.into()));
            assert_eq!(choice.effort.as_deref(), Some("high"));
        }
        offer.set_model("omp", &mut choice, Some("flash".into()));
        assert_eq!(
            (choice.model.as_deref(), &choice.effort),
            (Some("flash"), &None)
        );
        assert_eq!(offer.efforts("omp", Some("flash")), ["low"]);
        choice.effort = Some("low".into());
        offer.set_model("omp", &mut choice, Some("fixed".into()));
        assert_eq!(choice.effort, None);
    }

    #[test]
    fn what_their_own_settings_say_is_read_or_not_known() {
        let home = std::env::temp_dir().join(format!("paddock-defaults-{}", std::process::id()));
        for dir in [".claude", ".codex"] {
            std::fs::create_dir_all(home.join(dir)).unwrap();
        }
        assert_eq!(Defaults::read(&home), Defaults::default());
        let write = |claude: &str, codex: &str| {
            std::fs::write(home.join(".claude/settings.json"), claude).unwrap();
            std::fs::write(home.join(".codex/config.toml"), codex).unwrap();
            Defaults::read(&home)
        };
        let read = write(
            r#"{"model": "opus", "effortLevel": "xhigh", "env": {"A": "b"}}"#,
            "model = \"gpt-x\"\n[projects.\"/a\"]\nmodel = \"other\"\n",
        );
        assert_eq!(
            (read.model("claude"), read.effort("claude")),
            (Some("opus"), Some("xhigh"))
        );
        assert_eq!(
            (read.model("codex"), read.effort("codex")),
            (Some("gpt-x"), None)
        );
        assert_eq!((read.model("agy"), read.effort("agy")), (None, None));
        // Broken, or of another shape.
        assert_eq!(
            write("{\"model\": \"opus\"", "model = "),
            Defaults::default()
        );
        assert_eq!(
            write("{\"model\": 3}", "model = [\"a\"]"),
            Defaults::default()
        );
        assert_eq!(write("[]", "model = \" \""), Defaults::default());
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn an_older_ranch_has_four_kinds_once_each() {
        let rows = Roster::default().rows;
        let mut offer = Offer::default();
        assert!(offer.free(&rows).is_empty() && offer.refused().is_none());
        offer.take_kinds(Err(Refusal::default()));
        assert_eq!((offer.range(), offer.free(&rows)), ((2, 4), vec!["canter"]));
        assert!(offer.refused().is_some() && offer.efforts("claude", None).is_empty());
        assert!(!offer.to_ask("agy"));
        // A newer one put in its place is taken, and a failure after that changes nothing.
        let Some(Ok(kinds)) = self::offer().kinds else {
            unreachable!()
        };
        offer.take_kinds(Ok(kinds));
        offer.take_kinds(Err(Refusal::default()));
        assert_eq!((offer.range(), offer.free(&rows).len()), ((2, 10), 4));
        assert!(offer.to_ask("agy") && !offer.to_ask("claude"));
    }
}
