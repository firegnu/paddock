//! Draws paddock's window into a PNG without showing it, for the before and after pictures of a
//! change to what it looks like (DESIGN §13 P5-221). Everything in it is made up: agents from a
//! `corral` written for the run, a repository made for it, a home of its own. It never reads the
//! user's agents, settings or layout, and no window opens. `--look FOLDER` puts a copy of a folder of
//! pictures with its `look.json` (id P1-1) in the repository, for the user's row, card and window.
//! `--asks` picks what the agent that waits asks, `--limits` what is left of the agents' limits, and
//! `--mouse` where the mouse is, in points of the window drawn.
//!
//! ```sh
//! cargo run --example shot -- --out after.png --layer kanban --light --size 1440x900
//! ```
use anyhow::{Context as _, Result, anyhow, bail, ensure};
use gpui::{AnyWindowHandle, AppContext as _, HeadlessAppContext, px, size};
use paddock::{
    config::Config,
    fonts::UiFont,
    layout_state::{Content, Layout, SavedNode, SavedTab, Store},
    menu,
    menubar_view::{self, PanelView},
    right_panel::{self, Tab},
    theme::Theme,
    view::{Launch, Options},
    window::{NewShell, PaddockWindow},
    windows,
};
use std::{
    fs,
    os::unix::fs::PermissionsExt as _,
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
    time::{Duration, Instant, UNIX_EPOCH},
};

const HELP: &str = "shot --out FILE.png [--layer none|overview|menubar|kanban|inbox|settings|look] [--look FOLDER] [--light] \
[--asks command|long|wide|question|questions|nothing] [--limits plenty|low|used-up|old|unknown|missing] [--mouse X,Y] \
[--size WIDTHxHEIGHT] [--ui-size PX]";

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
    light: bool,
    size: (f32, f32),
    ui_size: Option<f32>,
}

