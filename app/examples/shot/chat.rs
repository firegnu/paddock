//! The chat in the pictures (P5-230): a made-up conversation with paddock/main as `corral
//! transcript` gives it, written into files that the run's `corral` answers with. What is sent it
//! joins the conversation, and `esc` stops it.
use anyhow::{Result, bail};
use serde_json::{Value, json};
use std::{fs, path::Path};

/// How the agent stands, by its name in `--chat`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scene {
    Idle,
    Working,
    Asking,
    Approval,
    Unsupported,
    /// Someone types in its terminal: the first send is refused.
    Typing,
    /// Something not sent is in its terminal: it goes along.
    Merged,
}

impl Scene {
    pub fn read(name: &str) -> Result<Scene> {
        Ok(match name {
            "idle" => Scene::Idle,
            "working" => Scene::Working,
            "asking" => Scene::Asking,
            "approval" => Scene::Approval,
            "unsupported" => Scene::Unsupported,
            "typing" => Scene::Typing,
            "merged" => Scene::Merged,
            other => bail!("--chat takes no {other}"),
        })
    }

    /// The agent whose chat is on show.
    pub fn agent(self) -> &'static str {
        match self {
            Scene::Unsupported => "paddock/icons",
            _ => "paddock/main",
        }
    }

    fn state(self) -> &'static str {
        match self {
            Scene::Working => "working",
            Scene::Asking | Scene::Approval => "blocked",
            _ => "idle",
        }
    }
}

/// paddock/main in `state` for `ago` seconds, as `corral status` says it.
fn status(state: &str, since: Value, now: f64, cwd: &Path) -> Value {
    json!({"ok": true, "name": "paddock/main", "kind": "claude", "instance": "i", "cwd": cwd,
        "state": state, "started": now - 9000.0, "turn_started": since, "state_started": since,
        "last_output": now, "labels": {"role": "controller", "effort": "high", "model": "Opus"},
        "title": "Exports by page", "capabilities": {"steer": 1},
        "supports": {"transcript": true, "answer": false}})
}

fn text(text: &str) -> Value {
    json!({"text": text, "truncated": false})
}

/// The conversation as it is written down here: an id for each, and the time it was.
struct Told {
    now: f64,
    items: Vec<Value>,
}

impl Told {
    fn add(&mut self, ago: f64, kind: &str, more: Value) -> &mut Self {
        let mut item = json!({"id": format!("i{}", self.items.len()), "kind": kind,
            "at": self.now - ago});
        let more = more.as_object().cloned().unwrap_or_default();
        item.as_object_mut().unwrap().extend(more);
        self.items.push(item);
        self
    }

    fn user(&mut self, ago: f64, text: &str) -> &mut Self {
        self.add(
            ago,
            "user",
            json!({"text": text, "truncated": false, "images": 0}),
        )
    }

    fn agent(&mut self, ago: f64, text: &str) -> &mut Self {
        self.add(ago, "assistant", json!({"text": text, "truncated": false}))
    }

    fn thought(&mut self, ago: f64, seconds: f64) -> &mut Self {
        self.add(ago, "thinking", json!({"seconds": seconds}))
    }

    /// A tool's call; `seconds` none while it runs.
    fn tool(&mut self, ago: f64, tool: &str, target: &str, seconds: Option<f64>) -> &mut Self {
        let action = match tool {
            "Read" => "read",
            "Edit" => "edit",
            "Bash" => "run",
            "Task" => "agent",
            _ => "other",
        };
        let status = if seconds.is_some() { "ok" } else { "running" };
        let more = json!({"tool": tool, "action": action, "target": target, "truncated": false,
            "status": status, "seconds": seconds, "added": null, "removed": null});
        self.add(ago, "tool", more)
    }

    /// Of the last one.
    fn with(&mut self, name: &str, value: Value) -> &mut Self {
        self.items.last_mut().unwrap()[name] = value;
        self
    }

    fn id(&self) -> String {
        self.items.last().unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned()
    }
}

fn section(items: &[Value], after: &str, before: Option<&str>) -> String {
    json!({"ok": true, "name": "paddock/main", "instance": "i", "session": "sample",
        "reset": false, "items": items, "after": after, "before": before, "more": false})
    .to_string()
}

