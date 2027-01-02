# 任务：任务里选用 swarm 来写这件活，在弹框里改拆法

2026-12-31，paddock/main 写；2027-01-01 和用户商量后写细，拆出 P5-274b。交给 paddock/dev-p5-274（Claude Code，中：opus[1m] / high）。
路由：常规 / 交叉审查不要 / 影响面：改行为（路由：常规（置信 0.67）、拿不准（核心规则 0.40）、拿不准（看得见 0.02）；主控定不要：写坏了能从 git 找回，用户定过派出的活由主控直接审）
你是被委派的 agent：照本文件做，不要再开别的 agent。
类型：功能变更
依据：用户 12-31：“我可以在padodck中认定某一个任务是否使用swarm来做，而不是ranch写成默认的。”；01-01：“一个是头脑风暴，一个是并行实现”，这件是后一种的入口。
依赖：P5-279b
提示：围绕已确认的使用目标完成变更，优先沿用现有机制。

需要 ranch：是，R92。本机已装 `7169b02`，2027-01-02 派之前对过格式，下面的例子 `--check` 通过。

## 用户定的
- 用不用由主控写任务时决定，用户能改（“我觉得还是要主控来决定这个任务是否使用swarm，但是我可以改变”）。
- 先有写明确的任务才能开（“要明确任务才能开”）。
- 在界面上改，不用直接改 md（“能不能有一个界面去改，而不是直接改md？”）。
- 一份一行（“选一份一行的那个，两条都同意。”）；拆法由主控写任务时拆好，用户只在放开执行前审一次；放开执行就算同意，主控直接开场，不再点 Start。
- 同一个文件一律先后做（“选 A，一律先后做。第一版先求稳，以后真觉得等得太久再放宽。”），“共用文档也算同一个文件”。
- 第一版不套沙箱。
- 存之前先查，查不过不让存；私人任务先不支持（“其他都同意”）。

## 先读
- 样稿 `docs/设计稿/P5-274-任务里的swarm/swarm.html`（甲，四个时刻都点一遍）和同目录 `README.md`。
- ranch 的 `docs/CONTRACT.md`「分工写代码（R92）」里拆法和 `--check` 那几段（只读）。
- `docs/DESIGN.md` §13 的 P5-60b、P5-67、P5-69（任务弹框和 `执行：`）、P5-275（名单）。

## 在哪里干活
- worktree：`/Users/firegnu/Developer/personal_projs/paddock-worktrees/p5-274-task-swarm`，分支 `p5-274-task-swarm`（已从 main 建好）。
- 编译目录：命令前加 `CARGO_TARGET_DIR=$HOME/Developer/personal_projs/paddock-worktrees/.target/p5-274-task-swarm`。

## 拆法在任务文件里怎么写
开头 `执行：swarm`，正文里一节 `## 拆法`：先可选写一两句为什么这样拆，再放一段 JSON，就是 `ranch swarm build` 认的那份，不另造格式：

````markdown
执行：swarm

## 拆法
存网页和切换可以分开写，但要先定好怎么存，所以 2 等 1。

```json
{"minutes": 60, "leader": {"model": "opus[1m]", "effort": "high"}, "parts": [
  {"title": "每个 agent 各存各的网页", "detail": "给切换入口提供按 agent 查找的方法",
   "kind": "claude", "model": "opus[1m]", "effort": "high", "files": ["app/src/browser.rs"]},
  {"title": "切换时换过去", "kind": "codex", "effort": "high",
   "files": ["app/src/browser_view.rs", "app/src/sidebar.rs"], "after": [1]}
]}
```
````

