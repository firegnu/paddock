//! The swarm in the pictures (P5-265): the made-up discussion of the mockup `docs/设计稿/P5-265-swarm页面`
//! as `ranch swarm` gives it, from files the run's own `ranch` answers with. What is said on the
//! board joins it, and `start`, `stop` and `close` turn it to what comes next. Nothing real is
//! started.
use anyhow::{Context as _, Result, bail};
use serde_json::{Value, json};
use std::{fs, path::Path};

pub const ID: &str = "261231-1";
const TOPIC: &str = "右侧栏的网页该跟着谁走";
const LEAD: &str = "组长";

/// How the swarm stands, by its name in `--swarm`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scene {
    /// None yet: one can be started.
    New,
    /// As `New`, and ranch can neither start one nor list them.
    Refused,
    First,
    Talk,
    Stuck,
    Starting,
    /// The others look the draft over.
    Review,
    Done,
    /// As `Done`, and two of its agents cannot be ended the first time.
    Unclosed,
    /// Over with a draft alone, and with nothing.
    Draft,
    Nothing,
    Lost,
    /// With words this paddock does not know.
    Unknown,
    /// `Done`, its table not open, after others that are closed; and those alone.
    Past,
    PastOnly,
    /// `Stuck` on a task of the board's, its table not open, with one on each of three others: going
    /// on, closed with a conclusion and closed without (P5-266).
    Tasks,
    /// `Talk` with this many at the table beside the leader.
    Many(usize),
}

impl Scene {
    pub fn read(name: &str) -> Result<Scene> {
        Ok(match name {
            "new" => Scene::New,
            "refused" => Scene::Refused,
            "first" => Scene::First,
            "talk" => Scene::Talk,
            "stuck" => Scene::Stuck,
            "starting" => Scene::Starting,
            "review" => Scene::Review,
            "done" => Scene::Done,
            "unclosed" => Scene::Unclosed,
            "draft" => Scene::Draft,
            "nothing" => Scene::Nothing,
            "lost" => Scene::Lost,
            "unknown" => Scene::Unknown,
            "past" => Scene::Past,
            "past-only" => Scene::PastOnly,
            "tasks" => Scene::Tasks,
            many => match many.parse() {
                Ok(count @ 2..=60) => Scene::Many(count),
                _ => bail!("--swarm takes no {many}"),
            },
        })
    }

    /// Whether its table is open from the start.
    pub fn there(self) -> bool {
        !matches!(
            self,
            Scene::New | Scene::Refused | Scene::Past | Scene::PastOnly | Scene::Tasks
        )
    }
}

