//! Draws paddock's window into a PNG without showing it, for the before and after pictures of a
//! change to what it looks like (DESIGN §13 P5-221). Everything in it is made up: agents from a
//! `corral` written for the run, a repository made for it, a home of its own. It never reads the
//! user's agents, settings or layout, and no window opens. `--look FOLDER` puts a copy of a folder of
//! pictures with its `look.json` (id P1-1) in the repository, for the user's row, card and window.
//! `--asks` picks what the agent that waits asks, `--limits` what is left of the agents' limits, and
//! `--mouse` where the mouse is, in points of the window drawn. `--chat` opens an agent's pane on
//! its chat, with a made-up conversation (P5-230). `--swarm` opens a swarm's table, or with `new`
//! has a ranch that starts one (P5-265). `--quiet` leaves no agents, the last of a day's
//! made-up runs having stopped that many hours ago, for the picture on an empty Overview (P5-242);
//! `--hour` is the hour it is of, and `--at` the second it is captured at. `--private` takes another
//! repository, without task files in Git, for the Kanban's private tasks (P5-253). Repeat `--do` to
//! try the change in that window, keeping a picture after each step (P5-226).
//!
//! ```sh
//! cargo run --example shot -- --out after.png --layer kanban --light --size 1440x900
//! ```
use anyhow::{Context as _, Result, anyhow, bail, ensure};
use gpui::{
    AnyWindowHandle, AppContext as _, Focusable, HeadlessAppContext, Keystroke, Modifiers,
    ModifiersChangedEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    PlatformInput, Point, ScrollDelta, ScrollWheelEvent, point, px, size,
};
use paddock::{
    config::{self, Config},
    control::{Caller, Message, Operation, Records},
    fonts::UiFont,
    kanban_loop, kanban_private,
    layout_state::{Content, Layout, SavedNode, SavedSwarm, SavedTab, Store},
    menu,
    menubar_view::{self, PanelEvent, PanelView},
    right_panel::{self, Tab},
    theme::Theme,
    view::{Launch, OpenLink, Options, TerminalView},
    window::{NewShell, PaddockWindow},
    windows,
};
#[path = "shot/chat.rs"]
mod chat;
use chat::Scene;
#[path = "shot/swarm.rs"]
mod swarm;
use std::{
    fs,
    os::unix::fs::PermissionsExt as _,
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
    time::{Duration, Instant, UNIX_EPOCH},
};

const HELP: &str = "shot --out FILE.png [--layer none|overview|menubar|kanban|inbox|settings|look] [--look FOLDER] [--light] [--theme NAME] [--pane AGENT] \
[--asks command|long|wide|question|questions|nothing] [--limits plenty|low|used-up|old|unknown|missing] [--mouse X,Y] \
[--chat idle|working|asking|approval|unsupported|typing|merged|long] \
[--swarm new|old|refused|first|talk|stuck|starting|review|done|unclosed|draft|nothing|asked|redraft|answered|unanswered|expired|unaskable|lost|unknown|opening|unread|past|past-only|tasks|build|build-old|models|groups-opening|groups-untold|groups|groups-failed|groups-headless|groups-head-stuck|groups-meeting|groups-asks-you|groups-asks-main|groups-missed|groups-again|groups-stood|groups-done|groups-followed|groups-answered|groups-30|\
writes-reading|writes-plan|writes-plan-ten|writes|writes-checking|writes-limit|writes-stuck|writes-waiting|writes-left|writes-broken|writes-question|writes-finishing|writes-done|writes-telling|writes-untold|writes-yours|writes-missing|writes-expired|writes-lost|writes-ten|writes-swapped|writes-busy|writes-old|writes-past|HOW-MANY] \
[--quiet HOURS] [--hour 17:30] [--at SECONDS] [--private new|tasks] \
[--size WIDTHxHEIGHT] [--ui-size PX] [--sidebar WIDTH] [--right WIDTH] [--workspaces] [--icons FOLDER] [--do 'STEP']...
--workspaces adds more repositories and agents, in workspaces and in none.
--right is how wide the right sidebar is: from 680 the board has its columns side by side.
--theme is any theme by its name in the settings, not Lagoon; --light is Lagoon Light.
--pane has that agent in the pane, such as paddock/main, not a shell.
--icons draws the kinds' icons from a folder such as ~/.config/paddock/icons, not the silhouettes;
pictures with them stay out of the repository.
--swarm past has one open in the sidebar after others that are closed, for Past Swarms…; past-only has
the closed ones alone, and new has none.
--swarm tasks has swarms on the board's tasks, each standing another way, for --layer kanban.
--swarm build has tasks for a swarm to write, P1-3 and P1-4, for --layer kanban, P1-4 with how it was
split in it still; build-old is that with a ranch that cannot run one.
--swarm asked has a follow-up just asked, redraft its draft, answered its conclusion; unanswered was
stopped and expired ran out of time. done takes one and goes through these in some seconds;
unaskable refuses it.
--swarm unclosed is done, and the first Close swarm leaves two of its agents.
--swarm opening has its agents before ranch tells of it; unread is one ranch cannot read.
--swarm old is new with a ranch that cannot choose models; models has several of a kind at the table.
--swarm groups has 15 in three groups, one of them waiting for the user; groups-30 is 30 in six, the
others are how such a one goes on. new with 4 claude, 4 codex and 3 agy starts one that goes through
all of it: its groups talk from the 5th second, the leads meet from the 40th, and it is done at the
70th. groups-asks-you and groups-asks-main have a question of the head lead's that takes one answer;
groups-missed one it did not wait for any longer; groups-again a group sent back to it, which comes
to nothing in groups-stood. groups-done takes a follow-up, whose conclusion comes after 8 seconds.
--swarm writes-plan and the others that begin so are one that writes P1-2 at its moments: its plan
can be started, made anew (another comes after 4 seconds) and its limits changed, one of its agents
ended, and it stopped and closed. writes-busy is ten at sixteen parts,
and writes-plan-ten their plan; writes-old is
writes-done from a ranch that wrote down nobody's times. writes-telling is writes-done whose
controller is told 20 seconds later, in writes-untold who opened it is gone, in writes-yours it is the
user, and writes-missing lacks a part. writes-past has such ones in Past Swarms… alone.
--swarm starting has one agent waiting at startup. With --layer inbox the table stays in the background.
--quiet leaves no agents: --layer overview is then a picture, of --hour, --at so long after it began.
--private new is a repository with no tasks, not asked yet who they are for; its controller works a
few seconds on what it is sent, then says it is done. --private tasks has some in every group.
Steps run after --layer and --mouse in the front window (coordinates in points):
  click X,Y | double X,Y | drag X,Y X,Y | move X,Y | scroll X,Y DY (points, negative scrolls down)
  key cmd-shift-a | type TEXT | wait SECONDS
  suggest FILE (paddock/main hands over the swarm in that JSON, as by paddock ctl swarm suggest)
Use --do 'key cmd' before a click for a Command-click, e.g. on a terminal link.
Each step saves FILE-01.png, FILE-02.png, ... and the last also saves FILE.png.";

#[derive(Debug, PartialEq)]
enum Step {
    Click(Point<Pixels>),
    Double(Point<Pixels>),
    Drag(Point<Pixels>, Point<Pixels>),
    Move(Point<Pixels>),
    Scroll(Point<Pixels>, f32),
    Key(Keystroke),
    Type(String),
    Wait(Duration),
    /// A swarm a controller sets up, in this file (P5-277).
    Suggest(PathBuf),
}