fn ask() -> Result<Ask> {
    let mut args = std::env::args().skip(1);
    let mut out = None;
    let mut ask = Ask {
        out: PathBuf::new(),
        layer: Layer::None,
        look: None,
        asks: "command".into(),
        limits: "plenty".into(),
        mouse: None,
        light: false,
        size: (1440.0, 900.0),
        ui_size: None,
    };
    while let Some(arg) = args.next() {
        let mut value = || args.next().with_context(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--out" => out = Some(std::path::absolute(value()?)?),
            "--look" => ask.look = Some(std::path::absolute(value()?)?),
            "--light" => ask.light = true,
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

impl Stage {
    fn set(look: Option<&Path>, asks: &str, limits: (String, Option<String>)) -> Result<Stage> {
        let home = std::env::temp_dir().join(format!("paddock-shot-{}", std::process::id()));
        fs::create_dir(&home)?;
        let stage = Stage {
            home: home.canonicalize()?,
        };
        let bin = stage.home.join("bin");
        fs::create_dir(&bin)?;
        // SAFETY: the first thing `main` does, before any other thread is there.
        unsafe {
            for (key, _) in std::env::vars_os() {
                let name = key.to_string_lossy();
                if ["CORRAL", "PADDOCK", "SADDLE", "CLAUDE", "XDG_", "GIT_"]
                    .iter()
                    .any(|own| name.starts_with(own))
                {
                    std::env::remove_var(&key);
                }
            }
            std::env::set_var("HOME", &stage.home);
            std::env::set_var("XDG_STATE_HOME", stage.home.join("state"));
            std::env::set_var("PATH", format!("{}:/usr/bin:/bin", bin.display()));
        }
        let repo = stage.repo();
        fs::create_dir_all(repo.join("docs/任务"))?;
        for (id, title, more) in TASKS {
            let text = format!("# 任务：{title}\n\n依据：样例\n{more}\n## 要做的\n- 样例\n");
            fs::write(repo.join(format!("docs/任务/{id}-sample.md")), text)?;
        }
        stage.git(&["init", "-q", "-b", "main"])?;
        stage.git(&["add", "."])?;
        stage.git(&["commit", "-q", "-m", "Tasks"])?;
        for id in ["p1-1", "p1-2"] {
            let place = stage.home.join(id).display().to_string();
            stage.git(&["worktree", "add", "-q", "-b", id, &place])?;
        }
        if let Some(look) = look {
            let folder = stage.pictures();
            fs::create_dir_all(&folder)?;
            for entry in fs::read_dir(look)? {
                let entry = entry?;
                fs::copy(entry.path(), folder.join(entry.file_name()))?;
            }
        }
        let corral = bin.join("corral");
        fs::write(&corral, stage.corral(asks, &limits.0)?)?;
        fs::set_permissions(&corral, fs::Permissions::from_mode(0o755))?;
        if let Some(said) = limits.1 {
            let canter = bin.join("canter");
            let text = format!(
                "#!/bin/sh\n[ \"$*\" = 'balance --json' ] || exit 1\nprintf '%s\\n' '{said}'\n"
            );
            fs::write(&canter, text)?;
            fs::set_permissions(&canter, fs::Permissions::from_mode(0o755))?;
        }
        Ok(stage)
    }

    fn repo(&self) -> PathBuf {
        self.home.join("paddock")
    }

    /// Where the pictures to look at go.
    fn pictures(&self) -> PathBuf {
        self.repo().join(".git/paddock/look/P1-1")
    }

    fn git(&self, args: &[&str]) -> Result<()> {
        let who = [
            "-c",
            "user.name=Sample",
            "-c",
            "user.email=sample@example.com",
        ];
        let output = Command::new("/usr/bin/git")
            .args(who)
            .args(args)
            .current_dir(self.repo())
            .output()?;
        ensure!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(())
    }

    fn corral(&self, asks: &str, limits: &str) -> Result<String> {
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
        let agents = [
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
                &format!(r#","labels":{{"task":"P1-2"}}{}"#, waiting(asks)?),
            ),
        ];
        let status = |(name, agent): (&str, &String)| {
            format!("\"status paddock/{name}\") printf '%s\\n' '{agent}' ;;")
        };
        let names = ["main", "icons", "search"];
        let status: Vec<String> = names.into_iter().zip(&agents).map(status).collect();
        Ok(format!(
            r#"#!/bin/sh
case "$1 $2" in
"ls "*) printf '%s\n' '{{"ok":true,"agents":[{}]}}' ;;
{}
"reply "*) echo '{{"ok":true,"text":"The icons are drawn and the tests pass.","at":{now}}}' ;;
quota*) printf '%s\n' '{limits}' ;;
"history --since") echo '{{"ok":true,"now":{now},"agents":[]}}' ;;
*) echo '{{"ok":false,"error":"sample","message":"not in the sample"}}'; exit 1 ;;
esac
"#,
            agents.join(","),
            status.join("\n")
        ))
    }
}

/// The saved layout to open: one shell's pane in the repository, and Kanban beside it if asked.
fn layout(stage: &Stage, ask: &Ask) -> Layout {
    Layout {
        version: 1,
        active_tab: 0,
        tabs: vec![SavedTab {
            tree: SavedNode::Pane { pane: 0 },
            active: 0,
            panes: vec![Content::Shell {
                cwd: stage.repo().display().to_string(),
            }],
        }],
        sidebar_collapsed: false,
        right_sidebar: right_panel::Saved {
            open: ask.layer == Layer::Kanban,
            tab: Tab::Kanban,
            ..Default::default()
        },
        activity_folded: false,
        sidebar_folded: Default::default(),
        window_size: Default::default(),
        machines: Default::default(),
    }
}

/// A shell that only shows a few lines.
fn shell(stage: &Stage) -> Result<String> {
    let path = stage.home.join("bin/zsh");
    fs::write(
        &path,
        "#!/bin/sh\nprintf '\\033[32m~/paddock\\033[0m main\\r\\n$ cargo test\\r\\n\\033[1mtest result: ok.\\033[0m 214 passed; 0 failed\\r\\n$ '\nexec /bin/cat\n",
    )?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?;
    Ok(path.display().to_string())
}

