# 任务：收件箱里直接看到 agent 在问什么

2026-12-26，paddock/main 交给开发 agent（Claude Code，中档：opus[1m] / high）。
路由：常规 / 交叉审查不要 / 影响面：改行为（路由：常规（置信 0.91）、拿不准、拿不准；后两项主控定）
类型：功能变更
依据：用户 12-26 同意收掉 P5-215 时新建：“可以，收掉215，新建222和223”。对应 `docs/调研/ADE对比-2026-12.md` 第 4 节 C。只显示，不在收件箱里回答。
依赖：P5-221
执行：派出
提示：围绕已确认的使用目标完成变更，优先沿用现有机制。
你是被委派的 agent：照本文件做，不要再开别的 agent。

## 为什么
现在收件箱里等用户的 agent，左边只写 `Waiting for input`，右边只写 `It is showing a prompt in its pane`，要打开它的窗格才知道问什么。总览页和菜单栏面板已经能直接看到。

## 做成什么样

提问时，右边：

```
┌───────────────────────────────────────────────────────┐
│ ▸ With several displays, where should the orb sit?     │
│   ( Display with the menu bar ) ( With the pointer )   │
│   Prompts can only be answered there.   [ Open pane ↩ ]│
└───────────────────────────────────────────────────────┘
Last reply · 6m ago
…
```

等批准命令时：

```
┌───────────────────────────────────────────────────────┐
│ ▸ Wants to run a command                               │
│   cargo test -p corral-core --all-targets              │
│   Prompts can only be answered there.   [ Open pane ↩ ]│
└───────────────────────────────────────────────────────┘
```

左边列表那一行：提问写题目，命令写 `Wants to run cargo test -p…`，都只占一行，放不下就截断。

## 先读
- `docs/DESIGN.md` §13：收件箱（P5-87、P5-103）、总览页“等你的”（P5-216，含长命令最多三行）、出错停下（P5-218）。
- `app/src/inbox.rs` 的 `line`、`composer`；`app/src/window_inbox.rs` 的 `Reading`、`inbox_showing`、`inbox_reply`；`app/src/overview.rs` 的 `questions`、`Ask`；`app/src/window_overview.rs` 的 `command_lines`；`app/src/corral.rs` 的 `Questions`、`Command`。

## 在哪里干活
- worktree：`/Users/firegnu/Developer/personal_projs/paddock-worktrees/p5-222-inbox-asks`，分支 `p5-222-inbox-asks`（已从 main 建好）。
- 编译目录：`CARGO_TARGET_DIR=$HOME/Developer/personal_projs/paddock-worktrees/.target/p5-222-inbox-asks`，在 `app/` 下跑 cargo。

## 要做的
1. 先改 `docs/DESIGN.md` §13，在收件箱那里写清下面的规则。
2. **右边的横幅**：在等用户、而且 corral 给了 `questions` 或 `command` 时，照上面的样子写。
   - 一次问好几题的，逐题列出，每题带自己的选项。选项只是给人看的，点了没有反应，也不要做得像按钮。
   - 命令原样按行显示，用等宽字体，最多 12 行，再多写 `+N lines`；一行特别长的折行，也算在 12 行里。题目最多 6 行。
   - corral 截短了的，写明只有一部分，全文在窗格里。
   - `Open pane ↩` 一直露着，不会被长内容挤掉或挤出窗口；窗口最小时也一样。
3. **左边那一行**：照上面写，颜色仍是等待的琥珀色。
4. **给不出内容的**（Codex、pi、omp 等，和旧版 corral）：两边都和现在一字不差。
5. 和总览页用同一份数据、同一套说法：共用 `overview.rs` 的 `questions` 和按行截断，不另写一份。总览页、菜单栏面板的样子不变。
6. 等待结束后立即换回平常的样子；远程机器的 agent 一样显示。
7. 界面文字用英文，深浅主题都要能看清，不加主题键、不加依赖。

