# 任务：关掉窗口再打开 paddock，先进总览页

2026-12-30，paddock/main 写，用户当天看过同意开工（“可以，提交并开工吧”），paddock/main 自己做：改动小、集中在几处，相关代码刚读过。
类型：功能变更
依据：用户 12-30 问关窗再打开是直接进 pane 好还是进预览页好，看过主控的建议和规则表后：“可以，⌘Q 重新启动也算进去，写任务文件吧”。改掉 P5-220 的“回来时原样到前面”。
执行：主控

## 用户原话
- 12-30：“我关掉paddock之后，就是那个窗口关闭按钮，然后再次打开paddock，就直接进入pane了。你觉得现在这种好还是关闭再打开之后默认是预览页好？”
- 12-30（主控建议默认进预览页，Esc 回到原来的 pane，列了下面的规则表）：“可以，⌘Q 重新启动也算进去，写任务文件吧”

用户说的预览页就是总览页（Overview，P5-216）。

## 先读
- `docs/DESIGN.md`：P3-9（布局恢复）、§13 的 P5-216「进出」、P5-217 里 P5-220 那几条、P5-242「什么时候有」。
- `app/src/windows.rs` 的 `reopen`、`bring_forward`，`app/src/window.rs` 里收起时图标没了的那一处（也调 `reopen`），`app/src/window_overview.rs` 的 `toggle_overview`，`app/src/main.rs` 开窗口那一段，`app/src/overview.rs` 的 `sentence`。

## 在哪里干活
- worktree：`/Users/firegnu/Developer/personal_projs/paddock-worktrees/p5-262-reopen-overview`，分支 `p5-262-reopen-overview`（已从 main 建好）。只动 `app/` 和 `docs/`。
- 编译目录：`$HOME/Developer/personal_projs/paddock-worktrees/.target/p5-262-reopen-overview`。

## 要做的
1. 先改 `docs/DESIGN.md`：P5-216「进出」、P5-220 那几条和 P3-9，写明什么时候先进总览页。
2. 照这张表：

   | 怎么回来的 | 看到什么 |
   |---|---|
   | 关窗后点程序坞图标，或再打开一次 paddock | 总览页 |
   | 退出后重新启动（⌘Q，或没有菜单栏图标时关窗） | 总览页，布局照旧在后面恢复 |
   | 从菜单栏面板点某个 agent、点看图 | 直接到那里，和现在一样 |
   | 关窗时有弹层开着，例如 New Agent 填了一半 | 还是那个弹层，内容不丢 |
   | 收起时用 New Agent、⌘Q 要确认、在 Settings 里关掉图标 | 和现在一样，不进总览页 |
   | 最小化、⌘H、切到别的应用再回来 | 原样不变 |
   | 带 `--attach` 或 `-- 程序` 启动 | 直接进那个终端，和现在一样 |

3. 总览页就是现在这一页，不另做。按 Esc（或别的关法）回到原来的窗格，键盘也回去；重新启动的，键盘给活动窗格。
4. 总览页开着时，后面活动窗格里的新回复一直算未读，回到那个窗格才算看过。窗口回来和总览页打开之间不能有一刻把它读掉。
5. 重新启动后，本机的 `corral ls` 第一次读完之前，最上面那句话和它下面的小字先空着。现在会写 `All quiet.`、`No agents are running.`，那时还不知道有没有。读不出来时照旧写读不到。菜单栏面板不改。

## 怎么算做完
- 上面的表逐条对得上。
- 验证只做这些：
  - 先写测试，看到它们因为现在的行为失败：收起后重开进总览页、Esc 回到原来的窗格；收起期间来的新回复，重开后仍未读，Esc 后才算看过；有弹层时重开还是那个弹层，关掉图标时回来不进总览页；普通启动进总览页，带 `--attach` 或程序的不进；第一次读完之前不写 `All quiet.`。
  - `cargo test --all-targets`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、`git diff --check` 最后各一次。
- 真的点关闭按钮、程序坞和 ⌘Q 再打开，画图工具画不出来，留给用户装上后试。

## 不要做
- 不加设置项，不按离开了多久来决定。
- 不改总览页的样子、内容和快捷键（第 5 条除外），不改菜单栏面板、布局的保存和恢复。
- 不碰用户正在跑的 paddock 和 agent。
