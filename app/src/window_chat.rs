//! The chats in the window (DESIGN §13 P5-230): which agents' panes show their chat rather than
//! their terminal, the switch in a pane's header, and what each chat is told. A pane's terminal
//! goes on under its chat as it does in a tab that is not on show: attached, only not drawn.
use super::*;
use crate::{
    chat::Runs,
    chat_view::{self, ChatEvent, ChatView, Facts, Went},
    corral::Client,
    git::Head,
    inbox::{self, Outcome, Way},
    overview,
};
use std::{collections::BTreeSet, sync::atomic::AtomicBool};

/// The switch: the room around its two parts, how tall they are, the room beside their words, and
/// how wide each is with an icon alone.
const SWITCH_PAD: f32 = 2.0;
const SWITCH_PART: f32 = 19.0;
const SWITCH_X: f32 = 11.0;
const SWITCH_SMALL: f32 = 26.0;

/// An agent, by its machine (`None` for this Mac) and its name.
type Who = (Option<String>, String);

#[derive(Default)]
pub(super) struct Chats {
    /// The agents whose panes show their chat; saved with the layout.
    pub(super) chosen: BTreeSet<Who>,
    views: HashMap<Who, Entity<ChatView>>,
    /// What was sent from a chat last, by agent and without its words: the agent works from then
    /// on, before corral says so.
    sent: HashMap<Who, inbox::Sent>,
    /// Tells the chats how things stand, once there has been one.
    beat: Option<Task<()>>,
    /// How wide what is said is in all of them, where it was dragged; saved with the layout.
    pub(super) width: Option<f32>,
}

impl Chats {
    /// As the layout kept them.
    pub(super) fn of(saved: Option<&Layout>) -> Self {
        Chats {
            chosen: saved.map(|saved| saved.chats.clone()).unwrap_or_default(),
            width: saved.and_then(|saved| saved.chat_width),
            ..Chats::default()
        }
    }
}

impl PaddockWindow {
    /// The agent `pane` shows, of the machine on show.
    fn chat_who(&self, pane: PaneId) -> Option<Who> {
        match self.workspace.shown(pane) {
            Shown::Agent(name) => {
                let machine = self.remote().map(|link| link.name.clone());
                Some((machine, name.clone()))
            }
            _ => None,
        }
    }

    /// The chat `pane` shows; none while it shows its terminal.
    pub(super) fn chat_in(&self, pane: PaneId) -> Option<Entity<ChatView>> {
        let who = self.chat_who(pane)?;
        let chosen = self.chats.chosen.contains(&who);
        self.chats.views.get(&who).filter(|_| chosen).cloned()
    }

    /// The ground of `pane`'s panel and of the tab joined to it: its terminal's, or while it shows
    /// its chat that one's.
    pub(super) fn pane_ground(&self, pane: PaneId) -> Hsla {
        match self.chat_in(pane).is_some() || self.swarm_in(pane).is_some() {
            true => chat_view::ground(&self.theme),
            false => hsla(self.theme.terminal().background, 1.0),
        }
    }

    /// What has the keyboard in `pane`: its chat while it shows it, so that nothing typed there
    /// reaches the terminal under it, or its swarm's table, else its terminal.
    pub(super) fn pane_focus(&self, pane: PaneId, cx: &gpui::App) -> Option<FocusHandle> {
        if let Some(table) = self.swarm_in(pane) {
            return Some(table.read(cx).focus_handle(cx));
        }
        match self.chat_in(pane) {
            Some(chat) => Some(chat.read(cx).focus_handle(cx)),
            None => Some(self.panes.get(&pane)?.read(cx).focus_handle(cx)),
        }
    }

    /// Whether the keyboard is in `pane`, in its terminal or in its chat.
    pub(super) fn pane_focused(&self, pane: PaneId, window: &Window, cx: &gpui::App) -> bool {
        let (chat, table) = (self.chat_in(pane), self.swarm_in(pane));
        chat.is_some_and(|chat| chat.read(cx).focused(window, cx))
            || table.is_some_and(|table| table.read(cx).focused(window, cx))
            || self.panes.get(&pane).is_some_and(|view| {
                let focus = view.read(cx).focus_handle(cx);
                focus.contains_focused(window, cx)
            })
    }

    /// Whether the keyboard is in a chat no pane of the tab on show has any more: its agent ended.
    pub(super) fn chat_left(&self, window: &Window, cx: &gpui::App) -> bool {
        let panes = self.workspace.tab().panes();
        let mut views = self.chats.views.iter();
        views.any(|(who, chat)| {
            let kept = panes
                .iter()
                .any(|pane| self.chat_who(*pane).as_ref() == Some(who));
            !kept && chat.read(cx).focused(window, cx)
        })
    }

    /// `Chat` or `Terminal` in `pane`'s header: only what it shows of its agent changes, and what
    /// has the keyboard. Kept for the agent, and saved.
    pub(super) fn show_chat(
        &mut self,
        pane: PaneId,
        chat: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(who) = self.chat_who(pane) else {
            return;
        };
        let changed = match chat {
            true => self.chats.chosen.insert(who),
            false => self.leave_chat(&who, cx),
        };
        if !changed {
            return;
        }
        self.fill_chats(window, cx);
        self.tell_chats(window, cx);
        self.workspace.focus(pane);
        self.focus_active(window, cx);
        cx.notify();
    }

    /// Turns `who` to its terminal; whether it was on its chat. What was left in the terminal's
    /// input box is the person's to deal with now, and nothing goes there by itself.
    pub(super) fn leave_chat(&mut self, who: &Who, cx: &mut Context<Self>) -> bool {
        let left = self.chats.chosen.remove(who);
        if left {
            self.inbox.unsent.remove(who);
            if let Some(chat) = self.chats.views.get(who) {
                chat.update(cx, |chat, cx| chat.take_back(cx));
            }
        }
        left
    }

