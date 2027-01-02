//! A swarm that writes its task in the pictures (P5-274b): the made-up one of the mockup
//! `docs/设计稿/P5-274b-圆桌上看分工`, as `ranch swarm` gives it, at each of its moments. What is
//! decided on its page turns it to what comes next.
use super::{ID, LEAD, head, kind};
use anyhow::{Context as _, Result};
use serde_json::{Value, json};
use std::{fs, path::Path};

const TOPIC: &str = "Browser 串页：换一个 agent 还是同样的网页";
const BRANCH: &str = "p5-263";

/// Its moments, in order; `Again` is the plan after another was not wanted, and `Gone` is closed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stage {
    Reading,
    Plan,
    /// The plan of `Busy`, ten who write sixteen parts (P5-285).
    PlanTen,
    Again,
    Writing,
    Checking,
    Limit,
    /// As `Limit` was, allowed.
    More,
    Stuck,
    /// codex has a file that codex-2 needs, which stopped until then.
    Waiting,
    /// codex ended, and nobody is on its part.
    Left,
    /// One stopped by an error.
    Broken,
    Question,
    Finishing,
    Done,
    /// As `Done`, and who opened it is told twenty seconds later (P5-286); has ended since; or is the
    /// user.
    Telling,
    Untold,
    Yours,
    /// As `Done`, closed.
    Closed,
    /// Done but for one part.
    Missing,
    Expired,
    Stopped,
    Gone,
    /// The program behind it quit.
    Lost,
    /// Ten parts, under way.
    Ten,
    /// What codex wrote was sent back, and then pi took it over; part 4 did not merge at once.
    Swapped,
    /// Ten who write at sixteen parts, with much said (P5-283).
    Busy,
    /// As `Done`, from a ranch that did not write down who wrote when.
    Old,
}

/// A part: its title, who does it, those before it, what it is, and the files it likely changes.
type Part = (
    &'static str,
    &'static str,
    &'static [usize],
    &'static str,
    &'static str,
);

const PARTS: [Part; 10] = [
    (
        "每个 agent 各存各的网页",
        "claude",
        &[],
        "按机器、agent 名和实例分开存。给第 2 件留一个按 agent 取网页的方法。",
        "app/src/browser.rs",
    ),
    (
        "切换 agent 时换过去，后台打开的只提示",
        "codex",
        &[1],
        "切到谁就显示谁的网页；别的 agent 在后台打开网页时只提示一句。",
        "app/src/browser_view.rs, app/src/sidebar.rs",
    ),
    (
        "测试用的假网页",
        "pi",
        &[],
        "不联网也能测切换和清理。",
        "app/tests/fake_page.rs",
    ),
    (
        "退出重开以后还在",
        "claude",
        &[1],
        "重开 paddock，各人的网页还在原来那页。",
        "app/src/layout_state.rs",
    ),
    (
        "窄窗口里提示看不全",
        "codex-2",
        &[2],
        "写第 2 件时发现的：右侧栏窄了提示会被截断。",
        "app/src/browser_narrow.rs",
    ),
    (
        "远端机器上的网页",
        "agy",
        &[1],
        "远端的 agent 也各有各的网页。",
        "app/src/browser_remote.rs",
    ),
    (
        "agent 结束后清掉它的网页",
        "codex",
        &[1],
        "",
        "app/src/browser.rs",
    ),
    ("快捷键和菜单", "canter", &[2], "", "app/src/menu.rs"),
    ("右侧栏的文字", "pi", &[2], "", "app/src/browser_text.rs"),
    ("说明文档", "pi", &[4], "", "docs/DESIGN.md"),
];

