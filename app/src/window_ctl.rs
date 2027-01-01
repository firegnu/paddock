//! `paddock ctl` in the window (P5-39b): what `control_ui` decides, done on the panes. The
//! transport (`control.rs`) hands each request over on the UI thread; steps that take time report
//! back through [`PaddockWindow::control_tick`]. Nothing here sends keys, reads a screen, stops
//! an agent or reads a page.
use super::*;
use crate::{
    control::{CloseTarget, Message, Operation, Records},
    control_ui::{self, Facts, Listed, Model, Plan, Track},
    layout::At,
    new_agent::Started,
};
use serde_json::{Value, json};
use std::collections::HashSet;

/// `paddock ctl`'s part of the window.
#[derive(Default)]
pub(super) struct Ctl {
    /// Close confirmations used, or void because their target changed.
    used: HashSet<String>,
    /// Requests whose pane is still on its way.
    tracks: Vec<Track>,
    /// New agents waiting on `corral start`, or on the user to be done before their pane opens.
    starting: Vec<Starting>,
    /// Agent shell handoffs wait for a fresh public listing, then recheck the caller.
    shells: Vec<ShellHandoff>,
    /// Results changed since the transport last asked.
    pub(super) updates: Vec<(String, Value)>,
}

struct ShellHandoff {
    message: Message,
    pane: PaneId,
    revision: u64,
    result: Option<anyhow::Result<Vec<Listed>>>,
}

struct Starting {
    request: String,
    anchor: PaneId,
    at: At,
    focus: bool,
    cwd: String,
    value: Value,
    /// What `corral start` said, once it has.
    result: Option<anyhow::Result<Started>>,
}

impl PaddockWindow {
    /// The identity a shell in `pane` starts with, for `paddock ctl` to know it by.
    pub(super) fn identity(&self, pane: PaneId) -> Vec<(String, String)> {
        // Without paddock ctl there is no instance to be known by.
        if self.new_shell.instance.is_empty() {
            return Vec::new();
        }
        vec![
            ("PADDOCK_INSTANCE".into(), self.new_shell.instance.clone()),
            ("PADDOCK_PANE".into(), pane.to_string()),
        ]
    }

