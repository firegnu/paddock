//! The window applies task commands to its own private board (P5-254).
use super::*;
use crate::{
    control::{Changes, TaskCommand},
    control_ui::failed,
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};

impl Private {
    /// Only a repository already checked against the caller by `control_ui`.
    pub fn command(
        &mut self,
        repo: &Path,
        command: &TaskCommand,
        lp: &Loop,
        agents: &[Seen],
        now: f64,
    ) -> Value {
        match self.choice(repo) {
            Some(Choice::Private) => {}
            Some(Choice::Shared) => return shared(),
            None => {
                if names(&repo.join(kanban::TASKS)).is_some_and(|files| !files.is_empty())
                    || crate::git::git(
                        "git",
                        repo,
                        &[
                            "ls-tree",
                            "-z",
                            "--name-only",
                            &format!("refs/heads/{}:{}", kanban::MAIN, kanban::TASKS),
                        ],
                        &AtomicBool::new(false),
                    )
                    .is_some_and(|out| {
                        out.status.success()
                            && out
                                .stdout
                                .split(|b| *b == 0)
                                .any(|name| name.ends_with(b".md"))
                    })
                {
                    return shared();
                }
                return failed(
                    "choose_tasks",
                    "ask the user to choose Private or Shared in Git in Kanban first",
                );
            }
        }
        self.run(repo, command, lp, agents, now)
            .unwrap_or_else(|why| failed("task_failed", why))
    }

    pub(crate) fn current(&self, repo: &Path) -> Option<Tasks> {
        let kept = self.repos.get(repo)?;
        let plans = kept
            .steps
            .values()
            .filter_map(|step| step.plan.clone())
            .collect::<Vec<_>>();
        tasks(repo, &self.folder(repo)?, &plans)
    }

    fn run(
        &mut self,
        repo: &Path,
        command: &TaskCommand,
        lp: &Loop,
        agents: &[Seen],
        now: f64,
    ) -> Result<Value> {
        let tasks = self.current(repo).context("cannot read private tasks")?;
        let folder = &tasks.folder;
        let board = self.board(&tasks, agents, now);
        let cards = || board.columns.iter().flatten();
        let find = |id: &str| {
            cards()
                .find(|c| c.id == id)
                .with_context(|| format!("unknown task {id}"))
        };
        let summary = |card: &Card| {
            let task = tasks.tasks.iter().find(|t| t.file == card.file).unwrap();
            json!({
                "id":card.id, "title":card.title, "column":card.column.label(),
                "priority":task.priority.label().to_ascii_lowercase(),
                "depends":task.depends, "waits_for":card.waits, "needs_you":card.needs_you,
                "asks":card.asks, "in_loop":lp.has(&card.id),
                "plan":self.plan(repo,&card.id), "dropped":card.dropped,
            })
        };
        let (id, before) = match command {
            TaskCommand::List => {
                let list: Vec<_> = cards().map(summary).collect();
                return Ok(json!({"ok":true,"tasks":list}));
            }
            TaskCommand::Show { id } => {
                let card = find(id)?;
                let mut task = summary(card);
                let text = std::fs::read_to_string(folder.join(&card.file))?;
                task["body"] = json!(&text[details_at(&text)..]);
                return Ok(json!({"ok":true,"task":task}));
            }
            TaskCommand::New { changes, by } => {
                let id = next_id(&tasks.name, tasks.tasks.iter().map(|t| t.id.as_str()));
                let fields = changes.apply(Fields::default(), &tasks, &id)?;
                let (y, m, d) = activity::date(activity::today());
                let by = match by {
                    Some(name) => format!("{name} 新建。"),
                    None => "用命令新建。".to_owned(),
                };
                create_by(folder, &id, &fields, &format!("{y:04}-{m:02}-{d:02}"), &by)
                    .map_err(anyhow::Error::msg)?;
                return Ok(complete(&id));
            }
            TaskCommand::Edit { id, changes } => {
                let card = find(id)?;
                ensure!(
                    card.column == Column::Queued,
                    "only queued tasks can be edited"
                );
                let text = std::fs::read_to_string(folder.join(&card.file))?;
                let fields = editable(&text).context("cannot edit this task header")?;
                let fields = changes.apply(fields, &tasks, id)?;
                save(folder, &card.file, &text, &fields).map_err(|e| anyhow::anyhow!("{e}"))?;
                return Ok(complete(id));
            }
            TaskCommand::Ask { id, reason } => {
                let card = find(id)?;
                ensure!(card.dropped.is_none(), "task was dropped");
                if let Some(why) = reason {
                    ensure!(
                        !why.trim().is_empty() && !why.contains(['\n', '\r']),
                        "give a single-line reason"
                    );
                }
                set_ask(folder, &card.file, card.asks.as_deref(), reason.as_deref())?;
                return Ok(complete(id));
            }
            TaskCommand::Start { id } => {
                ensure!(
                    kanban_loop::startable(find(id)?),
                    "task must be queued and not waiting"
                );
                self.begin(repo, id, now);
                (id, None)
            }
            TaskCommand::Review { id, plan } => {
                ensure!(
                    matches!(find(id)?.column, Column::InProgress | Column::ToReview),
                    "start the task first"
                );
                ensure!(
                    plan.as_ref().is_none_or(|path| !path.trim().is_empty()),
                    "empty plan path"
                );
                let step = self.repos.get_mut(repo).unwrap().steps.get_mut(id).unwrap();
                let before = step.clone();
                if step.stage == Stage::InProgress {
                    step.stage = Stage::ToReview;
                    step.since = now;
                }
                if let Some(plan) = plan {
                    step.plan = Some(plan.clone());
                }
                self.save();
                (id, Some(before))
            }
            TaskCommand::Done { id } => {
                ensure!(
                    matches!(find(id)?.column, Column::InProgress | Column::ToReview),
                    "start the task first"
                );
                let before = self.repos[repo].steps[id].clone();
                self.finish(repo, id, now);
                (id, Some(before))
            }
        };
        // The loop reads in-memory progress too. Don't advance it on a failed save.
        if let Some(why) = &self.problem {
            let steps = &mut self.repos.get_mut(repo).unwrap().steps;
            if let Some(before) = before {
                steps.insert(id.clone(), before);
            } else {
                steps.remove(id);
            }
            bail!("{why}");
        }
        Ok(complete(id))
    }
}

fn shared() -> Value {
    failed(
        "shared_in_git",
        "Shared in Git: follow this repository's rules in docs/任务/",
    )
}

fn complete(id: &str) -> Value {
    json!({"ok":true,"state":"complete","id":id})
}

impl Changes {
    fn apply(&self, mut fields: Fields, tasks: &Tasks, id: &str) -> Result<Fields> {
        ensure!(self != &Self::default(), "no task fields to change");
        if let Some(title) = &self.title {
            fields.title.clone_from(title);
        }
        if let Some(body) = &self.body {
            fields.body.clone_from(body);
        }
        if let Some(priority) = &self.priority {
            fields.priority = match priority.as_str() {
                "high" => Priority::High,
                "medium" => Priority::Medium,
                "low" => Priority::Low,
                _ => bail!("use high, medium or low"),
            };
        }
        if let Some(wait) = &self.waits_for {
            fields.depends = if wait == "none" {
                None
            } else {
                ensure!(
                    wait != id && tasks.tasks.iter().any(|t| t.id == *wait),
                    "choose another task in this repository"
                );
                Some(wait.clone())
            };
        }
        Ok(fields)
    }
}