/// Those of `Busy`, the writers and what they say.
const MANY: [&str; 16] = [
    "存储格式",
    "网页按 agent 分开",
    "切换时换过去",
    "后台只提示",
    "重开还在",
    "结束后清掉",
    "远端机器",
    "测试用假网页",
    "窄窗口",
    "菜单和快捷键",
    "查找栏",
    "下载提示",
    "确认框排队",
    "内存收起",
    "文字",
    "说明文档",
];
const WRITERS: [&str; 10] = [
    "codex", "codex-2", "codex-3", "claude", "claude-2", "agy", "pi", "omp", "canter", "pi-2",
];
const LINES: [&str; 6] = [
    "@claude 字段名按机器、agent、实例三样，照这个取。",
    "@组长 收到，我这边改好了。",
    "@codex @组长 右侧栏窄了提示会被截断，要不要顺手改？",
    "@pi 这件分给 codex-3，你接着写。",
    "@agy window.rs 我用完了，你可以改了。",
    "确认框我先排队，不抢键盘。",
];
/// How many minutes in it is.
const BUSY: f64 = 17.0;

const WHY: &str = "先定好怎么存，切换和重开都等它。假网页谁也不等，可以同时写。";
const AGAIN: &str = "照你说的并成三件：切换和提示归一家，重开以后再说。";
const ONE_MORE: &str =
    "又发现一件：agent 结束以后要清掉它的网页。大家手上都有活，想多开一个人同时写。";
const ASKS: &str = "普通终端要不要也各有各的网页？任务里没写。";

const DONE: &str = "## 做成了什么
每个 agent 各有各的网页，来回切各看各的；后台打开的只提示，不抢过来。

## 怎么验证的
全套测试在 `p5-263` 上跑过一遍，都过。

## 没做的和拿主意的
普通终端先合用一个网页。";

/// How far it is at a stage: the phase, the minutes gone by, and what each part is at: `w`aiting,
/// `k` at work, `h`eld up by who has part 2, `s`ubmitted, `c`ollected, `n` its writer needs the
/// user, `e` stopped by an error, `u` nobody's, `d`ropped, `x` not finished.
fn far(stage: Stage) -> (&'static str, f64, &'static str) {
    match stage {
        Stage::Reading => ("planning", 0.0, ""),
        Stage::Plan => ("planning", 0.0, "wwww"),
        Stage::PlanTen => ("planning", 0.0, ""),
        Stage::Again => ("planning", 0.0, "www"),
        Stage::Writing => ("building", 3.0, "kwkw"),
        Stage::Checking => ("building", 24.0, "ckskk"),
        // Nobody is free, as it says.
        Stage::Limit | Stage::More => ("building", 26.0, "ckkkk"),
        Stage::Stuck => ("building", 31.0, "cnckk"),
        Stage::Waiting => ("building", 29.0, "ckckh"),
        Stage::Left => ("building", 33.0, "cucck"),
        Stage::Broken => ("building", 33.0, "ceckk"),
        Stage::Question => ("building", 38.0, "ckcck"),
        Stage::Finishing => ("finishing", 44.0, "ccccc"),
        Stage::Done | Stage::Telling | Stage::Untold | Stage::Yours => ("ended", 47.0, "ccccc"),
        Stage::Closed => ("closed", 47.0, "ccccc"),
        Stage::Missing => ("ended", 47.0, "ccccx"),
        Stage::Expired => ("ended", 60.0, "cxdcx"),
        Stage::Stopped => ("ended", 24.0, "cxcxx"),
        Stage::Gone => ("closed", 60.0, "cxdcx"),
        Stage::Lost => ("building", 31.0, "ckckk"),
        Stage::Ten => ("building", 36.0, "ckcckkwwkw"),
        Stage::Swapped => ("building", 33.0, "ckcck"),
        Stage::Busy => ("building", BUSY, ""),
        Stage::Old => ("ended", 47.0, "ccccc"),
    }
}

/// The runs of a part that is at `at` by then, in minutes: who wrote, from when, when it was handed in,
/// and when and how that ended.
type Run = (&'static str, f64, Option<f64>, Option<(f64, &'static str)>);