/// Who said it, how many seconds in, and what.
const SAID: [(&str, f64, &str); 17] = [
    (
        "claude",
        44.0,
        "我主张网页跟 agent 走，没有 agent 的 shell 跟窗格走。现在全窗口只有一个 BrowserView（window.rs:1499），切 agent 时没人通知它。不能只按窗格记：点侧栏的 agent 会在原窗格里换着显示（layout.rs:613），窗格没变，毛病照旧。最易漏的坑是 ctl browse：做计划时丢了发起人（control_ui.rs:695），后台的 B 开页，会记到正显示的 A 名下。@codex @agy 后台开页该不该抢右侧栏？",
    ),
    (
        "codex",
        64.0,
        "网页跟本机或远端各自的活动 agent 实例走，切回保留历史，新实例空白。现为每窗一页（docs/DESIGN.md:335）。同一 agent 能换窗格（window.rs:4008-4023），只认 PaneId 会串页或丢页。坑在 browser.rs:98-100，covers() 读完就删！旧页若先走，新页可能盖住弹窗。",
    ),
    (
        "canter",
        93.0,
        "从用户看到的说：他点谁，就该看到谁的网页。分屏时两边各有一个 agent，右侧栏只有一个，得写明是谁的，不然点过去又以为串了。",
    ),
    (
        "agy",
        133.0,
        "现状整窗共一个 browser（window.rs:1374）。我主张跟主体走：agent 按（机器,名）绑，非 agent 按（机器,PaneId）。分屏会串，故不按标签页。最易漏的坑同 #1：control_ui.rs:695-708 没查 caller，后台 agent 调 browse 会把 A 的网页灌进 B。",
    ),
    (
        LEAD,
        148.0,
        "跟 agent 走、不能只认 PaneId，四家一致，不再谈。有个矛盾：codex 说认实例、新实例空白；agy 只认（机器,名），同名重开会接着看旧页。@codex 拿代码说：实例号什么时候会缺、会变？@claude 你问的后台开页，自己先答：不抢的话，用户怎么知道页开了？",
    ),
    (
        "claude",
        189.0,
        "@组长 不抢。B 不在眼前就只记到 B 名下，下次切到 B 时打开右侧栏给看一次；回执加 shown:false，由 B 告诉用户。更正：我引的 layout.rs:613 是 614。@codex 后台弹框直接取消，还是切回再弹？",
    ),
    (
        "codex",
        224.0,
        "@组长 列表查不到、status 失败或号为空就缺号（viewer.rs:47-52），同名重启可换号（window.rs:9244-48）。按机器、名、实例存网址；缺号只在本次接入临时用，别拿列表补号认旧页。@claude 后台弹框立即取消，不排队。",
    ),
    (
        "canter",
        251.0,
        "补一处用户会撞上的：关掉窗格不等于不要这个 agent，网页先留着，等它从列表消失才丢。shell 关窗格就丢。",
    ),
    (
        LEAD,
        284.0,
        "缺号怎么算还没定：#7 说只临时用，#8 说从列表消失才丢，缺号的一读列表就会被丢。@agy 按名认还坚持吗？正看远端时，没带身份的网址归谁？",
    ),
    ("用户", 310.0, "先不管远端"),
    (
        "agy",
        352.0,
        "@组长 更正行号：复用在 window.rs:3903-3907。改同意 @codex 认（机器,名,实例），window.rs:1270-1274 本就靠实例分重开。远端照 #10 先不谈。丢页时已在传的下载会不会断，未核对。",
    ),
    (
        "claude",
        391.0,
        "缺号那条我改主意，按 #7 的来。还没人谈存盘：现在只存一个网址（right_panel.rs:95）。旧网址没记主人，升级后第一次打开给当前窗格的主人，只给一次。",
    ),
    (
        LEAD,
        434.0,
        "【收场】主要问题都有着落，我来写初稿。没证据的放「没谈拢的」：切到有后台新页的 agent 要不要自动打开右侧栏、丢页时下载断不断。",
    ),
    ("canter", 621.0, "同意"),
    (
        "codex",
        639.0,
        "最要紧的一处：初稿说后台页「照旧收消息」。window.rs:1503-1520 不看是哪张页发的，后台页一跳转就会改掉眼前这张的网址。要写成「只认当前页」。",
    ),
    ("claude", 663.0, "同意，另外 #15 说得对。"),
    ("agy", 690.0, "同意"),
];

const DRAFT: &str = "## 答案
网页跟 agent 走，每个 agent 记自己的那一张；没有 agent 的 shell 跟窗格走。

- 点到谁，右侧栏就换成谁的网页，切回来还是原来那张。
- 后台的 agent 开网页，不抢右侧栏，下次切到它时给看一次。
- 同名重开算新的，从空白开始。
- 关掉窗格先留着，等 agent 从列表消失才丢。

## 怎么验证的
各家分别读了 window.rs、layout.rs、control_ui.rs，互相更正过两处行号。没有跑代码。

## 没谈拢的
- 切到有后台新页的 agent，要不要自动打开右侧栏。
- 丢页时，正在传的下载会不会断：没人核对出来。

## 关键留言
#2、#6、#7、#11";

/// What one that thinks is at, and for how many seconds.
fn doing(kind: &str) -> (&'static str, f64) {
    match kind {
        "claude" => ("Read window.rs", 38.0),
        "codex" => ("rg \"PaneId\" src", 52.0),
        "agy" => ("Read control_ui.rs", 71.0),
        "canter" => ("Thinking", 24.0),
        _ => ("Thinking", 19.0),
    }
}

fn kind(id: &str) -> &str {
    match id {
        LEAD => "claude",
        _ => id.split_once('-').map_or(id, |(kind, _)| kind),
    }
}

