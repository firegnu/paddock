# 任务：swarm 分组里回答总组长的问题，追问整场

2027-01-01，paddock/main 交给 paddock/dev-p5-279b（Claude Code，高：opus[1m] / xhigh）。从 P5-279 拆出来的后半，和 ranch 的 R97b 对应。
路由：高 / 交叉审查不要 / 影响面：改行为（路由：重（置信 0.61）、拿不准（核心规则 0.71）、拿不准（看得见 0.02）；主控定不要：问答的规则都在 ranch，那边已审过，这件只是显示和转发；用户定过派出的活由主控直接审）
你是被委派的 agent：照本文件做，不要再开别的 agent。
类型：功能变更
依据：用户 2027-01-01：“组长之间怎么沟通，组长们和大leader怎么沟通。大leader和主控又怎么沟通。这个要讨论清楚”。规则见 P5-279 的「规则」，用户已看过；拆成 R97、R97b 两件后，用户：“你们俩商量好就可以各干各的了”
依赖：P5-279
提示：围绕已确认的使用目标完成变更，优先沿用现有机制。

需要 ranch：是，R97b（`49da0c0`）。派之前照 ranch `docs/CONTRACT.md` 对过格式。

## 先读
- `docs/设计稿/P5-279-swarm分组/swarm.html`（甲）的“总组长有问题”和“总结论”两个时刻，和同目录 `README.md`。
- `/Users/firegnu/Developer/personal_projs/ranch/docs/CONTRACT.md` 的「分组讨论（R97）」和「总组长提问、回答和整场追问（R97b）」两节（只读）。
- `docs/DESIGN.md` §13 的 P5-279、P5-271（追问）、P5-269（铃铛）、P5-277（主控的建议）。

## 在哪里干活
- worktree：`/Users/firegnu/Developer/personal_projs/paddock-worktrees/p5-279b-swarm-questions`，分支 `p5-279b-swarm-questions`（已从 main 建好）。
- 编译目录：命令前加 `CARGO_TARGET_DIR=$HOME/Developer/personal_projs/paddock-worktrees/.target/p5-279b-swarm-questions`。

## 做成什么
1. **总组长问用户**（`questions` 里 `to` 是 `null`、`state` 是 `waiting`）：`All` 和 `Leads` 的右边出现问题、答案框和还剩多久，标题写 `The head lead has a question for you.`，左侧栏那行、标签圆点、看板卡片都变黄。铃铛提醒一次，点开就到这个问题。答完或过了时间，提醒自己消失。
2. **总组长问主控**（`to` 是名字）：写明在等谁，不变黄、不响铃，因为主控会答，要拿主意的由它转给用户。用户想答也能答，用同一个框。
3. **没赶上**（`expired`）：写明它没等、接着谈了，答案框留着，还能补答；总组长开始改定以后收起来。追问整场时又能补答上次没答的，同样到改定为止（ranch 装好前来信补的）。ranch 说答过了或来不及了，照它说的写，用户写的字不丢。
4. **某一组被叫回去再谈**（`waiting_for` 是 `g2`）：组长会的桌子中间写 `Waiting for Group 2`，那一组的小桌子重新亮起来，照追问的样子走；没谈成时写上一份结论还在，不标成整组失败。
5. **追问整场**：总结论出来后、解散前，`All` 的留言板下面是现在的 `Ask a follow-up…`，旧结论怎么留、`First`／`Latest` 怎么翻、铃铛怎么再提醒一次，全照 P5-271。某一组和组长会的页里没有追问框。没开过组长会的场没有追问框。
6. **总组长在组长会之前没了**：整场有 `head` 时，还没开会的那张桌子上总组长的座位照它的实际情况画（红圈、黄圈），鼠标停上去写原因，点它打开它的窗口。
7. **带上提建议的主控**：用户从主控的建议开场（P5-277），人数超过一张桌子、`ranch swarm kinds` 又带 `"advisor": true` 时（没有这个字段就是不认 `--advisor`），开场带上那个主控的名字。用户自己开的不带。

**不能变的**：10 个人以内的画面和命令一字不差；没有 `questions` 这个字段的场（ranch 还没装 R97b）和现在一样，不出现答案框和追问框。

## 容易错的
- 问题的编号是 `questions` 里的 `n`，不是留言板的编号。
- 同时可能有好几个问题没答（最多 3 个，前面的过了时间还能补答）：每个都看得到，正在等的排最前。
- 答案框和下面的插话框是两个框：在答案框里写的不能发成插话，反过来也不行。中文输入法按回车选字不能送出去。
- 每秒读一次新数据时，写了一半的答案不能丢，光标不能跳。
- 铃铛的已读用 `swarm-read.json` 里新的记号，旧记号照读，旧版读到多出来的记号无害。
- 再谈那组的板上，总组长的问题是 `from: "总组长"`、`role: "leader"`，别画成本组组长。

## 怎么算做完
- 上面 7 条都做到，和样稿一致，深色、浅色都看得清。
- 先写测试再改，用假 `ranch`，现有测试不改，冲突的停下来问。只测最容易错的五种：
  1. 问用户：出现、铃铛一次、答完就没了，跑的命令对；刷新时写了一半的答案还在。
  2. 问主控：不响铃，用户照样能答；过了时间还能补答。
  3. 某一组再谈：总览写得出在等谁，没谈成时上一份结论还在。
  4. 整场追问到新结论，铃铛再提醒一次；组里和组长会里没有追问框。
  5. ranch 没有 R97b、以及 10 个人以内：命令和现在一字不差，主控的建议照样开得了场。
- `cargo test --all-targets`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、`git diff --check` 各一次。
- 用 `shot` 画改前、改后的图（问用户、问主控、没赶上、某一组再谈、追问进行中、总组长没了、浅色一张），并用 `--do` 走一遍：答一个问题、补答一个、追问整场。在 `docs/DESIGN.md` §13 加一条。

