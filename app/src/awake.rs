//! Keep this Mac awake while its agents work (DESIGN §13 P5-228).
use crate::{
    agents::{Panel, Status},
    config::Config,
    sidebar::Sidebar,
};
use gpui::{App, Global};

#[cfg(not(test))]
mod activity;

#[cfg(test)]
mod activity {
    pub struct Activity;
    pub fn begin() -> Activity {
        Activity
    }
}

struct Awake {
    enabled: bool,
    working: bool,
    activity: Option<activity::Activity>,
}

impl Global for Awake {}

impl Awake {
    fn sync(&mut self) {
        if self.enabled && self.working {
            self.activity.get_or_insert_with(activity::begin);
        } else {
            self.activity = None;
        }
    }
}

/// Only the app installs this, never the shot example.
pub fn install(config: &Config, cx: &mut App) {
    cx.set_global(Awake {
        enabled: config.keep_awake,
        working: false,
        activity: None,
    });
}

pub(crate) fn apply(config: &Config, cx: &mut App) {
    if cx.has_global::<Awake>() {
        let awake = cx.global_mut::<Awake>();
        awake.enabled = config.keep_awake;
        awake.sync();
    }
}

/// Run on the sidebar's existing tick, even when no new result arrived or the window is hidden.
pub(crate) fn poll(sidebar: &Sidebar, read_at: Option<f64>, now: f64, cx: &mut App) {
    if sidebar.remote().is_some() || !cx.has_global::<Awake>() {
        return;
    }
    let working = working(sidebar.panel(), read_at, now);
    if working != cx.global::<Awake>().working {
        let awake = cx.global_mut::<Awake>();
        awake.working = working;
        awake.sync();
    }
}

#[cfg(test)]
pub(crate) fn held(cx: &App) -> bool {
    cx.global::<Awake>().activity.is_some()
}

// A failed read leaves both the previous panel and its last successful read time in place.
fn working(panel: &Panel, read_at: Option<f64>, now: f64) -> bool {
    read_at.is_some_and(|at| now - at < 300.0)
        && panel.agents.iter().any(|agent| {
            matches!(
                panel.shown(agent, now),
                Status::Working | Status::Starting | Status::Stalled
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::corral::Agent;

    fn agent(state: &str) -> Agent {
        Agent {
            state: Some(state.into()),
            ..Agent::default()
        }
    }

    #[test]
    fn starting_and_working_count_even_when_stalled_but_not_paused() {
        let mut panel = Panel::default();
        panel.agents = vec![
            agent("blocked"),
            agent("idle"),
            agent("exited"),
            Agent::default(),
            Agent {
                last_event: Some("StopFailure".into()),
                ..agent("idle")
            },
            Agent {
                error: Some("unreadable".into()),
                ..agent("working")
            },
        ];
        assert!(!working(&panel, Some(500.0), 500.0));
        for state in ["starting", "working"] {
            panel.agents.push(agent(state));
            assert!(working(&panel, Some(500.0), 500.0));
            let stalled = panel.agents.last_mut().unwrap();
            stalled.started = Some(1.0);
            stalled.last_output = Some(1.0);
            assert!(working(&panel, Some(500.0), 500.0));
            panel.agents.last_mut().unwrap().paused = true;
            assert!(!working(&panel, Some(500.0), 500.0));
        }
    }

    #[test]
    fn a_missing_listing_expires_after_five_minutes_until_the_next_good_read() {
        let mut panel = Panel::default();
        panel.agents.push(agent("working"));
        assert!(working(&panel, Some(10.0), 309.9));
        assert!(!working(&panel, Some(10.0), 310.0));
        assert!(working(&panel, Some(311.0), 311.0));
    }
}