fn runs(stage: Stage, n: usize, at: char, member: &'static str, gone: f64) -> Vec<Run> {
    let (from, sent, taken) = match n {
        1 => (10.5, 12.5, 13.5),
        2 => (13.8, 40.0, 41.5),
        3 => (0.2, 23.0, 25.0),
        4 => (13.8, 32.0, 32.8),
        5 => (20.5, 41.0, 42.5),
        6 => (14.0, 38.0, 39.0),
        _ => (26.0, 39.0, 40.0),
    };
    let sent_back = ("claude", 0.0, Some(9.0), Some((10.5, "returned")));
    match (stage, n) {
        (Stage::Swapped, 2) => {
            return vec![
                ("codex", 13.8, Some(20.0), Some((21.5, "returned"))),
                ("codex", 21.5, None, Some((27.0, "left"))),
                ("pi", 27.8, None, None),
            ];
        }
        (Stage::Swapped, 4) => {
            return vec![
                ("claude", 13.8, Some(26.0), Some((26.4, "conflict"))),
                ("claude", 26.4, Some(30.5), Some((31.5, "collected"))),
            ];
        }
        (Stage::Writing, 1) => return vec![("claude", 0.0, None, None)],
        _ => {}
    }
    let taken = f64::min(taken, gone - 0.2);
    let sent = f64::min(sent, taken - 0.5);
    let last = match at {
        'k' | 'n' | 'h' | 'e' => (member, from, None, None),
        's' => (member, from, Some(sent), None),
        'c' => (member, from, Some(sent), Some((taken, "collected"))),
        'x' => (member, from, None, Some((gone, "stopped"))),
        'u' => (member, from, None, Some((gone, "left"))),
        _ => return Vec::new(),
    };
    let first = (n == 1).then_some(sent_back);
    first.into_iter().chain([last]).collect()
}

/// [`Run`]s as ranch writes them.
fn told(runs: Vec<Run>, began: f64) -> Value {
    let at = |minutes: f64| began + minutes * 60.0;
    let runs = runs.into_iter().map(|(member, from, sent, ended)| {
        json!({"member": member, "started_at": at(from), "submitted_at": sent.map(at),
            "ended_at": ended.map(|(to, _)| at(to)), "result": ended.map(|(_, how)| how)})
    });
    runs.collect()
}

/// [`Stage::Swapped`]: part 2 is pi's now, and codex was let go.
fn swapped(mut swarm: Value) -> Value {
    swarm["parts"][1]["member"] = json!("pi");
    for member in swarm["members"].as_array_mut().into_iter().flatten() {
        let (state, part) = match member["id"].as_str() {
            Some("codex") => ("dismissed", None),
            Some("pi") => ("thinking", Some(2)),
            _ => continue,
        };
        (member["state"], member["part"]) = (json!(state), json!(part));
    }
    swarm
}

/// [`Stage::Busy`]: each takes the next part once the one before is in.
fn busy(mut swarm: Value, now: f64) -> Value {
    let mut free: Vec<f64> = (0..WRITERS.len()).map(|i| 0.2 + i as f64 * 0.05).collect();
    let began = now - BUSY * 60.0;
    let (mut parts, mut hands) = (Vec::new(), vec![None; WRITERS.len()]);
    for (i, title) in MANY.into_iter().enumerate() {
        let who = (0..free.len()).min_by(|a, b| free[*a].total_cmp(&free[*b]));
        let who = who.unwrap_or_default();
        let (n, from) = (i + 1, free[who]);
        let sent = from + 7.0 + (i * 197 % 560) as f64 / 60.0;
        let taken = sent + 0.5 + (i * 13 % 40) as f64 / 30.0;
        free[who] = taken + 0.1;
        let begun = from < BUSY;
        let run = (
            WRITERS[who],
            from,
            (sent <= BUSY).then_some(sent),
            (taken <= BUSY).then_some((taken, "collected")),
        );
        let state = match run {
            _ if !begun => "waiting",
            (_, _, None, _) => "working",
            (_, _, _, None) => "submitted",
            _ => "collected",
        };
        if matches!(state, "working" | "submitted") {
            hands[who] = Some((n, state));
        }
        let held = state == "working" && hands[1].is_some_and(|(of, _)| of == n);
        parts.push(
            json!({"n": n, "title": title, "detail": "", "member": WRITERS[who],
            "after": [], "files_hint": [format!("app/src/browser_{n}.rs")], "files": [],
            "added_at": (n > 12).then_some(now), "state": state, "problem": null,
            "waiting_for": if held { vec!["codex"] } else { vec![] }, "returns": 0,
            "branch": begun.then(|| format!("{BRANCH}.{n}")), "report": null,
            "runs": told(begun.then_some(run).into_iter().collect(), began)}),
        );
    }
    let members = WRITERS
        .iter()
        .zip(&hands)
        .enumerate()
        .map(|(i, (id, hand))| {
            let writes = hand.is_some_and(|(_, state)| state == "working") && i != 1;
            json!({"id": id, "role": "member", "agent": format!("swarm/{ID}/{id}"), "instance": "i",
            "kind": kind(id), "model": null, "effort": null,
            "state": if writes { "thinking" } else { "waiting" }, "turns_left": null,
            "part": hand.map(|(n, _)| n), "worktree": null, "problem": null})
        });
    let lead = swarm["members"]
        .as_array()
        .and_then(|all| all.last())
        .cloned();
    swarm["members"] = members.chain(lead).collect();
    swarm["parts"] = json!(parts);
    (swarm["agents"], swarm["agents_now"]) = (json!(10), json!(10));
    swarm
}