/// Lets what runs beside the window go on for `time`, drawing it as it goes.
fn go_on(cx: &mut HeadlessAppContext, window: AnyWindowHandle, time: Duration) -> Result<()> {
    let began = Instant::now();
    let mut last = began;
    while began.elapsed() < time {
        std::thread::sleep(Duration::from_millis(20));
        // All the time that went by, what drawing took of it too.
        let now = Instant::now();
        cx.advance_clock(now - last);
        last = now;
        cx.run_until_parked();
        cx.update_window(window, |_, window, _| window.refresh())?;
        cx.run_until_parked();
    }
    Ok(())
}

fn main() -> Result<()> {
    let ask = ask()?;
    let stage = Stage::set(ask.look.as_deref(), &ask.asks, limits(&ask.limits)?)?;
    let mut config = Config::parse(if ask.light {
        "theme = \"lagoon-light\"\nmascot_enabled = false\n"
    } else {
        "theme = \"lagoon\"\nmascot_enabled = false\n"
    })?;
    config.ui_font_size = ask.ui_size.unwrap_or(config.ui_font_size);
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
        program: shell(&stage)?,
        cwd: stage.repo().display().to_string(),
        instance: String::new(),
        ctl_problem: None,
    };
    let saved = layout(&stage, &ask);
    let text = gpui_platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(
        text,
        Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    cx.update(|cx| {
        cx.set_global(UiFont::from_config(&config));
        cx.bind_keys(menu::bindings());
        cx.bind_keys(paddock::text_input::bindings());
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
    go_on(&mut cx, shown, Duration::from_secs(8))?;
    let read = Instant::now();
    while ask.look.is_some()
        && cx.read_window(&main, |main, cx| main.read(cx).looks_waiting())? == 0
    {
        ensure!(
            read.elapsed() < Duration::from_secs(30),
            "paddock did not find the pictures"
        );
        go_on(&mut cx, shown, Duration::from_secs(1))?;
    }
    match ask.layer {
        Layer::None | Layer::Kanban => {}
        // The panel is filled from the Overview, whose opening reads the tasks' titles.
        Layer::Overview | Layer::Menubar => cx.update_window(shown, |_, window, cx| {
            window.dispatch_action(Box::new(menu::ShowOverview), cx)
        })?,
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
    go_on(&mut cx, shown, Duration::from_secs(3))?;
    let mut tall = None;
    if ask.layer == Layer::Menubar {
        let (look, width) = cx.update(|cx| {
            let look = main.update(cx, |main, _, cx| main.menubar_look(cx));
            look.map(|look| (look, UiFont::get(cx).scale(menubar_view::WIDTH)))
        })?;
        let most = px(ask.size.1);
        let panel = cx.open_window(size(px(width), most), |window, cx| {
            cx.new(|cx| PanelView::new(look, most, window, cx))
        })?;
        shown = panel.into();
        go_on(&mut cx, shown, Duration::from_secs(1))?;
        tall = cx.read_window(&panel, |panel, cx| panel.read(cx).height())?;
    }
    if let Some((x, y)) = ask.mouse {
        let to = gpui::MouseMoveEvent {
            position: gpui::point(px(x), px(y)),
            ..Default::default()
        };
        cx.update_window(shown, |_, window, cx| {
            window.dispatch_event(gpui::PlatformInput::MouseMove(to), cx);
        })?;
        go_on(&mut cx, shown, Duration::from_millis(300))?;
    }
    let mut picture = cx.capture_screenshot(shown)?;
    if let Some(tall) = tall {
        // Two pixels to the point.
        let tall = (2.0 * f32::from(tall)) as u32;
        picture = image::imageops::crop_imm(&picture, 0, 0, picture.width(), tall).to_image();
    }
    picture.save(&ask.out)?;
    println!(
        "{} {}x{}",
        ask.out.display(),
        picture.width(),
        picture.height()
    );
    Ok(())
}
