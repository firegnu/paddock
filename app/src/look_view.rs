//! The window over paddock with a task's pictures from before and after the change (DESIGN §13
//! P5-221): the user looks at them, rings what is wrong and says so, or says they are good. What
//! is there and what becomes of the answer is `look.rs`'s; opening it, writing the answer and
//! keeping what was not sent `window_look.rs`'s.
use crate::{
    fonts::UiFont,
    footer_icon::{self, Icon},
    look::{self, Item, Note, ON_RING, RING, Ring, Verdict},
    menu, popover,
    right_panel::Tip,
    text_input::{self, Changed, TextInput},
    theme::Theme,
    view::hsla,
};
use gpui::{
    App, Bounds, BoxShadow, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle, Focusable,
    FontWeight, Hsla, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ObjectFit,
    PathBuilder, Pixels, Point, RenderImage, Size, Stateful, Subscription, Task, Window, canvas,
    div, img, point, prelude::*, px, relative, rgb, size,
};
use image::imageops::FilterType;
use std::{cell::Cell, collections::HashMap, rc::Rc, sync::Arc};

/// Sizes, in points at the base interface size unless they are the window's. The panel keeps clear
/// of the window's own buttons at the top.
const TOP: f32 = 40.0;
const BOTTOM: f32 = 18.0;
const SIDES: f32 = 34.0;
const PAD: f32 = 24.0;
const BETWEEN: f32 = 30.0;
/// A picture's heading, and what is kept free under the pictures: what they show, and two notes.
const HEADING: f32 = 28.0;
const UNDER: f32 = 122.0;
const FIELD: f32 = 34.0;
/// A drag shorter than this is a click, which rings this much.
const DRAG: f32 = 12.0;
const RINGED: f32 = 48.0;
const BADGE: f32 = 19.0;

pub enum LookEvent {
    Close,
    /// What is ringed and written changed, to be kept.
    Changed,
    Good,
    Back(Vec<Note>),
    /// Tell the controller again.
    Retry,
}

/// How far the user's answer is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Open,
    Writing,
    /// Written down, and being handed to the controller.
    Given,
    /// The controller could not take it yet; it goes by itself (P5-249).
    Queued,
}

/// What is ringed and written and not sent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Draft {
    /// The picture on show, by its place among them.
    pub picture: usize,
    pub marks: Vec<(usize, Ring, String)>,
    /// What is written of no place.
    pub whole: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Side {
    Before,
    After,
}

struct Mark {
    picture: usize,
    ring: Ring,
    input: Entity<TextInput>,
    _changed: Subscription,
}

/// A picture made as large as it is drawn.
struct Shown {
    /// The room it was made for, in pixels.
    room: (u32, u32),
    natural: (u32, u32),
    image: Arc<RenderImage>,
}

pub struct LookView {
    item: Item,
    /// What its repository is called.
    place: String,
    /// The answer is given, but the controller does not have it: why.
    trouble: Option<String>,
    /// The answer could not be written: why.
    refused: Option<String>,
    stage: Stage,
    picture: usize,
    marks: Vec<Mark>,
    whole: Entity<TextInput>,
    zoomed: Option<Side>,
    /// The ring being dragged: where from and to, in shares of the picture.
    drag: Option<(Point<f32>, Point<f32>)>,
    shown: HashMap<(usize, Side), Result<Shown, String>>,
    loading: Option<Task<()>>,
    /// Where the pictures and all under them were laid out, and the picture that takes rings.
    area: Rc<Cell<Size<Pixels>>>,
    after: Rc<Cell<Bounds<Pixels>>>,
    theme: Rc<Theme>,
    focus: FocusHandle,
    rise: f32,
    _whole: Subscription,
}

impl EventEmitter<LookEvent> for LookView {}

impl Focusable for LookView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn input_colors(theme: &Theme) -> text_input::Colors {
    text_input::Colors {
        text: hsla(theme.fg(|t| t.agents_text), 1.0),
        placeholder: hsla(theme.fg(|t| t.agents_dimmer), 1.0),
        cursor: hsla(theme.fg(|t| t.focus), 1.0),
        selection: hsla(theme.fg(|t| t.focus), 0.3),
        faded: theme.is_faded(),
    }
}

/// How large something `natural` pixels is in `room`, as large as fits but not over twice its own
/// size.
fn fit(natural: (u32, u32), room: Size<f32>) -> Size<f32> {
    let (width, height) = (natural.0.max(1) as f32, natural.1.max(1) as f32);
    let scale = (room.width / width).min(room.height / height).min(2.0);
    size(width * scale, height * scale)
}

