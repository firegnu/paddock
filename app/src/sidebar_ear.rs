//! The same microphone button beside the Inbox and above it in the collapsed strip.
use super::*;

impl Sidebar {
    pub(super) fn ear(&self, cx: &App) -> Option<gpui::Stateful<Div>> {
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
        let tip = if muted {
            "Muted · click to unmute"
        } else {
            "Listening · click to mute"
        };
        let tip = match ear.voice_line() {
            Some(line) => SharedString::from(format!("{tip}\n{line}")),
            None => tip.into(),
        };
        let radius = ui.px(7.0);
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
            .bg(color.opacity(if dim { 0.08 } else { 0.14 + 0.16 * level }))
            .when(level > 0.0 && !reduce_motion::on(), |ear| {
                ear.shadow(vec![
                    BoxShadow::new(px(0.0), px(0.0), color.opacity(0.12))
                        .spread_radius(ui.px(1.0 + 2.0 * level)),
                ])
            })
            .when(starting && !reduce_motion::on(), |ear| {
                ear.relative().child(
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
            .on_click(|_, _, cx| crate::voice_ui::toggle_mute(cx)),
        )
    }
}