/// The swarm in `scene` without its messages, and how many of [`SAID`] are on its board.
fn swarm(scene: Scene, cwd: &Path) -> (Value, usize) {
    let four = ["claude", "codex", "agy", "canter"];
    let (phase, said, thinking, elapsed): (&str, usize, &[&str], f64) = match scene {
        Scene::New | Scene::Refused => ("first_round", 0, &four, 6.0),
        Scene::First => ("first_round", 2, &["agy", "canter"], 66.0),
        Scene::Starting => ("first_round", 0, &["claude", "agy", "canter"], 80.0),
        Scene::Talk | Scene::Many(_) => ("discussing", 10, &["agy"], 322.0),
        Scene::Stuck | Scene::Tasks => ("discussing", 10, &[], 322.0),
        Scene::Review => ("reviewing", 15, &["claude", "agy"], 645.0),
        Scene::Done | Scene::Unclosed | Scene::Past | Scene::PastOnly => ("ended", 17, &[], 772.0),
        Scene::Draft => ("ended", 17, &[], 1310.0),
        Scene::Nothing => ("ended", 11, &[], 365.0),
        Scene::Lost => ("discussing", 10, &[], 322.0),
        Scene::Unknown => ("voting", 10, &["agy"], 322.0),
    };
    let mut ids: Vec<String> = four.map(str::to_owned).to_vec();
    if scene == Scene::New || scene == Scene::Refused {
        ids.truncate(3);
    }
    if let Scene::Many(count) = scene {
        ids = (0..count)
            .map(|n| match n / 4 {
                0 => four[n % 4].to_owned(),
                more => format!("{}-{}", four[n % 4], more + 1),
            })
            .collect();
    }
    let member = |n: usize, id: &str| {
        let spoke = SAID[..said.min(13)].iter().filter(|(who, ..)| *who == id);
        let (state, problem) = match (scene, id) {
            (Scene::Stuck | Scene::Tasks, "agy") => ("needs_you", Some("卡在确认框上")),
            (Scene::Starting, "codex") => ("needs_you", Some("还没启动好")),
            (Scene::Unknown, "codex") => ("splitting_work", None),
            _ if thinking.contains(&id) => ("thinking", None),
            _ => ("waiting", None),
        };
        let left = match id.contains('-') {
            true => 1 + (n * 7) % 3,
            false => 4 - spoke.count(),
        };
        json!({"id": id, "role": "member", "agent": format!("swarm/{ID}/{id}"), "instance": "i",
            "state": state, "turns_left": left, "problem": problem})
    };
    let mut members: Vec<Value> = ids
        .iter()
        .enumerate()
        .map(|(n, id)| member(n, id))
        .collect();
    members.push(
        json!({"id": LEAD, "role": "leader", "agent": format!("swarm/{ID}/leader"),
        "instance": "i", "state": "waiting", "turns_left": null, "problem": null}),
    );
    let done = matches!(
        scene,
        Scene::Done | Scene::Unclosed | Scene::Past | Scene::PastOnly
    );
    let reason = match scene {
        _ if done => Some("done"),
        Scene::Draft => Some("failed"),
        Scene::Nothing => Some("stopped"),
        _ => None,
    };
    let draft = (done || matches!(scene, Scene::Review | Scene::Draft)).then_some(DRAFT);
    let conclusion = done.then(|| {
        let more = "- 后台那些页的消息只认当前页，不会改掉眼前这张。\n- 同名重开算新的";
        let last = DRAFT.replace("- 同名重开算新的", more);
        last.replace("#7、#11", "#7、#11、#15")
    });
    let postman = match (scene, phase) {
        (Scene::Lost, _) => "lost",
        (_, "ended") => "exited",
        _ => "running",
    };
    let topic = if scene == Scene::Starting {
        "Should search remember the last filter when you switch projects?\nCompare both options."
    } else {
        TOPIC
    };
    let task = (scene == Scene::Tasks).then_some("P1-2");
    let swarm = json!({"ok": true, "id": ID, "topic": topic, "cwd": cwd, "task": task, "phase": phase,
        "end_reason": reason, "postman": postman, "opened_by": "用户", "elapsed": elapsed,
        "minutes": 20, "turns": 4, "last_n": said, "draft": draft, "conclusion": conclusion,
        "members": members});
    (swarm, said)
}

