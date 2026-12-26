//! The window's part in the menu bar (DESIGN §13 P5-217): it tells the icon and the open panel what
//! the agents do, each time a machine's are read and whether or not it is drawn itself, and goes
//! where the panel leads. The icon and the panel are `menubar_item.rs`'s.
use super::*;
use crate::{
    menubar::{self, Go, Panel},
    menubar_item,
    menubar_view::Look,
    overview,
};

impl PaddockWindow {
    /// Says what the icon shows now, and what the panel lists while it is open. Without an icon
    /// nothing is worked out.
    pub(crate) fn tell_menubar(&mut self, cx: &mut Context<Self>) {
        let Some(open) = menubar_item::state(cx) else {
            self.menubar_titles = None;
            return;
        };
        let now = now();
        let panels = (0..self.seats.len()).map(|seat| self.parts(seat).0.read(cx).panel());
        let needs: usize = panels.map(|panel| overview::needs_you(panel, now)).sum();
        let needs = needs + self.looks.pictures().len();
        let unread = self.local_sidebar().read(cx).read_error().is_some();
        menubar_item::show(menubar::icon(needs, unread), cx);
        if open {
            self.read_quotas(cx);
            self.read_menubar_titles(cx);
            menubar_item::fill(self.menubar_list(cx), cx);
        } else {
            self.menubar_titles = None;
        }
    }

    fn menubar_list(&self, cx: &gpui::App) -> Panel {
        Panel::of(&self.overview_page(cx))
    }

    /// What the panel opens with, in the colours of paddock in front.
    pub fn menubar_look(&self, cx: &gpui::App) -> Look {
        Look {
            panel: self.menubar_list(cx),
            theme: self.theme(),
            mono: mono_font(&self.template),
        }
    }

    /// Where a row of the panel leads: an agent's pane, as the Inbox's `Open pane`; or the
    /// Overview, which stays when it is open.
    pub(crate) fn open_from_menubar(
        &mut self,
        go: &Go,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match go {
            Go::Agent(who) => {
                if self.popup.is_some() {
                    self.close_popup(window, cx);
                }
                let who = (who.machine.clone(), who.name.clone());
                self.open_pane_of(who, window, cx);
            }
            Go::Look(folder) => self.open_look(folder, window, cx),
            Go::More | Go::Overview => {
                if self.popup != Some(Popup::Overview) {
                    self.toggle_overview(window, cx);
                }
            }
        }
    }
}