fn step(text: &str) -> Result<Step> {
    fn number(s: &str) -> Result<f32> {
        let value = s.parse::<f32>()?;
        ensure!(value.is_finite(), "expected a finite number");
        Ok(value)
    }
    fn position(s: &str) -> Result<Point<Pixels>> {
        let (x, y) = s.split_once(',').context("expected X,Y")?;
        let (x, y) = (number(x)?, number(y)?);
        ensure!(x >= 0.0 && y >= 0.0, "negative window position");
        Ok(point(px(x), px(y)))
    }
    if let Some(words) = text.strip_prefix("type ") {
        ensure!(!words.is_empty(), "expected text to type");
        return Ok(Step::Type(words.into()));
    }
    if let Some(file) = text.strip_prefix("suggest ") {
        return Ok(Step::Suggest(file.trim().into()));
    }
    let parts: Vec<_> = text.split_whitespace().collect();
    Ok(match parts.as_slice() {
        ["click", at] => Step::Click(position(at)?),
        ["double", at] => Step::Double(position(at)?),
        ["drag", start, end] => Step::Drag(position(start)?, position(end)?),
        ["move", at] => Step::Move(position(at)?),
        ["scroll", at, dy] => Step::Scroll(position(at)?, number(dy)?),
        ["key", name] => {
            let key = Keystroke::parse(name)?;
            let bare = Keystroke {
                key: key.key.clone(),
                ..Default::default()
            };
            ensure!(
                key.key.chars().count() == 1
                    || matches!(key.key.as_str(), "space" | "tab" | "platform")
                    || paddock::keys::key_event(&bare).is_some(),
                "unknown key {name}"
            );
            Step::Key(key)
        }
        ["wait", seconds] => Step::Wait(Duration::try_from_secs_f64(seconds.parse()?)?),
        _ => bail!(
            "expected click, double, drag, move, scroll, key, type, wait or suggest and its arguments (see --help)"
        ),
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Layer {
    None,
    Overview,
    /// The panel under the menu bar icon, alone and as tall as what is in it.
    Menubar,
    Kanban,
    Inbox,
    Settings,
    Look,
}

struct Ask {
    out: PathBuf,
    layer: Layer,
    look: Option<PathBuf>,
    /// What the waiting agent asks, by its name in [`waiting`].
    asks: String,
    /// What `corral quota` and `canter` say, by its name in [`limits`].
    limits: String,
    mouse: Option<(f32, f32)>,
    steps: Vec<(String, Step)>,
    /// The theme, by its name in the settings.
    theme: String,
    size: (f32, f32),
    ui_size: Option<f32>,
    /// The sidebar's width, from the config file.
    sidebar: Option<f32>,
    /// The right sidebar's.
    right: Option<f32>,
    /// More repositories and agents, in workspaces and in none (P5-227).
    workspaces: bool,
    /// The folder with the kinds' original icons (P5-244).
    icons: Option<PathBuf>,
    /// The chat on show and how its agent stands.
    chat: Option<Scene>,
    /// The swarm whose table is on show.
    swarm: Option<swarm::Scene>,
    /// The agent in the pane, not a shell.
    pane: Option<String>,
    /// No agents, and since how many hours; the hour of the Overview's picture then, and how many
    /// seconds into it it is captured.
    quiet: Option<f64>,
    hour: Option<f64>,
    at: Option<f64>,
    /// A repository for private tasks, and whether it has some.
    private: Option<bool>,
}

fn ask(mut args: impl Iterator<Item = String>) -> Result<Ask> {
    let mut out = None;
    let mut ask = Ask {
        out: PathBuf::new(),
        layer: Layer::None,
        look: None,
        asks: "command".into(),
        limits: "plenty".into(),
        mouse: None,
        steps: Vec::new(),
        theme: "lagoon".into(),
        size: (1440.0, 900.0),
        ui_size: None,
        sidebar: None,
        right: None,
        workspaces: false,
        icons: None,
        chat: None,
        swarm: None,
        pane: None,
        quiet: None,
        hour: None,
        at: None,
        private: None,
    };
    while let Some(arg) = args.next() {
        let mut value = || args.next().with_context(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--out" => out = Some(std::path::absolute(value()?)?),
            "--look" => ask.look = Some(std::path::absolute(value()?)?),
            "--light" => ask.theme = "lagoon-light".into(),
            "--theme" => ask.theme = value()?,
            "--do" => {
                let n = ask.steps.len() + 1;
                let text = value().with_context(|| format!("step {n}"))?;
                let action = step(&text).with_context(|| format!("step {n} ({text:?})"))?;
                ask.steps.push((text, action));
            }
            "--asks" => {
                ask.asks = value()?;
                waiting(&ask.asks)?;
            }
            "--limits" => {
                ask.limits = value()?;
                limits(&ask.limits)?;
            }
            "--mouse" => {
                let text = value()?;
                let (x, y) = text.split_once(',').context("--mouse takes 700,850")?;
                ask.mouse = Some((x.parse()?, y.parse()?));
            }
            "--ui-size" => ask.ui_size = Some(value()?.parse()?),
            "--sidebar" => ask.sidebar = Some(value()?.parse()?),
            "--right" => ask.right = Some(value()?.parse()?),
            "--workspaces" => ask.workspaces = true,
            "--icons" => ask.icons = Some(value()?.into()),
            "--pane" => ask.pane = Some(value()?),
            "--chat" => ask.chat = Some(Scene::read(&value()?)?),
            "--swarm" => ask.swarm = Some(swarm::Scene::read(&value()?)?),
            "--quiet" => ask.quiet = Some(value()?.parse()?),
            "--hour" => {
                let text = value()?;
                let (hour, minute) = text.split_once(':').unwrap_or((&text, "0"));
                ask.hour = Some(hour.parse::<f64>()? + minute.parse::<f64>()? / 60.0);
            }
            "--at" => ask.at = Some(value()?.parse()?),
            "--private" => {
                ask.private = Some(match value()?.as_str() {
                    "new" => false,
                    "tasks" => true,
                    other => bail!("--private takes no {other}\n{HELP}"),
                })
            }
            "--size" => {
                let text = value()?;
                let (width, height) = text.split_once('x').context("--size takes 1440x900")?;
                ask.size = (width.parse()?, height.parse()?);
            }
            "--layer" => {
                ask.layer = match value()?.as_str() {
                    "none" => Layer::None,
                    "overview" => Layer::Overview,
                    "menubar" => Layer::Menubar,
                    "kanban" => Layer::Kanban,
                    "inbox" => Layer::Inbox,
                    "settings" => Layer::Settings,
                    "look" => Layer::Look,
                    other => bail!("no layer {other}\n{HELP}"),
                }
            }
            _ => bail!("{HELP}"),
        }
    }
    ask.out = out.context(HELP)?;
    Ok(ask)
}

#[test]
fn steps_are_checked_in_order_before_drawing() {
    let parse = |steps: &[&str]| {
        let args = ["--out", "out.png"].into_iter();
        ask(args
            .chain(steps.iter().flat_map(|s| ["--do", *s]))
            .map(str::to_owned))
    };
    let valid = parse(&[
        "click 1,2",
        "drag 1,2 3,4",
        "move 3.5,4",
        "scroll 3,4 -24",
        "key cmd-shift-a",
        "type 你好  世界",
        "wait 0.25",
    ]);
    let steps = valid.unwrap().steps;
    assert_eq!(steps.len(), 7);
    assert_eq!(steps[3].1, Step::Scroll(point(px(3.0), px(4.0)), -24.0));
    assert_eq!(steps[5].1, Step::Type("你好  世界".into()));
    assert_eq!(steps[6].1, Step::Wait(Duration::from_millis(250)));
    for bad in [
        "click 1",
        "drag 1,2",
        "move NaN,2",
        "scroll 1,2 x",
        "key cmd-",
        "type",
        "wait -1",
        "tap 1,2",
    ] {
        let Err(error) = parse(&["key up", bad]) else {
            panic!("accepted {bad:?}");
        };
        assert!(error.to_string().contains("step 2"), "{error:#}");
    }
}

/// What the waiting agent asks, as `corral status` says it: `,"command":…` or `,"questions":…`.
fn waiting(asks: &str) -> Result<String> {
    let question = |header: &str, question: &str, options: &[&str]| {
        let options: Vec<_> = options
            .iter()
            .map(|label| serde_json::json!({ "label": label }))
            .collect();
        serde_json::json!({ "header": header, "question": question, "options": options })
    };
    let orb = question(
        "Orb",
        "With several displays, where should the orb sit?",
        &["Display with the menu bar", "With the pointer"],
    );
    let (field, value) = match asks {
        "nothing" => return Ok(String::new()),
        "command" => (
            "command",
            serde_json::json!({ "text": "cargo test -p corral-core --all-targets", "truncated": false }),
        ),
        "long" => {
            let mut text = "cat > notes/release.md <<END\n".to_owned();
            for step in 1..=40 {
                text += &format!("{step}. Check part {step} of the release\n");
            }
            (
                "command",
                serde_json::json!({ "text": text + "END", "truncated": true }),
            )
        }
        "wide" => {
            let files: Vec<String> = (1..=120).map(|n| format!("src/part-{n}.rs")).collect();
            let text = format!("rustfmt --check {}", files.join(" "));
            (
                "command",
                serde_json::json!({ "text": text, "truncated": false }),
            )
        }
        "question" => (
            "questions",
            serde_json::json!({ "items": [orb], "truncated": false }),
        ),
        "questions" => {
            let size = question(
                "Size",
                "How large should it be?",
                &["Small", "Medium", "Large"],
            );
            let quiet = question(
                "Quiet",
                "Should it hide while another app is in full screen, so that it is never over a film or a talk?",
                &["Hide it", "Keep it, but fainter", "Ask each time"],
            );
            (
                "questions",
                serde_json::json!({ "items": [orb, size, quiet], "truncated": true }),
            )
        }
        other => bail!("--asks takes no {other}\n{HELP}"),
    };
    Ok(format!(",\"{field}\":{value}"))
}

/// What `corral quota` and `canter balance --json` write; none of canter's without a canter.
fn limits(which: &str) -> Result<(String, Option<String>)> {
    let now = UNIX_EPOCH.elapsed().map_or(0.0, |time| time.as_secs_f64());
    let (claude, codex, yuan) = match which {
        "plenty" => ((62.0, 41.0), Some(360.0), ("86.20", "10.00", "76.20")),
        "low" => ((86.0, 47.0), Some(360.0), ("14.30", "0.00", "14.30")),
        "used-up" => ((100.0, 52.0), Some(360.0), ("86.20", "10.00", "76.20")),
        "old" => ((62.0, 41.0), Some(11_000.0), ("86.20", "10.00", "76.20")),
        "unknown" => ((62.0, 41.0), None, ("86.20", "10.00", "76.20")),
        "missing" => {
            let old = r#"{"ok":false,"error":"usage","message":"unknown command"}"#;
            return Ok((old.into(), None));
        }
        other => bail!("--limits takes no {other}\n{HELP}"),
    };
    let (hour, day) = (3600.0, 86_400.0);
    let (five, week) = (300, 10_080);
    let window = |group: Option<&str>, minutes: i32, used: f64, resets: Option<f64>, ago: f64| {
        serde_json::json!({
            "id": "sample", "group": group, "minutes": minutes, "used_percent": used,
            "resets_at": resets.map(|after| (now + after).round()), "at": now - ago,
        })
    };
    let of = |name: &str, windows: Vec<serde_json::Value>| {
        let reason = windows.is_empty().then_some("no_data");
        serde_json::json!({ "name": name, "reason": reason, "windows": windows })
    };
    let (gemini, others) = (Some("Gemini Models"), Some("Claude and GPT models"));
    let codex = codex.map(|ago| window(None, week, 35.0, Some(2.1 * day), ago));
    let corral = serde_json::json!({ "ok": true, "now": now, "providers": [
        of("claude", vec![
            window(None, five, claude.0, Some(1.4 * hour), 130.0),
            window(None, week, claude.1, Some(1.8 * day), 130.0),
        ]),
        of("codex", codex.into_iter().collect()),
        of("agy", vec![
            window(gemini, five, 20.0, Some(2.2 * hour), 250.0),
            window(gemini, week, 12.0, Some(4.5 * day), 250.0),
            window(others, five, 0.0, None, 250.0),
            window(others, week, 0.0, None, 250.0),
        ]),
    ]});
    let canter = serde_json::json!({
        "status": "ok", "provider": "deepseek", "available": true, "fetchedAt": (now - 250.0) * 1000.0,
        "balances": [{ "currency": "CNY", "total": yuan.0, "granted": yuan.1, "toppedUp": yuan.2 }],
    });
    Ok((corral.to_string(), Some(canter.to_string())))
}

/// A home, a repository and a `corral` for the run, gone with it.
struct Stage {
    home: PathBuf,
    /// The repository's name, and its folder's.
    name: &'static str,
}

impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.home);
    }
}

