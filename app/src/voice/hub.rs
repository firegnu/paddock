//! The local voice hub owns all routing. Only the playback lock holder talks to it.
use super::listen::Transcript;
use crate::{
    agents::{Spell, Status},
    corral::{Agent, Client},
};
use std::{
    borrow::Cow,
    fs,
    io::Write,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

const NAME: &str = "voice/hub";
const RULES: &str = include_str!("../../assets/voice/AGENTS.md");
const TIMEOUT: Duration = Duration::from_secs(15);
const HUMAN_RETRY: Duration = Duration::from_secs(30);
const CHECK_AGAIN: Duration = Duration::from_millis(500);
const REPLY_TIMEOUT: Duration = Duration::from_secs(15);
const EARLY: &str = "（问题念完前听到的）";
const PAUSED: &str = "大主控已暂停，这句话没送出。";
const UNAVAILABLE: &str = "无法确认大主控的状态，请看屏幕。";

pub(crate) fn is_hub(agent: &Agent) -> bool {
    agent.labels.get("voice").and_then(|v| v.as_str()) == Some("hub")
}

// Only the reader knows whether a turn actually played, was skipped,
// or is still waiting for text. The worker sees only corral's idle state.
#[derive(Clone, Default)]
pub(super) struct ReplyProgress(Arc<Mutex<ReplyState>>);

#[derive(Default)]
struct ReplyState {
    current: Option<(Spell, Phase)>,
    last_end: Option<Instant>,
    asked: Option<Asked>,
}

/// What the hub was told last, for the Overview to show that it thinks (P5-206).
struct Asked {
    /// When something last came of it.
    since: Instant,
    /// How the hub idled as it took it; not yet while it waits to be delivered.
    before: Option<Spell>,
    /// The hub was seen at work since.
    worked: bool,
}

enum Phase {
    AwaitingText,
    Queued,
    Speaking,
    Skipped,
    Done { spoken: bool },
}

impl ReplyProgress {
    pub(super) fn awaiting_text(&self, spell: &Spell) {
        self.0.lock().unwrap().current = Some((spell.clone(), Phase::AwaitingText));
    }

    pub(super) fn blank(&self, spell: &Spell) {
        self.0.lock().unwrap().current = Some((spell.clone(), Phase::Done { spoken: false }));
    }

    pub(super) fn queued(&self, spell: &Spell) {
        self.0.lock().unwrap().current = Some((spell.clone(), Phase::Queued));
    }

    pub(super) fn started(&self, spell: &Spell) {
        if let Some((current, phase)) = self.0.lock().unwrap().current.as_mut()
            && current == spell
        {
            *phase = Phase::Speaking;
        }
    }

    // A failed line cannot skip a different reply still waiting for text or in the queue.
    pub(super) fn playback_failed(&self) {
        if let Some((_, phase @ Phase::Speaking)) = self.0.lock().unwrap().current.as_mut() {
            *phase = Phase::Skipped;
        }
    }

    pub(super) fn stopped(&self) {
        match self.0.lock().unwrap().current.as_mut() {
            Some((_, phase @ Phase::AwaitingText)) => *phase = Phase::Done { spoken: false },
            Some((_, phase @ (Phase::Queued | Phase::Speaking))) => *phase = Phase::Skipped,
            _ => {}
        }
    }

    pub(super) fn idle(&self, now: Instant) {
        let mut state = self.0.lock().unwrap();
        if let Some((_, phase @ (Phase::Speaking | Phase::Skipped))) = state.current.as_mut() {
            *phase = Phase::Done {
                spoken: matches!(phase, Phase::Speaking),
            };
            state.last_end = Some(now);
        }
    }

    fn asked(&self, before: Option<Spell>) {
        self.0.lock().unwrap().asked = Some(Asked {
            since: Instant::now(),
            before,
            worked: false,
        });
    }

    fn refused(&self) {
        self.0.lock().unwrap().asked = None;
    }

    /// Whether the hub is still at what it was told: until its reply is to be heard (`sounded`),
    /// or until it stops with none. It is not waited for without end.
    pub(super) fn thinking(
        &self,
        hub: Option<(Spell, Status)>,
        sounded: bool,
        now: Instant,
    ) -> bool {
        let mut state = self.0.lock().unwrap();
        let ReplyState { current, asked, .. } = &mut *state;
        let Some(Asked {
            since,
            before,
            worked,
        }) = asked
        else {
            return false;
        };
        match &hub {
            Some((_, Status::Working | Status::Starting)) => {
                (*since, *worked) = (now, true);
                return true;
            }
            // It may go on: a long tool says nothing either.
            Some((_, Status::Stalled)) => return false,
            _ => {}
        }
        let waits = now.saturating_duration_since(*since) < REPLY_TIMEOUT;
        // What it idles as now tells of an earlier turn until it took these words.
        let answered = before.as_ref().is_some_and(|before| match &hub {
            Some((spell, _)) => spell != before,
            None => *worked,
        });
        let phase = current.as_ref().and_then(|(spell, phase)| {
            (hub.as_ref().is_some_and(|(now, _)| now == spell)).then_some(phase)
        });
        let thinks = match phase {
            _ if !answered => waits,
            Some(Phase::AwaitingText) => waits,
            Some(Phase::Queued) => true,
            Some(Phase::Speaking) => !sounded,
            Some(Phase::Skipped | Phase::Done { .. }) | None => false,
        };
        if !thinks {
            *asked = None;
        }
        thinks
    }

    // Decide whether to wait and whether to mark the line from the same snapshot.
    fn message<'a>(
        &self,
        line: &'a Transcript,
        spell: &Spell,
        turn_started: Option<f64>,
        enabled_at: f64,
        elapsed: Duration,
    ) -> Option<Cow<'a, str>> {
        let state = self.0.lock().unwrap();
        let phase = state
            .current
            .as_ref()
            .and_then(|(current, phase)| (current == spell).then_some(phase));
        let spoken = match phase {
            // A failed turn has no announcement to wait for.
            _ if spell.failed => false,
            Some(Phase::Done { spoken }) => *spoken,
            _ if turn_started.is_none_or(|turn| turn < enabled_at) => false,
            None | Some(Phase::AwaitingText) if elapsed >= REPLY_TIMEOUT => false,
            _ => return None,
        };
        let unheard = turn_started.is_some() && !spoken;
        Some(
            if unheard || state.last_end.is_some_and(|end| line.first < end) {
                Cow::Owned(format!("{EARLY}{}", line.text))
            } else {
                Cow::Borrowed(&line.text)
            },
        )
    }
}