## 怎么算做完
- 有问题、有命令、两样都没有，三种情况下收件箱两边显示的都和上面写的一样；长命令、好几题时按钮还看得见。
- 总览页、菜单栏面板没有变化。
- 改前、改后的图：用 `cargo run --example shot -- --layer inbox` 画（数据全是编的，缺的情况自己给工具补上），至少有提问、命令、长命令三种，深色为主，浅色一张。放在 `/private/tmp/` 下自己的临时目录，路径写进回复。图不提交。改前的图在你动手之前先画好。
- 验证只做这些：先写针对第 2 到 4 条规则的测试，确认因为功能还没有而失败，再实现；最后 `cargo test --all-targets`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check` 各跑一次。觉得不够，在回复里说，不要自己加。

## 不要做
- 不做在收件箱里回答问题或批准命令，不加快捷键，不改 `composer` 的规则。
- 不改通知、语音、左侧栏卡片、看板、`paddock ctl`，不改 ranch、corral。
- 题目和命令不写进日志或诊断。
- 不碰用户的 agent，不装到 `~/Applications`，不打开会抢焦点的窗口。
- 不要按项目名或路径批量杀进程；停自己起的，用启动时记下的 PID。
- 碰到要拿主意的事，停下来，在回复里写清问题、可选办法和你的建议，然后结束这一轮，等主控回复再接着做；不在自己窗口里问用户，不要自己换别的办法。
- 不合并到 main，不推送。只在自己的分支上提交。

## 做完
在本文件末尾追加「## 完成记录」（在你的分支里提交）：做了什么、验证了什么、拿主意的地方、没做的事、踩过的坑，各几句话；没有踩坑就写「没有」。回复里只写这几样，加上图的路径和有没有要主控决定的事。命令都在前台跑完，全部做完后，回复最后一行写 DONE。

## 完成记录
2026-12-26，开发 agent（Claude Code）。

**做了什么**
- `overview.rs` 加 `asked`（收件箱用的提问、命令、是否截短、左边那一行的字），题目仍出自原来的 `questions`；按行截断挪成 `command_lines(code, most)`，总览页照旧 3 行，收件箱 12 行。
- 收件箱左边：提问写第一题，命令写 `Wants to run …`，并成一行，琥珀色。右边：逐题列题目和选项，或命令原文；长行先按横幅宽度折开再数 12 行，多的写 `+N lines`。两样都没有时文字和画法照旧。
- 有内容的横幅放在原文的滚动区外面，高度有上限，内容多了在横幅里滚，`Open pane ↩` 固定在横幅最下面一行。
- `examples/shot.rs` 加 `--asks command|long|wide|question|questions|nothing`。
- `docs/DESIGN.md` §13 加 P5-222 一条。

**验证了什么**
- 先写的两个测试在实现前都因为功能还没有而失败，实现后通过：`tests/inbox.rs` 的 `a_waiting_row_says_what_its_agent_asks`；`window.rs` 的 `the_inbox_shows_what_is_asked_and_keeps_the_way_to_the_pane`（1440×900、700×480、480×340 三种窗口，长命令、特长一行、三道长题时按钮都在面板里；没有内容时没有这块；不再等待就撤掉）。
- `cargo test --all-targets`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check` 通过。
- 改前、改后的图比过：没有内容时只差“多久前”和动画；总览页只差时钟、时间线和动画。菜单栏面板没有取图，它的代码没动，原有测试通过。

**拿主意的地方**
- `+N lines` 的 N 按折过的行数算，和 12 行的上限同一种数法。
- 选项画成只有细边的小签，没有底色、悬停和点击。
- 截短的说明写 `Incomplete — all of it is in the pane.`，沿用总览页的 `Incomplete`，放在按钮那一行里，不会被滚走。
- 一次问好几题时，左边只写第一题。
- 主窗口没有设最小尺寸，最小按 480×340 试的；这时命令正文基本看不到，只剩标题、说明和按钮，最下面那块“不能回”的说明被切掉。

**没做的事**
- 远程机器没有单独实测：和本机走同一段代码，只是数据来自那台的 `corral status`。

**踩过的坑**
- “只有一部分”那句起初放在命令后面，12 行的长命令会把它挤进滚动区、只露半行，看图才发现，挪到了固定的那一行。
- 取图工具的假 corral 原来用 `echo`，macOS 的 `sh` 会把 JSON 里的 `\n` 变成真换行，多行命令就读不出来，改用 `printf`。

## 主控审查
2026-12-26，paddock/main。看了全部 diff 和图：左边一行、右边横幅、长命令、几道题、浅色、小窗口都和任务写的一致；没有内容时照旧；总览页只是改用共用的截断，菜单栏没动。重跑：全量 1337 通过、0 失败、1 忽略，clippy、fmt 通过。
拿主意的几处都同意。没实测的：远程机器、真 agent 的提问。12-26 把五组图放进看图窗口，等用户看。
用户 12-26 在看图窗口点了 `Looks good`。
结果：一次过
