//! The window's part in what is left of the limits (DESIGN §13 P5-224): it has the two commands
//! read in the background, now and then and as the Overview or the menu bar's panel opens, and
//! draws them at the foot of the Overview. What they say is `quota.rs`'s, the colours
//! `quota_view.rs`'s, the panel's part `menubar_view.rs`'s.
use super::*;
use crate::{
    activity::local_offset,
    launch::LoginPath,
    menubar_item,
    quota::{self, Limit, Pace, Quota},
    quota_view,
};

/// How often it is looked whether a command is to be asked again.
const EVERY: Duration = Duration::from_secs(5);

// Sizes of the mock-up, at the base interface size.
const GAP: f32 = 30.0;
/// The gap in a narrow window.
const TIGHT: f32 = 14.0;
/// How wide one with a line is at least, and the room before the amount and what follows it.
const LEAST: f32 = 104.0;
const APART: f32 = 7.0;
const TEXT: f32 = 12.5;

/// What the Overview and the menu bar's panel share.
pub(super) struct Quotas {
    quota: Quota,
    corral: Pace,
    canter: Pace,
    /// The one under the mouse in the Overview.
    pub(super) over: Option<usize>,
    _watch: Task<()>,
}

impl Quotas {
    pub(super) fn new(cx: &mut Context<PaddockWindow>) -> Self {
        let watch = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(EVERY).await;
                if this.update(cx, |this, cx| this.read_quotas(cx)).is_err() {
                    return;
                }
            }
        });
        Quotas {
            quota: Quota::default(),
            corral: Pace::default(),
            canter: Pace::default(),
            over: None,
            _watch: watch,
        }
    }

    pub(super) fn limits(&self) -> Vec<Limit> {
        self.quota.limits(now(), local_offset)
    }
}

impl PaddockWindow {
    /// Has each command read that is due, off the UI thread.
    pub(super) fn read_quotas(&mut self, cx: &mut Context<Self>) {
        // Neither may be found before the login shell has said where commands are.
        let startup = cx.try_global::<Startup>();
        if startup.is_some_and(|startup| startup.login_path == Some(LoginPath::Loading)) {
            return;
        }
        let open =
            self.popup == Some(Popup::Overview) || menubar_item::state(cx).unwrap_or_default();
        let clocks = (Instant::now(), now());
        if self.quotas.corral.begin(&quota::CORRAL_OFTEN, open, clocks) {
            let program = self.template.corral.clone();
            let read = move || quota::read_corral(&program, quota::CORRAL_LIMIT);
            Self::read_quota(read, cx, |quotas, read| {
                quotas.corral.done();
                quotas.quota.take_corral(read);
            });
        }
        if self.quotas.canter.begin(&quota::CANTER_OFTEN, open, clocks) {
            let read = || quota::read_canter(quota::CANTER, quota::CANTER_LIMIT);
            Self::read_quota(read, cx, |quotas, read| {
                quotas.canter.done();
                quotas.quota.take_canter(read);
            });
        }
    }

    fn read_quota<T: Send + 'static>(
        read: impl FnOnce() -> T + Send + 'static,
        cx: &mut Context<Self>,
        take: fn(&mut Quotas, T),
    ) {
        let read = cx.background_spawn(async move { read() });
        cx.spawn(async move |this, cx| {
            let read = read.await;
            let _ = this.update(cx, |this, cx| {
                take(&mut this.quotas, read);
                this.tell_menubar(cx);
                if this.popup == Some(Popup::Overview) {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The limits at the foot of the Overview, in the `room` right of the keys: without the times
    /// when it is narrow, then closer together, and then only the first.
    pub(super) fn overview_limits(
        &self,
        limits: &[Limit],
        room: f32,
        ui: &UiFont,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let s = ui.scale(1.0);
        let wide = |text: &str| ui_text_width(window, ui, text, TEXT, FontWeight::NORMAL) / s;
        // Figures of one width are a little wider than measured.
        let after = |text: &str| match text {
            "" => 0.0,
            text => APART + wide(text) + 3.0,
        };
        let later = |limit: &Limit| after(&limit.when) + after(&limit.age);
        let width = |count: usize, times: bool, gap: f32| -> f32 {
            let cells = limits[..count].iter().map(|limit| {
                let least = if gap == GAP { LEAST } else { 0.0 };
                let times = if times { later(limit) } else { 0.0 };
                let width = wide(&limit.label()) + after(&limit.amount) + times;
                gap + if limit.is_money() {
                    width
                } else {
                    width.max(least)
                }
            });
            cells.sum::<f32>() - gap
        };
        let count = limits.len();
        let ways = [(count, true, GAP), (count, false, GAP)].into_iter();
        let ways = ways.chain((1..=count).rev().map(|count| (count, false, TIGHT)));
        let fits =
            ways.filter(|&(count, times, gap)| count > 0 && width(count, times, gap) <= room);
        let (count, times, gap) = fits.into_iter().next()?;
        let cells = limits[..count].iter().enumerate().map(|(index, limit)| {
            let dimmer = self.overview_fg(|t| t.agents_dimmer);
            let later = [&limit.when, &limit.age];
            let later = later.into_iter().filter(|text| times && !text.is_empty());
            let line = quota_view::line(self.theme.overview(), ui, limit);
            div()
                .id(("overview-limit", index))
                .debug_selector(move || format!("overview-limit-{index}"))
                .relative()
                .when(gap == GAP && !limit.is_money(), |cell| {
                    cell.min_w(ui.px(LEAST))
                })
                .child(
                    div()
                        .flex()
                        .gap(ui.px(APART))
                        .child(limit.label())
                        .child(
                            div()
                                .text_color(quota_view::tone(self.theme.overview(), limit))
                                .child(limit.amount.clone()),
                        )
                        .children(later.map(|text| div().text_color(dimmer).child(text.clone()))),
                )
                .child(
                    // Money has no line, only its room.
                    line.mt(ui.px(5.0))
                        .when(limit.is_money(), |line| line.invisible()),
                )
                .on_hover(cx.listener(move |this, on: &bool, _, cx| {
                    let over = on.then_some(index);
                    // Another may have been told of first.
                    if *on || this.quotas.over == Some(index) {
                        this.quotas.over = over;
                        cx.notify();
                    }
                }))
                .when(self.quotas.over == Some(index), |cell| {
                    cell.child(quota_view::all(self.theme.overview(), ui, limit))
                })
        });
        Some(
            div()
                .ml_auto()
                .flex()
                .flex_shrink_0()
                .gap(ui.px(gap))
                .text_size(ui.px(TEXT))
                .line_height(ui.px(18.0))
                .whitespace_nowrap()
                .font_features(quota_view::even())
                .text_color(self.overview_fg(|t| t.agents_dim))
                .children(cells.collect::<Vec<_>>()),
        )
    }
}