/// [`busy`] before anybody began.
fn plan_ten(mut swarm: Value) -> Value {
    for part in swarm["parts"].as_array_mut().into_iter().flatten() {
        (part["state"], part["added_at"]) = (json!("waiting"), Value::Null);
        (part["waiting_for"], part["runs"]) = (json!([]), json!([]));
        (part["branch"], part["after"]) = (Value::Null, json!([]));
        if part["n"].as_u64() > Some(10) {
            part["after"] = json!([1, 2]);
        }
    }
    for member in swarm["members"].as_array_mut().into_iter().flatten() {
        if member["role"] == "member" {
            (member["state"], member["part"]) = (json!("waiting"), Value::Null);
            member["instance"] = json!("");
        }
    }
    swarm["agents_now"] = json!(0);
    swarm
}

/// What is on the board by then: who, how many minutes in, and what. The program's own are as ranch
/// words them.
fn said(stage: Stage) -> Vec<(&'static str, f64, &'static str)> {
    let agreed = (
        "用户",
        0.0,
        "用户同意第 1 次请求，先定好怎么存，切换和重开都等它。假网页谁也不等，可以同时写。\n\n【共同约定，要改先 @组长】网页按机器、agent 名、实例三样存，都在 browser.rs。\n■ page_of(agent) 取一个 agent 的网页，没有就是空的。\n■ 后台打开的只提示，不抢过来。。分法已通过，开始计时",
    );
    let all = [
        agreed,
        (LEAD, 1.0, "第 1、3 件现在开始。第 2、4 件等第 1 件收进来。"),
        (
            "claude",
            2.0,
            "存的名字按机器、agent 名、实例三样。@codex 你切换时照这个取。",
        ),
        (
            "codex",
            12.0,
            "@claude @组长 第 2 件会用 page_of(agent) 取网页，取不到就留空白页。有三处要你那边配合：一是切换时先存旧的再取新的，不然正在加载的那页会丢；二是 agent 改名以后按实例还能找到；三是后台打开的网页先放着，等切过去再加载，省得一下子起好几个。都不急，写完第 1 件再看也行，不同意请直接说。",
        ),
        (
            LEAD,
            14.0,
            "第 1 件收进来了。退回过一次：漏了 agent 结束时清掉。",
        ),
        (
            "codex",
            19.0,
            "@组长 右侧栏窄了提示会被截断，不在我这件里，要不要顺手改？",
        ),
        (
            LEAD,
            20.0,
            "加人 codex-2，加活 第 5 件 窄窗口里提示看不全（codex-2），第 2 件里发现的，分出去不耽误切换",
        ),
        (
            LEAD,
            21.5,
            "@用户 加了一个人 codex-2，专门改窄窗口里的提示，切换那件不用等。",
        ),
        ("用户", 27.0, "第 5 件别只改宽度，字也短一点"),
        (LEAD, 36.0, "先按普通终端合用一个网页写，等主控回话。"),
        ("paddock/main", 37.0, "@组长 先合用一个，不用另做。"),
        (LEAD, 43.0, "都收进来了，在结果分支上跑一遍全套测试。"),
    ];
    let (_, gone, _) = far(stage);
    if stage == Stage::Busy {
        let many = (0..26).map(|i| {
            let from = match i * 7 % 11 {
                0 => LEAD,
                who => WRITERS[who - 1],
            };
            (from, 0.6 + i as f64 * 0.61, LINES[i % 6])
        });
        let mut said: Vec<_> = [agreed].into_iter().chain(many).collect();
        said.push((
            LEAD,
            16.3,
            "@codex @codex-2 @codex-3 @claude @claude-2 @agy @pi @omp @canter @pi-2 @用户 名字定了，都用 page_of。",
        ));
        said.push(("用户", 16.6, "@codex-3 提示那句短一点"));
        return said;
    }
    let some = match stage {
        Stage::Reading | Stage::Plan | Stage::PlanTen => 0,
        Stage::Again => {
            return vec![(
                "用户",
                0.0,
                "用户不同意第 1 次请求，并成三件就够。请重新 split",
            )];
        }
        _ => all.iter().filter(|(_, at, _)| *at < gone).count(),
    };
    let mut said = all[..some].to_vec();
    match stage {
        Stage::More => said.push((
            "用户",
            26.0,
            "用户同意第 2 次请求，想多开一个人同时写。上限现为 5 人、60 分钟",
        )),
        Stage::Waiting => said.push((
            "codex-2",
            28.0,
            "@codex 提示那句在 browser_view.rs，你占着，等你那件收下我再改。",
        )),
        Stage::Left => said.push(("用户", 33.0, "单独停止 codex")),
        Stage::Swapped => said.extend([
            (LEAD, 27.1, "请走 codex，第 2 件退回后还是抢前台，换个人写"),
            (LEAD, 27.6, "把第 2 件派给 pi，他刚写完假网页，正好能测"),
            (
                LEAD,
                28.2,
                "@pi 后台打开的只提示，不要切过去。codex 写到一半的在 p5-263.2。",
            ),
            ("pi", 29.0, "@组长 明白，先看旧分支，能用的拿过来。"),
        ]),
        _ => {}
    }
    said
}

