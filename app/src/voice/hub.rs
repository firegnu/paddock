//! The local voice hub owns all routing. Only the playback lock holder talks to it.
use crate::corral::{Agent, Client};
use std::{
    fs,
    io::Write,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

const NAME: &str = "paddock/voice";
const RULES: &str = include_str!("../../assets/voice/AGENTS.md");
const TIMEOUT: Duration = Duration::from_secs(15);
const PAUSED: &str = "大主控已暂停，这句话没送出。";
const UNAVAILABLE: &str = "无法确认大主控的状态，请看屏幕。";

pub(crate) fn is_hub(agent: &Agent) -> bool {
    agent.labels.get("voice").and_then(|v| v.as_str()) == Some("hub")
}

/// One FIFO and one worker, so a later confirmation cannot pass an earlier instruction.
pub(crate) struct Hub {
    lines: mpsc::Sender<String>,
    pub notices: mpsc::Receiver<&'static str>,
    cancel: Arc<AtomicBool>,
}

impl Hub {
    pub fn open(program: &str, dir: PathBuf) -> Self {
        let client = Client::local(program);
        let (lines, next) = mpsc::channel::<String>();
        let (say, notices) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let quitting = cancel.clone();
        thread::spawn(move || {
            deliver(&client, &dir, None, &quitting, &say);
            for line in next {
                if quitting.load(Ordering::Relaxed) {
                    break;
                }
                deliver(&client, &dir, Some(&line), &quitting, &say);
            }
        });
        Self {
            lines,
            notices,
            cancel,
        }
    }

    pub fn send(&self, line: String) {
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

fn deliver(
    client: &Client,
    dir: &Path,
    text: Option<&str>,
    cancel: &AtomicBool,
    notices: &mpsc::Sender<&'static str>,
) {
    if let Err(message) = try_deliver(client, dir, text, cancel, notices) {
        let _ = notices.send(message);
    }
}

fn try_deliver(
    client: &Client,
    dir: &Path,
    text: Option<&str>,
    cancel: &AtomicBool,
    notices: &mpsc::Sender<&'static str>,
) -> Result<(), &'static str> {
    let mut started = false;
    let mut wait_for_idle = false;
    while !cancel.load(Ordering::Relaxed) {
        let Some(hub) = locate(client, cancel).map_err(|_| UNAVAILABLE)? else {
            if started {
                return Err(UNAVAILABLE);
            }
            write_rules(dir).map_err(|_| "无法写入大主控的工作目录。")?;
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            client
                .json(
                    &[
                        "start",
                        NAME,
                        "--cwd",
                        dir.to_str().ok_or(UNAVAILABLE)?,
                        "--label",
                        "voice=hub",
                        "--",
                        "canter",
                        "--yolo",
                    ],
                    TIMEOUT,
                    cancel,
                )
                .map_err(|_| "大主控没有启动成功，请看屏幕。")?;
            if text.is_none() {
                break;
            }
            started = true;
            continue;
        };
        let Some(text) = text else { break };
        if !hub.starting {
            let status = client
                .json(&["status", &hub.name], TIMEOUT, cancel)
                .map_err(|_| UNAVAILABLE)?;
            let agent: Agent = serde_json::from_value(status).map_err(|_| UNAVAILABLE)?;
            if !is_hub(&agent)
                || matches!((&hub.instance, &agent.instance), (Some(a), Some(b)) if a != b)
            {
                return Err(UNAVAILABLE);
            }
            if agent.paused {
                return Err(PAUSED);
            }
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let sent = match agent.state.as_deref() {
                Some("idle") => Some(client.send(&hub.name, text, cancel)),
                Some("working") if !wait_for_idle && agent.can_steer() => {
                    Some(client.steer(&hub.name, text, cancel))
                }
                Some("working" | "starting") => None,
                Some("blocked") => return Err("大主控在等你处理，请看屏幕。这句话没送出。"),
                _ => return Err(UNAVAILABLE),
            };
            if let Some(result) = sent {
                let Err(refused) = result else { break };
                match refused.code.as_deref() {
                    // Rejected before writing. A transport error or uncertain receipt
                    // must never replay the user's words (including confirmations).
                    Some("not_idle" | "state_changed" | "unsupported_steer" | "unsupported") => {
                        if !wait_for_idle {
                            let _ = notices.send("大主控正忙，这句话等它空下来再送。");
                            wait_for_idle = true;
                        }
                    }
                    Some("human_active") => return Err("有人正在大主控窗口输入，这句话没送出。"),
                    Some("paused") => return Err(PAUSED),
                    _ => return Err("无法确认大主控收到这句话，请看屏幕。"),
                }
            }
        }
        thread::sleep(Duration::from_millis(500));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