## 做成什么
1. **Done by 加第四个 `Swarm`**，存成 `执行：swarm`。选了它，正文框多一个 `Swarm` 标签，打开弹框时先停在它上面；Write 里不再重复显示「拆法」这一节。
2. **Swarm 标签**照样稿甲：一份两行，改标题、哪一家、模型、强度、管哪些文件、等谁；加一份、删一份（别的份的 `after` 跟着改号）；最下面是组长的模型、强度和整场最长几分钟。最上面写那句为什么，没写就不显示。能选的家、模型、强度用 P5-275 那份名单的办法问 ranch。`detail` 也要看得到、改得了，平时收着。
3. **从别的选项改成 Swarm、文件里又没有拆法时**，给两份空的开始填。关掉弹框之前改成别的再改回来，填的都还在；改成别的存了，「拆法」一节就去掉。
4. **存之前让 ranch 查**：`ranch swarm build --check -`。两份撞文件（它给的 `clash`）照样稿标黄，给 `Let 3 wait for 2`；边改边查，还没填完的不急着报。查不过就不让存，把 ranch 的原因写在弹框里，填好的都在。存法沿用现在的：已提交的只提交这一个文件，草稿只写文件。
5. **看板卡片**：还没开工的写 `Swarm · 3 agents`（份数，不算组长），点它打开弹框、停在 Swarm 标签。拆法读不懂时照现在的格式问题那样标出来。
6. **开工以后**只能看不能改：控件变成文字，写 `The plan can’t change now.`，有这一场时给 `Open the swarm`。
7. **本仓库的约定**：改 `CLAUDE.md` 看板约定里 `执行：` 那一条，加上第三个值和「拆法」一节怎么写，写明什么时候用看派活技能，三五行说完。

## 容易错的
- JSON 读不懂、或者 ranch 以后多了不认识的字段：不能丢、不能改坏。读不懂时 Swarm 标签写原因，那一节在 Write 里照原样露出来让人改；多的字段原样留着。现在装的 ranch 遇到不认识的字段会拒收（`unknown field`，退出 2）：照样原样交给它查，拒收就显示它的原因，不要自己先删掉字段。
- `--check` 一次只报一对撞文件的（`clash` 是一个对象，不是数组）；修好一对再查，可能报出下一对。别的错没有 `clash`，只有 `message`。
- 只改一处时，文件别的地方一个字都不动；「拆法」前后的节、代码块里像标题的行不能认错。
- ranch 没有 `build_max`（旧版）：`Swarm` 灰掉并写原因；文件里已经写了拆法的照样看得到，存别的改动时原样留着。
- 每秒刷新时正在打的字和光标不能动；中文输入法回车选字不能当成确认。
- 看板的 Loop 照旧只送「开始做」，不管选的是哪一种。

## 怎么算做完
- 上面 7 条都做到，和样稿一致，深色、浅色都看得清。没选 Swarm 的任务，弹框、卡片、写出来的文件和现在一字不差。
- 先写测试再改，用假 `ranch`，现有测试不改，冲突的停下来问。只测最容易错的五种：
  1. 读进来、不改就存，文件一字不差；改一处只动「拆法」那一节。
  2. 读不懂的 JSON 和不认识的字段都留得住。
  3. 删中间一份，`after` 改号对；改成 Agent 再存，那一节没了、别的节都在。
  4. 撞文件不让存，点一下让后一份等前一份后能存。
  5. 旧版 ranch：选不了 Swarm，已有的拆法不丢。
- `cargo test --all-targets`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、`git diff --check` 各一次。
- 用 `shot` 画改前、改后的图（刚拆好、撞了文件、开工以后、卡片、旧版 ranch、浅色一张），并用 `--do` 走一遍：换一家、撞文件再修好、加一份、存。在 `docs/DESIGN.md` §13 加一条。

## 不做（这件的范围）
- 写的时候怎么看：P5-274b。
- 私人任务：它的弹框本来就没有 Done by，这次不加。
- 由 paddock 开场：主控照派活技能开。
- `New Swarm…` 和卡片上的蜂巢：只管头脑风暴，不动。

## 不做
- 开真的分工场、碰用户正在跑的场；用假 `ranch`，真的由用户开。
- 不按名字批量杀进程（`pkill -f paddock` 这类）；停自己起的进程用记下的 PID。不碰 `corral ls` 里现有的 agent，不碰用户正在跑的 paddock，不抢前台。
- 不合并到 main，不推送，只在自己的分支上提交。图不进仓库。
- 碰到要拿主意的事，停下来，在回复里写清问题、可选办法和你的建议，结束这一轮，等主控回复。不在自己窗口里问用户。

## 完成记录

### 做了什么
- 7 条都做了。新增 `app/src/task_plan.rs`（读写「拆法」那一节）和 `app/src/task_plan_view.rs`（Swarm 标签）；弹框和卡片在 `kanban_view.rs`，查拆法在 `swarm.rs`，`build_max` 在 `swarm_roster.rs`。
- `CLAUDE.md` 的 `执行：` 一条加了第四种写法，`docs/DESIGN.md` §13 加一条，§3 和两处相关说明跟着改。
- `shot` 多了 `--swarm plan` 和 `--swarm plan-old`。