const OLD: &str = "fn export(&self, out: &mut impl Write) -> Result<()> {
    let rows = self.load_all()?;
    out.write_all(render(&rows).as_bytes())?;
    out.flush()
}
";
const NEW: &str = "fn export(&self, out: &mut impl Write) -> Result<()> {
    for page in self.pages(1000) {
        render_into(&page?, out)?;
    }
    out.flush()
}
";
const OUTPUT: &str = "\u{1b}[1mrunning 6 tests\u{1b}[0m
test export::empty ... \u{1b}[32mok\u{1b}[0m
test export::streams_pages ... \u{1b}[32mok\u{1b}[0m
test export::keeps_order ... \u{1b}[32mok\u{1b}[0m
test export::last_page_is_whole ... \u{1b}[32mok\u{1b}[0m
test export::quotes ... \u{1b}[32mok\u{1b}[0m
test export::wide_rows ... \u{1b}[32mok\u{1b}[0m

test result: \u{1b}[32mok\u{1b}[0m. 6 passed; 0 failed; finished in 1.84s
";

/// Writes the files; the agent's directory is `cwd`.
pub fn write(scene: Scene, home: &Path, cwd: &Path, now: f64) -> Result<()> {
    let dir = home.join("chat");
    fs::create_dir(&dir)?;
    let put = |name: &str, text: String| fs::write(dir.join(name), text + "\n");
    let mut told = Told {
        now,
        items: Vec::new(),
    };
    let mut details = Vec::new();
    // Long before: two sections of it, read as the user scrolls up.
    let asked = [
        "先看看导出这块的代码，说说你的理解。",
        "只看，不改。",
        "那按页读会不会变慢？",
        "存储层还有谁在用 load_all？",
        "测试跑一遍要多久？",
        "这个报错以前见过吗？",
    ];
    let answers = [
        "导出分三步：读出整张表，拼成文本，再写到文件。每一步都等前一步全部做完。",
        "明白，只看不改。目前看到两处值得留意：`load_all()` 没有上限，`render()` 会再复制一份。",
        "不会明显变慢。每页一千行，读盘次数多一些，但不用一次分配几个 G 的内存。\n\n1. 小表几乎没有差别\n2. 大表反而更快，因为不再换页",
        "只有导出和一个旧的迁移脚本在用。",
        "全部跑完大约 `40s`，只跑导出的不到 `2s`。",
        "见过一次，是临时目录写满了，和这次改动没有关系。",
    ];
    for n in 0..36 {
        let ago = 90_000.0 - 2000.0 * n as f64;
        told.user(ago, &format!("{}（第 {} 次）", asked[n % 6], n / 6 + 1));
        told.tool(
            ago - 5.0,
            "Read",
            &format!("{}/src/export.rs", cwd.display()),
            Some(0.1),
        );
        told.agent(ago - 60.0, answers[n % 6]);
    }
    told.add(
        6200.0,
        "event",
        json!({"event": "interrupted", "text": null}),
    );
    told.add(
        6100.0,
        "command",
        json!({"source": "shell", "text": "git log --oneline -3", "truncated": false}),
    );
    details.push((told.id(), json!({"output": text("4f1c2ab Read rows by page\n91d07ee Quote cells\n0b3a5c8 Export to CSV\n")})));
    let earlier = told.items.len();
    // The one in the mockup.
    told.user(
        3600.0,
        "导出大表的时候内存会涨到几个 G，先查一下为什么，别急着改。",
    );
    told.tool(
        3590.0,
        "Read",
        &format!("{}/src/export.rs", cwd.display()),
        Some(0.1),
    );
    told.tool(3580.0, "Bash", "rg \"load_all\" src", Some(0.1));
    told.tool(3570.0, "Task", "Find every caller of export", Some(48.0));
    details.push((told.id(), json!({"input": text(&json!({"description": "Find every caller of export",
        "prompt": "Look for every place that calls export() and say what it does with it.\nChange nothing."}).to_string()),
        "output": text("Two callers: the export command, and an old migration script.")})));
    told.tool(
        3510.0,
        "Read",
        &format!("{}/src/store/page.rs", cwd.display()),
        Some(0.1),
    );
    told.agent(3490.0, "原因在 `export()`：它先用 `load_all()` 把整张表读进内存，拼成一个大字符串，再一次写出去。表有多大，内存就涨多少，而且同时留着两份。\n\n存储层本来就有按页读的 `pages()`，导出没用上。");
    told.add(700.0, "event", json!({"event": "compacted", "text": null}));
    told.user(600.0, "改成一页一页写，顺序不能变，补一个测试。")
        .with("images", json!(1));
    told.thought(590.0, 12.0);
    told.tool(
        570.0,
        "Edit",
        &format!("{}/src/export.rs", cwd.display()),
        Some(0.1),
    );
    told.with("added", json!(18)).with("removed", json!(9));
    details.push((
        told.id(),
        json!({"changes": [{"file": "src/export.rs", "old": text(OLD), "new": text(NEW)}]}),
    ));
    told.tool(
        540.0,
        "Edit",
        &format!("{}/tests/export.rs", cwd.display()),
        Some(0.1),
    );
    told.with("added", json!(41)).with("removed", json!(0));
    told.tool(500.0, "Bash", "cargo test export", Some(3.2))
        .with("status", json!("failed"));
    told.tool(
        470.0,
        "Edit",
        &format!("{}/src/store/page.rs", cwd.display()),
        Some(0.1),
    );
    told.with("added", json!(3)).with("removed", json!(1));
    let (old, new) = (
        "    for row in &page[..size] {\n",
        "    // The last page is not full.\n    let end = page.len().min(size);\n    for row in &page[..end] {\n",
    );
    details.push((
        told.id(),
        json!({"changes": [{"file": "src/store/page.rs", "old": text(old), "new": text(new)}]}),
    ));
    told.tool(400.0, "Bash", "cargo test export", Some(5.1));
    details.push((told.id(), json!({"input": text(&json!({"command": "cargo test export"}).to_string()), "output": text(OUTPUT)})));
    told.agent(348.0, "改好了，现在一次只留 1000 行在内存里。\n\n- 顺序和原来一样，新测试会对比前后两份输出。\n- 第一次测试没过：最后一页不满时少写了一行，已经在 `page.rs` 里修了。\n\n我用 200 万行的样例试了一次，内存最高 38 MB，原来是 2.1 GB。");
    match scene {
        // As it comes when several lines were pasted, thinking alone, and an answer in lines.
        Scene::Idle => {
            told.user(347.0, "\n\n\n改了哪几个文件？\n  每个一行就行\n\n");
            told.thought(342.0, 4.0);
            told.agent(341.0, "`src/export.rs`：一页一页读，一页一页写\n`src/store/page.rs`：最后一页不满时也写全\n`tests/export.rs`：对比前后两份输出");
        }
        Scene::Working => {
            told.user(68.0, "可以。再加一个进度条，每一页更新一次。");
            told.tool(
                60.0,
                "Read",
                &format!("{}/src/cli.rs", cwd.display()),
                Some(0.1),
            );
            told.tool(
                30.0,
                "Edit",
                &format!("{}/src/progress.rs", cwd.display()),
                Some(0.1),
            );
            told.with("added", json!(52)).with("removed", json!(0));
            told.tool(8.0, "Bash", "cargo test progress", None);
        }
        Scene::Asking => {
            told.user(68.0, "可以。再加一个进度条，每一页更新一次。");
            told.tool(
                60.0,
                "Read",
                &format!("{}/src/cli.rs", cwd.display()),
                Some(0.1),
            );
        }
        Scene::Approval => {
            told.user(68.0, "可以，提交并推送吧。");
            told.tool(
                60.0,
                "Bash",
                "git commit -m \"Stream exports by page\"",
                Some(0.2),
            );
        }
        _ => {}
    }
    let items = &told.items;
    put("last", section(&items[earlier..], "end", Some("b1")))?;
    put("b1", section(&items[50..earlier], "no", Some("b0")))?;
    put("b0", section(&items[..50], "no", None))?;
    put("end", section(&[], "end", None))?;
    for item in items {
        let id = item["id"].as_str().unwrap();
        let given = details.iter().find(|(of, _)| of == id);
        // Most have nothing kept of what came of them, as a picture that was read has not.
        let mut detail = json!({"input": null, "output": null, "changes": null, "text": null});
        if let Some(Value::Object(given)) = given.map(|(_, detail)| detail.clone()) {
            detail.as_object_mut().unwrap().extend(given);
        }
        let said = json!({"ok": true, "name": "paddock/main", "instance": "i",
            "session": "sample", "item": item, "detail": detail});
        put(&format!("item-{id}"), said.to_string())?;
    }
    let ago = if scene.state() == "idle" { 340.0 } else { 68.0 };
    let mut stands = status(scene.state(), json!(now - ago), now, cwd);
    match scene {
        Scene::Asking => {
            let option = |label: &str, more: &str| json!({"label": label, "description": more});
            stands["questions"] = json!({"truncated": false, "items": [{"header": "Progress",
                "question": "进度条要显示在哪里？", "options": [
                    option("只在终端里运行时显示", "输出接到文件或管道时不画"),
                    option("总是显示", "写到 stderr，不影响导出的内容"),
                    option("加一个 --progress 开关", "默认不显示")]}]});
        }
        Scene::Approval => {
            stands["command"] = json!({"text": "git push origin main", "truncated": false});
        }
        _ => {}
    }
    put("status", stands.to_string())?;
    // What it stands at after a send and after `esc`, from a time written in then.
    for state in ["working", "idle"] {
        put(state, status(state, json!("@AT@"), now, cwd).to_string())?;
    }
    if scene == Scene::Typing {
        put("typing", String::new())?;
    }
    if scene == Scene::Merged {
        put("merged", String::new())?;
    }
    Ok(())
}

/// The part of the run's `corral` that answers for paddock/main from those files. It has only the
/// commands of the system by their whole path.
pub const CORRAL: &str = r#"
"status paddock/main") exec /bin/cat "$HOME/chat/status" ;;
"transcript paddock/main")
    case "$3" in
    --item) file="item-$4" ;;
    --before) file=$4 ;;
    --after) file=end; for next in "$HOME"/chat/after-*; do [ -f "$next" ] && file=${next##*/} && break; done ;;
    *) file=last ;;
    esac
    /bin/cat "$HOME/chat/$file"
    case "$file" in after-*) /bin/rm "$HOME/chat/$file" ;; esac ;;
"send paddock/main"|"keys paddock/main")
    if [ -f "$HOME/chat/typing" ] && [ "$1" = send ]; then
        /bin/rm "$HOME/chat/typing"
        typed=$(($(/bin/date +%s) - 22))
        /usr/bin/sed "s/}\$/,\"last_human_input\":$typed}/" "$HOME/chat/status" > "$HOME/chat/new" && /bin/mv "$HOME/chat/new" "$HOME/chat/status"
        echo '{"ok":false,"error":"human_active","message":"someone typed in its terminal in the last 30 seconds"}'
        exit 8
    fi
    at=$(/bin/date +%s)
    if [ "$1" = send ]; then
        state=working
        said=$(printf '%s' "$3" | /usr/bin/sed 's/\\/\\\\/g; s/"/\\"/g' | /usr/bin/awk 'NR > 1 { printf "\\n" } { printf "%s", $0 }')
        item='{"id":"sent-'$at-$$'","kind":"user","at":'$at',"text":"'$said'","truncated":false,"images":0}'
    else
        state=idle
        item='{"id":"stop-'$at-$$'","kind":"event","at":'$at',"event":"interrupted","text":null}'
    fi
    printf '%s\n' '{"ok":true,"session":"sample","reset":false,"items":['"$item"'],"after":"end","before":null,"more":false}' > "$HOME/chat/after-$at-$$"
    /usr/bin/sed "s/\"@AT@\"/$at/g" "$HOME/chat/$state" > "$HOME/chat/new" && /bin/mv "$HOME/chat/new" "$HOME/chat/status"
    if [ -f "$HOME/chat/merged" ]; then echo '{"ok":true,"merged_with_draft":true}'; else echo '{"ok":true}'; fi ;;
"#;