/// One FIFO and one worker, so a later confirmation cannot pass an earlier instruction.
pub(crate) struct Hub {
    lines: mpsc::Sender<Transcript>,
    reply: ReplyProgress,
    pub notices: mpsc::Receiver<&'static str>,
    cancel: Arc<AtomicBool>,
}

impl Hub {
    pub fn open(program: &str, dir: PathBuf, reader: &super::Reader) -> Self {
        let client = Client::local(program);
        let (lines, next) = mpsc::channel();
        let (say, notices) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker = Worker {
            client,
            dir,
            cancel: cancel.clone(),
            notices: say,
            reply: reader.hub_reply.clone(),
            enabled_at: reader.enabled_at,
        };
        thread::spawn(move || {
            let mut wait = |mut delay: Duration| {
                // Voice can be turned off during the human-input grace period.
                while !delay.is_zero() && !worker.cancel.load(Ordering::Relaxed) {
                    let step = delay.min(CHECK_AGAIN);
                    thread::sleep(step);
                    delay -= step;
                }
            };
            worker.open();
            while let Ok(first) = next.recv() {
                worker.batch(std::iter::once(first).chain(next.try_iter()), &mut wait);
            }
        });
        Self {
            lines,
            reply: reader.hub_reply.clone(),
            notices,
            cancel,
        }
    }

    pub fn send(&self, line: Transcript) {
        self.reply.asked(None);
        let _ = self.lines.send(line);
    }
}

impl Drop for Hub {
    fn drop(&mut self) {
        // Cancel our client calls and forget unsent speech. The hub itself stays alive.
        self.cancel.store(true, Ordering::Relaxed);
    }
}

fn write_rules(dir: &Path) -> std::io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    let path = dir.join("AGENTS.md");
    if fs::read(&path).is_ok_and(|old| old == RULES.as_bytes()) {
        return Ok(());
    }
    fs::File::options()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)?
        .write_all(RULES.as_bytes())
}

fn locate(client: &Client, cancel: &AtomicBool) -> anyhow::Result<Option<Agent>> {
    #[derive(serde::Deserialize)]
    struct Listing {
        agents: Vec<Agent>,
    }
    let list: Listing = serde_json::from_value(client.json(&["ls"], TIMEOUT, cancel)?)?;
    let mut live = list
        .agents
        .iter()
        .filter(|a| a.state.as_deref() != Some("exited"));
    let mut hubs = live.clone().filter(|a| is_hub(a));
    let hub = hubs.next();
    anyhow::ensure!(hubs.next().is_none(), "multiple voice hubs");
    anyhow::ensure!(
        hub.is_some() || !live.any(|a| a.name == NAME),
        "voice name in use"
    );
    Ok(hub.cloned())
}

struct Worker {
    client: Client,
    dir: PathBuf,
    cancel: Arc<AtomicBool>,
    notices: mpsc::Sender<&'static str>,
    reply: ReplyProgress,
    enabled_at: f64,
}

impl Worker {
    fn open(&self) {
        // Even a running hub should find the latest instructions on its next launch.
        if let Err(message) = self.sync_rules().and_then(|_| {
            if locate(&self.client, &self.cancel)
                .map_err(|_| UNAVAILABLE)?
                .is_none()
            {
                self.start()?;
            }
            Ok(())
        }) {
            let _ = self.notices.send(message);
        }
    }

