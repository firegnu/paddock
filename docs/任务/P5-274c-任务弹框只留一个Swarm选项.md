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