## 不做
- 各组的人直接问用户；总组长替用户拿主意；直接追问某一组；替主控回答。
- 在界面里改等几分钟、问几次。
- 开真的 swarm：用假 `ranch`，真的由用户开。
- 不按名字批量杀进程（`pkill -f paddock` 这类）；停自己起的进程用记下的 PID。不碰 `corral ls` 里现有的 agent，不碰用户正在跑的 paddock，不抢前台。
- 不合并到 main，不推送，只在自己的分支上提交。图不进仓库。
- 碰到要拿主意的事，停下来，在回复里写清问题、可选办法和你的建议，结束这一轮，等主控回复。不在自己窗口里问用户。

## 做完
在本文件末尾加「## 完成记录」，在分支里提交：做了什么、验证了什么、拿主意的地方、没做的事、踩过的坑（没有就写没有），各几句话，再写图放在哪里（放 worktree 外的临时目录，给绝对路径，改前、改后成对命名）。回复里只写这几样和要主控决定的事。命令都在前台跑完，全部做完后，回复最后一行写 DONE。

## 完成记录

**做了什么**

- 「做成什么」7 条都做了，样子照样稿的甲。总组长的问题卡片和回答框在新文件 `app/src/swarm_asked.rs`；问了什么、在等谁、该写什么字在 `app/src/swarm_groups.rs`；组长会开始前总组长的座位在 `app/src/swarm_overview.rs`；铃、送回答、看过的记号在 `app/src/window_swarm.rs`；`answer` 和 `--advisor` 在 `app/src/swarm.rs`。
- 回答框 `All` 和 `Leads` 共用一个，和留言框是两个框。整场追问用的就是 P5-271 那一套，只放开了“分了组就没有”这一条。
- `shot` 加了 `--swarm groups-headless|groups-head-stuck|groups-asks-you|groups-asks-main|groups-missed|groups-again|groups-stood|groups-followed|groups-answered`，假 `ranch` 认 `answer`，分组的场也能追问。`docs/DESIGN.md` §13 加了一条，§3 命令表加了 `answer`、`--advisor`。

**验证了什么**

- 先写了 5 个用假 `ranch` 的窗口测试（问用户、问主控、某一组再谈、整场追问、带不带 `--advisor`），功能没做时都不过，做完全过。现有测试一行没改。
- `cargo test --all-targets`：1562 过、0 失败、1 个本来就跳过。`clippy --all-targets -- -D warnings` 第一次报了两处，都在新测试里，改完再跑过了；改完又跑了 swarm 的 94 个测试，没有整套重跑。`fmt --check`、`git diff --check` 过。
- 10 个人以内：`stuck`、`done`、`unanswered`、`new`、`talk`、`asked` 六种画面，改前、改后两个程序各画一张按像素比。前四种只差计时的数字；后两种有在动的光圈，差别和同一个程序画两次差不多。
- 用 `shot --do` 走了四遍，都对：答到一半切到 `Leads` 接着写完再送（只跑了 `ranch swarm answer 261231-1 1 …`）；没赶上的补答；谈完追问整场；从铃打开（直接落在回答框，没发命令）。

**拿主意的地方**

- 框里写了一半而问题已经收不了（别人先答了、过时、开始改定）时，卡片留着，写明没送出，点 `Clear` 才收起，字不会自己没。
- 答到一半换页、切走再回来，键盘都回到那一格；点留言框才去留言。答完后键盘停在页面上，点一下页面才回留言框，免得后面的字发给全场。
- 正看着某一组的页时问题不算看过，铃照响。窄窗格里有问题等用户时先露出留言板。
- 总组长在组长会之前等用户（例如卡在确认框）时，和别的 agent 一样算 `needs you`，左侧栏写 `The head lead needs you`。平常仍是虚线空座。
- 被叫回去的组没谈出新的：大字写 `Group 2 keeps its conclusion.`，步骤里的原因不标红。第二次交到组长会板上的那条标 `After talking again`。
- 某一组被叫回去时，它的页上写 `Follow-up`，和 P5-271 同一个词。

**没做的事**

- 任务书「不做」里的都没做。没开真的分组场，ranch R97b 的真输出没接过，只照它的约定文档和假 `ranch` 做。
- 留给用户试：真的被总组长问一次并回答；中文输入法在回答框里选字时按回车不会送出（测试里只模拟过）；铃声；有问题时看板卡片变黄（测试核对过字和颜色，没有画图）。

**踩过的坑**

- 走一遍时发现：答到一半点 `Leads` 标签，键盘会跑到留言框，剩下的字用 `tell` 发给了全场。测试原来没盖到（它换页后又点了回答框），先把测试改成不点、确认不过，再修好。

**图**

放在 `/private/tmp/claude-501/s/066641388741/scratchpad/look/`，改前 `<名字>-before.png`、改后 `<名字>-after.png`：

- 成对的：`ask-you`（问用户）、`ask-you-light`（浅色）、`ask-you-narrow`（窄窗口）、`ask-main`（问主控）、`ask-main-light`、`missed`（没赶上）、`again`（某一组再谈）、`again-group`（那一组的页）、`stood`、`stood-group`（没谈出新的）、`done`（谈完，能追问）、`follow-up`（追问进行中）、`headless`（总组长没了）、`head-stuck`（总组长等用户）。
- 只有改后的：`headless-tip`（悬停写原因）、`walk-answer`、`walk-late`、`walk-follow-up`、`walk-bell`（四遍走完的样子，逐步的图在旁边的 `/private/tmp/claude-501/s/066641388741/scratchpad/steps/`）。