    fn sync_rules(&self) -> Result<(), &'static str> {
        write_rules(&self.dir).map_err(|_| "无法写入大主控的工作目录。")
    }

    fn start(&self) -> Result<(), &'static str> {
        if self.cancel.load(Ordering::Relaxed) {
            return Ok(());
        }
        let dir = self.dir.to_str().ok_or(UNAVAILABLE)?;
        self.client
            .json(
                &[
                    "start",
                    NAME,
                    "--cwd",
                    dir,
                    "--label",
                    "voice=hub",
                    "--",
                    "canter",
                    "--yolo",
                ],
                TIMEOUT,
                &self.cancel,
            )
            .map_err(|_| "大主控没有启动成功，请看屏幕。")?;
        Ok(())
    }

    fn idle(&self, hub: &Agent) -> Result<Option<Agent>, &'static str> {
        if hub.starting {
            return Ok(None);
        }
        let status = self
            .client
            .json(&["status", &hub.name], TIMEOUT, &self.cancel)
            .map_err(|_| UNAVAILABLE)?;
        let mut agent: Agent = serde_json::from_value(status).map_err(|_| UNAVAILABLE)?;
        if !is_hub(&agent)
            || matches!((&hub.instance, &agent.instance), (Some(a), Some(b)) if a != b)
        {
            return Err(UNAVAILABLE);
        }
        if agent.paused {
            return Err(PAUSED);
        }
        match agent.state.as_deref() {
            Some("idle") => {
                // Match the sidebar's merge of ls and status when either omits fields.
                agent.name.clone_from(&hub.name);
                if agent.instance.is_none() {
                    agent.instance.clone_from(&hub.instance);
                }
                Ok(Some(agent))
            }
            Some("working" | "starting") => Ok(None),
            Some("blocked") => Err("大主控在等你处理，请看屏幕。这句话没送出。"),
            _ => Err(UNAVAILABLE),
        }
    }

    // Include lines that arrived during a retry, until the FIFO is empty.
    fn batch(&self, lines: impl Iterator<Item = Transcript>, wait: &mut impl FnMut(Duration)) {
        let mut human_warned = false;
        for line in lines {
            if self.cancel.load(Ordering::Relaxed) {
                break;
            }
            if let Err(message) = self.deliver(&line, &mut human_warned, wait, Instant::now) {
                self.reply.refused();
                let _ = self.notices.send(message);
            }
        }
    }

    fn deliver(
        &self,
        line: &Transcript,
        human_warned: &mut bool,
        wait: &mut impl FnMut(Duration),
        now: impl Fn() -> Instant,
    ) -> Result<(), &'static str> {
        let mut started = false;
        let mut busy_warned = false;
        let mut waiting: Option<(Spell, Instant)> = None;
        while !self.cancel.load(Ordering::Relaxed) {
            let Some(hub) = locate(&self.client, &self.cancel).map_err(|_| UNAVAILABLE)? else {
                if started {
                    return Err(UNAVAILABLE);
                }
                self.sync_rules()?;
                self.start()?;
                started = true;
                continue;
            };
            let Some(idle) = self.idle(&hub)? else {
                waiting = None;
                wait(CHECK_AGAIN);
                continue;
            };
            let spell = Spell::new(&idle);
            let at = now();
            let since = match &waiting {
                Some((old, since)) if old == &spell => *since,
                _ => at,
            };
            // Always derive the outgoing argument from the original, even on retries.
            let Some(text) = self.reply.message(
                line,
                &spell,
                idle.turn_started,
                self.enabled_at,
                at.duration_since(since),
            ) else {
                waiting = Some((spell, since));
                wait(CHECK_AGAIN);
                continue;
            };
            if self.cancel.load(Ordering::Relaxed) {
                break;
            }
            let Err(refused) = self.client.send(&hub.name, &text, &self.cancel) else {
                self.reply.asked(Some(spell));
                break;
            };
            // Retry only explicit refusals before writing. Never replay an uncertain send.
            match refused.code.as_deref() {
                Some("not_idle" | "state_changed") => {
                    if !busy_warned {
                        let _ = self.notices.send("大主控正忙，这句话等它空下来再送。");
                        busy_warned = true;
                    }
                    wait(CHECK_AGAIN);
                }
                Some("human_active") => {
                    if !*human_warned {
                        let _ = self.notices.send("刚才有人操作了大主控，等三十秒再送。");
                        *human_warned = true;
                    }
                    wait(HUMAN_RETRY);
                }
                Some("draft_not_submitted") => {
                    return Err("这句话留在大主控输入框里，会跟下一句一起送出");
                }
                Some("paused") => return Err(PAUSED),
                _ => return Err("无法确认大主控收到这句话，请看屏幕。"),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