    /// Chats for the panes of the tab on show that show one and have none yet, and those of
    /// agents that are neither listed nor in a pane any more gone.
    pub(super) fn fill_chats(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for pane in self.workspace.tab().panes() {
            let Some(who) = self.chat_who(pane) else {
                continue;
            };
            if !self.chats.chosen.contains(&who) || self.chats.views.contains_key(&who) {
                continue;
            }
            let client = Client {
                program: self.template.corral.clone(),
                remote: self.remote().cloned(),
            };
            let (theme, mono) = (self.theme.clone(), mono_font(&self.template));
            let (name, width) = (who.1.clone(), self.chats.width);
            let chat = cx.new(|cx| ChatView::new(name, client, theme, mono, width, cx));
            let of = who.clone();
            cx.subscribe_in(
                &chat,
                window,
                move |this, _, event: &ChatEvent, window, cx| match event {
                    ChatEvent::Terminal => this.show_terminal_of(&of, window, cx),
                    ChatEvent::Send(number, text) => {
                        this.send_from_chat(&of, *number, text.clone(), window, cx)
                    }
                    ChatEvent::Stop => this.stop_from_chat(&of, window, cx),
                    ChatEvent::Width(width) => this.widen_chats(*width, cx),
                },
            )
            .detach();
            self.chats.views.insert(who, chat);
        }
        if self.chats.views.is_empty() || self.chats.beat.is_some() {
            return;
        }
        self.chats.beat = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(chat_view::BEAT).await;
                let beat = this.update_in(cx, |this, window, cx| {
                    this.tell_chats(window, cx);
                    for chat in this.chats.views.values() {
                        chat.update(cx, |chat, cx| chat.beat(cx));
                    }
                });
                if beat.is_err() {
                    break;
                }
            }
        }));
    }

    /// The width was dragged in one chat: it is every one's, and saved.
    fn widen_chats(&mut self, width: Option<f32>, cx: &mut Context<Self>) {
        self.chats.width = width;
        for chat in self.chats.views.values() {
            chat.update(cx, |chat, cx| chat.set_width(width, cx));
        }
        self.save_layout(cx);
    }

    /// `Open Terminal` in `who`'s chat.
    fn show_terminal_of(&mut self, who: &Who, window: &mut Window, cx: &mut Context<Self>) {
        let panes = self.workspace.tab().panes();
        let pane = panes
            .into_iter()
            .find(|pane| self.chat_who(*pane).as_ref() == Some(who));
        if let Some(pane) = pane {
            self.show_chat(pane, false, window, cx);
        }
    }

    /// The agents whose chats are before the user's eyes: in the panes drawn of the tab on show,
    /// with the window neither hidden nor in the Dock nor behind the Overview.
    fn chats_on_show(&self, window: &Window, cx: &gpui::App) -> Vec<Who> {
        let panes = self.panes_on_show(window, cx).into_iter();
        let agents = panes.filter_map(|pane| self.chat_who(pane));
        agents
            .filter(|who| self.chats.chosen.contains(who))
            .collect()
    }

    /// The panes before the user's eyes, by the same.
    pub(super) fn panes_on_show(&self, window: &Window, cx: &gpui::App) -> Vec<PaneId> {
        let seen = native_window(window)
            .is_none_or(|native| native.isVisible() && !native.isMiniaturized());
        if !seen || windows::hidden(cx) || self.popup == Some(Popup::Overview) {
            return Vec::new();
        }
        match self.workspace.zoomed() {
            Some(pane) => vec![pane],
            None => self.workspace.tab().panes(),
        }
    }

    /// Tells each chat how things stand with its agent and whether it is on show.
    pub(super) fn tell_chats(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.chats.views.is_empty() {
            return;
        }
        let shown = self.chats_on_show(window, cx);
        // A machine taken out of the window takes its chats with it.
        let machines = &self.machines;
        let seated = |who: &Who| {
            who.0
                .as_ref()
                .is_none_or(|name| machines.seat_of(name).is_some())
        };
        self.chats.views.retain(|who, _| seated(who));
        for (who, chat) in &self.chats.views {
            let facts = self.chat_facts(who, shown.contains(who), cx);
            chat.update(cx, |chat, cx| chat.tell(facts, cx));
        }
    }

    /// The agent's status as the Inbox goes by it, at work too from when its chat sent it
    /// something.
    fn chat_status(&self, who: &Who, panel: &Panel, agent: &Agent) -> Status {
        let sent = [self.inbox.sent.get(who), self.chats.sent.get(who)];
        let last = sent
            .into_iter()
            .flatten()
            .max_by(|a, b| a.at.total_cmp(&b.at));
        inbox::status(panel, agent, last, now())
    }

    fn chat_facts(&self, who: &Who, shown: bool, cx: &gpui::App) -> Facts {
        let seat = self.machine_seat(who.0.as_deref()).unwrap_or(0);
        let link = self.machines.link(seat);
        let panel = self.parts(seat).0.read(cx).panel();
        let agent = panel.agents.iter().find(|agent| agent.name == who.1);
        let status = agent.map(|agent| self.chat_status(who, panel, agent));
        let away = link.filter(|link| !link.online()).map(|link| link.label());
        let way = match &away {
            Some(machine) => Err(format!("Disconnected from {machine}")),
            None => match agent.zip(status) {
                Some((agent, status)) => inbox::composer_of(agent, status),
                None => inbox::composer(None, false),
            }
            .map_err(str::to_owned),
        };
        let label = |name: &str| {
            let label = agent.and_then(|agent| agent.labels.get(name)?.as_str());
            label.map(str::to_owned)
        };
        let cwd = agent.and_then(|agent| agent.cwd.as_ref());
        let git = cwd.and_then(|cwd| panel.git.get(cwd)?.as_ref());
        Facts {
            shut: way.as_ref().err().cloned().unwrap_or_default(),
            way: way.ok(),
            busy: self.inbox.sending.contains(who),
            held: agent.is_some_and(|agent| self.inbox_held(who, agent)),
            asked: agent
                .filter(|_| status == Some(Status::Waiting))
                .and_then(overview::asked),
            typed: agent.and_then(|agent| agent.last_human_input),
            labels: Runs {
                model: label("model"),
                effort: label("effort"),
            },
            branch: git.and_then(|git| match &git.head {
                Head::Branch(branch) => Some(branch.clone()),
                _ => None,
            }),
            kind: agent.and_then(|agent| agent.kind.clone()),
            cwd: agent.and_then(|agent| agent.cwd.clone()),
            home: match link {
                Some(link) => link.snapshot().home,
                None => std::env::var("HOME").ok(),
            },
            status,
            reads: agent.and_then(Agent::has_transcript),
            turn: agent
                .map(|agent| {
                    let (instance, state) = (agent.instance.clone(), agent.state.clone());
                    (instance, state, agent.state_started, agent.turn_started)
                })
                .unwrap_or_default(),
            away,
            shown,
        }
    }

    /// Sends what was typed in `who`'s chat, as the Inbox sends a reply (P5-87, P5-199) and by its
    /// rules: to an agent that idles, or added to the turn of one that works. Never forced: while
    /// someone types in the terminal the chat waits. Written but not submitted, nothing more goes
    /// to the agent, from the Inbox either, until its terminal was looked at.
    fn send_from_chat(
        &mut self,
        who: &Who,
        number: u64,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(chat) = self.chats.views.get(who).cloned() else {
            return;
        };
        let refuse = |why: &str, cx: &mut Context<Self>| {
            let went = Went::Refused(why.to_owned());
            chat.update(cx, |chat, cx| chat.went(number, went, cx));
        };
        let Some(seat) = self.machine_seat(who.0.as_deref()) else {
            return refuse("Its machine is not in this window any more", cx);
        };
        let sidebar = self.parts(seat).0.clone();
        let panel = sidebar.read(cx).panel();
        let Some(agent) = panel.agents.iter().find(|agent| agent.name == who.1) else {
            return refuse(inbox::composer(None, false).err().unwrap_or_default(), cx);
        };
        let (steerable, instance) = (agent.can_steer(), agent.instance.clone());
        let status = self.chat_status(who, panel, agent);
        let Some(way) = self.way_to(who, agent, status) else {
            let why = inbox::composer_of(agent, status).err();
            return refuse(why.unwrap_or("Another reply is on its way to it"), cx);
        };
        let client = Client {
            program: self.template.corral.clone(),
            remote: self.machines.link(seat).cloned(),
        };
        self.inbox.sending.insert(who.clone());
        let (who, at) = (who.clone(), now());
        cx.spawn_in(window, async move |this, cx| {
            let to = who.1.clone();
            let result = cx
                .background_spawn(async move {
                    let cancel = AtomicBool::new(false);
                    match way {
                        Way::Reply => client.deliver(&to, &text, &cancel),
                        Way::Steer => client.add(&to, &text, &cancel),
                    }
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.inbox.sending.remove(&who);
                let merged = result.as_ref().is_ok_and(|taken| taken.merged_with_draft);
                // It waits for that only while the chat is what is on show in its pane.
                let typing = this.chats.chosen.contains(&who)
                    && matches!(&result, Err(refused)
                        if refused.code.as_deref() == Some("human_active"));
                let went = match inbox::outcome(result.map(|_| ()), way, steerable) {
                    Outcome::Taken | Outcome::Unconfirmed => Went::Taken { merged },
                    Outcome::Unsent => Went::Unsent,
                    Outcome::Refused(_) if typing => Went::Typing,
                    Outcome::Refused(why) => Went::Refused(why),
                };
                match went {
                    Went::Taken { .. } => {
                        let text = String::new();
                        let sent = inbox::Sent { text, at, instance };
                        this.chats.sent.insert(who, sent);
                    }
                    Went::Unsent => {
                        this.inbox.unsent.insert(who, instance);
                    }
                    _ => {}
                }
                sidebar.read(cx).refresh();
                this.tell_chats(window, cx);
                chat.update(cx, |chat, cx| chat.went(number, went, cx));
                cx.notify();
            });
        })
        .detach();
    }

    /// `Stop` in `who`'s chat.
    fn stop_from_chat(&mut self, who: &Who, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(chat), Some(seat)) = (
            self.chats.views.get(who).cloned(),
            self.machine_seat(who.0.as_deref()),
        ) else {
            return;
        };
        let client = Client {
            program: self.template.corral.clone(),
            remote: self.machines.link(seat).cloned(),
        };
        let (sidebar, name) = (self.parts(seat).0.clone(), who.1.clone());
        cx.spawn_in(window, async move |_, cx| {
            let stopped = cx
                .background_spawn(async move { client.esc(&name, &AtomicBool::new(false)) })
                .await;
            let _ = cx.update(|_, cx| {
                if let Err(error) = stopped {
                    let why = format!("Couldn't stop it: {error}");
                    chat.update(cx, |chat, cx| chat.refuse(why, cx));
                }
                sidebar.read(cx).refresh();
            });
        })
        .detach();
    }

    /// Every chat in the window's colours and code font.
    pub(super) fn restyle_chats(&self, cx: &mut Context<Self>) {
        for chat in self.chats.views.values() {
            let (theme, mono) = (self.theme.clone(), mono_font(&self.template));
            chat.update(cx, |chat, cx| chat.restyle(theme, mono, cx));
        }
    }

    /// How wide the switch is in a header, its words or, `small`, only their icons.
    pub(super) fn chat_switch_width(&self, small: bool, window: &Window, ui: &UiFont) -> f32 {
        let words = |text| ui_text_width(window, ui, text, PANE_HEADER_TEXT, FontWeight::NORMAL);
        let inside = match small {
            true => 2.0 * ui.scale(SWITCH_SMALL),
            false => words("Chat") + words("Terminal") + ui.scale(4.0 * SWITCH_X),
        };
        inside + ui.scale(2.0 * SWITCH_PAD)
    }

    /// `Chat | Terminal` in an agent's header (P5-230): which of the two its pane shows. `small`,
    /// in a pane with no room for the words, their icons.
    pub(super) fn chat_switch(
        &self,
        pane: PaneId,
        small: bool,
        ui: &UiFont,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let who = self.chat_who(pane)?;
        let chat = self.chats.chosen.contains(&who);
        let (text, accent) = (self.fg(|t| t.agents_text), self.fg(|t| t.agents_accent));
        let (bright, dim) = (self.fg(|t| t.bright), self.fg(|t| t.agents_dim));
        let part = |id: &'static str, icon: Icon, words: &'static str, on: bool, to: bool| {
            let ink = if on { bright } else { dim };
            div()
                .id((id, pane as usize))
                .debug_selector(|| id.into())
                .h(ui.px(SWITCH_PART))
                .flex()
                .items_center()
                .justify_center()
                .rounded(ui.px(7.0))
                .text_color(ink)
                .whitespace_nowrap()
                .cursor_pointer()
                .map(|part| match on {
                    true => part.bg(accent.opacity(0.2)),
                    false => part.hover(|part| part.text_color(bright)),
                })
                .map(|part| match small {
                    true => {
                        let icon = footer_icon::sized(icon, ink, ui.scale(13.0));
                        part.w(ui.px(SWITCH_SMALL)).child(icon)
                    }
                    false => part.px(ui.px(SWITCH_X)).child(words),
                })
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.show_chat(pane, to, window, cx)
                }))
        };
        Some(
            div()
                .debug_selector(|| "chat-switch".into())
                .flex_shrink_0()
                .flex()
                .items_center()
                .p(ui.px(SWITCH_PAD))
                .rounded(ui.px(9.0))
                .bg(text.opacity(0.08))
                .child(part("chat-to-chat", Icon::Chat, "Chat", chat, true))
                .child(part(
                    "chat-to-terminal",
                    Icon::NewShell,
                    "Terminal",
                    !chat,
                    false,
                )),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_state::Layout;
    use gpui::{Modifiers, ScrollDelta, ScrollWheelEvent, TouchPhase, VisualTestContext};
    use serde_json::{Value, json};
    use std::path::PathBuf;

    /// A corral that writes down each attach, what is typed there and each read of the
    /// conversation, and answers with files.
    const CORRAL: &str = r#"#!/bin/sh
case "$1" in
ls) cat "$HOME/ls" ;;
status) cat "$HOME/status" ;;
attach)
    echo attached >> "$HOME/attached"
    stty raw -echo
    i=0
    while [ $i -lt 200 ]; do printf 'line %s\r\n' $i; i=$((i+1)); done
    exec cat > "$HOME/typed" ;;