/// All of `swarm` up to its messages, which the script puts after it.
fn head(swarm: &Value) -> String {
    let whole = swarm.to_string();
    let inside = whole.strip_suffix('}').unwrap_or(&whole);
    format!("{inside},\"messages\":[")
}

/// A topic, how many days ago and at what time of day, for how many minutes, where, with whom, and
/// why it ended.
type Was = (
    &'static str,
    i64,
    (i64, i64),
    f64,
    &'static str,
    &'static [&'static str],
    &'static str,
);

/// The swarms there were in the mockup of P5-270.
const PAST: [Was; 7] = [
    (
        "看板的任务卡片上怎么开一场商量",
        0,
        (14, 6),
        6.0,
        "~/paddock",
        &["claude", "codex", "agy", "canter"],
        "done",
    ),
    (
        "一个人写代码，养什么动物陪着最好",
        0,
        (11, 40),
        9.0,
        "~",
        &["claude", "agy"],
        "done",
    ),
    (
        "corral 断线重连该谁来重试",
        1,
        (21, 12),
        20.0,
        "~/ranch",
        &["claude", "codex"],
        "timeout",
    ),
    (
        "八个嫌疑人里谁拿走了钥匙",
        1,
        (20, 30),
        3.0,
        "~/swarm-lab",
        &["claude", "codex", "agy"],
        "done",
    ),
    (
        "远程机器上的文件怎么预览",
        2,
        (16, 55),
        2.0,
        "~/paddock",
        &["codex", "canter"],
        "stopped",
    ),
    (
        "声纹误拒太多，先查哪一层",
        3,
        (10, 21),
        17.0,
        "~/paddock-voice",
        &["claude", "codex", "agy"],
        "done",
    ),
    (
        "仓库规矩要不要两边统一",
        4,
        (15, 48),
        14.0,
        "~/ranch",
        &["claude", "codex", "canter"],
        "done",
    ),
];

/// Writes [`PAST`] into `home/swarm`: `ls-past`, their lines in `ls`, and a folder for each with
/// its `head` and its messages, those of the one discussion there is, as far as they go for who
/// took part.
fn write_past(home: &Path, cwd: &Path, now: f64) -> Result<()> {
    let dir = home.join("swarm");
    let offset = paddock::activity::local_offset(now as i64);
    let today = paddock::activity::day_of(now as i64, offset);
    let mut lines = Vec::new();
    for (nth, (topic, ago, (hour, minute), minutes, place, kinds, reason)) in
        PAST.into_iter().enumerate()
    {
        let id = format!("2612{}-{}", 31 - ago, 9 - nth);
        let started = ((today - ago) * 86_400 + hour * 3600 + minute * 60 - offset) as f64;
        let place = place.replacen('~', &home.display().to_string(), 1);
        let done = reason == "done";
        let mut ids = kinds.to_vec();
        ids.push(LEAD);
        lines.push(
            json!({"id": id, "topic": topic, "cwd": place, "task": null, "phase": "closed",
                "end_reason": reason, "postman": "exited", "started_at": started,
                "ended_at": started + minutes * 60.0, "members": ids, "has_conclusion": done})
            .to_string(),
        );
        let (mut swarm, _) = swarm(if done { Scene::Done } else { Scene::Nothing }, cwd);
        for (key, value) in [
            ("id", json!(id)),
            ("topic", json!(topic)),
            ("cwd", json!(place)),
            ("phase", json!("closed")),
            ("end_reason", json!(reason)),
            ("elapsed", json!(minutes * 60.0)),
        ] {
            swarm[key] = value;
        }
        let members = swarm["members"].as_array_mut().context("no members")?;
        members.retain(|member| ids.iter().any(|id| member["id"] == *id));
        for member in members {
            member["state"] = json!("gone");
        }
        let own = dir.join(&id);
        fs::create_dir_all(&own)?;
        let said = SAID
            .iter()
            .filter(|(who, ..)| *who == "用户" || ids.contains(who));
        let last = said.clone().next_back().map_or(1.0, |(_, at, _)| *at);
        for (n, (from, at, text)) in said.enumerate() {
            let role = match *from {
                LEAD => "leader",
                "用户" => "user",
                _ => "member",
            };
            let message = json!({"n": n + 1, "from": from, "role": role,
                "at": started + at / last * minutes * 60.0, "text": text});
            fs::write(own.join(format!("m-{}", n + 1)), message.to_string())?;
        }
        fs::write(own.join("head"), head(&swarm))?;
    }
    fs::write(dir.join("ls-past"), lines.join(","))?;
    Ok(())
}