/// Whether its lead handed in what came of it.
fn finished(stage: Stage) -> bool {
    matches!(
        stage,
        Stage::Done
            | Stage::Telling
            | Stage::Untold
            | Stage::Yours
            | Stage::Closed
            | Stage::Missing
            | Stage::Old
    )
}

/// The swarm at `stage`, without its messages.
fn swarm(stage: Stage, cwd: &Path, now: f64) -> Value {
    let (phase, minutes, at) = far(stage);
    let live = !matches!(phase, "ended" | "closed");
    let planned = matches!(stage, Stage::Plan | Stage::PlanTen | Stage::Again);
    let parts: Vec<Value> = (at.chars().zip(PARTS).enumerate())
        .map(|(i, (at, (title, member, after, detail, files)))| {
            let n = i + 1;
            let state = match at {
                'k' | 'n' | 'h' => "working",
                's' => "submitted",
                'c' => "collected",
                'e' => "stuck",
                'd' => "dropped",
                'x' => "stopped",
                _ => "waiting",
            };
            let begun = !matches!(at, 'w' | 'u' | 'd');
            let files: Vec<&str> = files.split(", ").collect();
            let problem = match at {
                'e' => "出错停下了：API Error: 529 overloaded",
                'u' => "codex 停了，第 2 件没人做",
                _ => "",
            };
            let changing = matches!(at, 'k' | 'n').then(|| files.clone());
            json!({"n": n, "title": title, "detail": detail,
                "member": (at != 'u').then_some(member), "after": after, "files_hint": files,
                "files": changing.unwrap_or_default(),
                "added_at": (n >= 5).then_some(now - 240.0), "state": state,
                "problem": (!problem.is_empty()).then_some(problem), "waiting_for": if at == 'h' { vec![PARTS[1].1] } else { vec![] },
                "returns": usize::from(n == 1 && at == 'c'),
                "branch": begun.then(|| format!("{BRANCH}.{n}")), "report": null,
                "runs": match stage {
                    Stage::Old => json!([]),
                    _ => told(runs(stage, n, at, member, minutes), now - minutes * 60.0),
                }})
        })
        .collect();
    let mut ids: Vec<&str> = Vec::new();
    for (_, member, ..) in &PARTS[..at.len()] {
        if !ids.contains(member) {
            ids.push(member);
        }
    }
    let member = |id: &str| {
        let mut own = (at.chars().zip(PARTS).enumerate()).filter(|(_, (_, part))| part.1 == id);
        let hand = own.find(|(_, (at, _))| matches!(at, 'k' | 'h' | 's' | 'n' | 'e' | 'u'));
        let state = match hand {
            _ if planned => "waiting",
            _ if !live => "gone",
            Some((_, ('k', _))) => "thinking",
            Some((_, ('n', _))) => "needs_you",
            Some((_, ('e', _))) => "stuck",
            Some((_, ('u', _))) => "gone",
            _ => "waiting",
        };
        let hand = hand.filter(|(_, (at, _))| live && *at != 'u');
        let (model, effort) = match kind(id) {
            "claude" => (Some("opus[1m]"), Some("high")),
            "codex" => (Some("gpt-6-astra"), Some("high")),
            _ => (None, None),
        };
        json!({"id": id, "role": "member", "agent": format!("swarm/{ID}/{id}"),
            "instance": if planned { "" } else { "i" }, "kind": kind(id), "model": model,
            "effort": effort, "state": state, "turns_left": null,
            "part": hand.map(|(i, _)| i + 1), "worktree": null,
            "problem": (state == "needs_you").then_some("卡在确认框上")})
    };
    let mut members: Vec<Value> = ids.iter().map(|id| member(id)).collect();
    let here = members.iter().filter(|one| one["state"] != "gone").count();
    let leads = match stage {
        _ if !live => "gone",
        Stage::Reading | Stage::Checking | Stage::Finishing | Stage::Left => "thinking",
        _ => "waiting",
    };
    members.push(
        json!({"id": LEAD, "role": "leader", "agent": format!("swarm/{ID}/leader"),
        "instance": "i", "kind": "claude", "state": leads, "turns_left": null, "part": null,
        "problem": null}),
    );
    let ask = match stage {
        Stage::Plan | Stage::PlanTen => json!({"n": 1, "kind": "plan", "text": WHY}),
        Stage::Again => json!({"n": 2, "kind": "plan", "text": AGAIN}),
        Stage::Limit => {
            json!({"n": 2, "kind": "limit", "text": ONE_MORE, "agents": 5, "minutes": 60})
        }
        _ => Value::Null,
    };
    let most = match stage {
        Stage::More => 5,
        Stage::Ten => 6,
        _ => 4,
    };
    let reason = match stage {
        _ if finished(stage) => Some("done"),
        Stage::Expired | Stage::Gone => Some("timeout"),
        Stage::Stopped => Some("stopped"),
        _ => None,
    };
    let questions = match stage {
        Stage::Question => json!([{"n": 1, "to": "paddock/main", "text": ASKS,
            "asked_at": now - 90.0, "expires_at": null, "state": "waiting", "answer": null,
            "answered_by": null}]),
        _ => json!([]),
    };
    let changed: &[&str] = match stage {
        Stage::Old => &[],
        _ if finished(stage) => &["docs/DESIGN.md"],
        _ => &[],
    };
    let postman = match stage {
        Stage::Lost => "lost",
        _ if live => "running",
        _ => "exited",
    };
    let swarm = json!({"ok": true, "id": ID, "mode": "build", "topic": TOPIC, "task": "P1-2", "cwd": cwd,
        "repo": cwd, "branch": BRANCH, "phase": phase, "end_reason": reason, "postman": postman,
        "started_at": now - minutes * 60.0 - 120.0, "ended_at": (!live).then_some(now),
        "elapsed": minutes * 60.0, "minutes": 60, "turns": null, "agents": most,
        "agents_now": if planned { 0 } else { here }, "ask": ask, "parts": parts,
        "members": members, "repo_changes": changed, "questions": questions, "draft": null,
        "conclusion": finished(stage).then_some(DONE)});
    let told = |state: &str, at: Option<f64>| json!({"state": state, "at": at});
    let (by, notice) = match stage {
        _ if live => ("paddock/main", Value::Null),
        Stage::Old => ("paddock/main", Value::Null),
        Stage::Telling => ("paddock/main", told("waiting", None)),
        Stage::Untold => ("paddock/night", told("gone", Some(now))),
        Stage::Yours => ("用户", told("none", None)),
        _ => ("paddock/main", told("sent", Some(now))),
    };
    let mut swarm = swarm;
    (swarm["opened_by"], swarm["notice"]) = (json!(by), notice);
    match stage {
        Stage::Busy => busy(swarm, now),
        Stage::PlanTen => plan_ten(busy(swarm, now)),
        Stage::Swapped => swapped(swarm),
        _ => swarm,
    }
}

