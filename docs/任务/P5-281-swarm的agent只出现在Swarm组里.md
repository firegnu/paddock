# 任务：swarm 开出来的 agent 只出现在左侧栏的 Swarm 组里

2027-01-01，paddock/main 写。
类型：功能变更
依据：用户 01-01：“我觉得swarm开出来的agent只能出现在左侧swarm条目中，不应该出现在主控下面，我理解没错吧？”
执行：主控
（理由：只改左侧栏一组的显示规则，刚在 P5-280 里读过这段代码。）
需要 ranch：否

## 为什么
现在要等 ranch 读到这一场，它的 agent 才收进 `Swarm` 组。刚点 Start 的六七秒、ranch 读不到这一场时，它们会散在主控下面。后一种是 P5-265 定的（免得找不到它们），这次改掉。

## 在哪里干活
- worktree：`/Users/firegnu/Developer/personal_projs/paddock-worktrees/p5-281-swarm-group-only`，分支 `p5-281-swarm-group-only`（已从 main 建好）。

## 要做的
1. 带 `swarm` 标签的 agent 一出现就有那一行，不等 ranch，从不出卡片。
2. 还没读到时：没有题目，写 `Swarm <场号>`，下面写 `Starting…`，照样有几个 agent 的图标。
3. 读不到时：那一行还在，用红字写明原因（ranch 太旧、没有这一场的记录、没读到），点开圆桌看详细的、再试；点图标直接打开那个 agent，不会找不到。
4. 已解散、agent 还没从 corral 名单里消失的那一会儿，也不散出来。
5. 左侧栏收窄时的那一格照改。总览页、菜单栏面板不变。
6. DESIGN §13 P5-265 左侧栏那条跟着改。

## 怎么算做完
- 先写测试看它红：刚开场、读不到、读到过又读不到，agent 都不出卡片，那一行在、写得对；点图标打开那个 agent。
- P5-265 里“读不到时照旧出卡片”的那段测试按新规则改，写明改了哪条；别的测试不改。
- `cargo test --all-targets`、clippy、fmt 都过。
- 改前、改后的图给用户看，用户说可以再合并。

## 完成记录
- **做了什么**：左侧栏按 agent 的 `swarm` 标签归组，不等 ranch（`window_swarm.rs`、`sidebar_swarm.rs`、`swarm.rs`）。还没读到时写 `Swarm <场号>`、`Starting…`；读不到时红字写原因；这两种时候点图标直接打开那个 agent。左侧栏收窄时的那一格同一套文字。DESIGN §13 跟着改。`shot` 多了 `--swarm opening`、`--swarm unread` 两个场面。
- **验证**：改了 `a_swarms_agents_are_in_its_row_while_ranch_tells_of_it` 里“读不到时照旧出卡片”那段、`a_swarm_is_asked_for_until_ranch_has_written_it_down` 里“没读到时有四张卡片”那句，两条在旧规则下都红；新加 `a_swarm_never_written_down_is_not_asked_for_for_ever`。全套测试、clippy、fmt 都过。
- **用 `shot` 走过**：刚开场、读不到两个场面；读不到时点那一行，出来圆桌页的原因和 `Try again`；点 canter 的图标，打开的是它的终端。
- **拿主意的地方**：
  - P5-280 是 agent 还在就一直问。记录真没了时，那一行会一直写 `Starting…`，所以加了限度：最后开的那个 agent 超过一分钟还没有记录，就写 `ranch has no record of it`，不再自动问，圆桌里可以点 `Try again`。
  - 读到以后，图标照旧不能单独点，点那一行进圆桌再选人，和现在一样。
- **没做的事**：总览页、菜单栏面板不变，那里 swarm 的 agent 本来就单独一组。收窄时的那一格没有单独出图。
- **用户验收**：2027-01-01 看过图：“可以”。装上后留给用户：真开一场，看刚点 Start 那几秒。
- 超出预算的验证：无
- 中途停下来问：0 次
- 合并后补修：0 处
- 结果：一次过