/// The other swarms of [`Scene::Tasks`]: number, task, scene, phase, why it ended, and how many
/// seconds ago it was started and ended.
type On = (
    &'static str,
    &'static str,
    Scene,
    &'static str,
    Option<&'static str>,
    f64,
    Option<f64>,
);
const ON_TASKS: [On; 3] = [
    (
        "261231-2",
        "P1-1",
        Scene::Talk,
        "discussing",
        None,
        730.0,
        None,
    ),
    (
        "261230-3",
        "P1-3",
        Scene::Done,
        "closed",
        Some("done"),
        8400.0,
        Some(7500.0),
    ),
    (
        "261230-2",
        "P1-4",
        Scene::Nothing,
        "closed",
        Some("timeout"),
        90_000.0,
        Some(88_000.0),
    ),
];

/// Writes [`ON_TASKS`] into `home/swarm` as [`write_past`] does its own.
fn write_on_tasks(home: &Path, cwd: &Path, now: f64) -> Result<()> {
    let dir = home.join("swarm");
    let mut lines = Vec::new();
    for (id, task, scene, phase, reason, started, ended) in ON_TASKS {
        let (mut swarm, said) = swarm(scene, cwd);
        let (started, ended) = (now - started, ended.map(|ago| now - ago));
        for (key, value) in [
            ("id", json!(id)),
            ("task", json!(task)),
            ("phase", json!(phase)),
            ("end_reason", json!(reason)),
            ("started_at", json!(started)),
            ("ended_at", json!(ended)),
        ] {
            swarm[key] = value;
        }
        for member in swarm["members"].as_array_mut().context("no members")? {
            let name = member["agent"].as_str().unwrap_or_default();
            member["agent"] = json!(name.replace(ID, id));
        }
        let done = !swarm["conclusion"].is_null();
        lines.push(
            json!({"id": id, "topic": TOPIC, "cwd": cwd, "task": task, "phase": phase,
                "end_reason": reason, "postman": swarm["postman"], "started_at": started,
                "ended_at": ended, "members": ["claude", "codex", "agy", "canter", LEAD],
                "has_conclusion": done})
            .to_string(),
        );
        let own = dir.join(id);
        fs::create_dir_all(&own)?;
        for (n, (from, at, text)) in SAID[..said].iter().enumerate() {
            let role = match *from {
                LEAD => "leader",
                "用户" => "user",
                _ => "member",
            };
            let message = json!({"n": n + 1, "from": from, "role": role, "at": started + at,
                "text": text});
            fs::write(own.join(format!("m-{}", n + 1)), message.to_string())?;
        }
        fs::write(own.join("head"), head(&swarm))?;
    }
    fs::write(dir.join("ls-past"), lines.join(","))?;
    Ok(())
}