const TASKS: [(&str, &str, &str); 5] = [
    ("P1-1", "New icons", ""),
    ("P1-2", "Search in the sidebar", ""),
    ("P1-3", "Read replies aloud", "优先：高\n"),
    ("P1-4", "Remember the window's place", ""),
    ("P1-5", "Export the timeline", "依赖：P1-3\n"),
];

/// The private tasks of `--private tasks`: id, title, a line of its head, its details, and the
/// stage and plan of one that has left Queued.
type PrivateTask = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    Option<(&'static str, Option<&'static str>)>,
);
const PRIVATE: [PrivateTask; 7] = [
    (
        "OR-1",
        "Sort the harvest table by date",
        "",
        "- 按日期倒着排\n",
        Some(("done", Some("plans/harvest-table-sort.md"))),
    ),
    (
        "OR-2",
        "Export the query result as CSV",
        "优先：高\n",
        "- 导出 CSV\n",
        Some(("to_review", Some("plans/query-export-csv.md"))),
    ),
    (
        "OR-3",
        "Show who edited a block last",
        "待用户：Show the full name or initials?\n",
        "- 写上最后是谁改的\n",
        Some(("in_progress", None)),
    ),
    (
        "OR-4",
        "Remember the last filter on the orders page",
        "优先：高\n",
        "- 记住筛选\n",
        None,
    ),
    (
        "OR-5",
        "Load the map only when it is on screen",
        "",
        "- 晚点再加载地图\n",
        None,
    ),
    (
        "OR-6",
        "Group markers that overlap on the map",
        "依赖：OR-5\n",
        "- 重叠的合起来\n",
        None,
    ),
    (
        "OR-7",
        "Tidy the settings page",
        "优先：低\n",
        "- 收拾设置页\n",
        None,
    ),
];

/// The controller of `--private`, in place of its `ls`, `status`, `reply` and `send`: once sent a
/// task it works on it for a while, then says it is done.
const ORCHARD: &str = r#""ls "*|"status orchard/main"|"reply orchard/main")
    state=STATE at=AT said='Which one is next?'
    if [ -s "$HOME/sent" ]; then
        read -r id at < "$HOME/sent"
        state=working
        if [ $(($(/bin/date +%s) - at)) -ge 9 ]; then
            state=idle at=$((at + 9))
            said="It works, with a test for it.\\n\\nPlan: plans/query-export-csv.md\\nDONE $id"
        fi
    fi
    one=$(printf '{"ok":true,"name":"orchard/main","kind":"claude","instance":"i","cwd":"%s","state":"%s","started":%s,"turn_started":%s,"state_started":%s,"last_output":%s,"labels":{"role":"controller"},"title":"The orders page"}' "$HOME/orchard" "$state" AT "$at" "$at" "$(/bin/date +%s)")
    case "$1" in
    ls) printf '{"ok":true,"agents":[%s]}\n' "$one" ;;
    status) printf '%s\n' "$one" ;;
    reply) printf '{"ok":true,"text":"%s","at":%s}\n' "$said" "$at" ;;
    esac ;;
