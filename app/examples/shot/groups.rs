//! A swarm split into groups in the pictures (P5-279): the made-up discussion of the mockup
//! `docs/设计稿/P5-279-swarm分组` as `ranch swarm` gives it, in `home/swarm/split` for [`SPLIT`]. What is
//! said goes to the board it is said on, `stop` ends one group or the whole; and a swarm started in
//! the dialog with more than ten goes through the stages by itself.
use super::{ID, LEAD, doing, head, kind};
use anyhow::Result;
use serde_json::{Value, json};
use std::{fs, path::Path};

const TOPIC: &str = "几个 agent 一起写同一件代码任务，怎么分工才不互相踩";
const KINDS: [&str; 6] = ["claude", "codex", "agy", "canter", "pi", "omp"];

/// How it stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stage {
    Opening,
    /// As `Opening`, and ranch does not tell of it yet (P5-281).
    Untold,
    /// In the second group one waits for the user.
    Talk,
    /// The second group came to nothing.
    Failed,
    Meeting,
    Done,
}

/// The stages of one started in the dialog, and how many seconds in each comes. It is one of eleven:
/// 4 claude, 4 codex and 3 agy.
const PLAYED: [(Stage, f64); 4] = [
    (Stage::Opening, 0.0),
    (Stage::Talk, 5.0),
    (Stage::Meeting, 40.0),
    (Stage::Done, 70.0),
];

const SAID: [&str; 8] = [
    "先看哪些文件会一起改，再分。两家各写各的接口，合的时候一定撞。",
    "同意先看文件。补一条：共用的文件只许一个人改。",
    "从用的人看：他要的是早点看到东西，不是分得漂亮。先做能跑的一条路，再分开写。",
    "三家都说共用文件归一个人，这条不再谈。@THIRD 说先做一条路，和 @FIRST 的先分块冲突，你们各说代价。",
    "先做一条路的代价是别家要等。等多久没量过。",
    "两边各写各的接口，合的时候两份全要改：上周那件就是这样返工的，见 #1。",
    "@FIRST 等几分钟比返工便宜，我改主意。",
    "那就先定接口，只定会一起改的那几处。",
];
const LAST: [&str; 6] = [
    "共用的文件先列出来，谁也不许单独改。",
    "接口没定就动手，最后都要重写，#6 就是例子。",
    "写的人不能验自己的，这条我坚持。",
    "撞了别让组长改代码，它不知道两边为什么这么写。",
    "一件活最多三家写，再多合不过来。",
    "先看哪些文件会一起改，再决定分几块。",
];
const CAME_TO: [&str; 3] = [
    "按目录分，一人一块；共用的文件只许一个人改，别人要改就在板上说。合并由程序收，撞了退给写的人。",
    "按先后分：先一个人定好接口，再几家同时写。没定接口前不许动手。撞了由组长拆开重分。",
    "按目录分，但每块写完要换一家验收。撞了退给写的人，第二次再撞就交用户。",
];
const LEADS: [(&str, &str); 4] = [
    (
        LEAD,
        "几组都同意：一块只归一个人，写的人不验自己的。对不上的有两处。一、动手前要不要先定接口：@g2 说必须，@g1 没提。二、撞了找谁：退给写的人，还是组长重分？@g2 先说，定接口要花多久？",
    ),
    (
        "g2",
        "本组的依据是 g2 #6：两家各写各的接口，合的时候全要改。没量过要多久，组里估几分钟。",
    ),
    (
        "g1",
        "本组没谈过接口，g1 #2 只说共用文件归一个人。不反对先定接口，前提是只定共用的那几处。",
    ),
    ("用户", "只考虑一台电脑上干活"),
];
const CONCLUSION: &str = "## 答案
先花几分钟把会一起改的地方定好，再按目录分开写，一块只归一个人。

- 共用的文件只许一个人改，别人要改就在板上说。
- 写的人不验自己的，换一家验。
- 撞了先退给写的人；第二次还撞，才由组长重分。

## 怎么验证的
都是读代码和旧任务得出来的，没有真的几家一起写过。

## 没谈拢的
- 一件活最多几家写：第 1 组说三家，第 2 组说看文件多少。

