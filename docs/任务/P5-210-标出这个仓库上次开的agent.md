# 任务：New Agent 标出这个仓库上次开的 agent

2026-12-16，用户提出。
类型：界面
依据：DESIGN「New Agent」一节（表单打开时怎么选默认值：没有 `main` 时用第一个 Controller 预设，否则用 Claude；再次打开沿用上次填的）。
执行：主控

## 用户原话
- 12-16：「现在有一个需求是，我在某一个repo中开了某一个agent，但是完成任务关掉之后，下一次再开，我就忘记上一次使用的是哪一个agent了。我想的是能否下一次开的时候，有一个标识之类的标识出上一次这个repo开的agent是哪个？」
- 主控问了三处，用户都选主控推荐的：
  - 标识方式：「只标识，不改默认」。
  - 记录来源：「只算从 New Agent 开的」。
  - 记录粒度：「种类+模型+强度」。

## 在哪里干活
- worktree：`/Users/firegnu/Developer/personal_projs/paddock-worktrees/p5-210-last-agent`，分支 `p5-210-last-agent`（已从 main 建好）。
- 主要改 `app/src/new_agent.rs`（记录的读写）、`app/src/new_agent_view.rs`（标识），以及 `docs/DESIGN.md` 的 New Agent 一节。不加第三方库。
- 编译目录：`CARGO_TARGET_DIR=$HOME/Developer/personal_projs/paddock-worktrees/.target/p5-210-last-agent`，在 `app/` 下跑 cargo。

## 要做的
1. **记下来**：在 New Agent 按 Start、`corral start` 成功后，按项目目录（和 `recent-projects.json` 记的是同一个写法）记下这次的种类、模型和强度；没有模型选项的种类（pi、omp、amp、agy、kimi、canter）只记种类。每个目录只留最后一次。记在 `recent-projects.json` 旁边一个新文件里（例如 `last-agents.json`），写法照 `save_recent`（先写临时文件再改名）。文件不在或读不懂就当没有记录，不报错。
   - 只记从 New Agent 表单开出来的；主控派出去的、命令行 `corral start` 开的、远程 agent 表单开的都不记。
   - Controller 和普通 agent 都记，只是不记角色。
   - 条数上限和最近项目一样的思路，留最近用过的若干个目录（主控定个数，例如 32 个），免得文件一直变大。
2. **标出来**：表单当前的项目目录有记录时：
   - 底部种类那一块附近加一行淡色小字，写上次的设置，例如 `Last here: Codex · gpt-6.3-astra · high`，没有模型的写 `Last here: pi`。具体放在哪里、多大由主控按现在的版面定，不挤掉底部已有的东西，不让面板变高变宽到难看。
   - 种类下拉菜单里，上次用的那一项右边加一个小 `Last` 标签（和 `own defaults` 同一档淡色）。
   - 只是显示，点了没有反应；没有记录的目录什么都不显示。
   - 在表单里换了项目目录（下拉选最近的、Browse、从 workspace 打开），标识跟着换成新目录的记录。
3. **默认值不变**：表单打开时选什么、再次打开沿用什么，都和现在一样。这是加在表单上面的一层，拿掉标识后表单的行为和现在完全一样。
4. 先在 DESIGN 的 New Agent 一节补这条。

## 怎么算做完
- 用户原话（12-16）：「下一次开的时候，有一个标识之类的标识出上一次这个repo开的agent是哪个」。
- 主控想加的验收点（未经用户确认，列在这里供用户看）：
  - 在某个仓库用 Codex 开一个 agent 并关掉，再打开 New Agent 选这个仓库，能看到 `Last here: Codex …`，种类菜单里 Codex 那一项有 `Last`。
  - 换到一个没开过 agent 的仓库，标识消失。
- 自动验证：记录读写（新建、覆盖同目录、上限、文件坏了当没有）和“没模型的种类只记种类”的测试；`cargo test --all-targets`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、`git diff --check`。
- 界面上的位置、样式留给用户装好后实际看；启动测试窗口加 `PADDOCK_NO_ACTIVATE=1`，只截自己的窗口，截图不入库。

## 不要做
- 不改表单打开时的默认值和预设规则；不加 Settings 项；点标识不做任何事。
- 不读 corral 的内部状态，不靠 `corral ls` 推算；不记主控派出的、命令行开的 agent。
- 不改远程 agent 表单。
- 实测不对用户现有的 agent 做任何操作；需要真实开 agent 时用自己的 `paddock/test-<名字>`，用完 `corral stop`。

## 完成记录（主控，12-16）
- 做了什么：
  - `new_agent.rs`：`LastAgent`（项目、种类，Claude、Codex 再带模型和强度）、`last_path`（`~/.local/state/paddock/last-agents.json`）、`load_last`、`remember_last`（同目录只留最新、最多 32 个目录）、`last_in`、`save_last`；`Form::last_agent` 取表单当前的种类、模型、强度。`Tool` 加了 `Serialize`。
  - `new_agent_view.rs`：开面板时读记录，重开时重读（别的窗口可能记过）；`corral start` 成功后记下，后台写文件时先读文件再合并。当前目录有记录时，底边上方一行淡色 `Last here: <图标> <种类 · 模型 · 强度>`，种类菜单里那一项后面一个小 `Last` 标签。默认值、预设规则都没动。
  - DESIGN 在 P5-99 后面补了 P5-210 一条。
- 验证：新增 3 个测试（同目录覆盖、上限、存读、文件坏了当没有；`~`、末尾 `/` 写法不同也认得出；没有模型的种类只记种类，`describe` 的写法）。先跑确认因为没有实现而编译失败，实现后通过。`cargo test --all-targets`（1026 个，全部通过）、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、`git diff --check` 都过。
- 拿主意的地方：
  - 目录的写法：任务文件写“和 `recent-projects.json` 同一个写法”，实际改成展开 `~`、去掉末尾 `/` 再比，免得 `~/x` 和 `/Users/…/x` 被当成两个仓库。
  - 那一行放在提示框和底边之间（amp、agy 的那句提示后面），和那句提示同样的字号、颜色；有记录时面板高出一行。
  - 上限 32 个目录。
- 没做的：界面上的位置和样式没有截图核对。打开 New Agent 面板要按键或点击，按规矩不模拟，留给用户装好后实际看。
- 验收：12-16 装上分支版本，用户：「我打开了，满足我的要求。」
- 以后可能做：用户接着问「能否直接改为上次的，这样我就直接点击确定就行了」。主控问到没有 `main` 时是照旧选 Controller 预设还是也按上次，用户：「算了，先这样吧」。没做，要做另开一件。