"send orchard/main")
    task=${3#开始做 }
    printf '%s %s\n' "${task%%（*}" "$(/bin/date +%s)" > "$HOME/sent"
    echo '{"ok":true}' ;;"#;

/// The further agents `--workspaces` adds: name, kind, directory, state, how long, and the rest.
const MORE: [(&str, &str, &str, &str, f64, &str); 8] = [
    (
        "lantern/main",
        "claude",
        "lantern",
        "idle",
        9.0,
        r#","labels":{"role":"controller","effort":"high"}"#,
    ),
    (
        "tide/main",
        "claude",
        "tide",
        "idle",
        1500.0,
        r#","labels":{"role":"controller","effort":"high"}"#,
    ),
    (
        "reef/main",
        "claude",
        "reef",
        "idle",
        600.0,
        r#","labels":{"role":"controller","effort":"high"}"#,
    ),
    (
        "reef/dev",
        "codex",
        "reef",
        "idle",
        7200.0,
        r#","labels":{"effort":"medium"}"#,
    ),
    (
        "gull/docs",
        "codex",
        "gull",
        "idle",
        4000.0,
        r#","labels":{"effort":"medium"}"#,
    ),
    (
        "gull/parser",
        "claude",
        "gull",
        "working",
        75.0,
        r#","labels":{"effort":"high"},"last_tool":"Edit","title":"Parsing the second table""#,
    ),
    (
        "moss/main",
        "pi",
        "moss",
        "idle",
        300.0,
        r#","labels":{"role":"controller"}"#,
    ),
    ("scratch", "claude", "notes", "idle", 7300.0, ""),
];

/// The runs `--quiet` makes up, from the last to stop: kind, how long before that it stopped, and
/// how long it worked, in hours.
const RUNS: [(&str, f64, f64); 9] = [
    ("codex", 0.0, 3.2),
    ("claude", 0.3, 2.4),
    ("canter", 1.1, 0.4),
    ("codex", 2.0, 0.9),
    ("pi", 2.6, 1.6),
    ("claude", 4.0, 4.5),
    ("agy", 5.2, 0.7),
    ("kimi", 7.5, 1.2),
    ("codex", 9.0, 2.0),
];

impl Stage {
    fn set(ask: &Ask, limits: (String, Option<String>)) -> Result<Stage> {
        let home = std::env::temp_dir().join(format!("paddock-shot-{}", std::process::id()));
        fs::create_dir(&home)?;
        fs::set_permissions(&home, fs::Permissions::from_mode(0o700))?;
        let stage = Stage {
            home: home.canonicalize()?,
            name: if ask.private.is_some() {
                "orchard"
            } else {
                "paddock"
            },
        };
        if let Some(from) = &ask.icons {
            let to = stage.home.join(".config/paddock/icons");
            fs::create_dir_all(&to)?;
            for file in fs::read_dir(from)? {
                let file = file?;
                fs::copy(file.path(), to.join(file.file_name()))?;
            }
        }
        let bin = stage.home.join("bin");
        fs::create_dir(&bin)?;
        // SAFETY: the first thing `main` does, before any other thread is there.
        unsafe {
            for (key, _) in std::env::vars_os() {
                let name = key.to_string_lossy();
                // Settings can edit each agent's instructions, including at the
                // environment overrides in instructions::path.
                if [
                    "CORRAL",
                    "PADDOCK",
                    "SADDLE",
                    "CLAUDE",
                    "XDG_",
                    "GIT_",
                    "CODEX_HOME",
                    "PI_CODING_AGENT_DIR",
                    "KIMI_CODE_HOME",
                    "CANTER_HOME",
                ]
                .iter()
                .any(|own| name.starts_with(own))
                {
                    std::env::remove_var(&key);
                }
            }
            std::env::set_var("HOME", &stage.home);
            std::env::set_var("XDG_RUNTIME_DIR", &stage.home);
            std::env::set_var("XDG_STATE_HOME", stage.home.join("state"));
            std::env::set_var("CORRAL_HOME", stage.home.join(".corral"));
            std::env::set_var("PADDOCK_NO_ACTIVATE", "1");
            std::env::set_var("PADDOCK_NO_TRASH", "1");
            std::env::remove_var("BASH_ENV");
            std::env::remove_var("ENV");
            std::env::set_var("PATH", std::env::join_paths([&bin])?);
        }
        let repo = stage.repo();
        if let Some(tasks) = ask.private {
            stage.orchard(tasks)?;
        } else {
            fs::create_dir_all(repo.join("docs/任务"))?;
            for (id, title, more) in TASKS {
                let (doer, split) = swarm::for_swarm(ask.swarm, id);
                let text = format!(
                    "# 任务：{title}\n\n依据：样例\n{doer}{more}\n## 要做的\n- 样例\n{split}"
                );
                fs::write(repo.join(format!("docs/任务/{id}-sample.md")), text)?;
            }
            stage.git(&["init", "-q", "-b", "main"])?;
            stage.git(&["add", "."])?;
            stage.git(&["commit", "-q", "-m", "Tasks"])?;
            for id in ["p1-1", "p1-2"] {
                let place = stage.home.join(id).display().to_string();
                stage.git(&["worktree", "add", "-q", "-b", id, &place])?;
            }
        }
        if ask.workspaces {
            stage.workspaces()?;
        }
        if let Some(look) = &ask.look {
            let folder = stage.pictures();
            fs::create_dir_all(&folder)?;
            for entry in fs::read_dir(look)? {
                let entry = entry?;
                fs::copy(entry.path(), folder.join(entry.file_name()))?;
            }
        }
        let script = |name: &str, text: &str| -> Result<()> {
            let path = bin.join(name);
            fs::write(&path, text)?;
            fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
            Ok(())
        };
        script("corral", &stage.corral(ask, &limits.0)?)?;
        if let Some(said) = limits.1 {
            let text = format!(
                "#!/bin/sh\n[ \"$*\" = 'balance --json' ] || exit 1\nprintf '%s\\n' '{said}'\n"
            );
            script("canter", &text)?;
        }
        // No system commands on PATH, even 'open' (view/links.rs) and 'ssh'. Record
        // attempts here as the caller may suppress a failed command's error.
        for program in ["open", "ssh", "ranch", "cairn"] {
            script(
                program,
                r#"#!/bin/sh
printf 'cannot run %s %s in shot\n' "${0##*/}" "$*" >> "$HOME/blocked"
exit 1
"#,
            )?;
        }
        if ask.swarm.is_some() {
            script("ranch", &swarm::ranch())?;
        }
        // kanban::delete_draft requires a successful check of this individual path on
        // main before it calls NSFileManager. Listing the whole directory is read-only.
        script(
            "git",
            r#"#!/bin/sh
case "$*" in
  *"ls-tree -z --name-only refs/heads/main -- docs/任务/"?*)
    echo 'cannot move a draft to the system Trash in shot' >> "$HOME/blocked"
    exit 1 ;;
esac
case "$PWD/" in
  "$HOME/"*) ;;
  *) [ "$*" = --version ] || { echo 'cannot run git outside the sample in shot' >> "$HOME/blocked"; exit 1; } ;;
esac
exec /usr/bin/git "$@"
"#,
        )?;
        // Reading::start must open this as a writable file before creating any audio.
        fs::create_dir_all(config::default_path().with_file_name("voice.lock"))?;
        fs::write(stage.home.join("calls"), "")?;
        fs::write(stage.home.join("ranch-calls"), "")?;
        fs::write(stage.home.join("blocked"), "")?;
        Ok(stage)
    }

    fn check(&self, cx: &mut HeadlessAppContext) -> Result<()> {
        let blocked = fs::read_to_string(self.home.join("blocked"))?;
        ensure!(blocked.is_empty(), "{}", blocked.trim());
        let config = Config::load(&config::default_path())?;
        ensure!(
            !config.read_replies_aloud,
            "cannot use the microphone or play audio in shot"
        );
        ensure!(
            config.open_files_with.trim().is_empty(),
            "cannot use an external file opener in shot"
        );
        ensure!(
            cx.update(|cx| cx.read_from_clipboard().is_none()),
            "cannot copy to the system clipboard in shot"
        );
        if let Some(reason) = cx.update(|cx| cx.try_global::<Blocked>().map(|b| b.0)) {
            bail!(reason);
        }
        Ok(())
    }

    // Each call is argc followed by its arguments, NUL-separated so spaces, line
    // breaks and empty arguments survive. Show the same grouping on the command line.
    fn report(&self) -> Result<()> {
        for (program, calls) in [("corral", "calls"), ("ranch", "ranch-calls")] {
            let calls = fs::read_to_string(self.home.join(calls))?;
            let mut fields = calls.split_terminator('\0');
            while let Some(count) = fields.next() {
                let args = fields.by_ref().take(count.parse()?);
                println!("{program} {}", shell_words::join(args));
            }
        }
        Ok(())
    }

    fn repo(&self) -> PathBuf {
        self.home.join(self.name)
    }

    /// The repository of `--private`: two plans and no task files; with `tasks`, private ones kept
    /// as paddock keeps them, one of them waited for by the Loop.
    fn orchard(&self, tasks: bool) -> Result<()> {
        let repo = self.repo();
        fs::create_dir_all(repo.join("plans"))?;
        for plan in ["harvest-table-sort", "query-export-csv"] {
            fs::write(repo.join(format!("plans/{plan}.md")), "# Plan\n")?;
        }
        self.git(&["init", "-q", "-b", "main"])?;
        self.git(&["add", "."])?;
        self.git(&["commit", "-q", "-m", "Plans"])?;
        if !tasks {
            return Ok(());
        }
        let now = UNIX_EPOCH.elapsed()?.as_secs();
        let kept = kanban_private::kept_path().context("no state directory")?;
        let mut private = kanban_private::Private::load(Some(kept.clone()));
        private.choose(&repo, kanban_private::Choice::Private);
        let folder = private.folder(&repo).context("no folder")?;
        fs::create_dir_all(&folder)?;
        let mut steps = serde_json::Map::new();
        for (n, (id, title, more, details, step)) in (1..).zip(PRIVATE) {
            let text = format!(
                "# 任务：{title}\n\n2026-01-01，用户在看板上新建。\n{more}\n## 要做的\n{details}"
            );
            fs::write(folder.join(format!("{id}.md")), text)?;
            if let Some((stage, plan)) = step {
                let ago = 4000 / (n * n);
                let step = serde_json::json!({
                    "stage": stage, "sent": now - ago - 600, "since": now - ago, "plan": plan,
                });
                steps.insert(id.to_owned(), step);
            }
        }
        let all = serde_json::json!({ &*repo.to_string_lossy(): {
            "tasks": "private", "steps": steps,
        }});
        fs::write(kept, all.to_string())?;
        let mut loops = kanban_loop::Loops::load(kanban_loop::kept_path());
        loops.put(
            &repo,
            kanban_loop::Loop {
                on: true,
                tasks: vec!["OR-4".into()],
                sent: Some(kanban_loop::Sent {
                    id: "OR-2".into(),
                    at: (now - 1600) as f64,
                    nudged: None,
                }),
                ..Default::default()
            },
        );
        Ok(())
    }

    /// More repositories, and the workspaces they are in, for `--workspaces`: one with a
    /// controller and two it started beside one agent alone, and a repository without any, by name
    /// before both; one with two of those; one named as its one repository (P5-243); and several
    /// with no agent, some starred.
    fn workspaces(&self) -> Result<()> {
        let at = |name: &str| self.home.join(name);
        fs::create_dir(at("notes"))?;
        for repo in ["lantern", "tide", "gull", "moss", "reef"] {
            fs::create_dir(at(repo))?;
            self.git_in(&at(repo), &["init", "-q", "-b", "main"])?;
        }
        fs::write(at("tide/draft.txt"), "")?;
        // Commits over the last months, for Activity: read in at once, as hundreds of `git
        // commit` are slow, and set off git's housekeeping, which gets in the way of the next.
        let now = UNIX_EPOCH.elapsed()?.as_secs();
        // Busy weeks and quiet ones, and a day's luck: the ridges as high as they come (P5-243).
        let busy = [1, 1, 2, 2, 4, 7, 9, 8, 6, 3, 4, 6, 5, 8, 10, 11, 9, 10, 8];
        let mut history = String::new();
        for day in (0..130u64).rev() {
            let week = (130 - day) / 7;
            let luck = (day * 2_654_435_761 % 97) % 11;
            for _ in 0..busy[week.min(18) as usize] * (3 + luck) / 7 {
                let who = format!("Sample <sample@example.com> {} +0000", now - day * 86_400);
                history += &format!(
                    "commit refs/heads/main\nauthor {who}\ncommitter {who}\ndata 4\nWork\n"
                );
            }
        }
        let import = self.home.join("tide.history");
        fs::write(&import, history)?;
        let done = Command::new("/usr/bin/git")
            .args(["fast-import", "--quiet"])
            .current_dir(at("tide"))
            .stdin(fs::File::open(&import)?)
            .status()?;
        ensure!(done.success(), "git fast-import: {done}");
        for repo in ["lantern", "tide", "gull", "moss", "reef"] {
            self.git_in(&at(repo), &["commit", "-q", "--allow-empty", "-m", "Start"])?;
        }
        let workspace = |name: &str, repos: &[&str], starred: bool, ago: u64| {
            let repos: Vec<PathBuf> = repos.iter().map(|repo| at(repo)).collect();
            serde_json::json!({
                "name": name, "repos": repos, "agents": [], "starred": starred, "used": now - ago,
            })
        };
        let all = serde_json::json!([
            workspace("Field-Kit", &["almanac", "lantern", "paddock"], true, 60),
            workspace("Harbor", &["buoy", "tide", "winch"], false, 60),
            workspace("Reef", &["reef"], true, 60),
            workspace("demo-menubar", &["menubar"], true, 90_000),
            workspace("demo-runner", &["runner"], true, 90_000),
            workspace("side-tools", &["clip", "ruler"], true, 90_000),
            workspace("voice-lab", &["voice"], true, 90_000),
            workspace("old-site", &["site"], false, 900_000),
            workspace("reading", &[], false, 1_900_000),
        ]);
        let path = paddock::workspaces::path().context("no state directory")?;
        fs::create_dir_all(path.parent().context("no state directory")?)?;
        fs::write(path, all.to_string())?;
        Ok(())
    }

    /// Where the pictures to look at go.
    fn pictures(&self) -> PathBuf {
        self.repo().join(".git/paddock/look/P1-1")
    }

    fn git(&self, args: &[&str]) -> Result<()> {
        self.git_in(&self.repo(), args)
    }

    fn git_in(&self, dir: &Path, args: &[&str]) -> Result<()> {
        let who = [
            "-c",
            "user.name=Sample",
            "-c",
            "user.email=sample@example.com",
        ];
        let output = Command::new("/usr/bin/git")
            .env("PATH", "/usr/bin:/bin")
            .args(who)
            .args(args)
            .current_dir(dir)
            .output()?;
        ensure!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(())
    }

    fn corral(&self, ask: &Ask, limits: &str) -> Result<String> {
        let now = UNIX_EPOCH.elapsed().map_or(0.0, |time| time.as_secs_f64());
        let agent = |name: &str, kind: &str, cwd: &Path, state: &str, ago: f64, more: &str| {
            let at = now - ago;
            format!(
                r#"{{"ok":true,"name":"{name}","kind":"{kind}","instance":"i","cwd":"{}","state":"{state}","started":{},"turn_started":{at},"state_started":{at},"last_output":{now}{more}}}"#,
                cwd.display(),
                now - 9000.0,
            )
        };
        let home = |name: &str| self.home.join(name);
        let mut agents = vec![
            agent(
                "paddock/main",
                "claude",
                &self.repo(),
                "idle",
                120.0,
                r#","labels":{"role":"controller"},"title":"Reviewing P1-1""#,
            ),
            agent(
                "paddock/icons",
                "codex",
                &home("p1-1"),
                "working",
                260.0,
                r#","labels":{"task":"P1-1"},"last_tool":"cargo test""#,
            ),
            agent(
                "paddock/search",
                "claude",
                &home("p1-2"),
                "blocked",
                90.0,
                &format!(r#","labels":{{"task":"P1-2"}}{}"#, waiting(&ask.asks)?),
            ),
        ];
        let mut names = vec!["paddock/main", "paddock/icons", "paddock/search"];
        if ask.private.is_some() {
            agents.clear();
            names = vec!["orchard/main"];
        }
        if ask.workspaces {
            for (name, kind, cwd, state, ago, more) in MORE {
                agents.push(agent(name, kind, &home(cwd), state, ago, more));
                names.push(name);
            }
        }
        // paddock/main is as its chat has it.
        let mut talk = "";
        let orchard;
        if let Some(tasks) = ask.private {
            let state = if tasks { "working" } else { "idle" };
            let at = (now - 200.0).round().to_string();
            orchard = ORCHARD.replace("STATE", state).replace("AT", &at);
            talk = &orchard;
        }
        if let Some(scene) = ask.chat {
            chat::write(scene, &self.home, &self.repo(), now)?;
            agents[0] = fs::read_to_string(self.home.join("chat/status"))?;
            talk = chat::CORRAL;
            // Of its kind none can be read yet.
            let no = "\"supports\":{\"transcript\":false,\"answer\":false},\"last_tool\"";
            agents[1] = agents[1].replace("\"last_tool\"", no);
        }
        let mut listed = agents.join(",");
        let table;
        if let Some(scene) = ask.swarm {
            swarm::write(scene, &self.home, &self.repo(), now)?;
            table = swarm::CORRAL.replace("LISTED", &listed);
            talk = &table;
        }
        let mut history = Vec::new();
        if let Some(quiet) = ask.quiet {
            listed.clear();
            history.extend(RUNS.iter().enumerate().map(|(nth, (kind, before, long))| {
                let end = now - (quiet + before) * 3600.0;
                let start = end - long * 3600.0;
                serde_json::json!({
                    "name": "paddock/dev", "kind": kind, "instance": format!("run-{nth}"),
                    "cwd": self.repo(), "labels": {}, "started_by": null,
                    "started": start, "ended": end,
                    "segments": [{ "state": "working", "start": start, "end": end }],
                })
            }));
        }
        let history = serde_json::Value::Array(history);
        let status = |(name, agent): (&str, &String)| {
            format!("\"status {name}\") printf '%s\\n' '{agent}' ;;")
        };
        let status: Vec<String> = names.iter().copied().zip(&agents).map(status).collect();
        let attach: Vec<String> = names.iter().map(|n| format!("\"attach {n}\"")).collect();
        Ok(format!(
            r#"#!/bin/sh
case "$1 $2" in
"ls "*|"status "*|"reply "*|"quota "*|"history "*|"read "*|"wait "*|"transcript "*|"--version "*|"integration status") ;;
*) printf '%s\0' "$#" "$@" >> "$HOME/calls" ;;
esac
case "$1 $2" in
{talk}
"ls "*) printf '%s\n' '{{"ok":true,"agents":[{}]}}' ;;
{}
"reply "*) echo '{{"ok":true,"text":"The icons are drawn and the tests pass.","at":{now}}}' ;;
quota*) printf '%s\n' '{limits}' ;;
"history --since") echo '{{"ok":true,"now":{now},"agents":{history}}}' ;;
"send "*) echo '{{"ok":true}}' ;;
{})
    printf '\033[1;32m%s\033[0m\r\n' "$2"
    case "$2" in
        paddock/main) printf 'Reviewing P1-1\r\nThe icons are drawn and the tests pass.\r\n' ;;
        paddock/icons) printf 'Drawing the new icons\r\nRunning cargo test...\r\n' ;;
        paddock/search) printf 'Search in the sidebar\r\nWaiting for your answer.\r\n' ;;
    esac
    exec /bin/cat ;;