## 关键留言
g2 #6、g1 #2、#4";

fn came_to(at: usize) -> String {
    format!(
        "## 答案\n{}\n\n## 怎么验证的\n各家读了最近两件并行任务的提交记录，没有跑代码。\n\n\
         ## 没谈拢的\n- 一件活最多几家写。\n\n## 关键留言\n#2、#6",
        CAME_TO[at % CAME_TO.len()]
    )
}

/// As ranch deals them out: the kinds in turn, each to the next group.
fn deal(count: usize, kinds: &[&str]) -> Vec<Vec<String>> {
    let rows = kinds.iter().enumerate().flat_map(|(at, kind)| {
        let more = usize::from(at < count % kinds.len());
        std::iter::repeat_n(*kind, count / kinds.len() + more)
    });
    let rows: Vec<&str> = rows.collect();
    let groups = (count + 2) / 5;
    let group = |at: usize| {
        let mut ids: Vec<String> = Vec::new();
        for of in rows.iter().skip(at).step_by(groups) {
            let id = match ids.iter().filter(|id| kind(id) == *of).count() {
                0 => (*of).to_owned(),
                n => format!("{of}-{}", n + 1),
            };
            ids.push(id);
        }
        ids
    };
    (0..groups).map(group).collect()
}

fn role(from: &str) -> &'static str {
    match from {
        LEAD | "总组长" => "leader",
        "用户" => "user",
        _ => "member",
    }
}

struct Group {
    phase: &'static str,
    reason: Option<&'static str>,
    /// What its members are at, the leader last.
    states: Vec<&'static str>,
    /// How much of its time is gone.
    gone: f64,
    said: usize,
}

impl Group {
    fn done(&self) -> bool {
        self.phase == "ended" && self.reason == Some("done")
    }
}

fn group(stage: Stage, at: usize, size: usize) -> Group {
    let mut states = vec!["waiting"; size + 1];
    let mut reason = None;
    let (phase, gone, said) = match stage {
        Stage::Opening | Stage::Untold => {
            match at {
                0 => states[..size].fill("thinking"),
                1 => states[2..].fill("starting"),
                _ => states.fill("starting"),
            }
            ("first_round", 0.02, 0)
        }
        Stage::Talk if at == 1 => {
            states[1] = "needs_you";
            ("discussing", 0.41, 8)
        }
        Stage::Talk if at == 2 => {
            states[0] = "thinking";
            ("reviewing", 0.62, 8)
        }
        Stage::Talk => {
            states[(at * 2 + 1) % size] = "thinking";
            ("discussing", 0.34, 6 + at % 3)
        }
        Stage::Failed if at == 1 => {
            states[..size.min(4)].fill("failed");
            reason = Some("failed");
            ("ended", 0.05, 0)
        }
        Stage::Failed if at == 0 => {
            states[size] = "thinking";
            ("concluding", 0.7, 9)
        }
        _ => {
            reason = Some("done");
            ("ended", 0.55, 9 + at)
        }
    };
    Group {
        phase,
        reason,
        states,
        gone,
        said,
    }
}

/// `part` as it is once it was stopped, or closed.
fn turned(mut part: Value, closed: bool) -> Value {
    if part["phase"] != "ended" {
        part["end_reason"] = json!("stopped");
    }
    part["phase"] = json!(if closed { "closed" } else { "ended" });
    part["postman"] = json!("exited");
    for member in part["members"].as_array_mut().into_iter().flatten() {
        if closed {
            member["state"] = json!("gone");
        } else if member["state"] != "failed" && member["state"] != "starting" {
            member["state"] = json!("waiting");
            member["problem"] = Value::Null;
        }
    }
    part
}

fn put(dir: &Path, name: &str, turn: impl Fn(Value, bool) -> String, value: &Value) -> Result<()> {
    fs::write(dir.join(name), turn(value.clone(), false))?;
    let stopped = turned(value.clone(), false);
    fs::write(dir.join(format!("{name}-stop")), turn(stopped, false))?;
    let closed = turned(value.clone(), true);
    fs::write(dir.join(format!("{name}-gone")), turn(closed, true))?;
    Ok(())
}