/// Writes `stage` into `dir`: its `head` and its messages.
fn write_stage(stage: Stage, dir: &Path, cwd: &Path, now: f64) -> Result<Value> {
    fs::create_dir_all(dir)?;
    let swarm = swarm(stage, cwd, now);
    fs::write(dir.join("head"), head(&swarm))?;
    let (_, minutes, _) = far(stage);
    for (i, (from, at, text)) in said(stage).into_iter().enumerate() {
        let role = match from {
            LEAD => "leader",
            "用户" => "user",
            "paddock/main" => "opener",
            _ => "member",
        };
        let message = json!({"n": i + 1, "from": from, "role": role,
            "at": now - (minutes - at) * 60.0, "text": text});
        fs::write(dir.join(format!("m-{}", i + 1)), message.to_string())?;
    }
    Ok(swarm)
}

/// Writes one at `stage` into `dir`, and what each decision turns it to.
pub fn write(stage: Stage, dir: &Path, cwd: &Path, now: f64) -> Result<()> {
    let swarm = write_stage(stage, dir, cwd, now)?;
    let writes = dir.join("writes");
    for (name, next) in [
        ("reading", Stage::Reading),
        ("again", Stage::Again),
        ("writing", Stage::Writing),
        ("more", Stage::More),
        ("checking", Stage::Checking),
        ("left", Stage::Left),
        ("stopped", Stage::Stopped),
        ("told", Stage::Done),
        (
            "gone",
            match finished(stage) {
                true => Stage::Closed,
                false => Stage::Gone,
            },
        ),
    ] {
        write_stage(next, &writes.join(name), cwd, now)?;
    }
    let (yes, no) = match stage {
        Stage::Limit => ("more", "checking"),
        _ => ("writing", "reading"),
    };
    if stage == Stage::Telling {
        fs::write(writes.join("telling"), "")?;
    }
    fs::write(writes.join("yes"), yes)?;
    fs::write(writes.join("no"), no)?;
    fs::write(dir.join("open"), "")?;
    fs::create_dir_all(dir.join("status"))?;
    let mut listed = Vec::new();
    for member in swarm["members"].as_array().context("no members")? {
        let name = member["agent"].as_str().unwrap_or_default();
        // Those gone are not there, nor those that were not opened.
        if member["state"] == "gone" && swarm["phase"] != "ended" || member["instance"] == "" {
            continue;
        }
        let of = kind(member["id"].as_str().unwrap_or_default());
        let (state, ago, tool) = match member["state"].as_str() {
            Some("thinking") => match of {
                "claude" => ("working", 480.0, "Edit layout_state.rs"),
                "codex" => ("working", 300.0, "cargo test browser"),
                _ => ("working", 120.0, "Write fake_page.rs"),
            },
            Some("needs_you") => ("blocked", 40.0, "cargo test"),
            _ => ("idle", 60.0, ""),
        };
        let mut agent = json!({"ok": true, "name": name, "kind": of, "instance": "i", "cwd": cwd,
            "state": state, "started": now - 1800.0, "turn_started": now - ago,
            "state_started": now - ago, "last_output": now, "labels": {"swarm": ID}});
        if state == "working" {
            agent["last_tool"] = json!(tool);
        }
        let file = dir.join("status").join(name.replace('/', "_"));
        fs::write(file, agent.to_string())?;
        listed.push(agent.to_string());
    }
    fs::write(dir.join("listed"), listed.join(","))?;
    Ok(())
}

