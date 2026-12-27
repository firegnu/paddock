//! The chats in the window (DESIGN §13 P5-230): which agents' panes show their chat rather than
//! their terminal, the switch in a pane's header, and what each chat is told. A pane's terminal
//! goes on under its chat as it does in a tab that is not on show: attached, only not drawn.
use super::*;
use crate::{
    chat_view::{self, ChatEvent, ChatView, Facts},
    corral::Client,
};
use std::collections::BTreeSet;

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
    /// Tells the chats how things stand, once there has been one.
    beat: Option<Task<()>>,
}

impl Chats {
    /// As the layout kept them.
    pub(super) fn of(saved: Option<&Layout>) -> Self {
        Chats {
            chosen: saved.map(|saved| saved.chats.clone()).unwrap_or_default(),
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

    /// What has the keyboard in `pane`: its chat while it shows it, so that nothing typed there
    /// reaches the terminal under it, else its terminal.
    pub(super) fn pane_focus(&self, pane: PaneId, cx: &gpui::App) -> Option<FocusHandle> {
        match self.chat_in(pane) {
            Some(chat) => Some(chat.read(cx).focus_handle(cx)),
            None => Some(self.panes.get(&pane)?.read(cx).focus_handle(cx)),
        }
    }

    /// Whether the keyboard is in `pane`, in its terminal or in its chat.
    pub(super) fn pane_focused(&self, pane: PaneId, window: &Window, cx: &gpui::App) -> bool {
        let chat = self.chat_in(pane);
        chat.is_some_and(|chat| chat.read(cx).focused(window, cx))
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
            false => self.chats.chosen.remove(&who),
        };
        if !changed {
            return;
        }
        self.fill_chats(window, cx);
        self.workspace.focus(pane);
        self.focus_active(window, cx);
        cx.notify();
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
            let name = who.1.clone();
            let chat = cx.new(|cx| ChatView::new(name, client, theme, mono, cx));
            let of = who.clone();
            cx.subscribe_in(
                &chat,
                window,
                move |this, _, event: &ChatEvent, window, cx| match event {
                    ChatEvent::Terminal => this.show_terminal_of(&of, window, cx),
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
        let seen = native_window(window)
            .is_none_or(|native| native.isVisible() && !native.isMiniaturized());
        if !seen || windows::hidden(cx) || self.popup == Some(Popup::Overview) {
            return Vec::new();
        }
        let panes = match self.workspace.zoomed() {
            Some(pane) => vec![pane],
            None => self.workspace.tab().panes(),
        };
        let agents = panes.into_iter().filter_map(|pane| self.chat_who(pane));
        agents
            .filter(|who| self.chats.chosen.contains(who))
            .collect()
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

    fn chat_facts(&self, who: &Who, shown: bool, cx: &gpui::App) -> Facts {
        let seat = self.machine_seat(who.0.as_deref()).unwrap_or(0);
        let link = self.machines.link(seat);
        let panel = self.parts(seat).0.read(cx).panel();
        let agent = panel.agents.iter().find(|agent| agent.name == who.1);
        Facts {
            kind: agent.and_then(|agent| agent.kind.clone()),
            cwd: agent.and_then(|agent| agent.cwd.clone()),
            home: match link {
                Some(link) => link.snapshot().home,
                None => std::env::var("HOME").ok(),
            },
            status: agent.map(|agent| self.inbox_status(who, panel, agent)),
            reads: agent.and_then(Agent::has_transcript),
            turn: agent
                .map(|agent| {
                    let (instance, state) = (agent.instance.clone(), agent.state.clone());
                    (instance, state, agent.state_started, agent.turn_started)
                })
                .unwrap_or_default(),
            away: link.filter(|link| !link.online()).map(|link| link.label()),
            shown,
        }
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
}
