//! The same microphone button beside the Inbox and above it in the collapsed strip. On this
//! Mac's list it stands for the voice hub too (P5-209): its status dot, a ring while its pane is
//! the active one, and a right-click menu to show it.
use super::*;

/// The sidebar's ground round the hub's dot on the ear.
const HUB_DOT_RING: f32 = 2.0;
/// The ear's menu, at least this wide.
const EAR_MENU: f32 = 210.0;

impl Sidebar {
    /// The ear; `strip` in the collapsed strip, where its menu hangs to the right.
    pub(super) fn ear(&self, strip: bool, cx: &mut Context<Self>) -> Option<gpui::Stateful<Div>> {
        let muted = crate::voice_ui::muted(cx)?;
        let ui = UiFont::get(cx);
        let ear = crate::voice_ui::ear(cx);
        let level = f32::from(ear.level) / 10.0;
        // Dim while the local voice starts, breathing unless motion is reduced (P5-208).
        let starting = ear.starting();
        let dim = muted || ear.flashing || starting;
        let ink: Pick = if dim {
            |t| t.agents_dim
        } else {
            |t| t.agents_accent
        };
        let color = hsla(self.theme.fg(ink), 1.0);
        let accent = hsla(self.theme.fg(|t| t.agents_accent), 1.0);
        // The hub is this Mac's: another machine's list keeps the ear as it was.
        let local = self.remote.is_none();
        let hub = local
            .then(|| card::hub_mark(&self.listing.panel, now()))
            .flatten();
        let showing = self.on_show
            && hub
                .as_ref()
                .is_some_and(|hub| self.selected.as_deref() == Some(hub.name.as_str()));
        let mut tip = String::from(if muted {
            "Muted · click to unmute"
        } else {
            "Listening · click to mute"
        });
        if let Some(line) = ear.voice_line() {
            tip.push('\n');
            tip.push_str(&line);
        }
        if local {
            tip.push('\n');
            tip.push_str(&card::hub_tip(hub.as_ref()));
            tip.push_str("\nRight-click to show the hub");
        }
        let radius = ui.px(7.0);
        let open = local && matches!(self.floating, Some(Floating::Ear));
        let menu = open.then(|| Self::hung(self.ear_menu(muted, hub.as_ref(), &ui, cx), strip));
        let dot = hub.as_ref().filter(|hub| hub.dot).map(|hub| {
            let color = hsla(self.theme.fg(hub.look.color), 1.0);
            let breathing = hub.look.breathing && !reduce_motion::on();
            div()
                .absolute()
                .right(ui.px(-HUB_DOT_RING))
                .bottom(ui.px(-HUB_DOT_RING))
                .p(ui.px(HUB_DOT_RING))
                .rounded_full()
                .bg(hsla(self.theme.bg(|t| t.agents_bg), 1.0))
                .child(status_dot(color, breathing, &ui))
        });
        let press = cx.listener(|this, event: &MouseDownEvent, window, cx| {
            cx.stop_propagation();
            this.press_menu(Floating::Ear, event, window, cx);
        });
        Some(
            button(
                (&self.theme, color.opacity(0.25), ink),
                &ui,
                "voice-ear",
                (Icon::Ear { muted }, Pose::Rest, footer_icon::SIZE),
                tip,
                (COMPACT_BELL, COMPACT_BELL, 7.0),
                false,
            )
            .relative()
            .bg(color.opacity(if dim { 0.08 } else { 0.14 + 0.16 * level }))
            .when(level > 0.0 && !reduce_motion::on(), |ear| {
                ear.shadow(vec![
                    BoxShadow::new(px(0.0), px(0.0), color.opacity(0.12))
                        .spread_radius(ui.px(1.0 + 2.0 * level)),
                ])
            })
            .when(starting && !reduce_motion::on(), |ear| {
                ear.child(
                    div().absolute().inset_0().rounded(radius).with_animation(
                        "voice-starting",
                        Animation::new(Duration::from_millis(1600))
                            .repeat_synced()
                            .with_max_fps(30.0),
                        move |glow, delta| {
                            let rise = if delta < 0.5 { delta } else { 1.0 - delta };
                            glow.bg(color.opacity(0.18 * ease_in_out(rise * 2.0)))
                        },
                    ),
                )
            })
            // The hub's pane is the active one: an accent ring, as a folded group has (P5-209).
            .when(showing, |ear| {
                ear.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(radius)
                        .border(ui.px(1.5))
                        .border_color(accent),
                )
            })
            .children(dot)
            .when(local, |ear| ear.on_mouse_down(MouseButton::Right, press))
            .children(menu)
            .on_click(|_, _, cx| crate::voice_ui::toggle_mute(cx)),
        )
    }

    /// The ear's menu: show the hub, faded while there is none, and the microphone's switch.
    fn ear_menu(
        &self,
        muted: bool,
        hub: Option<&card::HubMark>,
        ui: &UiFont,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let theme = &*self.theme;
        let dim = hsla(theme.fg(|t| t.agents_dim), 1.0);
        let mark = match hub {
            Some(hub) => status_dot(hsla(theme.fg(hub.look.color), 1.0), false, ui),
            None => div().size(ui.px(DOT)).into_any_element(),
        };
        let tone = if hub.is_some() {
            crate::popover::Tone::Plain
        } else {
            crate::popover::Tone::Off
        };
        let show = crate::popover::marked_row(theme, ui, "ear-hub", mark, "Show Voice Hub", tone)
            .children(hub.map(|hub| div().flex_shrink_0().text_color(dim).child(hub.look.label)))
            .when_some(hub.cloned(), |row, hub| {
                row.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.close_floating(window, cx);
                    cx.emit(SidebarEvent::ShowHub {
                        name: hub.name.clone(),
                        metadata: AgentMetadata {
                            cwd: hub.cwd.clone(),
                            instance: hub.instance.clone(),
                        },
                    });
                }))
            });
        let mute = crate::popover::text_row(
            theme,
            ui,
            "ear-mute",
            if muted {
                "Unmute Microphone"
            } else {
                "Mute Microphone"
            },
            crate::popover::Tone::Plain,
        )
        .child(crate::popover::keys(
            theme,
            ui,
            &["⌥".into(), "⌘".into(), "M".into()],
        ))
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            this.close_floating(window, cx);
            crate::voice_ui::toggle_mute(cx);
        }));
        self.floated(crate::popover::panel(theme, ui), "ear-menu", cx)
            .min_w(ui.px(EAR_MENU))
            .mt(ui.px(4.0))
            .child(show)
            .child(crate::popover::rule(theme, ui))
            .child(mute)
    }

    /// Shows the voice hub in a tab of its own, or where it is open already, when this Mac has
    /// one (P5-209): the Agent menu's `Show Voice Hub`.
    pub fn show_hub(&mut self, cx: &mut Context<Self>) {
        let Some(hub) = self.listing.panel.hub().filter(|_| self.remote.is_none()) else {
            return;
        };
        cx.emit(SidebarEvent::ShowHub {
            name: hub.name.clone(),
            metadata: AgentMetadata {
                cwd: hub.cwd.clone(),
                instance: hub.instance.clone(),
            },
        });
    }

    /// There is a voice hub to show, on this Mac.
    pub fn has_hub(&self) -> bool {
        self.remote.is_none() && self.listing.panel.hub().is_some()
    }
}