/// Lines of `ranch swarm ls` for several that wrote, over in different ways, the newest first.
pub fn past(cwd: &Path, now: f64) -> Vec<Value> {
    let line = |n: usize, topic: &str, phase: &str, reason: Option<&str>, done: (usize, usize)| {
        let began = now - 5400.0 * n as f64;
        json!({"id": format!("261230-{}", 9 - n), "mode": "build", "topic": topic, "cwd": cwd,
            "repo": cwd, "branch": "p1-3", "task": null, "phase": phase, "end_reason": reason,
            "postman": if reason.is_some() { "exited" } else { "running" }, "started_at": began,
            "ended_at": reason.map(|_| began + 2800.0),
            "members": ["claude", "codex", "pi", LEAD], "has_conclusion": reason == Some("done"),
            "parts": done.1, "collected": done.0, "ask": null, "agents": 4, "agents_now": 0,
            "minutes": 60})
    };
    vec![
        line(1, "侧栏的行高跟着字号走", "building", None, (2, 5)),
        line(2, "设置里的搜索", "closed", Some("done"), (4, 4)),
        line(3, TOPIC, "closed", Some("timeout"), (2, 4)),
        line(4, "把旧的样式表拆开", "closed", Some("halted"), (1, 6)),
    ]
}

/// What the run's `ranch` does for one that writes, ahead of what it does for others.
pub const WRITES: &str = r##"
writes="$dir/writes"
if [ -d "$writes" ]; then
    turn() { /bin/rm -f "$dir"/m-*; /bin/cp "$writes/$1"/* "$dir/"; }
    ok() { echo '{"ok":true}'; exit; }
    case "$1" in
    show)
        # The lead has made another plan some seconds after the first was not wanted.
        if [ -f "$writes/since" ] && [ $(($(/bin/date +%s) - $(/bin/cat "$writes/since"))) -ge 4 ]; then
            /bin/rm "$writes/since"
            turn again
        fi
        if [ -f "$writes/telling" ]; then
            [ -s "$writes/telling" ] || /bin/date +%s > "$writes/telling"
            if [ $(($(/bin/date +%s) - $(/bin/cat "$writes/telling"))) -ge 20 ]; then
                /bin/rm "$writes/telling"
                turn told
            fi
        fi ;;
    approve) turn "$(/bin/cat "$writes/yes")"; ok ;;
    reject)
        turn "$(/bin/cat "$writes/no")"
        [ "$(/bin/cat "$writes/no")" = reading ] && /bin/date +%s > "$writes/since"
        ok ;;
    limit)
        shift 2
        while [ $# -gt 1 ]; do
            case "$1" in
            --agents) /usr/bin/sed -i '' 's/"agents":[0-9]*,"agents_now"/"agents":'"$2"',"agents_now"/' "$dir/head" "$writes"/*/head ;;
            --minutes) /usr/bin/sed -i '' 's/"minutes":[0-9]*,"turns"/"minutes":'"$2"',"turns"/' "$dir/head" "$writes"/*/head ;;
            esac
            shift 2
        done
        ok ;;
    stop)
        case "$2" in */*) turn left ;; *) turn stopped ;; esac
        /bin/sleep 1
        ok ;;
    close)
        turn gone
        /bin/rm "$dir/open"
        echo '{"ok":true,"closed":[],"failed":[],"kept":{"worktrees":[{"member":"codex","path":"~/worktrees/p5-263.codex","message":"有没提交的改动"}],"branches":[{"n":2,"name":"p5-263.2"},{"n":5,"name":"p5-263.5"}]}}'
        exit ;;
    esac
fi
"##;