/// Writes what the run's `ranch` and `corral` answer with into `home/swarm`: `head`, a file for
/// each message, and the agents, each as `corral status` has it.
pub fn write(scene: Scene, home: &Path, cwd: &Path, now: f64) -> Result<()> {
    let dir = home.join("swarm");
    fs::create_dir_all(dir.join("status"))?;
    let (mut swarm, said) = swarm(scene, cwd);
    let elapsed = swarm["elapsed"].as_f64().unwrap_or(0.0);
    swarm["started_at"] = json!(now - elapsed);
    fs::write(dir.join("head"), head(&swarm))?;
    // What `stop` and `close` make of it.
    let mut after = swarm.clone();
    after["phase"] = json!("ended");
    after["postman"] = json!("exited");
    after["end_reason"] = json!("stopped");
    for member in after["members"].as_array_mut().context("no members")? {
        member["state"] = json!("waiting");
        member["problem"] = Value::Null;
    }
    fs::write(dir.join("head-stop"), head(&after))?;
    after = match swarm["phase"] == "ended" {
        true => swarm.clone(),
        false => after,
    };
    after["phase"] = json!("closed");
    for member in after["members"].as_array_mut().context("no members")? {
        member["state"] = json!("gone");
    }
    fs::write(dir.join("head-close"), head(&after))?;
    for (n, (from, at, text)) in SAID[..said].iter().enumerate() {
        let role = match *from {
            LEAD => "leader",
            "用户" => "user",
            _ => "member",
        };
        let message = json!({"n": n + 1, "from": from, "role": role,
            "at": now - elapsed + at, "text": text});
        fs::write(dir.join(format!("m-{}", n + 1)), message.to_string())?;
    }
    if scene == Scene::Unknown {
        let message = json!({"n": said + 1, "from": "裁判", "role": "judge", "at": now,
            "text": "先投票：缺号的页要不要保留？"});
        fs::write(dir.join(format!("m-{}", said + 1)), message.to_string())?;
    }
    let mut listed = Vec::new();
    for member in swarm["members"].as_array().context("no members")? {
        let (id, name) = (
            member["id"].as_str().unwrap_or_default(),
            member["agent"].as_str().unwrap_or_default(),
        );
        let (tool, ago) = doing(kind(id));
        let (state, ago) = match member["state"].as_str() {
            Some("thinking") => ("working", ago),
            Some("needs_you") if scene == Scene::Starting => ("starting", elapsed),
            Some("needs_you") => ("blocked", 40.0),
            _ => ("idle", 60.0),
        };
        let mut agent = json!({"ok": true, "name": name, "kind": kind(id), "instance": "i",
            "cwd": cwd, "state": state, "started": now - elapsed, "turn_started": now - ago,
            "state_started": now - ago, "last_output": now, "labels": {"swarm": ID}});
        if state == "working" {
            agent["last_tool"] = json!(tool);
        }
        fs::write(
            dir.join("status").join(name.replace('/', "_")),
            agent.to_string(),
        )?;
        listed.push(agent.to_string());
    }
    fs::write(dir.join("listed"), listed.join(","))?;
    if matches!(scene, Scene::Past | Scene::PastOnly) {
        let line = json!({"id": ID, "topic": TOPIC, "cwd": cwd, "task": null, "phase": "ended",
            "end_reason": "done", "postman": "exited", "started_at": now - elapsed,
            "ended_at": now, "members": ["claude", "codex", "agy", "canter", LEAD],
            "has_conclusion": true});
        fs::write(dir.join("ls-open"), line.to_string())?;
        write_past(home, cwd, now)?;
    }
    if scene == Scene::Tasks {
        let line = json!({"id": ID, "topic": TOPIC, "cwd": cwd, "task": "P1-2",
            "phase": "discussing", "end_reason": null, "postman": "running",
            "started_at": now - elapsed, "ended_at": null,
            "members": ["claude", "codex", "agy", "canter", LEAD], "has_conclusion": false});
        fs::write(dir.join("ls-open"), line.to_string())?;
        write_on_tasks(home, cwd, now)?;
    }
    if scene.there() || matches!(scene, Scene::Past | Scene::Tasks) {
        fs::write(dir.join("open"), "")?;
    }
    if scene == Scene::Unclosed {
        fs::write(dir.join("unclosed"), "")?;
    }
    if scene == Scene::Refused {
        fs::write(dir.join("refused"), "")?;
    }
    Ok(())
}

/// The run's `ranch`: what it is asked to do is noted down for the report.
pub const RANCH: &str = r##"#!/bin/sh
dir="$HOME/swarm"
if [ "$1" != swarm ]; then
    printf 'cannot run ranch %s in shot\n' "$*" >> "$HOME/blocked"
    exit 1