    /// What the user is in the middle of, when a change from `paddock ctl` would get in the way.
    /// Read from the window as it is now: requests and late `corral start` results both ask here.
    fn ctl_busy(&self, window: &Window, cx: &gpui::App) -> Option<&'static str> {
        control_ui::busy_reason(&control_ui::Activity {
            dragging: self.resizing.is_some()
                || self.right.resizing()
                || self.splitting.is_some()
                || self.dragging,
            asking: self.asking,
            // A page's alert, confirm or prompt and its file chooser are sheets on this window.
            sheet: native_window(window).is_some_and(|native| native.attachedSheet().is_some()),
            popup: self.popup.is_some(),
            kanban_confirming: self.kanban.read(cx).confirming(),
            creating: self.new_agent_busy(cx),
            quitting: windows::quitting(cx),
        })
    }

    fn pane_facts(&self, cx: &gpui::App) -> HashMap<PaneId, Facts> {
        self.panes
            .iter()
            .map(|(pane, view)| (*pane, view.read(cx).facts()))
            .collect()
    }

    fn listed(&self, cx: &gpui::App) -> Vec<Listed> {
        self.sidebar
            .read(cx)
            .agents()
            .into_iter()
            .map(|agent| Listed {
                name: agent.name,
                instance: agent.instance,
                cwd: agent.cwd,
                error: agent.error.is_some(),
            })
            .collect()
    }

    /// One `paddock ctl` request, on the UI thread: `inspect`, `open`, `close` or `browse`.
    pub fn control(
        &mut self,
        message: &Message,
        records: &Records,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Value {
        // This Mac's, whichever machine is on show.
        self.on_local(|this| this.control_here(message, records, window, cx))
    }

    fn control_here(
        &mut self,
        message: &Message,
        records: &Records,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Value {
        // Neither gets in the user's way, whatever they are at (P5-277).
        match &message.operation {
            Operation::Suggest { suggestion } => {
                return self.suggest(message, suggestion, window, cx);
            }
            Operation::Suggestion { id } => return self.suggestion(id),
            _ => {}
        }
        let facts = self.pane_facts(cx);
        let listed = self.listed(cx);
        let model = Model {
            instance: &self.new_shell.instance,
            workspace: &self.workspace,
            facts: &facts,
            listed: &listed,
            startup_cwd: &self.new_shell.cwd,
            busy: self.ctl_busy(window, cx),
        };
        if matches!(message.operation, Operation::Inspect) {
            return control_ui::inspect(&model, &message.caller);
        }
        if matches!(message.operation, Operation::AgentShell { .. }) {
            if let Some(reason) = model.busy {
                return control_ui::busy(reason);
            }
            let pane = match control_ui::agent_shell_caller(&model, &message.caller) {
                Ok(pane) => pane,
                Err(error) => return error,
            };
            let request = message.request_id.clone();
            let corral = self.template.corral.clone();
            let task = cx.background_spawn(async move {
                let value = crate::corral::Client::local(corral).json(
                    &["ls"],
                    Duration::from_secs(15),
                    &std::sync::atomic::AtomicBool::new(false),
                )?;
                let agents: Vec<crate::corral::Agent> =
                    serde_json::from_value(value["agents"].clone())?;
                Ok(agents
                    .into_iter()
                    .map(|a| Listed {
                        name: a.name,
                        instance: a.instance,
                        cwd: a.cwd,
                        error: a.error.is_some() || a.state.as_deref() == Some("exited"),
                    })
                    .collect())
            });
            cx.spawn(async move |this, cx| {
                let result = task.await;
                let _ = this.update(cx, |this, _| {
                    if let Some(pending) = this
                        .ctl
                        .shells
                        .iter_mut()
                        .find(|s| s.message.request_id == request)
                    {
                        pending.result = Some(result);
                    }
                });
            })
            .detach();
            self.ctl.shells.push(ShellHandoff {
                message: message.clone(),
                pane,
                revision: self.workspace.revision(pane).expect("caller checked"),
                result: None,
            });
            return json!({"ok":true,"accepted":true,"state":"checking","pane":pane});
        }
        let plan = control_ui::plan(&model, message, records.values(), &mut self.ctl.used);
        let request = message.request_id.clone().unwrap_or_default();
        let relative = |this: &Self, anchor: PaneId| json!({"pane": anchor, "revision": this.workspace.revision(anchor)});
        match plan {
            Plan::Task { repo, task } => self
                .kanban
                .update(cx, |view, cx| view.task_command(&repo, &task, cx)),
            Plan::ReplaceShell { .. } => {
                unreachable!("Agent shell requests first refresh corral ls")
            }
            Plan::Reply(value) => value,
            Plan::Shell {
                anchor,
                at,
                cwd,
                cwd_source,
                focus,
            } => {
                let relative_to = relative(self, anchor);
                let before = window.focused(cx);
                let pane = self
                    .workspace
                    .open_at(anchor, at, Shown::Shell)
                    .expect("the plan checked the anchor");
                let launch = Launch::Shell {
                    program: self.new_shell.program.clone(),
                    cwd: cwd.clone(),
                    env: Vec::new(),
                    agent_shell: false,
                };
                let view = self.view(pane, launch, window, cx);
                self.panes.insert(pane, view);
                self.opened(pane, focus, before, window, cx);
                let value = json!({
                    "ok": true, "accepted": true, "state": "starting", "pty": "pending",
                    "pane": pane, "revision": self.workspace.revision(pane),
                    "cwd": cwd, "cwd_source": cwd_source, "relative_to": relative_to,
                });
                self.track(request, pane, None, &value, cx);
                value
            }
            Plan::Attach {
                name,
                cwd,
                instance,
                anchor,
                at,
                focus,
            } => {
                let relative_to = relative(self, anchor);
                let before = window.focused(cx);
                let pane = self
                    .workspace
                    .open_at(anchor, at, Shown::Agent(name.clone()))
                    .expect("the plan checked the anchor");
                let view = self.view(pane, Launch::Empty, window, cx);
                self.panes.insert(pane, view);
                let metadata = AgentMetadata {
                    cwd: cwd.clone(),
                    instance,
                };
                self.attach(pane, &name, metadata, cx);
                self.opened(pane, focus, before, window, cx);
                let value = json!({
                    "ok": true, "accepted": true, "state": "attaching", "pty": "pending",
                    "pane": pane, "revision": self.workspace.revision(pane),
                    "agent": name, "cwd": cwd, "relative_to": relative_to,
                });
                self.track(request, pane, Some(name), &value, cx);
                value
            }
            Plan::Move {
                name,
                pane,
                anchor,
                at,
                reattach,
                focus,
            } => {
                let relative_to = relative(self, anchor);
                let moved = self.workspace.move_pane(pane, anchor, at);
                if reattach {
                    let metadata = self.sidebar.read(cx).metadata(&name);
                    self.attach(pane, &name, metadata, cx);
                }
                if focus {
                    self.workspace.focus(pane);
                    self.focus_active(window, cx);
                } else {
                    self.sync(cx);
                }
                let attached =
                    self.panes[&pane].read(cx).facts().attached.as_deref() == Some(name.as_str());
                let value = json!({
                    "ok": true, "accepted": true,
                    "state": if attached { "complete" } else { "attaching" },
                    "pty": if attached { "running" } else { "pending" },
                    "pane": pane, "revision": self.workspace.revision(pane),
                    "agent": name, "moved": moved, "relative_to": relative_to,
                });
                if !attached {
                    self.track(request, pane, Some(name), &value, cx);
                }
                value
            }
            Plan::Start {
                args,
                cwd,
                cwd_source,
                anchor,
                at,
                focus,
            } => {
                let value = json!({
                    "ok": true, "accepted": true, "state": "starting", "pty": "not_started",
                    "pane": null, "revision": null, "agent_created": null,
                    "cwd": cwd, "cwd_source": cwd_source, "relative_to": relative(self, anchor),
                });
                // As New Agent does: the agent first, then its pane.
                let corral = self.template.corral.clone();
                let task = cx.background_spawn(async move { new_agent::start(&corral, &args) });
                let id = request.clone();
                cx.spawn(async move |this, cx| {
                    let result = task.await;
                    let _ = this.update(cx, |this, _| {
                        if let Some(starting) =
                            this.ctl.starting.iter_mut().find(|s| s.request == id)
                        {
                            starting.result = Some(result);
                        }
                    });
                })
                .detach();
                self.ctl.starting.push(Starting {
                    request,
                    anchor,
                    at,
                    focus,
                    cwd,
                    value: value.clone(),
                    result: None,
                });
                value
            }
            Plan::Close { target, panes } => {
                let gone = match target {
                    CloseTarget::Pane(pane) => self.workspace.close_pane(pane),
                    CloseTarget::Tab(id) => self
                        .workspace
                        .tab_index(id)
                        .map(|index| self.workspace.close_tab(index))
                        .unwrap_or_default(),
                };
                self.close_quietly(gone, window, cx);
                json!({
                    "ok": true, "accepted": true, "state": "complete",
                    "target": target, "closed": panes,
                })
            }
            Plan::Browse { url, focus } => {
                self.browse(url.clone(), focus, window, cx);
                json!({"ok": true, "accepted": true, "state": "complete", "url": url, "focus": focus})
            }
        }
    }

    /// `url` in the right sidebar's Browser, opened on that tab; with `focus`, the page takes the
    /// keyboard (`paddock ctl browse --focus`), else the keyboard stays where it is.
    pub(crate) fn browse(
        &mut self,
        url: String,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.right.open = true;
        self.right.tab = RightTab::Browser;
        self.browser.update(cx, |browser, cx| {
            browser.visit(url, cx);
            if focus {
                browser.give_back(window, cx);
            }
        });
        self.save_layout(cx);
        cx.notify();
    }

    /// Follows `request` until `pane` shows what it asked for: this revision of the pane and, for
    /// an agent, the instance its attach is for.
    fn track(
        &mut self,
        request: String,
        pane: PaneId,
        agent: Option<String>,
        value: &Value,
        cx: &gpui::App,
    ) {
        let instance = agent
            .as_ref()
            .and_then(|_| self.panes.get(&pane))
            .and_then(|view| view.read(cx).facts().instance);
        self.ctl.tracks.push(Track {
            request,
            pane,
            revision: self.workspace.revision(pane).unwrap_or_default(),
            instance,
            agent,
            value: value.clone(),
        });
    }

    /// A pane `paddock ctl` opened: the keyboard goes to it with `--focus`; otherwise it stays
    /// where it was (a new terminal takes it as it is made).
    fn opened(
        &mut self,
        pane: PaneId,
        focus: bool,
        before: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if focus {
            self.workspace.focus(pane);
            self.focus_active(window, cx);
        } else {
            refocus(before, window, cx);
            self.sync(cx);
        }
    }

    /// Closes `gone`'s views as closing them in the window does, without moving the keyboard
    /// unless it was in one of them.
    pub(super) fn close_quietly(
        &mut self,
        gone: Vec<PaneId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Or in the chat of one of them.
        let had = self.chat_left(window, cx)
            || self.swarm_left(window, cx)
            || gone.iter().any(|pane| {
                self.panes
                    .get(pane)
                    .is_some_and(|view| view.read(cx).focus_handle(cx).contains_focused(window, cx))
            });
        let before = window.focused(cx);
        for pane in gone {
            if let Some(view) = self.panes.remove(&pane) {
                view.update(cx, |v, cx| v.close(cx));
            }
        }
        self.fill(window, cx);
        if had {
            self.focus_active(window, cx);
        } else {
            refocus(before, window, cx);
            self.sync(cx);
        }
    }

    /// Moves `paddock ctl`'s requests along, on the UI thread: opens the panes of new agents
    /// corral has started (once the user is not in the middle of something), and notes requests
    /// that have finished. Returns the results that changed, for the transport's records.
    pub fn control_tick(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(String, Value)> {
        self.on_local(|this| this.control_tick_here(window, cx))
    }

    fn control_tick_here(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(String, Value)> {
        let busy = self.ctl_busy(window, cx).is_some();
        let (ready, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.ctl.shells)
            .into_iter()
            .partition(|s| s.result.is_some() && !busy);
        self.ctl.shells = waiting;
        for handoff in ready {
            let request = handoff.message.request_id.clone().unwrap_or_default();
            let value = self.shell_handoff(handoff, cx);
            self.ctl.updates.push((request, value));
        }
        let (ready, waiting): (Vec<Starting>, Vec<Starting>) =
            std::mem::take(&mut self.ctl.starting)
                .into_iter()
                .partition(|s| match &s.result {
                    Some(Ok(_)) => !busy,
                    Some(Err(_)) => true,
                    None => false,
                });
        self.ctl.starting = waiting;
        for starting in ready {
            self.started(starting, window, cx);
        }
        for track in std::mem::take(&mut self.ctl.tracks) {
            let facts = self
                .panes
                .get(&track.pane)
                .map(|view| view.read(cx).facts());
            match control_ui::progress(&track, &self.workspace, facts.as_ref()) {
                Some(value) => self.ctl.updates.push((track.request, value)),
                None => self.ctl.tracks.push(track),
            }
        }
        std::mem::take(&mut self.ctl.updates)
    }

    fn shell_handoff(&mut self, handoff: ShellHandoff, cx: &mut Context<Self>) -> Value {
        if self.workspace.revision(handoff.pane) != Some(handoff.revision) {
            return control_ui::failed(
                "target_invalid",
                "the caller's pane changed while checking the agent",
            );
        }
        let listed = match handoff.result.expect("ready") {
            Ok(listed) => listed,
            Err(error) => return control_ui::failed("listing_failed", error),
        };
        let facts = self.pane_facts(cx);
        let model = Model {
            instance: &self.new_shell.instance,
            workspace: &self.workspace,
            facts: &facts,
            listed: &listed,
            startup_cwd: &self.new_shell.cwd,
            busy: None,
        };
        match control_ui::plan(
            &model,
            &handoff.message,
            std::iter::empty(),
            &mut self.ctl.used,
        ) {
            Plan::ReplaceShell {
                pane,
                name,
                cwd,
                instance,
            } => {
                self.workspace.set_shown(pane, Shown::Agent(name.clone()));
                self.attach(pane, &name, AgentMetadata { cwd, instance }, cx);
                self.sidebar.read(cx).refresh();
                self.sync(cx);
                let value = json!({"ok":true,"accepted":true,"state":"attaching","pty":"pending",
                    "pane":pane,"revision":self.workspace.revision(pane),"agent":name});
                self.track(
                    handoff.message.request_id.unwrap_or_default(),
                    pane,
                    Some(name),
                    &value,
                    cx,
                );
                value
            }
            Plan::Reply(value) => value,
            _ => unreachable!("only Agent shell handoffs are queued here"),
        }
    }

    /// Opens the pane of an agent `corral start` answered for, beside the pane asked for.
    fn started(&mut self, starting: Starting, window: &mut Window, cx: &mut Context<Self>) {
        let Starting {
            request,
            anchor,
            at,
            focus,
            cwd,
            mut value,
            result,
        } = starting;
        let started = match result.expect("answered") {
            Ok(started) => started,
            Err(error) => {
                value["ok"] = json!(false);
                value["state"] = json!("failed");
                value["error"] = json!({"code": "start_failed", "message": format!("{error:#}")});
                self.ctl.updates.push((request, value));
                return;
            }
        };
        let name = started.name.clone();
        value["agent_created"] = json!({"name": name, "instance": started.instance});
        self.sidebar.update(cx, |sidebar, cx| {
            sidebar.note(format!("Started {name}"), false, cx);
            sidebar.refresh();
        });
        // The pane it was to open beside closed meanwhile; the agent keeps running.
        if self.workspace.revision(anchor).is_none() {
            value["ok"] = json!(false);
            value["state"] = json!("target_invalid");
            value["pty"] = json!("target_invalid");
            value["error"] = json!({"code": "target_invalid", "message": "the pane to open beside closed; the created agent keeps running"});
            self.ctl.updates.push((request, value));
            return;
        }
        // Shown meanwhile (from the sidebar, or `--agent`): that very instance moves beside the
        // anchor and is followed; another instance under the name is not this request's agent.
        let facts = self.pane_facts(cx);
        let landing =
            control_ui::landing(&self.workspace, &facts, &name, started.instance.as_deref());
        let before = window.focused(cx);
        let pane = match landing {
            control_ui::Landing::Conflict(pane) => {
                value["ok"] = json!(false);
                value["state"] = json!("failed");
                value["pty"] = json!("not_started");
                value["error"] = json!({
                    "code": "agent_conflict",
                    "message": format!("pane {pane} already shows another instance of {name}; the created agent keeps running"),
                });
                self.ctl.updates.push((request, value));
                return;
            }
            control_ui::Landing::Reuse(pane) => {
                self.workspace.move_pane(pane, anchor, at);
                pane
            }
            control_ui::Landing::Open => {
                let pane = self
                    .workspace
                    .open_at(anchor, at, Shown::Agent(name.clone()))
                    .expect("anchor is open");
                let view = self.view(pane, Launch::Empty, window, cx);
                self.panes.insert(pane, view);
                let metadata = AgentMetadata {
                    cwd: Some(cwd),
                    instance: started.instance,
                };
                self.attach(pane, &name, metadata, cx);
                pane
            }
        };
        self.opened(pane, focus, before, window, cx);
        value["state"] = json!("attaching");
        value["pty"] = json!("pending");
        value["pane"] = json!(pane);
        value["revision"] = json!(self.workspace.revision(pane));
        self.ctl.updates.push((request.clone(), value.clone()));
        self.track(request, pane, Some(name), &value, cx);
    }
}

/// Puts the keyboard back where it was.
fn refocus(before: Option<FocusHandle>, window: &mut Window, cx: &mut gpui::App) {
    match before {
        Some(focus) => window.focus(&focus, cx),
        None => window.blur(cx),
    }
}
