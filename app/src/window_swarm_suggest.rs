//! The swarms controllers set up, in the window (DESIGN §13 P5-277): taken in from `paddock ctl`
//! without touching what the user is at, shown in the bell, on the board's cards and in a dialog of
//! their own, and started only from there. The rules are `swarm_suggest.rs`'s.
use super::*;
use crate::{
    config,
    control::Message,
    control_ui, models,
    swarm_suggest::{self, Asked, State, Suggestion},
};
use serde_json::{Value, json};

impl PaddockWindow {
    /// `paddock ctl swarm suggest`: takes it in once ranch said what can take part, which the
    /// window does not wait for.
    pub(in crate::window) fn suggest(
        &mut self,
        message: &Message,
        asked: &Asked,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Value {
        let agents = self.local_sidebar().read(cx).agents();
        let (by, own) = match swarm_suggest::by(&agents, &message.caller) {
            Ok(by) => by,
            Err(why) => return control_ui::failed("not_allowed", &why),
        };
        let asked = asked.clone();
        let checked = cx.background_spawn(async move {
            let config = config::Config::load(&config::default_path()).unwrap_or_default();
            let lists = models::load(&config.agent_models);
            swarm_suggest::check(asked, own, swarm::PROGRAM, &lists)
        });
        let request = message.request_id.clone().unwrap_or_default();
        cx.spawn_in(window, async move |this, cx| {
            let checked = checked.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let value = match checked {
                    Err(why) => control_ui::failed("invalid_suggestion", &why),
                    Ok((asked, repo)) => {
                        let new = crate::control::random_id().map(|id| Suggestion {
                            id,
                            by,
                            at: now(),
                            asked,
                            repo,
                            seen: false,
                            state: State::Waiting,
                        });
                        let new = new.map_err(|error| error.to_string());
                        let added = new.and_then(|new| {
                            let id = new.id.clone();
                            this.swarms.suggestions.add(new).map(|()| id)
                        });
                        match added {
                            Err(why) => control_ui::failed("not_saved", &why),
                            Ok(id) => json!({"ok": true, "accepted": true, "state": "waiting",
                                "suggestion": id}),
                        }
                    }
                };
                this.ctl.updates.push((request, value));
                this.suggestions_changed(window, cx);
            });
        })
        .detach();
        json!({"ok": true, "accepted": true, "state": "checking"})
    }

    /// `paddock ctl swarm suggestion`.
    pub(in crate::window) fn suggestion(&self, id: &str) -> Value {
        let Some(one) = self.swarms.suggestions.get(id) else {
            return control_ui::failed("not_found", "there is no such suggestion, or not any more");
        };
        let mut value = json!({"ok": true, "suggestion": id});
        let state = serde_json::to_value(&one.state).unwrap_or_default();
        for (key, part) in state.as_object().into_iter().flatten() {
            value[key] = part.clone();
        }
        value
    }

    /// One came, or was decided: the bell, the board and the dialogs go by it.
    pub(super) fn suggestions_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = (self.popup == Some(Popup::NewSwarm))
            .then(|| self.swarms.showing.clone())
            .flatten();
        let suggestions = &self.swarms.suggestions;
        let held = |dialog: &Entity<NewSwarmView>, cx: &gpui::App| {
            open.as_ref() == Some(dialog) || dialog.read(cx).changed(cx)
        };
        // Each is known by the one it stands for now. What the user changed, or looks at, stays
        // and only says there is a newer one.
        let mut dialogs = HashMap::new();
        for (id, dialog) in std::mem::take(&mut self.swarms.suggested) {
            let view = dialog.read(cx);
            if view.starting() {
                dialogs.insert(id, dialog);
                continue;
            }
            let from = view.from().filter(|_| !view.started());
            let Some(latest) = from.and_then(|from| suggestions.latest(from)) else {
                continue;
            };
            let (own, latest) = (
                from.is_some_and(|from| from.id == latest.id),
                latest.clone(),
            );
            if own {
                dialogs.insert(latest.id, dialog);
            } else if held(&dialog, cx) {
                dialog.update(cx, |dialog, cx| dialog.offer(Some(latest.clone()), cx));
                dialogs.entry(latest.id).or_insert(dialog);
            }
        }
        self.swarms.suggested = dialogs;
        if let Some(dialog) = &self.swarms.card_dialog
            && !dialog.read(cx).starting()
        {
            let task = dialog.read(cx).task().filter(|_| held(dialog, cx));
            let latest = task.and_then(|task| suggestions.for_task(&task.repo, &task.id));
            let latest = latest.cloned();
            dialog.update(cx, |dialog, cx| dialog.offer(latest, cx));
        }
        self.sync_inbox(window, cx);
        cx.notify();
    }

    /// Their rows in the bell.
    pub(in crate::window) fn suggestion_notices(&self) -> impl Iterator<Item = Notice> + '_ {
        self.swarms.suggestions.waiting().map(|one| Notice {
            repo: Target::Suggestion {
                id: one.id.clone(),
                seen: one.seen,
            },
            name: one.name(),
            text: one.line(),
            needs: !one.seen,
        })
    }

    /// The one numbered `id`, which the bell shows before it is opened.
    pub(in crate::window) fn suggested(&self, id: &str) -> Option<&Suggestion> {
        self.swarms.suggestions.get(id)
    }

    /// The tasks a swarm is set up for, and by whom: their repository, id and the controller.
    pub(in crate::window) fn set_up(&self) -> Vec<(std::path::PathBuf, String, String)> {
        let waiting = self.swarms.suggestions.waiting();
        let on_tasks = waiting.filter_map(|one| {
            let (repo, task) = (one.repo.clone()?, one.asked.task.clone()?);
            Some((repo, task, one.by.name.clone()))
        });
        on_tasks.collect()
    }

    /// The dialog as `id` has it filled in, or as the user left it.
    pub(in crate::window) fn open_suggestion(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let waits = |one: &&Suggestion| one.state == State::Waiting;
        let Some(one) = self.swarms.suggestions.get(id).filter(waits).cloned() else {
            return;
        };
        let limits = self.swarms.limits;
        let dialog = match self.swarms.suggested.get(id).cloned() {
            Some(dialog) => {
                let cwd = one.asked.cwd.unwrap_or_default();
                dialog.update(cx, |dialog, cx| dialog.reopen(cwd, limits, cx));
                dialog
            }
            None => {
                let (theme, mono) = (self.theme.clone(), mono_font(&self.template));
                let dialog = cx.new(|cx| NewSwarmView::suggested(theme, mono, one, limits, cx));
                cx.subscribe_in(&dialog, window, Self::on_new_swarm)
                    .detach();
                self.swarms.suggested.insert(id.into(), dialog.clone());
                dialog
            }
        };
        self.swarms.suggestions.see(id);
        self.show_swarm_dialog(&dialog, window, cx);
    }

    /// The user decided on what `dialog` stands for, if it is a suggestion.
    pub(super) fn decide_suggestion(
        &mut self,
        dialog: &Entity<NewSwarmView>,
        state: State,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(id) = dialog.read(cx).stands_for().map(str::to_owned) {
            self.swarms.suggestions.decide(&id, state);
        }
        self.suggestions_changed(window, cx);
    }

    /// The newer one in place of `dialog`, which goes with all that was changed in it.
    pub(super) fn use_newer(
        &mut self,
        dialog: &Entity<NewSwarmView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = dialog.read(cx).stands_for().map(str::to_owned) else {
            return;
        };
        self.swarms.suggested.retain(|_, kept| kept != dialog);
        if self.swarms.card_dialog.as_ref() == Some(dialog) {
            self.swarms.card_dialog = None;
        }
        self.open_suggestion(&id, window, cx);
    }
}