/// Writes how it stands in `stage` into `dir`, what is said on the boards since `before`, and
/// gives back its agents as corral tells of them.
fn write_stage(
    stage: Stage,
    before: Option<Stage>,
    dir: &Path,
    cwd: &Path,
    split: &[Vec<String>],
    now: f64,
) -> Result<Vec<Value>> {
    fs::create_dir_all(dir)?;
    let mut agents = Vec::new();
    let say = |part: &str, nth: usize, from: &str, role: &str, text: &str| {
        let add = dir.join("add").join(part);
        fs::create_dir_all(&add)?;
        let message = json!({"n": 0, "from": from, "role": role, "at": now, "text": text});
        fs::write(add.join(format!("{nth:02}")), message.to_string())
    };
    let member = |part: &str, id: &str, name: &str, leader: bool, state: &str| {
        let problem = match state {
            "needs_you" => Some("卡在确认框上"),
            "failed" => Some("没能启动"),
            _ => None,
        };
        let instance = if state == "starting" { "" } else { "i" };
        json!({"id": id, "role": if leader { "leader" } else { "member" },
            "agent": format!("swarm/{ID}/{part}/{name}"), "instance": instance,
            "kind": kind(name), "model": null, "effort": null, "state": state,
            "turns_left": (!leader).then_some(2), "problem": problem})
    };
    let whole = json!({"ok": true, "id": ID, "topic": TOPIC, "cwd": cwd, "task": null,
        "opened_by": "用户", "minutes": 20, "turns": 4, "round": 1, "draft": null,
        "conclusion": null, "end_reason": null, "postman": "running"});
    let with = |mut value: Value, more: Value| {
        for (key, of) in more.as_object().into_iter().flatten() {
            value[key] = of.clone();
        }
        value
    };
    let rounds = |reason: Option<&str>, conclusion: Option<&str>| {
        json!([{"round": 1, "question": null, "first_n": 1, "end_reason": reason,
            "conclusion": conclusion}])
    };
    // What the script puts the number of messages in for, and the messages after.
    let counted = |value: &Value| value.to_string().replace("\"LAST\"", "LAST");
    for (at, ids) in split.iter().enumerate() {
        let part = format!("g{}", at + 1);
        let of = group(stage, at, ids.len());
        let all: Vec<&str> = ids.iter().map(String::as_str).chain([LEAD]).collect();
        let members = all.iter().zip(&of.states).map(|(id, state)| {
            let name = if *id == LEAD { "leader" } else { id };
            member(&part, id, name, *id == LEAD, state)
        });
        let members: Vec<Value> = members.collect();
        let conclusion = of.done().then(|| came_to(at));
        let elapsed = of.gone * 1200.0;
        let own = json!({"id": format!("{ID}/{part}"), "phase": of.phase, "end_reason": of.reason,
            "postman": if of.phase == "ended" { "exited" } else { "running" },
            "started_at": now - elapsed, "round_started_at": now - elapsed,
            "ended_at": (of.phase == "ended").then_some(now), "elapsed": elapsed,
            "last_n": "LAST", "members": members});
        let row = with(own.clone(), json!({"has_conclusion": of.done()}));
        put(
            dir,
            &format!("{part}.row"),
            |value, _| counted(&value),
            &row,
        )?;
        let more = json!({"draft": conclusion, "conclusion": conclusion,
            "rounds": rounds(of.reason, conclusion.as_deref())});
        let own = with(with(whole.clone(), own), more);
        put(
            dir,
            &format!("{part}.head"),
            |value, _| head(&value).replace("\"LAST\"", "LAST"),
            &own,
        )?;

        let spoke = before.map_or(0, |before| group(before, at, ids.len()).said);
        for nth in spoke..of.said {
            let (from, text) = match (nth, of.said) {
                (nth, said) if nth + 1 == said && of.done() => (&*ids[1], "同意初稿。".to_owned()),
                (nth, said) if nth + 1 == said => (
                    &*ids[(at * 2) % ids.len()],
                    LAST[at % LAST.len()].to_owned(),
                ),
                (3, _) => (LEAD, SAID[3].to_owned()),
                (nth, _) => (&*ids[nth % ids.len()], SAID[nth % SAID.len()].to_owned()),
            };
            let text = text.replace("THIRD", &ids[2]).replace("FIRST", &ids[0]);
            say(&part, nth, from, role(from), &text)?;
        }
        for value in &members {
            let (tool, ago) = doing(value["kind"].as_str().unwrap_or_default());
            let (state, ago) = match value["state"].as_str() {
                Some("starting" | "failed") => continue,
                Some("thinking") => ("working", ago),
                Some("needs_you") => ("blocked", 40.0),
                _ => ("idle", 60.0),
            };
            let mut agent = json!({"ok": true, "name": value["agent"], "kind": value["kind"],
                "instance": "i", "cwd": cwd, "state": state, "started": now - elapsed,
                "turn_started": now - ago, "state_started": now - ago, "last_output": now,
                "labels": {"swarm": ID, "group": part}});
            if state == "working" {
                agent["last_tool"] = json!(tool);
            }
            agents.push(agent);
        }
    }

    // Opened with the others, and idle until the leads meet.
    let chair = member("top", "总组长", "leader", true, "waiting");
    agents.push(
        json!({"ok": true, "name": chair["agent"], "kind": "claude", "instance": "i",
        "cwd": cwd, "state": "idle", "started": now, "turn_started": now - 60.0,
        "state_started": now - 60.0, "last_output": now,
        "labels": {"swarm": ID, "group": "top"}}),
    );
    let met = matches!(stage, Stage::Meeting | Stage::Done);
    if met {
        let over = stage == Stage::Done;
        let mut members = Vec::new();
        for at in 0..split.len() {
            let part = format!("g{}", at + 1);
            let state = match at == 1 && !over {
                true => "thinking",
                false => "waiting",
            };
            members.push(member(&part, &part, "leader", false, state));
        }
        members.push(chair.clone());
        let conclusion = over.then_some(CONCLUSION);
        let elapsed = if over { 640.0 } else { 270.0 };
        let own = json!({"id": format!("{ID}/top"), "phase": if over { "ended" } else { "discussing" },
            "end_reason": over.then_some("done"), "minutes": 15, "turns": 3,
            "postman": if over { "exited" } else { "running" }, "started_at": now - elapsed,
            "round_started_at": now - elapsed, "ended_at": over.then_some(now), "elapsed": elapsed,
            "last_n": "LAST", "members": members});
        let row = with(own.clone(), json!({"has_conclusion": over}));
        put(dir, "top.row", |value, _| counted(&value), &row)?;
        let more = json!({"draft": conclusion, "conclusion": conclusion,
            "rounds": rounds(over.then_some("done"), conclusion)});
        let own = with(with(whole.clone(), own), more);
        put(
            dir,
            "top.head",
            |value, _| head(&value).replace("\"LAST\"", "LAST"),
            &own,
        )?;
        if !matches!(before, Some(Stage::Meeting)) {
            for at in 0..split.len() {
                say(
                    "top",
                    at,
                    &format!("g{}", at + 1),
                    "conclusion",
                    &came_to(at),
                )?;
            }
            for (nth, (from, text)) in LEADS.into_iter().enumerate() {
                let from = if from == LEAD { "总组长" } else { from };
                say("top", split.len() + nth, from, role(from), text)?;
            }
        }
        if over {
            say("top", 90, "g1", "member", "同意初稿，g1 #2 引得对。")?;
        }
    }

    let (phase, elapsed) = match stage {
        Stage::Opening | Stage::Untold => ("groups", 6.0),
        Stage::Talk | Stage::Failed => ("groups", 430.0),
        Stage::Meeting => ("meeting", 1100.0),
        Stage::Done => ("ended", 1500.0),
    };
    let over = stage == Stage::Done;
    let own = json!({"phase": phase, "end_reason": over.then_some("done"),
        "postman": if over { "exited" } else { "running" }, "elapsed": elapsed,
        "started_at": now - elapsed, "round_started_at": now - elapsed,
        "conclusion": over.then_some(CONCLUSION),
        "rounds": rounds(over.then_some("done"), over.then_some(CONCLUSION))});
    let open = |value: Value, _| {
        let value = value.to_string();
        value.strip_suffix('}').unwrap_or(&value).to_owned()
    };
    put(dir, "whole", open, &with(whole, own))?;
    Ok(agents)
}

