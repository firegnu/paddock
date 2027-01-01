//! The private task operations of `paddock ctl`. No target repository option and no
//! operations to send a message, control a loop, drop or delete a task.
use super::*;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Changes {
    pub title: Option<String>,
    pub body: Option<String>,
    pub priority: Option<String>,
    pub waits_for: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum TaskCommand {
    List,
    Show {
        id: String,
    },
    New {
        changes: Changes,
        /// The agent that asked, filled in by `control_ui` once checked, never by the message.
        #[serde(skip)]
        by: Option<String>,
    },
    Edit {
        id: String,
        changes: Changes,
    },
    Start {
        id: String,
    },
    Ask {
        id: String,
        reason: Option<String>,
    },
    Review {
        id: String,
        plan: Option<String>,
    },
    Done {
        id: String,
    },
}

impl TaskCommand {
    pub fn writes(&self) -> bool {
        !matches!(self, Self::List | Self::Show { .. })
    }
}

pub(super) fn body(path: String) -> Result<String> {
    let input: Box<dyn Read> = if path == "-" {
        Box::new(std::io::stdin())
    } else {
        Box::new(fs::File::open(&path).with_context(|| format!("cannot read {path}"))?)
    };
    let mut text = String::new();
    input.take(LIMIT as u64 + 1).read_to_string(&mut text)?;
    anyhow::ensure!(text.len() <= LIMIT, "control message exceeds 64 KiB");
    Ok(text)
}

pub(super) fn parse(args: &[String], caller: Caller) -> Result<Message> {
    let (verb, args) = args.split_first().context("missing task command")?;
    let mut values = BTreeMap::new();
    let mut positional = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let value = match arg.as_str() {
            "--clear" => String::new(),
            "--title" | "--file" | "--priority" | "--waits-for" | "--plan" | "--request-id"
            | "--instance" => args.next().context("option needs a value")?.clone(),
            _ if arg.starts_with('-') => bail!("unknown option {arg}"),
            _ => {
                positional.push(arg.clone());
                continue;
            }
        };
        anyhow::ensure!(
            values.insert(arg.as_str(), value).is_none(),
            "duplicate option {arg}"
        );
    }
    let instance = values.remove("--instance");
    if let Some(id) = &instance {
        socket_path(std::path::Path::new("/"), id)?;
    }
    let request_id = values.remove("--request-id");
    let mut positional = positional.into_iter();
    let mut id = || positional.next().context("missing task ID");
    let task = match verb.as_str() {
        "list" => TaskCommand::List,
        "show" => TaskCommand::Show { id: id()? },
        "new" | "edit" => {
            let changes = Changes {
                title: values.remove("--title"),
                body: values.remove("--file").map(body).transpose()?,
                priority: values.remove("--priority"),
                waits_for: values.remove("--waits-for"),
            };
            if verb == "new" {
                anyhow::ensure!(changes.title.is_some(), "task new needs --title");
                TaskCommand::New { changes, by: None }
            } else {
                TaskCommand::Edit { id: id()?, changes }
            }
        }
        "start" => TaskCommand::Start { id: id()? },
        "ask" => TaskCommand::Ask {
            id: id()?,
            reason: if values.remove("--clear").is_some() {
                None
            } else {
                Some(
                    positional
                        .next()
                        .context("task ask needs a reason or --clear")?,
                )
            },
        },
        "review" => TaskCommand::Review {
            id: id()?,
            plan: values.remove("--plan"),
        },
        "done" => TaskCommand::Done { id: id()? },
        _ => bail!("unknown task command; use paddock ctl --help"),
    };
    anyhow::ensure!(
        values.is_empty() && positional.next().is_none(),
        "unexpected task argument"
    );
    let request_id = if task.writes() {
        Some(match request_id {
            Some(id) => id,
            None => random_id()?,
        })
    } else {
        anyhow::ensure!(request_id.is_none(), "read-only task command");
        None
    };
    let cwd = std::env::current_dir()?;
    let repo = crate::activity::main_repository(
        "git",
        cwd.to_str().context("invalid cwd")?,
        &AtomicBool::new(false),
    )
    .context("run task commands in the caller's repository")?;
    Ok(Message {
        caller,
        instance: instance.unwrap_or_default(),
        request_id,
        operation: Operation::Task { repo, task },
    })
}