/// The ring from `a` to `b`, shares of a picture `on` points large; a click's own size about `a`
/// for hardly a drag.
fn ring(a: Point<f32>, b: Point<f32>, on: Size<f32>, clicked: Size<f32>) -> Ring {
    let (w, h) = ((a.x - b.x).abs(), (a.y - b.y).abs());
    if w * on.width < clicked.width || h * on.height < clicked.height {
        let share = clicked.map(|side| side * RINGED / DRAG);
        let (w, h) = (
            (share.width / on.width).min(1.0),
            (share.height / on.height).min(1.0),
        );
        return Ring {
            x: (a.x - w / 2.0).clamp(0.0, 1.0 - w),
            y: (a.y - h / 2.0).clamp(0.0, 1.0 - h),
            w,
            h,
        };
    }
    Ring {
        x: a.x.min(b.x),
        y: a.y.min(b.y),
        w,
        h,
    }
}

impl LookView {
    pub fn new(
        item: Item,
        place: String,
        draft: Draft,
        trouble: Option<String>,
        theme: Rc<Theme>,
        cx: &mut Context<Self>,
    ) -> Self {
        let colors = input_colors(&theme);
        let words = "Or just write what is wrong";
        let whole = cx.new(|cx| TextInput::new(draft.whole, words, colors, cx));
        let changed = cx.subscribe(&whole, |_, _, _: &Changed, cx| {
            cx.emit(LookEvent::Changed);
            cx.notify();
        });
        cx.on_release(|this, cx| {
            for shown in this.shown.drain().filter_map(|(_, shown)| shown.ok()) {
                cx.drop_image(shown.image, None);
            }
        })
        .detach();
        let pictures = item.look.as_ref().map_or(0, |look| look.pictures.len());
        let mut view = LookView {
            item,
            place,
            trouble,
            refused: None,
            stage: Stage::Open,
            picture: draft.picture.min(pictures.saturating_sub(1)),
            marks: Vec::new(),
            whole,
            zoomed: None,
            drag: None,
            shown: HashMap::new(),
            loading: None,
            area: Rc::default(),
            after: Rc::default(),
            theme,
            focus: cx.focus_handle(),
            rise: 0.0,
            _whole: changed,
        };
        for (picture, ring, text) in draft.marks {
            view.mark(picture, ring, text, cx);
        }
        view
    }

    pub fn item(&self) -> &Item {
        &self.item
    }

    pub fn draft(&self, cx: &App) -> Draft {
        let marks = self.marks.iter().map(|mark| {
            let text = mark.input.read(cx).text().to_owned();
            (mark.picture, mark.ring, text)
        });
        Draft {
            picture: self.picture,
            marks: marks.collect(),
            whole: self.whole.read(cx).text().to_owned(),
        }
    }

    /// Drawn `rise` points below its place, as it comes in over the window (P5-148a).
    pub fn set_rise(&mut self, rise: f32) {
        self.rise = rise;
    }

    pub fn set_theme(&mut self, theme: Rc<Theme>, cx: &mut Context<Self>) {
        self.theme = theme;
        let colors = input_colors(&self.theme);
        let inputs = self.marks.iter().map(|mark| &mark.input);
        for input in inputs.chain([&self.whole]) {
            input.update(cx, |input, cx| input.set_colors(colors, cx));
        }
        cx.notify();
    }

    /// The answer was not taken, for `why`; what is ringed and written stays.
    pub fn refuse(&mut self, why: String, cx: &mut Context<Self>) {
        self.stage = Stage::Open;
        self.refused = Some(why);
        cx.notify();
    }