*) echo '{{"ok":false,"error":"sample","message":"not in the sample"}}'; exit 1 ;;
esac
"#,
            listed,
            status.join("\n"),
            attach.join("|")
        ))
    }
}

/// The saved layout to open: one shell's pane in the repository, and Kanban beside it if asked.
fn layout(stage: &Stage, ask: &Ask) -> Layout {
    let table = ask.swarm.filter(|scene| scene.there()).map(|_| SavedTab {
        tree: SavedNode::Pane { pane: 0 },
        active: 0,
        panes: vec![Content::Empty],
    });
    let swarms = table.iter().map(|_| SavedSwarm {
        tab: 1,
        pane: 0,
        id: swarm::ID.into(),
    });
    let swarms = swarms.collect();
    let mut tabs = vec![SavedTab {
        tree: SavedNode::Pane { pane: 0 },
        active: 0,
        panes: vec![
            match ask.chat.map(|scene| scene.agent()).or(ask.pane.as_deref()) {
                Some(name) => Content::Agent {
                    name: name.into(),
                    cwd: None,
                    instance: None,
                },
                None => Content::Shell {
                    cwd: stage.repo().display().to_string(),
                },
            },
        ],
    }];
    tabs.extend(table);
    Layout {
        version: 1,
        active_tab: if ask.layer == Layer::Inbox {
            0
        } else {
            tabs.len() - 1
        },
        tabs,
        swarms,
        sidebar_collapsed: false,
        right_sidebar: right_panel::Saved {
            open: ask.layer == Layer::Kanban,
            tab: Tab::Kanban,
            width: ask
                .right
                .unwrap_or_else(|| right_panel::Saved::default().width),
            ..Default::default()
        },
        activity_folded: false,
        sidebar_folded: Default::default(),
        window_size: Default::default(),
        machines: Default::default(),
        chats: ask
            .chat
            .iter()
            .map(|scene| (None, scene.agent().to_owned()))
            .collect(),
        chat_width: None,
    }
}

