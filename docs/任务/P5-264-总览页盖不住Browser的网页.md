# 任务：总览页盖不住 Browser 的网页

2026-12-31，paddock/main 写，用户当天看过同意开工（“可以，提交 P5-264 并开工吧”），paddock/main 自己做。
类型：Bug 修复
依据：用户 12-31 发来截图：右侧栏开着 Browser 的网页，打开总览页，网页还压在总览页上，挡住右边的时间线和下面的额度。
执行：主控
（理由：只补一处登记和一个测试，原因已经查清，相关代码刚读过。）
提示：依据证据定位并修复导致问题的原因，保持无关行为不变。

## 用户原话
- “插一个一个任务。现在有这么一个bug。”（附截图）

## 原因
Browser 的网页是压在界面上面的系统原生视图，界面自己画的东西盖不住它。所以弹层都要用 `browser::cover()` 登记自己盖住了哪里，网页看到有重叠就先藏起来（`app/src/browser.rs` 的 `cover`、`Scene::page`，DESIGN §13 P5-28 第 2 条）。总览页（P5-216）铺满窗口，却没登记（`app/src/window_overview.rs` 的 `overview_panel`）。

命令面板、收件箱、送出、New Agent、远程开 agent、任务弹框、看图、各种菜单和悬停说明都查过，都登记了，只漏了总览页。

## 在哪里干活
- worktree：`/Users/firegnu/Developer/personal_projs/paddock-worktrees/p5-264-overview-over-page`，分支 `p5-264-overview-over-page`（已从 main 建好）。只动 `app/` 和 `docs/`。
- 编译目录：`$HOME/Developer/personal_projs/paddock-worktrees/.target/p5-264-overview-over-page`。

## 要做的
1. 先写测试：总览页画出来时，登记的范围盖住整个窗口。确认它现在失败。
2. `overview_panel` 里加上 `cover()`。关掉总览页，网页照旧回来，不重新加载。
3. DESIGN 的 P5-216 里补一句：总览页开着时，Browser 的网页藏起来。

## 不做
- P5-263（网页跟着 agent 走）是另一件。

## 怎么算做完
- 用户截图里的情况不再出现：总览页开着时看不到网页，关掉后网页还在。自动测试看不到真网页，装上后请用户看一眼。

## 完成记录（2026-12-31，paddock/main）

做了什么：
- `window_overview.rs`：总览页像别的弹层一样登记自己盖住的范围，Browser 的网页就藏起来。
- `docs/DESIGN.md` 的 P5-216「进出」补了一句。

验证了什么：
- 在 `under_the_overview_nothing_is_drawn_once_it_is_all_there` 里加了一段：只画总览页，看它登记了什么。没修复时登记是空的，修复后正好是整个窗口。
- `cargo test --all-targets`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、`git diff --check` 都过。
- 用假 corral、临时 HOME 和一份右侧栏开着网页的布局真启动，只截自己的窗口：P5-262 的现装版网页压在总览页上，和用户截图一样；这一版看不到网页。

没做的事：
- 关掉总览页后网页回来、键盘在网页里时打开再关掉总览页，没有真按键试，留给用户装上后看。走的是命令面板那条现成的路。
- 用户装上后试过（12-31）：“可以，收尾 P5-264 吧”。
