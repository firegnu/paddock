//! What the head lead of a split swarm asks (DESIGN §13 P5-279b), as the mockup
//! `docs/设计稿/P5-279-swarm分组/swarm.html` has it: over the box where something is said, each
//! question with a box of its own for the answer. The page of the whole swarm and its leads' show
//! the same one, so half an answer is there on both.
use super::{
    colors,
    draw::{button, chief},
};
use crate::{
    chat_view::{self, Ink},
    fonts::UiFont,
    swarm::Swarm,
    swarm_groups::Question,
    text_input::{Changed, TextInput},
    theme::Theme,
};
use gpui::{
    ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle, Focusable as _, FontWeight,
    MouseButton, Render, ScrollHandle, Subscription, Window, div, prelude::*, px,
};
use std::{collections::BTreeMap, rc::Rc};

/// A line of an answer, and the most of them; the question's own.
const LINE: f32 = 21.0;
const LINES: f32 = 5.0;
const SAID: f32 = 14.0;
const SMALL: f32 = 12.5;

/// What is typed for the question of this number, on its way to ranch.
pub struct Answer(pub usize, pub String);

/// The answer to one question.
struct Entry {
    question: Question,
    /// It can still be given.
    open: bool,
    input: Entity<TextInput>,
    typed: ScrollHandle,
    /// What is on its way; it stays in the box until ranch took it.
    sending: Option<String>,
    refused: Option<String>,
    /// Ranch took it, whatever was read before that.
    taken: bool,
    _typing: Subscription,
}

pub struct AskedView {
    theme: Rc<Theme>,
    entries: BTreeMap<usize, Entry>,
    now: f64,
    /// They are asked by the lead of one that writes, and nothing waits for the answers (P5-274b).
    builds: bool,
    /// The question whose box the page's keyboard is in, kept while it is out of the page.
    held: Option<usize>,
    /// The box that went last, for the page to take the keyboard from it.
    gone: Option<FocusHandle>,
}

impl EventEmitter<Answer> for AskedView {}

impl AskedView {
    pub fn new(theme: Rc<Theme>) -> Self {
        AskedView {
            theme,
            entries: BTreeMap::new(),
            now: 0.0,
            builds: false,
            held: None,
            gone: None,
        }
    }

    pub fn restyle(&mut self, theme: Rc<Theme>, cx: &mut Context<Self>) {
        self.theme = theme;
        let colors = colors(&self.theme);
        for entry in self.entries.values() {
            entry
                .input
                .update(cx, |field, cx| field.set_colors(colors, cx));
        }
        cx.notify();
    }

    /// How its questions stand. One that takes no answer any more goes, unless something is typed
    /// for it.
    pub fn tell(&mut self, swarm: &Swarm, now: f64, cx: &mut Context<Self>) {
        (self.now, self.builds) = (now, swarm.builds());
        let open: Vec<usize> = swarm.open_questions().iter().map(|one| one.n).collect();
        for question in swarm.questions.iter().flatten() {
            let (n, open) = (question.n, open.contains(&question.n));
            if open && !self.entries.contains_key(&n) {
                let entry = self.entry(question.clone(), cx);
                self.entries.insert(n, entry);
            }
            if let Some(entry) = self.entries.get_mut(&n) {
                entry.question = question.clone();
                entry.open = open;
            }
        }
        self.drop_done(cx);
        cx.notify();
    }

    fn entry(&self, question: Question, cx: &mut Context<Self>) -> Entry {
        let colors = colors(&self.theme);
        let input = cx.new(|cx| {
            TextInput::new("", "Your answer", colors, cx)
                .wrapping(true)
                .sending()
        });
        let n = question.n;
        let typing = cx.subscribe(&input, move |this, input, _: &Changed, cx| {
            if let Some(entry) = this.entries.get_mut(&n) {
                if input.read(cx).at_end() {
                    entry.typed.scroll_to_bottom();
                }
                entry.refused = None;
            }
            cx.notify();
        });
        Entry {
            question,
            open: true,
            input,
            typed: ScrollHandle::new(),
            sending: None,
            refused: None,
            taken: false,
            _typing: typing,
        }
    }

    fn drop_done(&mut self, cx: &mut Context<Self>) {
        let done = |entry: &Entry| {
            let blank = entry.input.read(cx).text().trim().is_empty();
            blank && entry.sending.is_none() && !entry.open
        };
        let done: Vec<usize> = (self.entries.iter())
            .filter(|(_, entry)| done(entry))
            .map(|(n, _)| *n)
            .collect();
        for n in done {
            let entry = self.entries.remove(&n);
            self.gone = entry.map(|entry| entry.input.read(cx).focus_handle(cx));
        }
    }