/// A shell that only shows a few lines.
fn shell(stage: &Stage) -> Result<String> {
    let path = stage.home.join("bin/zsh");
    fs::write(
        &path,
        format!(
            "#!/bin/sh\nprintf '\\033[32m~/{}\\033[0m main\\r\\n$ cargo test\\r\\n\\033[1mtest result: ok.\\033[0m 214 passed; 0 failed\\r\\n$ '\nexec /bin/cat\n",
            stage.name
        ),
    )?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?;
    Ok(path.display().to_string())
}

/// A step may open a window or close the one the input went to.
fn go_on(cx: &mut HeadlessAppContext, time: Duration) -> Result<()> {
    let began = Instant::now();
    let mut last = began;
    while began.elapsed() < time {
        std::thread::sleep(Duration::from_millis(20));
        // All the time that went by, what drawing took of it too.
        let now = Instant::now();
        cx.advance_clock(now - last);
        last = now;
        cx.run_until_parked();
        for handle in cx.update(|cx| cx.windows()) {
            cx.update_window(handle, |_, window, _| window.refresh())?;
        }
        cx.run_until_parked();
    }
    Ok(())
}

/// TestPlatform remembers explicit raises but doesn't raise new windows or restore the
/// previous one on close. Keep the open windows in order, with the front one last.
fn front(cx: &mut HeadlessAppContext, stack: &mut Vec<AnyWindowHandle>) -> Result<AnyWindowHandle> {
    let (open, active) = cx.update(|cx| (cx.windows(), cx.active_window()));
    stack.retain(|w| open.contains(w));
    if let Some(active) = active.filter(|w| stack.contains(w)) {
        stack.retain(|w| *w != active);
        stack.push(active);
    }
    for window in open {
        if !stack.contains(&window) {
            stack.push(window);
        }
    }
    let shown = *stack.last().context("no window left open")?;
    if Some(shown) != active {
        cx.update_window(shown, |_, window, _| window.activate_window())?;
        cx.run_until_parked();
    }
    Ok(shown)
}