fn write_agents(dir: &Path, agents: &[Value]) -> Result<()> {
    fs::create_dir_all(dir.join("status"))?;
    for agent in agents {
        let name = agent["name"].as_str().unwrap_or_default().replace('/', "_");
        fs::write(dir.join("status").join(name), agent.to_string())?;
    }
    let listed: Vec<String> = agents.iter().map(Value::to_string).collect();
    fs::write(dir.join("listed"), listed.join(","))?;
    Ok(())
}

/// One of `count` that stays in `stage`.
pub fn write(stage: Stage, count: usize, dir: &Path, cwd: &Path, now: f64) -> Result<()> {
    let split = deal(count, &KINDS);
    let agents = write_stage(stage, None, &dir.join("split/0"), cwd, &split, now)?;
    write_agents(dir, &agents)?;
    fs::write(dir.join("split/on"), "")?;
    fs::write(dir.join("open"), "")?;
    if stage == Stage::Untold {
        let why = r#"{"ok":false,"error":"not_found","message":"找不到这一场"}"#;
        fs::write(dir.join("untold"), why)?;
    }
    Ok(())
}

/// That started in the dialog, for `start` to turn to.
pub fn write_played(dir: &Path, cwd: &Path, now: f64) -> Result<()> {
    let split = deal(11, &KINDS[..3]);
    let mut before = None;
    for (at, (stage, from)) in PLAYED.into_iter().enumerate() {
        let own = dir.join("split").join(at.to_string());
        let agents = write_stage(stage, before, &own, cwd, &split, now)?;
        fs::write(own.join("from"), from.to_string())?;
        if stage == Stage::Talk {
            write_agents(&dir.join("split"), &agents)?;
        }
        before = Some(stage);
    }
    Ok(())
}