    /// The answer is written down: nothing more is taken here.
    pub fn give(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stage = Stage::Given;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// The answer is written down, whether the controller has it or not.
    pub fn given(&self) -> bool {
        matches!(self.stage, Stage::Given | Stage::Queued)
    }

    /// The controller could not take the answer yet, which the window now says.
    pub fn queue(&mut self, cx: &mut Context<Self>) {
        if self.stage != Stage::Queued {
            self.stage = Stage::Queued;
            cx.notify();
        }
    }

    fn mark(&mut self, picture: usize, ring: Ring, text: String, cx: &mut Context<Self>) {
        let colors = input_colors(&self.theme);
        let input = cx.new(|cx| TextInput::new(text, "What is wrong here?", colors, cx));
        let changed = cx.subscribe(&input, |_, _, _: &Changed, cx| {
            cx.emit(LookEvent::Changed);
            cx.notify();
        });
        self.marks.push(Mark {
            picture,
            ring,
            input,
            _changed: changed,
        });
    }

    fn unmark(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.marks.remove(at);
        window.focus(&self.focus, cx);
        cx.emit(LookEvent::Changed);
        cx.notify();
    }

    /// Something can be ringed, written and answered.
    fn open(&self) -> bool {
        self.item.look.is_ok() && self.trouble.is_none() && self.stage == Stage::Open
    }

    /// Something is ringed or written.
    fn said(&self, cx: &App) -> bool {
        !self.marks.is_empty() || !self.whole.read(cx).text().trim().is_empty()
    }

    /// `Send back` can be clicked: there are words to send.
    pub fn can_send_back(&self, cx: &App) -> bool {
        let inputs = self.marks.iter().map(|mark| &mark.input);
        self.open()
            && inputs
                .chain([&self.whole])
                .any(|input| !input.read(cx).text().trim().is_empty())
    }

    /// `Looks good` can be clicked: nothing is ringed or written, and every picture is there to be
    /// looked at.
    pub fn can_approve(&self, cx: &App) -> bool {
        self.open()
            && !self.said(cx)
            && self
                .sides()
                .all(|side| matches!(self.shown.get(&side), Some(Ok(_))))
    }

    /// What the user says is wrong, in the order the rings are numbered.
    fn notes(&self, cx: &App) -> Vec<Note> {
        let Ok(look) = &self.item.look else {
            return Vec::new();
        };
        let marks = self.marks.iter().map(|mark| Note {
            picture: Some(look.pictures[mark.picture].name.clone()),
            ring: Some(mark.ring),
            text: mark.input.read(cx).text().trim().to_owned(),
        });
        let whole = self.whole.read(cx).text().trim().to_owned();
        let whole = (!whole.is_empty()).then_some(Note {
            picture: None,
            ring: None,
            text: whole,
        });
        marks.chain(whole).collect()
    }

    pub fn send_back(&mut self, cx: &mut Context<Self>) {
        if self.can_send_back(cx) {
            self.stage = Stage::Writing;
            cx.emit(LookEvent::Back(self.notes(cx)));
            cx.notify();
        }
    }

    pub fn approve(&mut self, cx: &mut Context<Self>) {
        if self.can_approve(cx) {
            self.stage = Stage::Writing;
            cx.emit(LookEvent::Good);
            cx.notify();
        }
    }

    /// Where the picture that takes rings is.
    #[cfg(test)]
    pub(crate) fn taking(&self) -> Bounds<Pixels> {
        self.after.get()
    }

    /// Rings the picture on show, and the words for it take the keys.
    pub fn ring_it(&mut self, ring: Ring, window: &mut Window, cx: &mut Context<Self>) {
        if !self.open() {
            return;
        }
        self.mark(self.picture, ring, String::new(), cx);
        self.zoomed = None;
        if let Some(mark) = self.marks.last() {
            window.focus(&mark.input.focus_handle(cx), cx);
        }
        cx.emit(LookEvent::Changed);
        cx.notify();
    }

    /// Every picture there is, the one on show first.
    fn sides(&self) -> impl Iterator<Item = (usize, Side)> {
        let pictures = self.item.look.as_ref().map_or(&[][..], |l| &l.pictures);
        let (own, others): (Vec<_>, Vec<_>) = pictures
            .iter()
            .enumerate()
            .flat_map(|(at, picture)| {
                let before = picture.before.is_some().then_some((at, Side::Before));
                [Some((at, Side::After)), before]
            })
            .flatten()
            .partition(|(at, _)| *at == self.picture);
        own.into_iter().chain(others)
    }

    /// The room for a picture of the one on show, in points.
    fn room(&self, side: Option<Side>, ui: &UiFont) -> Size<f32> {
        let area = self.area.get().map(f32::from);
        let (across, under) = match (side, &self.item.look) {
            (None, Ok(look)) if look.pictures[self.picture].before.is_some() => {
                ((area.width - ui.scale(BETWEEN)) / 2.0, UNDER)
            }
            (None, _) => (area.width, UNDER),
            (Some(_), _) => (area.width, 0.0),
        };
        size(
            across.max(1.0),
            (area.height - ui.scale(HEADING + under)).max(1.0),
        )
    }

    /// Reads the next picture that is not there yet, or not as large as it is drawn now, one at a
    /// time and off the UI thread.
    fn load(&mut self, ui: &UiFont, scale: f32, cx: &mut Context<Self>) {
        if self.loading.is_some() || f32::from(self.area.get().width) <= 0.0 {
            return;
        }
        let room = self.room(self.zoomed, ui).map(|side| side * scale);
        let room = (room.width as u32, room.height as u32);
        let next = self.sides().find(|side| match self.shown.get(side) {
            None => true,
            Some(Err(_)) => false,
            Some(Ok(shown)) => side.0 == self.picture && shown.room != room,
        });
        let (Some(key), Ok(look)) = (next, &self.item.look) else {
            return;
        };
        let picture = &look.pictures[key.0];
        let name = match key.1 {
            Side::Before => picture.before.clone().unwrap_or_default(),
            Side::After => picture.after.clone(),
        };
        let folder = self.item.folder.clone();
        let read = cx.background_spawn(async move {
            let picture = look::picture(&folder, &name)?;
            let natural = picture.dimensions();
            let drawn = fit(natural, size(room.0 as f32, room.1 as f32));
            let (width, height) = (
                (drawn.width.round() as u32).max(1),
                (drawn.height.round() as u32).max(1),
            );
            let mut picture = if width < natural.0 {
                image::imageops::resize(&picture, width, height, FilterType::CatmullRom)
            } else {
                picture
            };
            // GPUI takes blue first.
            for pixel in picture.pixels_mut() {
                pixel.0.swap(0, 2);
            }
            Ok::<_, String>(Shown {
                room,
                natural,
                image: Arc::new(RenderImage::new(vec![image::Frame::new(picture)])),
            })
        });
        self.loading = Some(cx.spawn(async move |this, cx| {
            let shown = read.await;
            let _ = this.update(cx, |this, cx| {
                this.loading = None;
                if let Some(Ok(old)) = this.shown.insert(key, shown) {
                    cx.drop_image(old.image, None);
                }
                cx.notify();
            });
        }));
    }

    fn fg(&self, pick: crate::card::Pick) -> Hsla {
        hsla(self.theme.fg(pick), 1.0)
    }

    /// Where the mouse is on the picture that takes rings, in shares of it, kept on it.
    fn on_picture(&self, at: Point<Pixels>) -> Point<f32> {
        let bounds = self.after.get();
        let share = |at: Pixels, from: Pixels, across: Pixels| {
            (f32::from(at - from) / f32::from(across).max(1.0)).clamp(0.0, 1.0)
        };
        point(
            share(at.x, bounds.origin.x, bounds.size.width),
            share(at.y, bounds.origin.y, bounds.size.height),
        )
    }

    /// The mouse let go of a ring; on an enlarged picture a click only makes it small again.
    fn drop_ring(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((from, to)) = self.drag.take() else {
            return;
        };
        cx.notify();
        let on = self.after.get().size.map(f32::from);
        let ui = UiFont::get(cx);
        let clicked = size(ui.scale(DRAG), ui.scale(DRAG));
        let moved = |a: f32, b: f32, on: f32| (a - b).abs() * on >= clicked.width;
        if self.zoomed.is_some()
            && !moved(from.x, to.x, on.width)
            && !moved(from.y, to.y, on.height)
        {
            self.zoomed = None;
            return;
        }
        self.ring_it(ring(from, to, on, clicked), window, cx);
    }

    /// A small round button with an icon.
    fn icon_button(&self, id: (&'static str, usize), icon: Icon, ui: &UiFont) -> Stateful<Div> {
        let hover = self.fg(|t| t.agents_rule).opacity(0.5);
        div()
            .id(id)
            .flex_shrink_0()
            .size(ui.px(22.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(ui.px(7.0))
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child(footer_icon::sized(
                icon,
                self.fg(|t| t.agents_dim),
                ui.scale(13.0),
            ))
    }

    /// The rings on a picture `on` points large: the user's, last round's ticked, and the one
    /// being dragged.
    fn rings(&self, on: Size<f32>, ui: &UiFont) -> Vec<gpui::AnyElement> {
        let Ok(look) = &self.item.look else {
            return Vec::new();
        };
        let name = &look.pictures[self.picture].name;
        let old = self.item.answer.iter().flat_map(|answer| &answer.notes);
        let old = old
            .filter(|note| note.picture.as_ref() == Some(name))
            .filter_map(|note| Some((note.ring?, "✓".to_owned())));
        let marks = self.marks.iter().enumerate();
        let own = marks
            .filter(|(_, mark)| mark.picture == self.picture)
            .map(|(at, mark)| (mark.ring, (at + 1).to_string()));
        let drag = self.drag.map(|(from, to)| {
            let none = size(0.0, 0.0);
            (ring(from, to, on, none), String::new())
        });
        let (orange, accent) = (Hsla::from(rgb(RING)), self.fg(|t| t.agents_accent));
        let ground = hsla(self.theme.bg(|t| t.agents_bg), 1.0);
        let old = old.map(|(ring, badge)| (ring, badge, accent, ground));
        let new = own
            .chain(drag)
            .map(|(ring, badge)| (ring, badge, orange, Hsla::from(rgb(ON_RING))));
        old.chain(new)
            .map(|(ring, badge, color, ink)| {
                let thick = ui.scale(2.5);
                div()
                    .absolute()
                    .left(px(ring.x * on.width))
                    .top(px(ring.y * on.height))
                    .w(px(ring.w * on.width))
                    .h(px(ring.h * on.height))
                    .child(
                        canvas(
                            |_, _, _| {},
                            move |bounds, _, window, _| {
                                for (color, thick) in
                                    [(gpui::black().opacity(0.35), thick + 2.0), (color, thick)]
                                {
                                    if let Some(path) = ellipse(bounds, thick) {
                                        window.paint_path(path, color);
                                    }
                                }
                            },
                        )
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full(),
                    )
                    .when(!badge.is_empty(), |ring| {
                        ring.child(
                            self.badge(badge, color, ink, ui)
                                .absolute()
                                .left(ui.px(-9.0))
                                .top(ui.px(-7.0)),
                        )
                    })
                    .into_any_element()
            })
            .collect()
    }

    fn badge(&self, text: String, color: Hsla, ink: Hsla, ui: &UiFont) -> Div {
        div()
            .flex_shrink_0()
            .size(ui.px(BADGE))
            .flex()
            .items_center()
            .justify_center()
            .rounded(ui.px(BADGE / 2.0))
            .bg(color)
            .text_size(ui.px(11.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(ink)
            .child(text)
    }

    /// One picture under its heading.
    fn figure(&self, side: Side, ui: &UiFont, cx: &mut Context<Self>) -> Div {
        let zoomed = self.zoomed.is_some();
        let room = self.room(self.zoomed, ui);
        let scale = |side| match self.shown.get(&(self.picture, side)) {
            Some(Ok(shown)) => Some(fit(shown.natural, room)),
            _ => None,
        };
        // Both as large as the later one, so that they compare.
        let other = match side {
            Side::After => Side::Before,
            Side::Before => Side::After,
        };
        let after = if zoomed { side } else { Side::After };
        let on = scale(after)
            .or_else(|| scale(side))
            .or_else(|| scale(other).filter(|_| !zoomed))
            .unwrap_or(size(room.width, room.height.min(room.width * 0.625)));
        let live = side == Side::After && self.open();
        let rule = self.fg(|t| t.agents_rule);
        let inside = match self.shown.get(&(self.picture, side)) {
            Some(Ok(shown)) => img(shown.image.clone())
                .size_full()
                .object_fit(ObjectFit::Contain)
                .rounded(ui.px(10.0))
                .into_any_element(),
            other => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .p(ui.px(20.0))
                .text_color(self.fg(|t| t.agents_yellow))
                .children(match other {
                    Some(Err(why)) => Some(why.clone()),
                    _ => None,
                })
                .into_any_element(),
        };
        let there = matches!(self.shown.get(&(self.picture, side)), Some(Ok(_)));
        let after = self.after.clone();
        let picture = div()
            .id(("look-picture", side as usize))
            .relative()
            .w(px(on.width))
            .h(px(on.height))
            .rounded(ui.px(10.0))
            .border_1()
            .border_color(rule)
            .child(inside)
            .when(side == Side::After, |picture| {
                picture
                    .child(
                        canvas(move |bounds, _, _| after.set(bounds), |_, _, _, _| {})
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full(),
                    )
                    .children(self.rings(on, ui))
            });
        let picture = match (live && there, there) {
            (true, _) => picture.cursor_crosshair().on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    let at = this.on_picture(event.position);
                    this.drag = Some((at, at));
                    cx.notify();
                }),
            ),
            (false, true) => picture
                .cursor_pointer()
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.zoom(side, cx))),
            (false, false) => picture,
        };
        let (icon, tip) = if zoomed {
            (Icon::Restore, "Show both")
        } else {
            (Icon::Zoom, "Enlarge")
        };
        div()
            .flex_shrink_0()
            .w(px(on.width))
            .child(
                div()
                    .h(ui.px(HEADING))
                    .pb(ui.px(4.0))
                    .flex()
                    .items_center()
                    .gap(ui.px(8.0))
                    .text_size(ui.px(13.0))
                    .child(
                        div()
                            .flex_1()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(self.fg(|t| t.bright))
                            .child(match side {
                                Side::Before => "Before",
                                Side::After => "After",
                            }),
                    )
                    .when(live && there, |heading| {
                        heading.child(
                            div()
                                .truncate()
                                .text_color(self.fg(|t| t.agents_dim))
                                .child("Drag to circle what is wrong"),
                        )
                    })
                    .when(there, |heading| {
                        heading.child(
                            self.icon_button(("look-zoom", side as usize), icon, ui)
                                .tooltip({
                                    let tip = Tip::new(tip, &self.theme, ui);
                                    move |_, cx| cx.new(|_| tip.clone()).into()
                                })
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.zoom(side, cx)
                                })),
                        )
                    }),
            )
            .child(picture)
    }

    fn zoom(&mut self, side: Side, cx: &mut Context<Self>) {
        self.zoomed = match self.zoomed {
            Some(_) => None,
            None => Some(side),
        };
        cx.notify();
    }

    /// The names of the pictures, each with how many rings it has.
    fn tabs(&self, look: &look::Look, ui: &UiFont, cx: &mut Context<Self>) -> Div {
        let hover = self.fg(|t| t.agents_rule).opacity(0.5);
        let tabs = look.pictures.iter().enumerate().map(|(at, picture)| {
            let rings = self.marks.iter().filter(|mark| mark.picture == at).count();
            let on = at == self.picture;
            div()
                .id(("look-tab", at))
                .flex()
                .gap(ui.px(6.0))
                .px(ui.px(11.0))
                .py(ui.px(5.0))
                .rounded(ui.px(14.0))
                .cursor_pointer()
                .text_color(self.fg(if on { |t| t.bright } else { |t| t.agents_dim }))
                .when(on, |tab| tab.bg(self.fg(|t| t.agents_accent).opacity(0.14)))
                .when(!on, |tab| tab.hover(move |style| style.bg(hover)))
                .child(picture.name.clone())
                .when(rings > 0, |tab| {
                    tab.child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(RING))
                            .child(rings.to_string()),
                    )
                })
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.picture = at;
                    this.zoomed = None;
                    cx.emit(LookEvent::Changed);
                    cx.notify();
                }))
        });
        div()
            .flex_shrink_0()
            .flex()
            .flex_wrap()
            .gap(ui.px(6.0))
            .mt(ui.px(12.0))
            .ml(ui.px(-10.0))
            .children(tabs)
    }

    /// What the user asked for last time, or has just asked for.
    fn asked(&self, ui: &UiFont) -> Option<Div> {
        let answer = self.item.answer.as_ref();
        let notes = &answer.filter(|a| a.answer == Verdict::Back)?.notes;
        let notes = notes.iter().filter(|note| !note.text.is_empty());
        Some(
            div()
                .flex_shrink_0()
                .flex()
                .flex_wrap()
                .gap_x(ui.px(10.0))
                .mt(ui.px(10.0))
                .text_size(ui.px(13.5))
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(self.fg(|t| t.agents_dim))
                        .child("You asked"),
                )
                .children(notes.map(|note| {
                    div()
                        .text_color(self.fg(|t| t.bright))
                        .child(note.text.clone())
                })),
        )
    }

    /// The fields: one for each ring, or one for the whole.
    fn fields(&self, ui: &UiFont, cx: &mut Context<Self>) -> Stateful<Div> {
        // Given, the words stand there to be read only.
        let queued = self.stage == Stage::Queued;
        let field = |input: &Entity<TextInput>| {
            let focus = input.focus_handle(cx);
            if queued {
                let words = input.read(cx).text().to_owned();
                return div().flex_1().min_w(px(0.0)).truncate().child(words);
            }
            div()
                .flex_1()
                .h(ui.px(FIELD))
                .flex()
                .items_center()
                .px(ui.px(11.0))
                .rounded(ui.px(9.0))
                .border_1()
                .border_color(self.fg(|t| t.agents_rule))
                .bg(hsla(self.theme.bg(|t| t.agents_bg), 0.6))
                .cursor_text()
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    window.focus(&focus, cx);
                })
                .child(input.clone())
        };
        let row = || div().flex_shrink_0().flex().items_center().gap(ui.px(10.0));
        let marks: Vec<_> = self
            .marks
            .iter()
            .enumerate()
            .map(|(at, mark)| {
                let ink = Hsla::from(rgb(ON_RING));
                row()
                    .child(self.badge((at + 1).to_string(), rgb(RING).into(), ink, ui))
                    .child(field(&mark.input))
                    .children((!queued).then(|| {
                        self.icon_button(("look-unmark", at), Icon::Close, ui)
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.unmark(at, window, cx)
                            }))
                    }))
            })
            .collect();
        // It stays while it has words, whatever is ringed after.
        let whole = (marks.is_empty() || !self.whole.read(cx).text().is_empty())
            .then(|| row().child(field(&self.whole)));
        div()
            .id("look-notes")
            .flex_1()
            .min_h(px(0.0))
            .mt(ui.px(12.0))
            .flex()
            .flex_col()
            .gap(ui.px(6.0))
            .overflow_y_scroll()
            .children(marks)
            .children(whole)
    }

    /// What stands beside the buttons, and whether it is the matter.
    fn foot(&self) -> (String, bool) {
        let unread = self.shown.values().any(Result::is_err);
        if self.stage == Stage::Queued {
            // Where the buttons were, it says how the answer is.
            (String::new(), false)
        } else if let Some(why) = self.refused.as_ref().or(self.trouble.as_ref()) {
            (why.clone(), true)
        } else if self.item.look.is_err() {
            ("The controller has to write it again.".into(), true)
        } else if unread {
            let words = "Not every picture can be shown, so this can't be approved. Send it back.";
            (words.into(), true)
        } else {
            let words =
                "Movement and feel do not show in pictures. Try those once it is installed.";
            (words.into(), false)
        }
    }

    fn button(
        &self,
        id: &'static str,
        words: &'static str,
        (main, on): (bool, bool),
        ui: &UiFont,
    ) -> Stateful<Div> {
        let accent = self.fg(|t| t.agents_accent);
        let (ground, ink) = if main {
            (accent, hsla(self.theme.bg(|t| t.agents_bg), 1.0))
        } else {
            (
                self.fg(|t| t.agents_rule).opacity(0.6),
                self.fg(|t| t.bright),
            )
        };
        div()
            .id(id)
            .debug_selector(|| id.into())
            .flex_shrink_0()
            .h(ui.px(FIELD))
            .px(ui.px(16.0))
            .flex()
            .items_center()
            .rounded(ui.px(9.0))
            .bg(ground)
            .font_weight(FontWeight::MEDIUM)
            .text_color(ink)
            .child(words)
            .map(|button| {
                if on {
                    button.cursor_pointer().hover(|style| style.opacity(0.88))
                } else {
                    button.opacity(0.4)
                }
            })
    }
}

