# 任务：任务弹框只留一个 Swarm 选项，拿掉拆法

2027-01-02，paddock/main 交给 paddock/dev-p5-274c（Claude Code，高：opus[1m] / xhigh）。
路由：重 / 交叉审查不要 / 影响面：改行为（路由：重（置信 0.52）、拿不准（核心规则 0.74）、拿不准（看得见 0.02）；只是拿掉一块、少写一节，任务文件别的写法不变，用户定过派出的活由主控直接审）
你是被委派的 agent：照本文件做，不要再开别的 agent。
类型：功能变更
依据：本轮只改任务弹框、看板卡片和约定文字，圆桌不动。用户 2027-01-02 试 P5-274 的 Swarm 标签：“这个界面我觉得有点乱。不好理解”；“是不是把这个swarm限制的太死了”；看过和 ranch 谈拢的新做法后：“我觉得这个做法是对的。不然所谓的蜂群也就失去意义了。因为之前限制的太死了”
提示：围绕已确认的使用目标完成变更，优先沿用现有机制。

需要 ranch：是，R98（合并提交 `213f758`，本机还没装）。用假 `ranch` 测。格式以 `/Users/firegnu/Developer/personal_projs/ranch/docs/CONTRACT.md`「分工写代码（R92、R98）」为准，只读。

## 新做法（用户 01-02 同意）
- 任务里只写要不要用 swarm。怎么分由组长到场看代码再定，在圆桌上给用户看（P5-274b）。
- 人数和时间用 ranch 的默认（4 个写的人、60 分钟），在圆桌上调，弹框里不填。

## 先读
- `docs/DESIGN.md` §13 的 P5-274；`AGENTS.md` 里 `执行：swarm` 那几条。
- `app/src/task_plan.rs`、`task_plan_view.rs`、`kanban.rs`、`kanban_view.rs`、`swarm_roster.rs` 里 P5-274 加的部分（合并提交 `4f8edb3`）。

## 在哪里干活
- worktree：`/Users/firegnu/Developer/personal_projs/paddock-worktrees/p5-274c-swarm-option`，分支 `p5-274c-swarm-option`（已从 main 建好）。
- 编译目录：命令前加 `CARGO_TARGET_DIR=$HOME/Developer/personal_projs/paddock-worktrees/.target/p5-274c-swarm-option`。

## 做成什么
1. **弹框**：Done by 的四个选项照旧，选 `Swarm` 只写一行 `执行：swarm`。Swarm 标签整个拿掉。选中时下面一句 `The lead splits the work and asks you before anyone writes.`。
2. **能不能选**：看 ranch `kinds` 里有没有新的 `build` 对象（`{"agents_max":10,"agents":4,"minutes":60}`），没有就灰掉，悬停写原因，照现在的做法；不再认 `build_max`。已经写了 `执行：swarm` 的任务，灰掉时照样显示选着 `Swarm`，改别的再存不会丢。
3. **卡片**：Queued 里写了 `执行：swarm` 的，标题下写 `Swarm`。不再写几个 agent，点它照旧打开弹框。拿掉 `See how it’s split` 和开工以后只能看的弹框，回到 P5-274 以前（圆桌的入口是 P5-266 那一行，不动）。缺「拆法」不算格式问题。
4. **老任务里的「拆法」**：当成普通正文，原样留着，不读、不改、不删。
5. **拿掉没人用的代码**：`task_plan.rs`、`task_plan_view.rs`、`check_build` 等只为拆法服务的；圆桌配人那边还在用的（种类、模型、强度的来源）不动。
6. **约定**（`AGENTS.md`）：`执行：swarm` 下面那些讲「拆法」的改成：主控只定要不要用，有想法写进任务正文给组长参考；开工时建好 worktree，用 `ranch swarm build` 开场；组长报出分法后由用户在圆桌上点同意。

## 怎么算做完
- 上面 6 条都做到。不选 Swarm 的任务，弹框、卡片、写出来的文件都不变；私人任务不变。
- 先写测试再改：选 Swarm 存出来只多一行；带「拆法」的老任务从 Swarm 换成别的、再换回来，正文一字不差；没有 `build` 字段时灰掉。因为去掉功能而不再成立的旧测试可以删，在完成记录里逐个写明。
- `cargo test --all-targets`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、`git diff --check` 各一次。
- 用 `shot` 画改前、改后的图（选了 Swarm 的弹框、卡片，浅色一张），并用 `--do` 走一遍选 Swarm 再存。图放在 `/private/tmp/claude-501/s/044531859373/scratchpad/look-274c/`，回复里写每张是什么。更新 `docs/DESIGN.md` §13 的 P5-274 那条。

## 不做
- 圆桌页面（P5-274b）；改 ranch。
- 开真的分工场、碰用户正在跑的场；用假 `ranch`。
- 不按名字批量杀进程（`pkill -f paddock` 这类）；停自己起的进程用记下的 PID。不碰 `corral ls` 里现有的 agent，不碰用户正在跑的 paddock，不抢前台。
- 不合并到 main，不推送，只在自己的分支上提交。图不进仓库。
- 碰到要拿主意的事，停下来，在回复里写清问题、可选办法和你的建议，结束这一轮，等主控回复。不在自己窗口里问用户。

## 做完
在本文件末尾追加「## 完成记录」（在你的分支里提交）：做了什么、验证了什么、拿主意的地方、没做的事、踩过的坑，各几句话。命令都在前台跑完，全部做完后，回复最后一行写 DONE。

## 完成记录