/// Hands the window the swarm in `file`, as from paddock/main by `paddock ctl swarm suggest`.
fn suggest(cx: &mut HeadlessAppContext, shown: AnyWindowHandle, file: &Path) -> Result<()> {
    let suggestion = serde_json::from_slice(&fs::read(file)?)?;
    let message = Message {
        instance: String::new(),
        request_id: Some("shot".into()),
        caller: Caller {
            name: Some("paddock/main".into()),
            corral_instance: Some("i".into()),
            ..Caller::default()
        },
        operation: Operation::Suggest { suggestion },
    };
    let main = shown.downcast::<PaddockWindow>();
    let main = main.context("not paddock's window")?;
    cx.update(|cx| {
        main.update(cx, |main, window, cx| {
            main.control(&message, &Records::default(), window, cx)
        })
    })?;
    go_on(cx, Duration::from_secs(1))?;
    let said = cx.update(|cx| main.update(cx, |main, window, cx| main.control_tick(window, cx)))?;
    let taken = said.iter().any(|(_, said)| said["state"] == "waiting");
    ensure!(taken, "it was not taken: {said:?}");
    Ok(())
}

fn perform(cx: &mut HeadlessAppContext, shown: AnyWindowHandle, action: &Step) -> Result<()> {
    let event = |cx: &mut HeadlessAppContext, input| -> Result<()> {
        cx.update_window(shown, |_, window, cx| {
            window.dispatch_event(input, cx);
        })?;
        cx.run_until_parked();
        Ok(())
    };
    let (area, modifiers) =
        cx.update_window(shown, |_, w, _| (w.viewport_size(), w.modifiers()))?;
    let inside = |at: &Point<Pixels>| at.x < area.width && at.y < area.height;
    let movement = |position, pressed_button| {
        PlatformInput::MouseMove(MouseMoveEvent {
            position,
            pressed_button,
            modifiers,
        })
    };
    if let Step::Click(at)
    | Step::Double(at)
    | Step::Drag(at, _)
    | Step::Move(at)
    | Step::Scroll(at, _) = action
    {
        ensure!(
            inside(at) && !matches!(action, Step::Drag(_, end) if !inside(end)),
            "position outside the front window"
        );
        event(cx, movement(*at, None))?;
    }
    match action {
        Step::Wait(time) => return go_on(cx, *time),
        Step::Suggest(file) => return suggest(cx, shown, file),
        Step::Key(key) if key.key == "platform" => {
            event(
                cx,
                PlatformInput::ModifiersChanged(ModifiersChangedEvent {
                    modifiers: Modifiers::command(),
                    ..Default::default()
                }),
            )?;
        }
        Step::Key(key) => {
            ensure!(
                !(key.modifiers.platform && matches!(key.key.as_str(), "c" | "v" | "x")),
                "cannot use the system clipboard in shot"
            );
            cx.update_window(shown, |_, window, cx| -> Result<()> {
                if window
                    .context_stack()
                    .iter()
                    .any(|c| c.contains(menu::BROWSER))
                    && (key.key == "enter" || key.modifiers.platform && key.key == "r")
                {
                    bail!("cannot load web pages in shot");
                }
                window.dispatch_keystroke(key.clone(), cx);
                Ok(())
            })??;
        }
        Step::Type(words) => {
            // A single text commit, including spaces and non-Latin text. No clipboard.
            let input = Keystroke {
                key_char: Some(words.clone()),
                ..Default::default()
            };
            let accepted =
                cx.update_window(shown, |_, window, cx| window.dispatch_keystroke(input, cx))?;
            ensure!(accepted, "no text input has focus");
        }
        Step::Move(_) => {}
        Step::Scroll(at, dy) => {
            event(
                cx,
                PlatformInput::ScrollWheel(ScrollWheelEvent {
                    position: *at,
                    delta: ScrollDelta::Pixels(point(px(0.0), px(*dy))),
                    modifiers,
                    ..Default::default()
                }),
            )?;
        }
        Step::Click(at) | Step::Double(at) | Step::Drag(at, _) => {
            if modifiers.platform {
                // Terminal file links are checked off the UI thread on hover.
                go_on(cx, Duration::from_millis(150))?;
            }
            let clicks = if matches!(action, Step::Double(_)) {
                2
            } else {
                1
            };
            for click_count in 1..=clicks {
                event(
                    cx,
                    PlatformInput::MouseDown(MouseDownEvent {
                        position: *at,
                        click_count,
                        modifiers,
                        ..Default::default()
                    }),
                )?;
                let end = if let Step::Drag(_, end) = action {
                    event(cx, movement((*at + *end) * 0.5, Some(MouseButton::Left)))?;
                    event(cx, movement(*end, Some(MouseButton::Left)))?;
                    *end
                } else {
                    *at
                };
                event(
                    cx,
                    PlatformInput::MouseUp(MouseUpEvent {
                        position: end,
                        click_count,
                        modifiers,
                        ..Default::default()
                    }),
                )?;
            }
            if modifiers.platform {
                event(cx, PlatformInput::ModifiersChanged(Default::default()))?;
            }
        }
    }
    go_on(cx, Duration::from_millis(500))
}