    /// What became of the answer to `n`: taken, its question is done with; else it is still there,
    /// with the reason.
    pub fn answered(&mut self, n: usize, result: Result<(), String>, cx: &mut Context<Self>) {
        let Some(entry) = self.entries.get_mut(&n) else {
            return;
        };
        let Some(sent) = entry.sending.take() else {
            return;
        };
        match result {
            Ok(()) => {
                entry.taken = true;
                let now = entry.input.read(cx).text().to_owned();
                if let Some(since) = now.strip_prefix(&sent) {
                    let since = since.trim_start().to_owned();
                    entry
                        .input
                        .update(cx, |input, cx| input.set_text(since, cx));
                }
                if entry.input.read(cx).text().is_empty() {
                    self.gone = Some(entry.input.read(cx).focus_handle(cx));
                }
            }
            Err(why) => entry.refused = Some(why),
        }
        cx.notify();
    }

    /// Those to show, the one waited for first: what ranch took leaves with its words.
    fn shown(&self, cx: &gpui::App) -> Vec<&Entry> {
        let mut shown: Vec<&Entry> = (self.entries.values())
            .filter(|entry| !entry.taken || !entry.input.read(cx).text().trim().is_empty())
            .collect();
        shown.sort_by_key(|entry| !(entry.takes() && entry.question.waits()));
        shown
    }

    pub fn is_empty(&self, cx: &gpui::App) -> bool {
        self.shown(cx).is_empty()
    }

    /// Where the question `n` is answered.
    #[cfg(test)]
    pub fn input(&self, n: usize) -> Option<&Entity<TextInput>> {
        self.entries.get(&n).map(|entry| &entry.input)
    }

    /// Where the one that waits for the user is.
    pub fn first(&self, cx: &gpui::App) -> Option<FocusHandle> {
        let mut shown = self.shown(cx).into_iter();
        let first =
            shown.find(|one| one.takes() && one.question.waits() && one.question.to.is_none())?;
        Some(first.input.read(cx).focus_handle(cx))
    }

    /// Whether the keyboard is in one of its boxes.
    pub fn focused(&self, window: &Window, cx: &gpui::App) -> bool {
        self.focused_in(window, cx).is_some()
    }

    fn focused_in(&self, window: &Window, cx: &gpui::App) -> Option<usize> {
        let mut entries = self.entries.iter();
        let found =
            entries.find(|(_, entry)| entry.input.read(cx).focus_handle(cx).is_focused(window))?;
        Some(*found.0)
    }

    /// Takes down which box has the keyboard; `elsewhere`: it is in another place of the page.
    pub fn hold(&mut self, elsewhere: bool, window: &Window, cx: &gpui::App) {
        let held = self.held.filter(|_| !elsewhere);
        self.held = self.focused_in(window, cx).or(held);
    }

    /// The box the keyboard goes to when it comes to the page: half an answer goes on there, not
    /// on the board.
    pub fn held(&self, cx: &gpui::App) -> Option<FocusHandle> {
        let shown = self.shown(cx).into_iter();
        let mut held = shown.filter(|entry| Some(entry.question.n) == self.held);
        Some(held.next()?.input.read(cx).focus_handle(cx))
    }

    /// Whether it was in the one that went.
    pub fn left(&self, window: &Window) -> bool {
        (self.gone.as_ref()).is_some_and(|gone| gone.is_focused(window))
    }

    fn send(&mut self, n: usize, cx: &mut Context<Self>) {
        let Some(entry) = self.entries.get_mut(&n).filter(|entry| entry.takes()) else {
            return;
        };
        let text = entry.input.read(cx).text().to_owned();
        if entry.sending.is_some() || text.trim().is_empty() {
            return;
        }
        (entry.sending, entry.refused) = (Some(text.clone()), None);
        cx.emit(Answer(n, text));
        cx.notify();
    }

    fn clear(&mut self, n: usize, cx: &mut Context<Self>) {
        if let Some(entry) = self.entries.get(&n) {
            (entry.input).update(cx, |input, cx| input.set_text(String::new(), cx));
        }
        self.drop_done(cx);
        cx.notify();
    }