fi
shift
case "$1" in ls|show) ;; *) printf '%s\0' "$(($# + 1))" swarm "$@" >> "$HOME/ranch-calls" ;; esac
show() {
    [ -d "$dir/$2" ] && dir="$dir/$2"
    /bin/cat "$dir/head"
    n=$(($1 + 1)) comma=
    while [ -f "$dir/m-$n" ]; do
        printf '%s' "$comma"
        /bin/cat "$dir/m-$n"
        comma=, n=$((n + 1))
    done
    echo ']}'
}
case "$1" in
ls)
    if [ -f "$dir/refused" ]; then
        echo '{"ok":false,"error":"io","message":"读不到往期的记录：~/.local/state/ranch/swarm 打不开（Permission denied）。先看看这个目录归谁，再试一次"}'
        exit 1
    fi
    lines=
    if [ -f "$dir/open" ]; then
        if [ -f "$dir/ls-open" ]; then lines=$(/bin/cat "$dir/ls-open")
        else lines='{"id":"261231-1","topic":"","phase":"discussing"}'; fi
    fi
    if [ -f "$dir/ls-past" ]; then lines="$lines${lines:+,}$(/bin/cat "$dir/ls-past")"; fi
    printf '{"ok":true,"swarms":[%s]}\n' "$lines" ;;
show) show "$4" "$2" ;;
start)
    /bin/sleep 2
    if [ -f "$dir/refused" ]; then
        echo '{"ok":false,"error":"agent_failed","message":"codex 没开起来：corral start 报 no_service。已关掉开好的 claude、agy，没有留下这一场"}'
        exit 1
    fi
    # On a task it is kept with it, in all it says of itself.
    while [ $# -gt 0 ]; do
        if [ "$1" = --task ]; then
            for head in head head-stop head-close; do
                /usr/bin/sed 's/"task":null/"task":"'"$2"'"/; s/"started_at":[0-9.]*/"started_at":'"$(/bin/date +%s)"'/' "$dir/$head" > "$dir/new"
                /bin/mv "$dir/new" "$dir/$head"
            done
        fi
        shift
    done
    : > "$dir/open"
    show 0 none ;;
tell)
    n=1
    while [ -f "$dir/m-$n" ]; do n=$((n + 1)); done
    said=$(printf '%s' "$3" | /usr/bin/sed 's/\\/\\\\/g; s/"/\\"/g' | /usr/bin/awk 'NR > 1 { printf "\\n" } { printf "%s", $0 }')
    printf '{"n":%s,"from":"用户","role":"user","at":%s,"text":"%s"}' "$n" "$(/bin/date +%s)" "$said" > "$dir/m-$n"
    echo '{"ok":true}' ;;
stop) /bin/cp "$dir/head-stop" "$dir/head"; echo '{"ok":true}' ;;
close)
    if [ -f "$dir/unclosed" ]; then
        /bin/rm "$dir/unclosed"
        echo '{"ok":false,"error":"close_failed","message":"等了 10 秒还没退出","failed":["swarm/261231-1/codex","swarm/261231-1/agy"]}'
        exit 1
    fi
    /bin/cp "$dir/head-close" "$dir/head"; /bin/rm "$dir/open"; echo '{"ok":true}' ;;
esac
"##;

/// What the run's `corral` says of its agents, before the others'; `LISTED` is these.
pub const CORRAL: &str = r##"
"ls "*)
    more=
    [ -f "$HOME/swarm/open" ] && more=",$(/bin/cat "$HOME/swarm/listed")"
    printf '%s%s%s\n' '{"ok":true,"agents":[LISTED' "$more" ']}' ;;
"status swarm/"*) /bin/cat "$HOME/swarm/status/$(printf '%s' "$2" | /usr/bin/tr / _)" ;;
"send paddock/icons")
    echo '{"ok":false,"error":"not_idle","message":"agent is working"}'
    exit 1 ;;
"attach swarm/"*)
    printf '\033[1m%s\033[0m\r\n\r\n' "$2"
    if /usr/bin/grep -q '"blocked"' "$HOME/swarm/status/$(printf '%s' "$2" | /usr/bin/tr / _)"; then
        printf '\033[33mAllow this command?\033[0m\r\n\r\n  rg "on_local" src\r\n\r\n\033[1m> 1. Yes, once\033[0m\r\n  2. Yes, and do not ask again\r\n  3. No\r\n'
    else
        printf 'Reading window.rs\r\n> '
    fi
    exec /bin/cat ;;"##;