### 做了什么
- 6 条都做了。选 `Swarm` 只写一行 `执行：swarm`，选项下面写那句说明；Swarm 标签、存之前查拆法、开工以后只能看的弹框、`See how it’s split` 都拿掉了。
- 能不能选只看 `kinds` 有没有 `build`；没有就灰掉，悬停写原因。卡片只写 `Swarm`，点它打开弹框。「拆法」一节当普通正文。
- 删了 `task_plan.rs`、`task_plan_view.rs`；`swarm.rs` 回到 P5-274 以前（`check_build`、`Clash`、`mode` 都没人用了）。`AGENTS.md` 和 `docs/DESIGN.md`（§3、§13）跟着改。
- `shot` 的 `--swarm plan`、`plan-old` 换成 `build`、`build-old`。

### 验证了什么
- 先写了 4 个测试，在旧代码上跑过，都因为旧行为失败，再改到通过：
  - `a_task_for_a_swarm_is_one_line_more`：只多一行，卡片点得开，不跑 `kinds`、`ls` 以外的 ranch 命令。
  - `how_a_task_was_split_before_stays_in_it`：带「拆法」、末尾没有换行的文件换成 Agent 存、再换回来存，一字不差。
  - `a_ranch_that_cannot_build_leaves_swarm_as_it_is`：只有 `build_max` 的 ranch 选不了；已经是 swarm 的改标题再存不会丢。
  - `a_task_for_a_swarm_needs_no_more_than_its_line`：没有「拆法」或读不懂都不算格式问题；开工以后卡片不写。
- `cargo test --all-targets` 1566 条通过（另有 1 条本来就跳过），`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、`git diff --check` 都干净。全套跑完后又给第 4 个测试加了卡片那两句断言，只重跑了 `kanban` 的测试和 clippy。
- 删掉的旧测试 7 个，都是测拆法的，功能没了：
  - `task_plan.rs`：`only_the_plan_changes_and_nothing_when_it_does_not`、`a_plan_that_cannot_be_read_stays_as_it_is`、`a_part_taken_out_has_the_others_renumbered`。
  - `window_swarm.rs`：`a_split_task_is_saved_as_it_was_but_for_what_changed`、`a_plan_paddock_cannot_read_is_not_lost`、`parts_that_clash_are_not_saved_until_one_waits`、`an_older_ranch_leaves_a_plan_as_it_is`。
- 用 `shot --do` 走过：P1-5 点 Edit → 选 Swarm → ⌘↩ 存 → 卡片多一行 `Swarm` → 点它再打开，还选着 Swarm。旧版 ranch 下点灰掉的 Swarm 选不上，悬停有原因。走查时改了一处：选了 Swarm，四个选项的底框被下面那句话撑宽。

### 图（不进仓库）
在 `/private/tmp/claude-501/s/044531859373/scratchpad/look-274c/`：
- 改前：`before-dialog.png`、`before-dialog-light.png`、`before-card.png`。
- 改后：`after-dialog.png`、`after-dialog-light.png`、`after-card.png`、`after-old-split.png`（带「拆法」的老任务）、`after-old-ranch.png`（旧版 ranch，选不了）、`after-old-ranch-was-swarm.png`（旧版 ranch，已经是 swarm 的任务）。
- 走查：`walk-1-open.png` 到 `walk-4-open-from-card.png`。
- 改前的卡片图里 P1-1 那行 `Discussing` 是旧样例数据里的一场分工，改后的样例没放，不是这次改掉的。

### 拿主意的地方
- 已经是 swarm 的任务遇到旧版 ranch：`Swarm` 选着，同时变灰、悬停有原因；换成别的没存之前能点回来，免得点错就回不去。
- 悬停的原因从 `This ranch can’t split a task yet…` 改成 `This ranch can’t have a swarm write a task yet. Install a newer ranch.`：R92 其实能拆，原来那句不对了。
- 弹框宽照旧 720：四个选项 640 放不下。
- 正文没动时，换成 Swarm 或从 Swarm 换走都原样写回；别的任务照以前的规矩，末尾缺换行会补上。
- 留着 P5-274 顺手修的一处：标题里用输入法按回车选字，不会跳到正文。

### 没做的事
- 圆桌没动。本机装的 ranch 还没有 `build`，装上 R98 之前 `Swarm` 都是灰的。没用真 `ranch` 试过。
- `HANDOFF.md` 的「现装」没改，装的时候再改。派活技能里怎么开场不在本仓库，没动。
- 中文输入法打标题留给用户试。

### 踩过的坑
- Waits for 的标题很长时，选 Swarm 会让四个选项左移二十来点：那句说明比选项宽一点。没选 Swarm 时不变，没再改。

## 主控审查
2027-01-02，paddock/main。拿结果和 P5-274 之前的代码（`4f8edb3^1`）比：只多出 Swarm 这个选项、灰掉的判断和卡片那一行，拆法的代码没有残留；圆桌没动。6 条都达到，「不做」的一件没做。开发列的取舍都同意。

测试：第一轮全套里 `shell_marks` 的 `zsh_and_bash_mark_each_command_once…` 失败一次：`sh -c 'exit 3'` 之后 bash 多打了一行 `child setpgid … Operation not permitted`，看着是子进程退得太快，当时测试和 clippy 同时在跑；根因没查。终端代码这件没动。单独复跑通过，并补跑了因它中断没跑到的几组：合起来 1566 条都过，clippy、fmt 干净。

建议改（不交回）：「等谁」的标题很长时，选 Swarm 四个选项会左移二十来点，不影响用。
超出预算的验证：无
中途停下来问：0 次
合并后补修：0 处
结果：一次过

用户 2027-01-02 看图：“可以”（第 1 轮）。