    fn card(&self, entry: &Entry, ui: &UiFont, ink: Ink, cx: &mut Context<Self>) -> Div {
        let question = &entry.question;
        let n = question.n;
        let takes = entry.takes();
        let waits = takes && question.waits();
        let yours = waits && question.to.is_none() && !self.builds;
        let (title, note) = entry.says(self.builds);
        let left = question.expires_at.filter(|_| waits).map(|at| {
            let left = (at - self.now).max(0.0);
            let left = left as u64;
            format!("goes on without it in {}:{:02}", left / 60, left % 60)
        });
        let small = |words: String| {
            div()
                .text_size(ui.px(SMALL))
                .line_height(ui.px(18.0))
                .text_color(ink.dim)
                .child(words)
        };
        let blank = entry.input.read(cx).text().trim().is_empty();
        let ready = !blank && entry.sending.is_none();
        let act = match takes {
            true => {
                let id = format!("swarm-answer-send-{n}");
                let words = match entry.sending {
                    Some(_) => "Sending…",
                    None => "Answer",
                };
                match ready {
                    true => chief(id, words, ui, ink)
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.send(n, cx))),
                    false => button(id, words, ui, ink)
                        .text_color(ink.dimmer)
                        .cursor_default(),
                }
            }
            false => button(format!("swarm-answer-clear-{n}"), "Clear", ui, ink)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.clear(n, cx))),
        };
        let keys = entry.input.read(cx).focus_handle(cx);
        div()
            .debug_selector(move || format!("swarm-ask-{n}"))
            .px(ui.px(13.0))
            .py(ui.px(11.0))
            .rounded(ui.px(13.0))
            .border_1()
            .map(|card| match yours {
                true => card
                    .border_color(ink.yellow.opacity(0.7))
                    .bg(ink.yellow.opacity(0.1)),
                false => card
                    .border_color(ink.text.opacity(0.14))
                    .bg(ink.text.opacity(0.05)),
            })
            // Anywhere on it is its box: what is typed next is not for the board.
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
                window.focus(&keys, cx);
            })
            .on_action(cx.listener(move |this, _: &chat_view::SendMessage, _, cx| {
                let entry = this.entries.get(&n);
                if entry.is_some_and(|entry| !entry.input.read(cx).composing()) {
                    this.send(n, cx);
                }
            }))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_between()
                    .gap_x(ui.px(12.0))
                    .child(
                        div()
                            .text_size(ui.px(13.0))
                            .line_height(ui.px(18.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if yours { ink.yellow } else { ink.bright })
                            .child(title),
                    )
                    .children(left.map(small)),
            )
            .child(
                div()
                    .mt(ui.px(5.0))
                    .text_size(ui.px(SAID))
                    .line_height(ui.px(22.0))
                    .text_color(ink.bright)
                    .child(question.text.trim().to_owned()),
            )
            .children(note.map(|note| small(note).mt(ui.px(4.0))))
            .children(entry.refused.as_ref().map(|why| {
                small(format!("Not sent. {why}"))
                    .debug_selector(move || format!("swarm-answer-refused-{n}"))
                    .mt(ui.px(4.0))
                    .text_color(ink.red)
            }))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(ui.px(8.0))
                    .mt(ui.px(9.0))
                    .pl(ui.px(12.0))
                    .pr(ui.px(6.0))
                    .py(ui.px(6.0))
                    .rounded(ui.px(12.0))
                    .border_1()
                    .border_color(ink.text.opacity(0.14))
                    .bg(ink.float)
                    .child(
                        div()
                            .id(("swarm-answer", n))
                            .debug_selector(move || format!("swarm-answer-{n}"))
                            .track_scroll(&entry.typed)
                            .flex_1()
                            .min_w(px(0.0))
                            .my(ui.px(4.5))
                            .max_h(ui.px(LINE * LINES))
                            .overflow_y_scroll()
                            .text_size(ui.px(SAID))
                            .line_height(ui.px(LINE))
                            .cursor_text()
                            .child(entry.input.clone()),
                    )
                    .child(act),
            )
    }
}

impl Entry {
    fn takes(&self) -> bool {
        self.open && !self.taken
    }

    /// What its card says over the question, and under it.
    fn says(&self, builds: bool) -> (String, Option<String>) {
        let question = &self.question;
        if !self.takes() {
            let by = question.answered_by.as_deref().filter(|_| !self.taken);
            let title = match by {
                // Here or in another window.
                Some(USER) => "You answered this already".into(),
                Some(name) => format!("{name} answered first"),
                None if self.taken => "You answered this already".into(),
                None => "Too late to answer".into(),
            };
            return (title, Some("What you typed here was not sent.".into()));
        }
        if builds {
            let whom = question.to.as_deref();
            let whom = whom.map_or(String::new(), |name| format!(" {name}"));
            let note = "The others go on meanwhile. You can answer too.";
            return (format!("The lead asks{whom}"), Some(note.into()));
        }
        match (&question.to, question.waits()) {
            (None, true) => ("The head lead asks".into(), None),
            (Some(name), true) => (
                format!("The head lead asks {name}"),
                Some(format!("Waiting for {name}. You can answer too.")),
            ),
            (_, false) => (
                "The head lead went on without an answer".into(),
                Some("You can still answer, until it writes the final version.".into()),
            ),
        }
    }
}

/// How ranch calls the user who answered.
const USER: &str = "用户";

impl Render for AskedView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = UiFont::get(cx);
        let ink = Ink::of(&self.theme);
        let shown: Vec<usize> = self.shown(cx).iter().map(|one| one.question.n).collect();
        let cards = shown.into_iter().filter_map(|n| {
            let entry = self.entries.get(&n)?;
            Some(self.card(entry, &ui, ink, cx))
        });
        let cards: Vec<_> = cards.collect();
        div().flex().flex_col().gap(ui.px(8.0)).children(cards)
    }
}