/// What the run's `ranch` does for one in groups, ahead of what it does for others: `split` is on
/// once there is one, and its stages are `split/0` and on, each from so many seconds in.
pub const SPLIT: &str = r##"
split="$dir/split"
count() { n=0; while [ -f "$split/board/$1/m-$((n + 1))" ]; do n=$((n + 1)); done; echo $n; }
# Turns to the stage it is time for, with what was said in it.
turn() {
    until /bin/mkdir "$split/lock" 2>/dev/null; do /bin/sleep 0.05; done
    at=$(/bin/cat "$split/at" 2>/dev/null || echo -1)
    age=0
    [ -f "$split/began" ] && age=$(($(/bin/date +%s) - $(/bin/cat "$split/began")))
    while [ ! -f "$split/over" ] && [ -d "$split/$((at + 1))" ]; do
        from=$(/bin/cat "$split/$((at + 1))/from" 2>/dev/null || echo 0)
        [ "$age" -ge "$from" ] || break
        at=$((at + 1))
        for said in "$split/$at/add"/*/*; do
            [ -f "$said" ] || continue
            part=${said%/*} part=${part##*/}
            /bin/mkdir -p "$split/board/$part"
            n=$(($(count "$part") + 1))
            /usr/bin/sed "s/\"n\":0/\"n\":$n/" "$said" > "$split/board/$part/m-$n"
        done
        echo $at > "$split/at"
    done
    /bin/rmdir "$split/lock"
    now="$split/$at"
}
# How a part stands: stopped by itself, or with the whole.
how() {
    if [ -f "$split/closed" ]; then echo -gone
    elif [ -f "$split/over" ] || [ -f "$split/stopped-$1" ]; then echo -stop; fi
}
part() { /usr/bin/sed "s/LAST/$(count "$1")/" "$now/$1.$2$(how "$1")"; }
whole() {
    /bin/cat "$now/whole$(how whole)"
    printf ',"groups":['
    comma=
    for g in 1 2 3 4 5 6; do
        [ -f "$now/g$g.row" ] || break
        printf '%s' "$comma"
        part g$g row
        comma=,
    done
    printf '],"meeting":'
    if [ -f "$now/top.row" ]; then part top row; else printf null; fi
    echo '}'
}
# Which part is meant: `261231-1/g2`.
of=${2#*/}
[ "$of" = "$2" ] && of=
if [ "$1" = plan ]; then
    # As ranch deals them out.
    if [ "$2" = --roster ]; then /bin/cat "$3"; else printf '%s' "$3" | /usr/bin/tr , '\n' | /usr/bin/sed 's/.*/{"kind":"&"}/'; fi |
        /usr/bin/awk 'BEGIN { RS = "}" }
            match($0, /"kind":"[a-z]+"/) {
                kind = substr($0, RSTART + 8, RLENGTH - 9); n = 1
                if (match($0, /"count":[0-9]+/)) n = substr($0, RSTART + 8, RLENGTH - 8)
                if ($0 ~ /"leader":/) next
                if (!(kind in many)) kinds[++of] = kind
                many[kind] += n; all += n
            }
            END {
                groups = int((all + 2) / 5)
                for (k = 1; k <= of; k++) for (i = 0; i < many[kinds[k]]; i++) {
                    g = at++ % groups; n = ++had[g, kinds[k]]
                    row[g] = row[g] (row[g] ? "," : "") "\"" kinds[k] (n > 1 ? "-" n : "") "\""
                }
                printf "{\"ok\":true,\"grouped\":true,\"members\":%d,\"agents\":%d,\"groups\":[", all, all + groups + 1
                for (g = 0; g < groups; g++) printf "%s[%s]", (g ? "," : ""), row[g]
                print "]}"
            }'
    exit
fi
if [ "$1" = start ] && [ -f "$split/listed" ]; then
    for word in "$@"; do [ -f "$word" ] && /usr/bin/grep -q '"members"' "$word" && roster=$word; done
    many=$([ -n "$roster" ] && /usr/bin/tr '}' '\n' < "$roster" | /usr/bin/awk -F '"count":' '/"kind":/ { n += NF > 1 ? $2 + 0 : 1 } END { print n + 0 }')
    if [ "${many:-0}" -gt 10 ]; then
        printf '%s\0' 2 roster "$(/bin/cat "$roster")" >> "$HOME/ranch-calls"
        /bin/sleep 2
        /bin/cp "$split/listed" "$dir/listed"
        /bin/cp "$split/status/"* "$dir/status/"
        /bin/date +%s > "$split/began"
        : > "$split/on"
        : > "$dir/open"
        turn
        whole
        exit
    fi
fi
if [ -f "$split/on" ] && [ ! -f "$dir/untold" ]; then
    case "$1" in
    show)
        turn
        if [ -z "$of" ]; then whole; exit; fi
        if [ ! -f "$now/$of.head" ]; then
            echo '{"ok":false,"error":"not_found","message":"找不到这一组"}'
            exit 3
        fi
        part "$of" head
        n=$(($4 + 1)) comma=
        while [ -f "$split/board/$of/m-$n" ]; do
            printf '%s' "$comma"
            /bin/cat "$split/board/$of/m-$n"
            comma=, n=$((n + 1))
        done
        echo ']}'
        exit ;;
    tell)
        turn
        # To the whole: every group, and the leads once they meet.
        parts=${of:-g1 g2 g3 g4 g5 g6}
        [ -z "$of" ] && [ -f "$now/top.row" ] && parts=top
        said=$(printf '%s' "$3" | /usr/bin/sed 's/\\/\\\\/g; s/"/\\"/g' | /usr/bin/awk 'NR > 1 { printf "\\n" } { printf "%s", $0 }')
        for g in $parts; do
            [ -f "$now/$g.row" ] || continue
            /usr/bin/grep -q '"phase":"ended"' "$now/$g.row" && continue
            /bin/mkdir -p "$split/board/$g"
            n=$(($(count "$g") + 1))
            printf '{"n":%s,"from":"用户","role":"user","at":%s,"text":"%s"}' "$n" "$(/bin/date +%s)" "$said" > "$split/board/$g/m-$n"
        done
        echo '{"ok":true}'
        exit ;;
    stop)
        turn
        : > "$split/${of:+stopped-}${of:-over}"
        echo '{"ok":true}'
        exit ;;
    close)
        turn
        : > "$split/over"
        : > "$split/closed"
        /bin/rm "$dir/open"
        echo '{"ok":true}'
        exit ;;
    esac
fi
"##;