/// The outline of an ellipse in `bounds`, `thick` points wide.
fn ellipse(bounds: Bounds<Pixels>, thick: f32) -> Option<gpui::Path<Pixels>> {
    /// How far a quarter's control points lie along its sides.
    const ROUND: f32 = 0.552_284_8;
    let (middle, radius) = (bounds.center(), bounds.size.map(|side| side / 2.0));
    let at = |x: f32, y: f32| point(middle.x + radius.width * x, middle.y + radius.height * y);
    let mut path = PathBuilder::stroke(px(thick));
    path.move_to(at(1.0, 0.0));
    path.cubic_bezier_to(at(0.0, 1.0), at(1.0, ROUND), at(ROUND, 1.0));
    path.cubic_bezier_to(at(-1.0, 0.0), at(-ROUND, 1.0), at(-1.0, ROUND));
    path.cubic_bezier_to(at(0.0, -1.0), at(-1.0, -ROUND), at(-ROUND, -1.0));
    path.cubic_bezier_to(at(1.0, 0.0), at(ROUND, -1.0), at(1.0, -ROUND));
    path.close();
    path.build().ok()
}

impl Render for LookView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = UiFont::get(cx);
        let theme = self.theme.clone();
        self.load(&ui, window.scale_factor(), cx);
        let dim = self.fg(|t| t.agents_dim);
        let view = window.viewport_size();
        let header = div()
            .flex_shrink_0()
            .flex()
            .items_start()
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .child(
                        div()
                            .text_size(ui.px(12.5))
                            .text_color(dim)
                            .child(format!("{} in {}", self.item.id, self.place)),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(ui.px(21.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(self.fg(|t| t.bright))
                            .child(self.item.title().to_owned()),
                    ),
            )
            .child(
                self.icon_button(("look-close", 0), Icon::Close, &ui)
                    .size(ui.px(28.0))
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(LookEvent::Close))),
            );
        // Everything between the header and the foot, measured for the pictures' room.
        let area = self.area.clone();
        let this = cx.entity().downgrade();
        let measure = canvas(
            move |bounds, window, _| {
                if area.replace(bounds.size) != bounds.size {
                    window.on_next_frame(move |_, cx| {
                        let _ = this.update(cx, |_, cx| cx.notify());
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        let middle = div()
            .relative()
            .flex_1()
            .min_h(px(0.0))
            .mt(ui.px(12.0))
            .flex()
            .flex_col()
            .child(measure);
        let middle = match self.item.look.clone() {
            Err(why) => middle.text_color(self.fg(|t| t.agents_yellow)).child(why),
            Ok(look) => {
                let picture = &look.pictures[self.picture];
                match self.zoomed {
                    Some(side) => middle.items_center().child(self.figure(side, &ui, cx)),
                    None => middle
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .gap(ui.px(BETWEEN))
                                .when(picture.before.is_some(), |pair| {
                                    pair.child(self.figure(Side::Before, &ui, cx))
                                })
                                .child(self.figure(Side::After, &ui, cx)),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .mt(ui.px(12.0))
                                .text_size(ui.px(13.5))
                                .text_color(self.fg(|t| t.agents_text))
                                .child(picture.what.clone()),
                        )
                        .when(self.trouble.is_none(), |middle| {
                            middle.child(self.fields(&ui, cx))
                        }),
                }
            }
        };
        let (words, matter) = self.foot();
        let buttons = if self.stage == Stage::Queued {
            let check =
                footer_icon::sized(Icon::Check, self.fg(|t| t.agents_accent), ui.scale(15.0));
            vec![
                div()
                    .id("look-queued")
                    .debug_selector(|| "look-queued".into())
                    .flex_shrink_0()
                    .h(ui.px(FIELD))
                    .flex()
                    .items_center()
                    .gap(ui.px(7.0))
                    .text_size(ui.px(13.5))
                    .text_color(self.fg(|t| t.bright))
                    .child(check)
                    .child("Saved. Your controller gets it as soon as it's free."),
            ]
        } else if self.trouble.is_some() {
            vec![
                self.button("look-retry", "Retry", (true, true), &ui)
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(LookEvent::Retry))),
            ]
        } else {
            let (back, good) = (self.can_send_back(cx), self.can_approve(cx));
            vec![
                self.button("look-back", "Send back", (false, back), &ui)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.send_back(cx))),
                self.button("look-good", "Looks good", (true, good), &ui)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.approve(cx))),
            ]
        };
        let foot = div()
            .flex_shrink_0()
            .mt(ui.px(12.0))
            .flex()
            .items_center()
            .gap(ui.px(8.0))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .text_size(ui.px(12.5))
                    .text_color(if matter {
                        self.fg(|t| t.agents_yellow)
                    } else {
                        dim
                    })
                    .child(words),
            )
            .children(buttons);
        let tabs = match self.item.look.clone() {
            Ok(look) => Some(self.tabs(&look, &ui, cx)),
            Err(_) => None,
        };
        let panel = div()
            .id("look")
            .absolute()
            .left(px(SIDES))
            .top(px(TOP + self.rise))
            .w((view.width - px(2.0 * SIDES)).max(px(0.0)))
            .h((view.height - px(TOP + BOTTOM)).max(px(0.0)))
            .flex()
            .flex_col()
            .px(ui.px(PAD))
            .pt(ui.px(18.0))
            .pb(ui.px(16.0))
            .rounded(ui.px(15.0))
            .border_1()
            .border_color(self.fg(|t| t.agents_rule))
            .bg(popover::ground(&theme))
            .shadow(vec![BoxShadow {
                color: gpui::black().opacity(theme.shade(0.6)),
                offset: point(px(0.0), ui.px(26.0)),
                blur_radius: ui.px(80.0),
                spread_radius: px(0.0),
                inset: false,
            }])
            .text_size(ui.px(13.0))
            .line_height(relative(1.45))
            .text_color(self.fg(|t| t.agents_text))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(header)
            .children(tabs)
            .children(self.asked(&ui))
            .child(middle)
            .child(foot);
        ui.apply(crate::new_agent_view::hold_main_window(div()))
            .id("look-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .bg(gpui::black().opacity(theme.shade(0.6)))
            .key_context(menu::PALETTE)
            .track_focus(&self.focus)
            .on_action(cx.listener(|_, _: &menu::Cancel, _, cx| cx.emit(LookEvent::Close)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _: &MouseDownEvent, _, cx| cx.emit(LookEvent::Close)),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                let at = this.on_picture(event.position);
                if let Some((_, to)) = &mut this.drag {
                    *to = at;
                    // Let go of outside the window, where nobody said so.
                    if event.pressed_button != Some(MouseButton::Left) {
                        this.drop_ring(window, cx);
                    }
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, window, cx| this.drop_ring(window, cx)),
            )
            .child(panel)
            // It dims the whole window, the Browser's page and all.
            .child(crate::browser::cover())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_rings_what_it_crossed_and_a_click_a_size_of_its_own() {
        let (on, clicked) = (size(480.0, 240.0), size(DRAG, DRAG));
        let dragged = ring(point(0.5, 0.5), point(0.25, 0.25), on, clicked);
        let there = |x, y, w, h| Ring { x, y, w, h };
        assert_eq!(dragged, there(0.25, 0.25, 0.25, 0.25));
        let click = ring(point(0.5, 0.5), point(0.5, 0.5), on, clicked);
        assert_eq!(click, there(0.45, 0.4, 0.1, 0.2));
        // At an edge it stays on the picture.
        let click = ring(point(1.0, 0.0), point(1.0, 0.0), on, clicked);
        assert_eq!(click, there(0.9, 0.0, 0.1, 0.2));
    }
}