struct Blocked(&'static str);
impl gpui::Global for Blocked {}

fn main() -> Result<()> {
    let ask = ask(std::env::args().skip(1))?;
    let stage = Stage::set(&ask, limits(&ask.limits)?)?;
    let result = draw(&ask, &stage);
    if !ask.steps.is_empty() {
        stage.report()?;
    }
    result
}

fn draw(ask: &Ask, stage: &Stage) -> Result<()> {
    let theme = &ask.theme;
    let mut text = format!("theme = \"{theme}\"\nmascot_enabled = false\n");
    if let Some(px) = ask.ui_size {
        text += &format!("ui_font_size = {px:?}\n");
    }
    if let Some(width) = ask.sidebar {
        text += &format!("sidebar_width = {width:?}\n");
    }
    // Settings reads the file again when a step changes something in it.
    fs::write(config::default_path(), &text)?;
    let mut config = Config::parse(&text)?;
    config.corral = stage.home.join("bin/corral").display().to_string();
    let options = Options {
        launch: Launch::Empty,
        corral: config.corral.clone(),
        remote: None,
        font_family: config.font.clone(),
        fallbacks: config.font_fallbacks.clone(),
        font_size: config.font_size,
        line_height: config.line_height,
        blink_cursor: false,
        animate_cursor: false,
        smooth_scroll: false,
        copy_on_select: false,
        zoom: 0,
        minimum_contrast: config.minimum_contrast,
        stats: false,
    };
    let new_shell = NewShell {
        program: shell(stage)?,
        cwd: stage.repo().display().to_string(),
        instance: String::new(),
        ctl_problem: None,
    };
    let saved = layout(stage, ask);
    let text = gpui_platform::current_platform(true).text_system();
    // Not dropped: shut down, it can wait for good for the thread of a terminal that says something
    // just then.
    let mut cx = std::mem::ManuallyDrop::new(HeadlessAppContext::with_platform(
        text,
        Arc::new(()),
        gpui_platform::current_headless_renderer,
    ));
    cx.update(|cx| {
        cx.set_global(UiFont::from_config(&config));
        cx.bind_keys(menu::bindings());
        cx.bind_keys(paddock::text_input::bindings());
        cx.bind_keys(paddock::remote_agent_view::bindings());
        cx.on_action(|_: &menu::OpenSettings, cx| cx.defer(windows::open_settings));
        cx.on_action(|_: &menu::About, cx| cx.defer(windows::open_about));
        cx.on_action(|_: &menu::NewAgent, cx| {
            cx.defer(|cx| windows::open_new_agent(paddock::new_agent::Place::Current, cx))
        });
        cx.on_action(|_: &menu::NewSwarm, cx| cx.defer(windows::open_new_swarm));
        cx.on_action(|_: &menu::PastSwarms, cx| cx.defer(windows::open_past_swarms));
        cx.observe_new::<TerminalView>(|_, _, cx| {
            cx.subscribe_self(|_, _: &OpenLink, cx| {
                cx.set_global(Blocked("cannot open terminal links in shot"));
            })
            .detach();
        })
        .detach();
    });
    let theme = Theme::from_config(&config)?;
    let main = cx.open_window(size(px(ask.size.0), px(ask.size.1)), |window, cx| {
        cx.new(|cx| {
            PaddockWindow::new(
                &config,
                theme,
                options,
                new_shell,
                (Store::skip(None), Some(saved)),
                window,
                cx,
            )
        })
    })?;
    cx.update(|cx| windows::set_main(main, cx));
    let mut shown: AnyWindowHandle = main.into();
    // The agents, then Git of their directories, then the pictures (every 3 seconds).
    go_on(&mut cx, Duration::from_secs(8))?;
    let read = Instant::now();
    while ask.look.is_some()
        && cx.read_window(&main, |main, cx| main.read(cx).looks_waiting())? == 0
    {
        ensure!(
            read.elapsed() < Duration::from_secs(30),
            "paddock did not find the pictures"
        );
        go_on(&mut cx, Duration::from_secs(1))?;
    }
    match ask.layer {
        Layer::None | Layer::Kanban => {}
        // The panel is filled from the Overview, whose opening reads the tasks' titles.
        Layer::Overview | Layer::Menubar => {
            cx.update_window(shown, |_, window, cx| {
                window.dispatch_action(Box::new(menu::ShowOverview), cx)
            })?;
            cx.update(|cx| main.update(cx, |main, _, _| main.hold_overview(ask.hour, ask.at)))?;
        }
        Layer::Inbox => cx.update_window(shown, |_, window, cx| {
            window.dispatch_action(Box::new(menu::ShowAttention), cx)
        })?,
        Layer::Look => {
            let folder = stage.pictures();
            cx.update_window(shown, |root, window, cx| {
                let main = root.downcast::<PaddockWindow>();
                main.map(|main| main.update(cx, |main, cx| main.open_look(&folder, window, cx)))
            })?
            .map_err(|_| anyhow!("no window of paddock's"))?;
        }
        Layer::Settings => {
            cx.update(windows::open_settings);
            let all = cx.update(|cx| cx.windows());
            let settings = all.into_iter().find(|window| *window != shown);
            shown = settings.context("Settings did not open")?;
        }
    }
    go_on(&mut cx, Duration::from_secs(3))?;
    let mut tall = None;
    if ask.layer == Layer::Menubar {
        let (look, width) = cx.update(|cx| {
            let look = main.update(cx, |main, _, cx| main.menubar_look(cx));
            look.map(|look| (look, UiFont::get(cx).scale(menubar_view::WIDTH)))
        })?;
        let most = px(ask.size.1);
        let panel = cx.open_window(size(px(width), most), |window, cx| {
            let panel = cx.new(|cx| PanelView::new(look, most, window, cx));
            if !ask.steps.is_empty() {
                window.focus(&panel.read(cx).focus_handle(cx), cx);
                cx.subscribe(&panel, |_, event: &PanelEvent, cx| {
                    if matches!(
                        event,
                        PanelEvent::Go(_) | PanelEvent::Quit | PanelEvent::Close
                    ) {
                        cx.set_global(Blocked("the system menu bar is unavailable in shot"));
                    }
                })
                .detach();
            }
            panel
        })?;
        shown = panel.into();
        go_on(&mut cx, Duration::from_secs(1))?;
        tall = cx.read_window(&panel, |panel, cx| panel.read(cx).height())?;
    }
    if let Some((x, y)) = ask.mouse {
        let to = MouseMoveEvent {
            position: point(px(x), px(y)),
            ..Default::default()
        };
        cx.update_window(shown, |_, window, cx| {
            window.dispatch_event(PlatformInput::MouseMove(to), cx);
        })?;
        go_on(&mut cx, Duration::from_millis(300))?;
    }
    if ask.steps.is_empty() {
        let picture = capture(&mut cx, shown, tall)?;
        picture.save(&ask.out)?;
        println!(
            "{} {}x{}",
            ask.out.display(),
            picture.width(),
            picture.height()
        );
        return Ok(());
    }
    let layer = shown;
    let mut stack = vec![main.into()];
    let stem = ask
        .out
        .file_stem()
        .context("expected an output file name")?
        .to_string_lossy();
    for (index, (text, action)) in ask.steps.iter().enumerate() {
        let n = index + 1;
        let path = ask.out.with_file_name(format!("{stem}-{n:02}.png"));
        let run = || -> Result<()> {
            shown = front(&mut cx, &mut stack)?;
            perform(&mut cx, shown, action)?;
            shown = front(&mut cx, &mut stack)?;
            stage.check(&mut cx)?;
            let picture = capture(&mut cx, shown, tall.filter(|_| shown == layer))?;
            picture
                .save(&path)
                .with_context(|| format!("saving {}", path.display()))?;
            if n == ask.steps.len() {
                fs::copy(&path, &ask.out)
                    .with_context(|| format!("saving {}", ask.out.display()))?;
            }
            Ok(())
        };
        // Some test-platform services (e.g. open_with_system) panic when requested.
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(run))
            .map_err(|panic| {
                let why = panic.downcast_ref::<String>().map(String::as_str)
                    .or_else(|| panic.downcast_ref::<&str>().copied())
                    .unwrap_or("unknown panic");
                anyhow!("headless GPUI failed (system actions such as opening files are unavailable): {why}")
            })
            .flatten()
            .with_context(|| format!("step {n} ({text:?})"))?;
        let last = if n == ask.steps.len() {
            format!(" (also {})", ask.out.display())
        } else {
            String::new()
        };
        println!("step {n} {text:?} -> {}{last}", path.display());
    }
    Ok(())
}

fn capture(
    cx: &mut HeadlessAppContext,
    shown: AnyWindowHandle,
    tall: Option<Pixels>,
) -> Result<image::RgbaImage> {
    let mut picture = cx.capture_screenshot(shown)?;
    if let Some(tall) = tall {
        // Two pixels to the point.
        let tall = (2.0 * f32::from(tall)) as u32;
        picture = image::imageops::crop_imm(&picture, 0, 0, picture.width(), tall).to_image();
    }
    Ok(picture)
}