### 验证了什么
- `cargo test --all-targets` 全过，`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、`git diff --check` 都干净。现有测试一个没改。
- 新测试 7 个，都用假 `ranch`：`task_plan.rs` 3 个（读写不变、读不懂和不认识的字段、删中间一份改号），`window_swarm.rs` 4 个从弹框走到文件（不改就存一字不差、改一处、改成 Agent；读不懂和不认识的字段；撞文件存不了、点一下能存；旧版 ranch）。弹框的 4 个是和实现一起写的，没有先单独跑出失败；其中一个查出真毛病：拆法读不懂时换走再换回 Swarm，Esc 关不掉弹框，已修。
- 用 `shot --do` 走过：点卡片那一行打开；把第 2 份从 codex 换成 claude；撞文件时 Save 是灰的，点 `Let 3 wait for 2` 后能存；加第 4 份、写标题、加文件；⌘↩ 存，卡片变成 4 agents、多一个提交，再打开内容都在。还走了等谁、选模型、展开 Details、开工后点 `Open the swarm`、旧版 ranch 下点灰掉的 Swarm（选不了）、1000×640 小窗口（各份自己滚动）。走查时改了两处：撞文件的提示会闪一下；组长那行的 `Default model` 被截断。

### 图（不进仓库）
- 改前：`/private/tmp/claude-501/s/801827219791/scratchpad/before/` 的 `board.png`、`dialog.png`、`dialog-light.png`。
- 改后：`/private/tmp/claude-501/s/801827219791/scratchpad/after/` 的 `split.png`（刚拆好）、`clash.png`（撞文件）、`started.png`（开工以后）、`card.png`（卡片）、`old.png` 和 `old-plain.png`（旧版 ranch）、`light-split.png` 和 `light-card.png`（浅色）。
- 在系统临时目录里，重启会没，要看请先拷走。

### 拿主意的地方
- 弹框宽从 640 变 720，不选 Swarm 的 Git 任务也一样：四个选项 640 放不下，样稿也是 720。
- 最上面只写为什么这样拆，不写样稿里的“谁拆的”：文件里没有这一项。
- 开工后卡片上没有 `Swarm · 3 agents` 这一行（任务只要求没开工的有），所以在悬停按钮里加了 `See how it’s split`，不然没有地方能打开只读的弹框。
- 开工以后整个弹框都只能看，不只是拆法。
- ranch 一时跑不起来时，没存的原因写在弹框里，可以再点 Save。
- `执行：` 写错时的提示还是“isn't 主控 or 派出”，没提 swarm：现有测试定死了这句话，没动。要改请主控定。

### 没做的事
- 写的时候怎么看留给 P5-274b。现在 `Open the swarm` 打开的还是圆桌页面；真的分工场 `show` 里 `turns` 可能是 `null`，现在的读法会读不出来，要在 274b 里改。卡片上分工场也还写着 `Discussing`。
- 没用真 `ranch` 从弹框里存过，也没开真的分工场；动手前用装着的 ranch 对过 `--check` 的格式。
- 留给用户试：中文输入法打标题和文件名（回车选字不应当成确认）、真的 ranch 下的模型列表和检查快不快。

## 主控审查
2027-01-02，paddock/main。看了全部改动和图，重跑 `cargo test --all-targets`、clippy、fmt、`git diff --check`，都过。7 条都做到，没有必须改的。
- 取舍都同意。弹框宽 640 变 720 和「没选 Swarm 的弹框一字不差」不完全一样，但样稿就是 720，看图时请用户确认。
- 主控自己补了三处文字：`执行：` 写错时的提示加上 swarm（连同那条测试和 DESIGN 的说明）；`edit` 的注释挪回原处；暗色的撞文件图是修截断之前截的，重截了一张。改后重跑了看板的测试。
- P5-274b 合并之前不要开真的分工场：`turns` 是 `null` 时圆桌页面读不出来，卡片也还写着 `Discussing`。
超出预算的验证：无
中途停下来问：0 次
合并后补修：无
结果：一次过