transcript)
    echo "$*" >> "$HOME/asked"
    case "$*" in
    *--item*) cat "$HOME/item" ;;
    *--before*) cat "$HOME/before" ;;
    *--after*) cat "$HOME/after" ;;
    *) cat "$HOME/last" ;;
    esac ;;
send|keys)
    echo "$*" >> "$HOME/told"

    if [ "$1" = send ] && [ -f "$HOME/refuse" ]; then cat "$HOME/refuse"; exit 8; fi
    if [ -f "$HOME/answer" ]; then cat "$HOME/answer"; else echo '{"ok":true}'; fi ;;
*) echo '{"ok":true}' ;;
esac
"#;

    /// Runs the test `name` in a process of its own, whose home has [`CORRAL`] and its answers;
    /// true there, false in the one that started it, which has nothing more to do.
    fn at_home(name: &str) -> bool {
        const CHILD: &str = "PADDOCK_CHAT_TEST";
        if std::env::var_os(CHILD).is_some() {
            return true;
        }
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("paddock-chat-{}-{name}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let corral = dir.join("corral");
        std::fs::write(&corral, CORRAL).unwrap();
        std::fs::set_permissions(&corral, std::fs::Permissions::from_mode(0o755)).unwrap();
        let write = |name: &str, value: Value| {
            std::fs::write(dir.join(name), value.to_string()).unwrap();
        };
        write(
            "ls",
            json!({"ok": true, "agents": [{"name": "demo/main", "instance": "i"}]}),
        );
        write("status", status("idle"));
        write("last", part(30..60, Some("B")));
        write("before", part(0..30, None));
        write("after", part(60..60, None));
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                &format!("window::chat_part::tests::{name}"),
                "--nocapture",
            ])
            .env(CHILD, "1")
            .env("HOME", &dir)
            .env("XDG_STATE_HOME", dir.join("state"))
            .env("PATH", format!("{}:/usr/bin:/bin", dir.display()))
            .current_dir(&dir)
            .output()
            .unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(
            result.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr),
        );
        false
    }

    fn status(state: &str) -> Value {
        json!({"ok": true, "name": "demo/main", "instance": "i", "kind": "claude", "state": state,
            "state_started": 100.0, "supports": {"transcript": true}, "capabilities": {"steer": 1}})
    }

    /// The messages of `numbers`, the user's and the agent's by turns.
    fn part(numbers: std::ops::Range<usize>, before: Option<&str>) -> Value {
        let items: Vec<Value> = numbers
            .map(|n| {
                let kind = if n % 2 == 0 { "user" } else { "assistant" };
                json!({"id": format!("m{n}"), "kind": kind, "at": 1000.0 + n as f64,
                    "text": format!("Message {n}, about the export and what it holds in memory.")})
            })
            .collect();
        json!({"ok": true, "session": "s", "reset": false, "items": items, "after": "A",
            "before": before, "more": false})
    }

    fn home(name: &str) -> PathBuf {
        PathBuf::from(std::env::var("HOME").unwrap()).join(name)
    }

    fn written(name: &str) -> String {
        std::fs::read_to_string(home(name)).unwrap_or_default()
    }

    fn open(
        store: (Store, Option<Layout>),
        cx: &mut gpui::TestAppContext,
    ) -> (Entity<PaddockWindow>, &mut VisualTestContext) {
        // A terminal's own threads tell of what came.
        cx.executor().allow_parking();
        cx.update(|cx| {
            cx.bind_keys(menu::bindings());
            cx.bind_keys(crate::text_input::bindings());
        });
        let config = Config {
            mascot_enabled: false,
            ..Config::default()
        };
        let options = Options {
            corral: home("corral").display().to_string(),
            ..crate::view::tests::shell_options()
        };
        let (root, cx) = cx.add_window_view(|window, cx| {
            PaddockWindow::new(
                &config,
                Theme::from_config(&config).unwrap(),
                options,
                NewShell {
                    program: "/bin/cat".into(),
                    cwd: "/".into(),
                    instance: String::new(),
                    ctl_problem: None,
                },
                store,
                window,
                cx,
            )
        });
        cx.simulate_resize(size(px(1200.0), px(800.0)));
        (root, cx)
    }

    /// Time goes on until `done`, which `what` says.
    fn until(
        cx: &mut VisualTestContext,
        what: &str,
        mut done: impl FnMut(&mut VisualTestContext) -> bool,
    ) {
        let began = Instant::now();
        while !done(cx) {
            assert!(began.elapsed() < Duration::from_secs(20), "never {what}");
            std::thread::sleep(Duration::from_millis(20));
            cx.executor().advance_clock(Duration::from_millis(100));
            cx.run_until_parked();
        }
    }

    fn settle(cx: &mut VisualTestContext, seconds: u32) {
        for _ in 0..seconds * 2 {
            cx.executor().advance_clock(Duration::from_millis(500));
            cx.run_until_parked();
        }
    }

    /// demo/main's pane, once corral has listed it.
    fn pane(root: &Entity<PaddockWindow>, cx: &mut VisualTestContext) -> PaneId {
        until(cx, "listed", |cx| {
            root.read_with(cx, |root, cx| {
                let agents = root.sidebar.read(cx).agents();
                agents.iter().any(|a| a.has_transcript() == Some(true))
            })
        });
        root.update_in(cx, |root, window, cx| {
            let metadata = root.sidebar.read(cx).metadata("demo/main");
            root.show_agent("demo/main", metadata, window, cx);
            root.workspace.active_pane()
        })
    }

    fn turn_to(root: &Entity<PaddockWindow>, chat: bool, cx: &mut VisualTestContext) {
        root.update_in(cx, |root, window, cx| {
            let pane = root.workspace.active_pane();
            root.show_chat(pane, chat, window, cx)
        });
        cx.run_until_parked();
    }

    fn there(cx: &mut VisualTestContext, what: &'static str) -> bool {
        cx.debug_bounds(what).is_some()
    }

    fn click(cx: &mut VisualTestContext, what: &'static str) {
        let at = cx.debug_bounds(what).expect(what).center();
        cx.simulate_click(at, Modifiers::default());
        cx.run_until_parked();
    }

    /// What the terminal shows and how far back it is scrolled.
    fn screen(
        root: &Entity<PaddockWindow>,
        pane: PaneId,
        cx: &mut VisualTestContext,
    ) -> Option<(usize, String)> {
        root.read_with(cx, |root, cx| {
            let screen = root.panes[&pane].read(cx).screen()?;
            let screen = screen.lock().unwrap();
            let grid = screen.term.grid();
            let text = grid.display_iter().map(|cell| cell.c).collect();
            Some((grid.display_offset(), text))
        })
    }

    #[gpui::test]
    fn the_terminal_goes_on_under_the_chat_and_hears_nothing_typed_there(
        cx: &mut gpui::TestAppContext,
    ) {
        if !at_home("the_terminal_goes_on_under_the_chat_and_hears_nothing_typed_there") {
            return;
        }
        let (root, cx) = open((Store::skip(None), None), cx);
        let pane = pane(&root, cx);
        assert!(!there(cx, "chat"), "a pane opens on its terminal");
        until(cx, "attached", |cx| {
            screen(&root, pane, cx).is_some_and(|(_, text)| text.contains("line 199"))
        });
        let back = cx.debug_bounds("chat-switch").expect("the switch");
        let view = root.read_with(cx, |root, _| root.panes[&pane].clone());
        cx.simulate_event(ScrollWheelEvent {
            position: back.origin + point(px(-200.0), px(300.0)),
            delta: ScrollDelta::Pixels(point(px(0.0), px(400.0))),
            modifiers: Modifiers::default(),
            touch_phase: TouchPhase::Moved,
        });
        let before = screen(&root, pane, cx).unwrap();
        assert!(before.0 > 0, "scrolled back");

        turn_to(&root, true, cx);
        until(cx, "read", |cx| there(cx, "chat-m59"));
        for keys in ["x", "enter", "ctrl-c", "escape", "up", "tab"] {
            cx.simulate_keystrokes(keys);
        }
        cx.simulate_input("not for the terminal");
        // The pane pressed, as a click brings the keyboard to it.
        cx.simulate_click(
            back.origin + point(px(-300.0), px(300.0)),
            Modifiers::default(),
        );
        cx.simulate_input("nor this");
        until(cx, "a while", {
            let began = Instant::now();
            move |_| began.elapsed() > Duration::from_millis(300)
        });
        assert_eq!(written("typed"), "");

        turn_to(&root, false, cx);
        assert!(!there(cx, "chat"));
        assert_eq!(screen(&root, pane, cx).unwrap(), before);
        root.read_with(cx, |root, _| assert!(root.panes[&pane] == view));
        assert_eq!(written("attached"), "attached\n");
        cx.simulate_input("ls");
        until(cx, "typed", |_| written("typed") == "ls");
    }

    #[gpui::test]
    fn reading_back_brings_what_was_before_without_moving_the_page(cx: &mut gpui::TestAppContext) {
        if !at_home("reading_back_brings_what_was_before_without_moving_the_page") {
            return;
        }
        let (root, cx) = open((Store::skip(None), None), cx);
        pane(&root, cx);
        turn_to(&root, true, cx);
        until(cx, "read", |cx| there(cx, "chat-m59"));
        // At its end, and no more read than was needed.
        assert!(!there(cx, "chat-latest"));
        assert!(!written("asked").contains("--before"));
        let log = cx.debug_bounds("chat-log").unwrap();
        let wheel = |up: f32, cx: &mut VisualTestContext| {
            cx.simulate_event(ScrollWheelEvent {
                position: log.center(),
                delta: ScrollDelta::Pixels(point(px(0.0), px(up))),
                modifiers: Modifiers::default(),
                touch_phase: TouchPhase::Moved,
            });
            cx.run_until_parked();
        };
        let mut before = None;
        for _ in 0..200 {
            // Where the first message is, last drawn before what was before it came.
            before = cx.debug_bounds("chat-m30").or(before);
            if there(cx, "chat-m29") || written("asked").contains("--before") {
                break;
            }
            wheel(60.0, cx);
        }
        assert!(written("asked").contains("--before B"), "asked for more");
        until(cx, "read back", |cx| {
            root.read_with(cx, |root, _| root.chats.views.len() == 1)
                && !written("asked").is_empty()
                && there(cx, "chat-m30")
        });
        let after = cx.debug_bounds("chat-m30").unwrap();
        assert!(there(cx, "chat-latest"), "not at the end");
        assert!(
            (after.top() - before.unwrap().top()).abs() < px(70.0),
            "{before:?} is at {after:?} now"
        );
        wheel(300.0, cx);
        assert!(there(cx, "chat-m29"), "what was before is over it");
        let count = written("asked").matches("--before").count();
        for _ in 0..40 {
            wheel(200.0, cx);
        }
        assert!(there(cx, "chat-m0"));
        assert_eq!(written("asked").matches("--before").count(), count);
        click(cx, "chat-latest");
        assert!(there(cx, "chat-m59") && !there(cx, "chat-latest"));
    }

    /// Read about every second while the agent works and once after, and not at all while the
    /// chat is not on show.
    #[gpui::test]
    fn a_chat_reads_only_while_it_is_on_show(cx: &mut gpui::TestAppContext) {
        if !at_home("a_chat_reads_only_while_it_is_on_show") {
            return;
        }
        let (root, cx) = open((Store::skip(None), None), cx);
        pane(&root, cx);
        let reads = || written("asked").matches("--after").count();
        settle(cx, 3);
        assert_eq!(written("asked"), "", "not while the terminal shows");
        turn_to(&root, true, cx);
        until(cx, "read", |cx| there(cx, "chat-m59"));
        let quiet = reads();
        settle(cx, 5);
        assert_eq!(reads(), quiet, "idle, nothing is new");
        std::fs::write(home("status"), status("working").to_string()).unwrap();
        until(cx, "working", |cx| there(cx, "chat-live"));
        let from = reads();
        settle(cx, 3);
        assert!(
            (2..=5).contains(&(reads() - from)),
            "{} in 3 s",
            reads() - from
        );
        std::fs::write(home("status"), status("idle").to_string()).unwrap();
        until(cx, "idle", |cx| !there(cx, "chat-live"));
        settle(cx, 2);
        let after = reads();
        settle(cx, 5);
        assert_eq!(reads(), after);
    }

    #[gpui::test]
    fn a_chat_behind_another_tab_does_not_read(cx: &mut gpui::TestAppContext) {
        if !at_home("a_chat_behind_another_tab_does_not_read") {
            return;
        }
        std::fs::write(home("status"), status("working").to_string()).unwrap();
        let (root, cx) = open((Store::skip(None), None), cx);
        pane(&root, cx);
        turn_to(&root, true, cx);
        until(cx, "working", |cx| there(cx, "chat-live"));
        cx.simulate_keystrokes("cmd-n");
        settle(cx, 1);
        assert!(!there(cx, "chat"));
        let hidden = written("asked");
        settle(cx, 3);
        assert_eq!(written("asked"), hidden);
    }

    /// What was opened of a step is read again when corral gives the step again, and only then.
    #[gpui::test]
    fn an_opened_step_is_read_again_when_it_changes(cx: &mut gpui::TestAppContext) {
        if !at_home("an_opened_step_is_read_again_when_it_changes") {
            return;
        }
        let step = json!({"id": "c1", "kind": "tool", "at": 1001.0, "tool": "Bash", "action": "run",
            "target": "cargo test", "truncated": false, "status": "ok", "seconds": 3.0,
            "added": null, "removed": null});
        let mut last = part(0..1, None);
        last["items"].as_array_mut().unwrap().push(step.clone());
        std::fs::write(home("last"), last.to_string()).unwrap();
        // No output, as of a picture that was read.
        let item = json!({"ok": true, "item": step, "detail": {"output": null, "changes": null,
            "text": null, "input": {"text": "{\"command\":\"cargo test\"}", "truncated": false}}});
        std::fs::write(home("item"), item.to_string()).unwrap();
        let (root, cx) = open((Store::skip(None), None), cx);
        pane(&root, cx);
        turn_to(&root, true, cx);
        let reads = || written("asked").matches("--item c1").count();
        until(cx, "read", |cx| there(cx, "chat-steps"));
        click(cx, "chat-steps");
        click(cx, "chat-step-c1");
        until(cx, "opened", |_| reads() == 1);
        settle(cx, 2);
        assert!(there(cx, "chat-inside-c1"));
        assert_eq!(reads(), 1);
        let mut after = part(0..0, None);
        after["items"].as_array_mut().unwrap().push(step);
        std::fs::write(home("after"), after.to_string()).unwrap();
        std::fs::write(home("status"), status("working").to_string()).unwrap();
        until(cx, "read again", |_| reads() > 1);
        // Closed, there is nothing to read again.
        click(cx, "chat-step-c1");
        settle(cx, 1);
        let closed = reads();
        settle(cx, 1);
        assert_eq!(reads(), closed);
    }

    #[gpui::test]
    fn an_agents_choice_comes_back_with_the_layout(cx: &mut gpui::TestAppContext) {
        if !at_home("an_agents_choice_comes_back_with_the_layout") {
            return;
        }
        let file = || Store::open(Some(home("layout.json")));
        let (root, vcx) = open(file(), cx);
        pane(&root, vcx);
        turn_to(&root, true, vcx);
        let (root, cx) = open(file(), cx);
        until(cx, "read", |cx| there(cx, "chat-m59"));
        assert!(root.read_with(cx, |root, _| root.workspace.active_agent().is_some()));
        // A shell beside it has no switch.
        cx.simulate_keystrokes("cmd-n");
        cx.run_until_parked();
        assert!(!there(cx, "chat-switch") && !there(cx, "chat"));
    }

    fn user(id: &str, text: &str) -> Value {
        json!({"id": id, "kind": "user", "at": now(), "text": text, "truncated": false,
            "images": 0})
    }

    /// The chat of demo/main, idle, with the keyboard in its box.
    fn chatting(cx: &mut gpui::TestAppContext) -> (Entity<PaddockWindow>, &mut VisualTestContext) {
        let (root, cx) = open((Store::skip(None), None), cx);
        pane(&root, cx);
        turn_to(&root, true, cx);
        until(cx, "read", |cx| there(cx, "chat-m59"));
        until(cx, "the box", |cx| there(cx, "chat-input"));
        (root, cx)
    }

    #[gpui::test]
    fn a_message_goes_to_the_agent_and_shows_once(cx: &mut gpui::TestAppContext) {
        if !at_home("a_message_goes_to_the_agent_and_shows_once") {
            return;
        }
        let (root, cx) = chatting(cx);
        // A command is for the terminal, and nothing blank goes.
        cx.simulate_input("/clear");
        cx.simulate_keystrokes("enter");
        assert!(there(cx, "chat-command-note"));
        cx.simulate_keystrokes("cmd-a backspace enter");
        // What was typed stays with its agent, whatever is on show.
        cx.simulate_input("Look at");
        turn_to(&root, false, cx);
        turn_to(&root, true, cx);
        cx.simulate_keystrokes("shift-enter");
        cx.simulate_input("the docs");
        assert_eq!(written("told"), "");
        cx.simulate_keystrokes("enter");
        assert!(there(cx, "chat-sent-0"), "shown at once");
        until(cx, "sent", |_| !written("told").is_empty());
        assert_eq!(written("told"), "send demo/main Look at\nthe docs\n");
        let mut after = part(0..0, None);
        after["items"] = json!([user("n1", "Look at\nthe docs")]);
        std::fs::write(home("after"), after.to_string()).unwrap();
        std::fs::write(home("status"), status("working").to_string()).unwrap();
        until(cx, "in the conversation", |cx| there(cx, "chat-n1"));
        assert!(!there(cx, "chat-sent-0"), "and not twice");
        // At work, it is added to its turn.
        cx.simulate_input("And the tests");
        cx.simulate_keystrokes("enter");
        until(cx, "added", |_| {
            written("told").ends_with("send demo/main And the tests --steer\n")
        });
        assert_eq!(written("typed"), "");
    }

    /// Someone typed in the terminal: it waits, goes by itself when the time is over, never
    /// forced, and not at all once cancelled.
    #[gpui::test]
    fn a_message_waits_while_someone_types_in_the_terminal(cx: &mut gpui::TestAppContext) {
        if !at_home("a_message_waits_while_someone_types_in_the_terminal") {
            return;
        }
        let refuse = r#"{"ok":false,"error":"human_active","message":"typing"}"#;
        std::fs::write(home("refuse"), refuse).unwrap();
        let (root, cx) = chatting(cx);
        cx.simulate_input("Go on");
        cx.simulate_keystrokes("enter");
        until(cx, "held", |cx| there(cx, "chat-wait"));
        assert!(!there(cx, "chat-sent-0"));
        let box_says = |root: &Entity<PaddockWindow>, cx: &mut VisualTestContext| {
            root.read_with(cx, |root, cx| {
                let chat = root.chat_in(root.workspace.active_pane()).unwrap();
                chat.read(cx).draft(cx)
            })
        };
        assert_eq!(box_says(&root, cx), "Go on");
        settle(cx, 5);
        cx.simulate_keystrokes("escape");
        assert!(!there(cx, "chat-wait"));
        settle(cx, 40);
        assert_eq!(written("told"), "send demo/main Go on\n", "cancelled");
        assert_eq!(box_says(&root, cx), "Go on");
        cx.simulate_keystrokes("enter");
        until(cx, "held again", |cx| there(cx, "chat-wait"));
        std::fs::remove_file(home("refuse")).unwrap();
        settle(cx, 20);
        assert_eq!(written("told").lines().count(), 2, "not before its time");
        // By the clock, however rarely it looks: the machine may have slept.
        cx.executor().advance_clock(Duration::from_secs(12));
        settle(cx, 1);
        assert_eq!(written("told").lines().count(), 3, "sent");
        assert_eq!(written("told"), "send demo/main Go on\n".repeat(3));
        assert_eq!(box_says(&root, cx), "");
        assert!(!there(cx, "chat-wait"));
    }

    /// Turned to its terminal while a message was on its way, nothing goes there by itself later:
    /// the person may be typing there.
    #[gpui::test]
    fn nothing_waits_to_go_once_its_terminal_is_on_show(cx: &mut gpui::TestAppContext) {
        if !at_home("nothing_waits_to_go_once_its_terminal_is_on_show") {
            return;
        }
        let refuse = r#"{"ok":false,"error":"human_active","message":"typing"}"#;
        std::fs::write(home("refuse"), refuse).unwrap();
        let (root, cx) = chatting(cx);
        cx.simulate_input("Go on");
        // Turned before the send, in the background, has run.
        cx.update(|window, cx| {
            window.dispatch_keystroke(gpui::Keystroke::parse("enter").unwrap(), cx);
        });
        root.update_in(cx, |root, window, cx| {
            assert!(!root.inbox.sending.is_empty(), "on its way");
            let pane = root.workspace.active_pane();
            root.show_chat(pane, false, window, cx);
        });
        until(cx, "refused", |_| !written("told").is_empty());
        settle(cx, 40);
        assert_eq!(written("told"), "send demo/main Go on\n");
        turn_to(&root, true, cx);
        assert!(there(cx, "chat-refused") && !there(cx, "chat-wait"));
    }

    /// The marks at the right open the list of messages; a click on them does not close it, one
    /// anywhere else does.
    #[gpui::test]
    fn a_click_on_the_marks_leaves_their_list_open(cx: &mut gpui::TestAppContext) {
        if !at_home("a_click_on_the_marks_leaves_their_list_open") {
            return;
        }
        let (_root, cx) = chatting(cx);
        let marks = cx.debug_bounds("chat-marks").unwrap().center();
        cx.simulate_mouse_move(marks, None, Modifiers::default());
        assert!(there(cx, "chat-jump-list"));
        click(cx, "chat-marks");
        assert!(there(cx, "chat-jump-list"));
        click(cx, "chat-m59");
        assert!(!there(cx, "chat-jump-list"));
    }

    /// From the marks the pointer goes into the list, which stays for it: a message there is
    /// clicked to go to it. Off both, the list goes.
    #[gpui::test]
    fn the_list_of_the_marks_stays_for_the_pointer(cx: &mut gpui::TestAppContext) {
        if !at_home("the_list_of_the_marks_stays_for_the_pointer") {
            return;
        }
        let (_root, cx) = chatting(cx);
        let over = |cx: &mut gpui::VisualTestContext, name: &'static str| {
            let at = cx.debug_bounds(name).unwrap().center();
            cx.simulate_mouse_move(at, None, Modifiers::default());
            at
        };
        over(cx, "chat-marks");
        assert!(there(cx, "chat-jump-list"));
        over(cx, "chat-jump-list");
        assert!(there(cx, "chat-jump-list"));
        over(cx, "chat-marks");
        assert!(there(cx, "chat-jump-list"));
        assert!(!there(cx, "chat-m44"));
        over(cx, "chat-to-m44");
        click(cx, "chat-to-m44");
        until(cx, "gone to", |cx| there(cx, "chat-m44"));
        let left = cx.debug_bounds("chat").unwrap().origin;
        cx.simulate_mouse_move(
            left + point(px(20.0), px(200.0)),
            None,
            Modifiers::default(),
        );
        assert!(!there(cx, "chat-jump-list"));
    }

    /// What corral sent and cannot tell of starts no turn as far as anyone knows: the Inbox says
    /// so, and the next reply can go (P5-239).
    #[gpui::test]
    fn a_reply_corral_cannot_confirm_leaves_the_inbox_box_open(cx: &mut gpui::TestAppContext) {
        if !at_home("a_reply_corral_cannot_confirm_leaves_the_inbox_box_open") {
            return;
        }
        let mut status = status("idle");
        status["supports"]["steer"] = json!(false);
        status["labels"] = json!({"role": "controller"});
        std::fs::write(home("status"), status.to_string()).unwrap();
        let answer = |confirmed: bool| {
            let answer = json!({"ok": true, "confirmed": confirmed, "message": "not known"});
            std::fs::write(home("answer"), answer.to_string()).unwrap();
        };
        answer(false);
        let (root, cx) = open((Store::skip(None), None), cx);
        pane(&root, cx);
        cx.simulate_keystrokes("cmd-shift-a");
        root.update_in(cx, |root, window, cx| {
            root.select_in_inbox("demo/main", window, cx)
        });
        cx.run_until_parked();
        let sent = |cx: &mut VisualTestContext| root.read_with(cx, |root, _| root.inbox.sent.len());
        let told = || written("told").lines().count();
        cx.simulate_input("!ls");
        cx.simulate_keystrokes("enter");
        until(cx, "told", |_| told() == 1);
        settle(cx, 2);
        assert_eq!(sent(cx), 0, "nothing is waited for");
        assert!(there(cx, "inbox-note"), "it says so");
        assert_eq!(told(), 1, "not sent again by itself");
        // The box is empty and still takes the next one, which corral knows of.
        answer(true);
        cx.simulate_input("Go on");
        assert!(!there(cx, "inbox-note"));
        cx.simulate_keystrokes("enter");
        until(cx, "told again", |_| told() == 2);
        settle(cx, 1);
        assert_eq!(
            written("told"),
            "send demo/main !ls\nsend demo/main Go on\n"
        );
        assert_eq!(sent(cx), 1);
        assert!(!there(cx, "inbox-note"));
    }

    /// ⌘C takes what was selected last, in the conversation or in the box.
    #[gpui::test]
    fn copying_takes_what_was_selected_last(cx: &mut gpui::TestAppContext) {
        if !at_home("copying_takes_what_was_selected_last") {
            return;
        }
        let (_root, cx) = chatting(cx);
        cx.simulate_input("typed here");
        let copied = |cx: &mut VisualTestContext| {
            cx.simulate_keystrokes("cmd-c");
            cx.read_from_clipboard().and_then(|item| item.text())
        };
        clicks("chat-m59", 2, cx);
        let said = copied(cx).expect("a word of the conversation");
        assert!(!said.is_empty() && said != "typed here");
        cx.simulate_keystrokes("cmd-a");
        assert_eq!(copied(cx).as_deref(), Some("typed here"));
        clicks("chat-m59", 2, cx);
        assert_eq!(copied(cx), Some(said));
    }

    /// Clicks `times` in a row on the last line of the message `what`.
    fn clicks(what: &'static str, times: usize, cx: &mut VisualTestContext) {
        let said = cx.debug_bounds(what).expect(what);
        let at = gpui::point(said.left() + gpui::px(50.0), said.bottom() - gpui::px(8.0));
        for click_count in 1..=times {
            let (button, modifiers) = (gpui::MouseButton::Left, Default::default());
            cx.simulate_event(gpui::MouseDownEvent {
                button,
                position: at,
                modifiers,
                click_count,
                first_mouse: false,
            });
            cx.simulate_mouse_up(at, button, modifiers);
        }
    }

    /// What was said has the lines it was written in, drawn and copied, without the blank ones
    /// around it; and thinking alone has nothing to open.
    #[gpui::test]
    fn what_was_said_keeps_its_lines(cx: &mut gpui::TestAppContext) {
        if !at_home("what_was_said_keeps_its_lines") {
            return;
        }
        conversation(json!([
            user("u1", "First\n\n    then"),
            said("a1", "one two"),
            user("u2", "\n\n\nFirst\n\n    then\n\n"),
            json!({"id": "t1", "kind": "thinking", "at": now(), "seconds": 12.0}),
            said("m59", "one\ntwo\n**three** four"),
        ]));
        let (_root, cx) = chatting(cx);
        let copied = |what: &'static str, cx: &mut VisualTestContext| {
            clicks(what, 3, cx);
            cx.simulate_keystrokes("cmd-c");
            cx.read_from_clipboard().and_then(|item| item.text())
        };
        let tall = |what: &'static str, cx: &mut VisualTestContext| {
            cx.debug_bounds(what).expect(what).size.height
        };
        assert_eq!(copied("chat-u2", cx).as_deref(), Some("First\n\n    then"));
        assert_eq!(tall("chat-u2", cx), tall("chat-u1", cx));
        assert_eq!(
            copied("chat-m59", cx).as_deref(),
            Some("one\ntwo\nthree four")
        );
        assert!(tall("chat-m59", cx) > tall("chat-a1", cx));
        let before = cx.debug_bounds("chat-m59");
        click(cx, "chat-steps");
        assert_eq!(cx.debug_bounds("chat-m59"), before, "it does not open");
    }

    #[gpui::test]
    fn esc_in_the_box_stops_the_agent_once(cx: &mut gpui::TestAppContext) {
        if !at_home("esc_in_the_box_stops_the_agent_once") {
            return;
        }
        let (root, cx) = chatting(cx);
        cx.simulate_keystrokes("escape");
        assert!(!there(cx, "chat-stop"), "idle, there is nothing to stop");
        std::fs::write(home("status"), status("working").to_string()).unwrap();
        until(cx, "working", |cx| there(cx, "chat-stop"));
        assert_eq!(written("told"), "");
        // Picking a word in the input method, the key is its own.
        let mark = |marked: &str, cx: &mut VisualTestContext| {
            root.update_in(cx, |root, window, cx| {
                let chat = root.chat_in(root.workspace.active_pane()).unwrap();
                let input = chat.read(cx).input().clone();
                input.update(cx, |input, cx| {
                    use gpui::EntityInputHandler as _;
                    input.replace_and_mark_text_in_range(None, marked, None, window, cx)
                });
            });
        };
        mark("ni", cx);
        cx.simulate_keystrokes("escape enter");
        assert_eq!(written("told"), "");
        mark("", cx);
        cx.simulate_keystrokes("escape");
        cx.simulate_keystrokes("escape");
        until(cx, "stopped", |_| !written("told").is_empty());
        settle(cx, 1);
        assert_eq!(written("told"), "keys demo/main esc\n");
    }

    /// While it waits its box is shut and what it asks is there to read; and a message written
    /// into its input box and not submitted has to be looked at in its terminal.
    #[gpui::test]
    fn a_waiting_agent_is_answered_in_its_terminal(cx: &mut gpui::TestAppContext) {
        if !at_home("a_waiting_agent_is_answered_in_its_terminal") {
            return;
        }
        let (root, cx) = chatting(cx);
        let unsent = r#"{"ok":false,"error":"draft_not_submitted","message":"left in the box"}"#;
        std::fs::write(home("refuse"), unsent).unwrap();
        cx.simulate_input("Hello");
        cx.simulate_keystrokes("enter");
        until(cx, "left there", |cx| there(cx, "chat-unsent"));
        assert!(!there(cx, "chat-input") && !there(cx, "chat-sent-0"));
        std::fs::remove_file(home("refuse")).unwrap();
        click(cx, "chat-terminal");
        turn_to(&root, true, cx);
        assert!(there(cx, "chat-input"), "looked at");
        let mut blocked = status("blocked");
        blocked["command"] = json!({"text": "git push", "truncated": false});
        std::fs::write(home("status"), blocked.to_string()).unwrap();
        until(cx, "asking", |cx| there(cx, "chat-asked"));
        assert!(!there(cx, "chat-input"));
        for keys in ["1", "y", "enter", "escape"] {
            cx.simulate_keystrokes(keys);
        }
        settle(cx, 1);
        assert_eq!(written("told"), "send demo/main Hello\n");
        assert_eq!(written("typed"), "");
        click(cx, "chat-terminal");
        assert!(!there(cx, "chat"));
    }

    /// Its agent gone, a pane closes under its chat, and the keyboard goes to what takes its place.
    #[gpui::test]
    fn an_agent_that_ends_gives_the_keyboard_back(cx: &mut gpui::TestAppContext) {
        if !at_home("an_agent_that_ends_gives_the_keyboard_back") {
            return;
        }
        let (root, cx) = open((Store::skip(None), None), cx);
        pane(&root, cx);
        turn_to(&root, true, cx);
        until(cx, "read", |cx| there(cx, "chat-m59"));
        // Its first attach is over before it is taken for ended.
        until(cx, "attached", |_| written("attached") == "attached\n");
        std::fs::write(home("ls"), r#"{"ok":true,"agents":[]}"#).unwrap();
        until(cx, "closed", |cx| !there(cx, "chat"));
        root.update_in(cx, |root, window, cx| {
            let pane = root.workspace.active_pane();
            assert!(root.pane_focused(pane, window, cx));
        });
    }

    /// An agent corral cannot read says so and leads to its terminal, whatever its kind.
    #[gpui::test]
    fn an_agent_without_a_transcript_leads_to_its_terminal(cx: &mut gpui::TestAppContext) {
        if !at_home("an_agent_without_a_transcript_leads_to_its_terminal") {
            return;
        }
        let (root, cx) = open((Store::skip(None), None), cx);
        pane(&root, cx);
        let mut without = status("idle");
        without["supports"] = json!({"transcript": false});
        std::fs::write(home("status"), without.to_string()).unwrap();
        turn_to(&root, true, cx);
        until(cx, "unsupported", |cx| there(cx, "chat-none"));
        click(cx, "chat-terminal");
        assert!(!there(cx, "chat"));
    }

    fn said(id: &str, text: &str) -> Value {
        json!({"id": id, "kind": "assistant", "at": now(), "text": text, "truncated": false})
    }

    fn ran(id: &str) -> Value {
        json!({"id": id, "kind": "tool", "at": now(), "tool": "Bash", "action": "run",
            "target": "cargo test", "truncated": false, "status": "ok", "seconds": 3.0,
            "added": null, "removed": null})
    }

    /// The conversation has `items` alone; the last of them has to be `m59`.
    fn conversation(items: Value) {
        let mut last = part(0..0, None);
        last["items"] = items;
        std::fs::write(home("last"), last.to_string()).unwrap();
    }

    /// Something long the user said is cut to a few lines until it is opened, and copied whole
    /// either way; what has eight lines is not.
    #[gpui::test]
    fn a_long_message_is_cut_short_until_it_is_opened(cx: &mut gpui::TestAppContext) {
        if !at_home("a_long_message_is_cut_short_until_it_is_opened") {
            return;
        }
        let lines = |count: usize| -> String {
            let lines = (1..=count).map(|n| format!("line {n} of what was pasted"));
            lines.collect::<Vec<_>>().join("\n")
        };
        conversation(json!([
            user("u1", &lines(8)),
            user("u2", &lines(23)),
            said("m59", "Done.")
        ]));
        let (_root, cx) = chatting(cx);
        let tall = |what: &'static str, cx: &mut VisualTestContext| {
            cx.debug_bounds(what).expect(what).size.height
        };
        assert!(!there(cx, "chat-more-u1"), "eight lines are shown");
        assert!(there(cx, "chat-more-u2"));
        let cut = tall("chat-u2", cx);
        assert!(cut < tall("chat-u1", cx), "{cut:?}");
        clicks("chat-u2", 3, cx);
        cx.simulate_keystrokes("cmd-c");
        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied, Some(lines(23)));
        click(cx, "chat-more-u2");
        assert!(tall("chat-u2", cx) > cut * 3.0);
        click(cx, "chat-latest");
        click(cx, "chat-more-u2");
        assert_eq!(tall("chat-u2", cx), cut);
    }

    /// A word in the line of a turn's steps is neither on show nor copied, until it is found: the
    /// line opens.
    #[gpui::test]
    fn a_word_that_is_folded_away_comes_out_when_it_is_found(cx: &mut gpui::TestAppContext) {
        if !at_home("a_word_that_is_folded_away_comes_out_when_it_is_found") {
            return;
        }
        conversation(json!([
            user("u1", "Look into it"),
            said("a1", "See where the needle is."),
            ran("c1"),
            said("m59", "Done with it."),
        ]));
        let (_root, cx) = chatting(cx);
        assert!(!there(cx, "chat-a1") && there(cx, "chat-steps"));
        // From one end to the other.
        let from = cx.debug_bounds("chat-u1").unwrap();
        let to = cx.debug_bounds("chat-m59").unwrap();
        let (button, none) = (gpui::MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_down(from.origin, button, none);
        cx.simulate_mouse_move(to.bottom_right(), Some(button), none);
        cx.simulate_mouse_up(to.bottom_right(), button, none);
        cx.simulate_keystrokes("cmd-c");
        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.as_deref(), Some("Look into it\n\nDone with it."));
        cx.simulate_keystrokes("cmd-f");
        cx.simulate_input("needle");
        assert!(!there(cx, "chat-a1"));
        cx.simulate_keystrokes("enter");
        assert!(there(cx, "chat-a1") && there(cx, "chat-step-c1"));
    }

    /// The width is dragged at either side, kept with the layout, and given back by a double
    /// click; in a pane without the room for it the chat is as wide as goes, and it stays set.
    #[gpui::test]
    fn the_width_that_was_dragged_stays(cx: &mut gpui::TestAppContext) {
        if !at_home("the_width_that_was_dragged_stays") {
            return;
        }
        let file = || Store::open(Some(home("layout.json")));
        let kept = || -> Value {
            let file: Value = serde_json::from_str(&written("layout.json")).unwrap();
            file["chat_width"].clone()
        };
        let wide = |cx: &mut VisualTestContext| {
            f32::from(cx.debug_bounds("chat-m59").expect("read").size.width)
        };
        let (root, vcx) = open(file(), cx);
        vcx.simulate_resize(size(px(1600.0), px(800.0)));
        pane(&root, vcx);
        turn_to(&root, true, vcx);
        until(vcx, "read", |cx| there(cx, "chat-m59"));
        assert_eq!(wide(vcx), 720.0);
        assert_eq!(kept(), Value::Null);
        let (button, none) = (gpui::MouseButton::Left, Modifiers::default());
        let drag = |side: &'static str, by: f32, cx: &mut VisualTestContext| {
            let from = cx.debug_bounds(side).expect(side).center();
            cx.simulate_mouse_down(from, button, none);
            for part in [0.5, 1.0] {
                let to = from + point(px(by * part), px(0.0));
                cx.simulate_mouse_move(to, Some(button), none);
            }
            cx.simulate_mouse_up(from + point(px(by), px(0.0)), button, none);
            cx.run_until_parked();
        };
        drag("chat-grip-right", 70.0, vcx);
        assert_eq!(wide(vcx), 860.0, "as much at the other side");
        assert_eq!(kept(), json!(860.0));
        drag("chat-grip-left", 400.0, vcx);
        assert_eq!(wide(vcx), 480.0, "no less");
        drag("chat-grip-left", -190.0, vcx);
        assert_eq!(kept(), json!(860.0));
        // Pressed and let go, it stays; so it does in a pane too small for it.
        drag("chat-grip-left", 0.0, vcx);
        vcx.simulate_resize(size(px(1000.0), px(800.0)));
        vcx.run_until_parked();
        let pane = f32::from(vcx.debug_bounds("chat").unwrap().size.width);
        assert_eq!(wide(vcx), pane - 96.0);
        assert_eq!(kept(), json!(860.0));

        let (_root, cx) = open(file(), cx);
        cx.simulate_resize(size(px(1600.0), px(800.0)));
        until(cx, "read", |cx| there(cx, "chat-m59"));
        assert_eq!(wide(cx), 860.0);
        let at = cx.debug_bounds("chat-grip-right").unwrap().center();
        for click_count in 1..=2 {
            cx.simulate_event(gpui::MouseDownEvent {
                button,
                position: at,
                modifiers: none,
                click_count,
                first_mouse: false,
            });
            cx.simulate_mouse_up(at, button, none);
        }
        assert_eq!(wide(cx), 720.0);
        assert_eq!(kept(), Value::Null);
    }
}
