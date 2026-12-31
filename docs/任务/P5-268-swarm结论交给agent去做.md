# 任务：swarm 谈完以后：结论交给主控，解散好找

2026-12-31，paddock/main 写，P5-270 当天合并后开工，交给 paddock/dev-p5-268（Claude Code，中：`opus[1m]` / high）。
路由：中 / 交叉审查不做 / 影响面：改行为（路由：拿不准（常规 0.57、重 0.43）、拿不准（安全和隐私 0.73）、拿不准（看得见 0.02）；样稿已选定、送话沿用 P5-148c 那套，没有待定的设计，按中算；交叉审查：用户定主控直接审，送给谁、误关这两处审时重点看；影响面：圆桌、左侧栏多了能送话和解散的操作，按改行为算）
类型：功能变更
依据：用户 12-31 开完第一场后：“现在做完之后，就停那了？”；看过主控列的四样缺口：“这些我觉得其实都是建立在ranch实现上的ui交互，并不是核心的东西，所以可以paddock继续做。”“把这些都记成一个个的任务，需要ranch的就写上需要ranch。”“没有解散的功能吗？你觉得解散这个如何做比较好？”；看过建议：“可以，写进 P5-268，P5-270 排最前面”；看过样稿：“按照你的建议来吧。”
依赖：P5-270
执行：派出
（理由：圆桌、左侧栏和送话三块都要动，还要做图，派出去做、主控审更合适。和 P5-270 改的是同几个文件，它已合并。）
提示：围绕已确认的使用目标完成变更，优先沿用现有机制。
你是被委派的 agent：照本文件做，不要再开别的 agent。
需要 ranch：否

## 为什么
谈完以后结论只停在圆桌上，没有按钮能交给主控去做，只能用户自己转述。解散已经有，但不好找：`Close swarm` 在留言板最上面靠右，谈完时用户在看左边的结论；左侧栏那一行上也没有。

## 先读
- `AGENTS.md`「规矩」一节（编译目录、桌面窗口测试、截图不入库）。
- 样稿 `docs/设计稿/P5-270-swarm往期和谈完以后/`：README 和 `swarm.html`，浏览器打开，看第三排「P5-268 谈完以后」的九个时刻。
- ranch 仓库 `/Users/firegnu/Developer/personal_projs/ranch/docs/CONTRACT.md`：`corral send`、「ranch swarm」一节，只读，不改 ranch。
- `docs/DESIGN.md` §13：P5-148c（终端选中文字送给 agent）、P5-265、P5-270。
- 代码：`app/src/send_to.rs`、`window_send.rs`、`swarm_view.rs`、`swarm_draw.rs`、`window_swarm.rs`、`sidebar_swarm.rs`，`kanban.rs` 的 `controllers_for`。

## 在哪里干活
- worktree：`/Users/firegnu/Developer/personal_projs/paddock-worktrees/p5-268-swarm-after`，分支 `p5-268-swarm-after`（已从 main 建好）。只动 `app/` 和 `docs/`。
- 编译前设 `CARGO_TARGET_DIR=$HOME/Developer/personal_projs/paddock-worktrees/.target/p5-268-swarm-after`。

## 要做的
样子、文案照样稿，界面文字用英文，颜色从主题取。

1. **圆桌下面固定一条**，谈完才出现：左边写现在怎样，右边是 `Close swarm` 和 `Send to…`。看圆桌还是看结论、窗格宽窄，都在。右上角原来的 `Close swarm` 和留言板底下那句“谈完了”去掉；讨论中的 `Stop` 不动。
2. **`Send to…`**：
   - 列出本机的 agent，默认选中这一场目录所在仓库的主控；没有主控就不预选，要用户自己选。这一场自己的 agent 不列。正在干活的标出来。
   - 能加一句话。送过去的依次是：场号和题目、整篇结论、用户的话。面板上看得到会送什么。
   - **用户没写话时，末尾自动写 `Just read it for now. I’ll tell you what to do next.`**，免得对方收到就动手；写了话就用用户的话代替（用户 12-31 同意）。
   - 只有初稿时按钮写 `Send draft to…`，送出去的开头写明是没谈完的初稿。结论和初稿都没有时不出这个按钮。
   - 送到了写明送给谁、几点，还能再送给别人。没送成写原因，选的人和写的话都留着。
   - 解散以后照样能送。
   - 只是送到：不改任务文件，不派活，不自动解散。
3. **解散**：
   - 就地再确认一次：`Closes its 5 agents. The board and conclusion are kept.`（数字照实际；没有结论时只说 board）。
   - 左侧栏谈完的那一行，鼠标移上去，时间的位置换成 `×`；点了在那一行里确认，不用先打开圆桌。讨论中的没有 `×`（ranch 要先停才能解散）。没全关掉时写明哪几个，能再点。
   - 解散后圆桌还开着，下面那一条写 `Closed. You can find it again in Past Swarms.`
   - 不自动解散：谈完用户可能还想点进某一家接着问。

## 做法上的限制
- 送话用公开的 `corral send`，先看 P5-148c 那套能不能直接用（选人、备注、被拒时怎么写）；终端选中文字送给 agent 的行为不能变。
- 题目、结论、用户的话都当普通文字送，不经过 shell；`-` 开头、多行、很长的都要原样送到。`corral send` 对长度或开头的字有限制时，停下来问。已知整段以 `-` 开头的 `corral send` 送不出去（见 `HANDOFF.md`「已知没修的」）；这里开头是场号，不会碰到，别为它另想办法。
- 现有测试不改；写死 `Close swarm` 位置或旧文案的，先停下来列出来问。
- 不加新的第三方库。

## 怎么算做完
- 上面 3 条都做到，样子和样稿一致，深色、浅色都看得清。
- 先写测试再改，用假 `ranch`、假 `corral`，测这几种：
  1. 送出的内容：有结论、只有初稿、写了话、没写话；原样到达。
  2. 送给谁：默认是目录所在仓库的主控，worktree 里开的场也认得出；没有主控时不预选；不列这一场自己的 agent。
  3. 对方正忙、退出了：写原因，写好的话还在。
  4. 左侧栏的 `×`：讨论中没有；确认前不跑 `close`；没全关掉时写得出是哪几个。
- `app/` 下 `cargo test --all-targets`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check` 各跑一次，`git diff --check`。
- 交图（编的数据，放 `/private/tmp` 下自己的目录，不入库，回复里写路径）：样稿第三排的九个时刻各一张，窄窗格一张，`Send to…` 再交一张浅色；谈完时改前、改后各一张。
- 交图前用 `shot --do` 走一遍，逐步看图，不对的先改好：`Send to…` → 换人 → 写一句 → `Send`；`Close swarm` → 确认；左侧栏 `×` → `Cancel` → `×` → 确认。
- `docs/DESIGN.md` §13 加 P5-268 一条，P5-265、P5-270 里因此不对的话跟着改。
- 觉得不够，在回复里说，不要自己加。

## 不做
- 很久没解散时提醒；谈完在铃铛里提醒（P5-269）；送给远程机器上的 agent；结束后接着谈（P5-271）。
- 不真的开、停、解散 swarm，不真的给任何 agent 送话：都用假 `ranch`、假 `corral`。真的 `ranch` 只跑 `ranch swarm ls`、`ranch swarm show <场号>` 和 `ranch swarm --help`，真的 `corral` 只跑 `--help`。
- 不改 ranch、corral，不改任何别的仓库；不碰用户现有的 agent。测试和画图不读写用户真实的 `~/.local/state/paddock`；临时 HOME 不隔离 corral，要另设 `CORRAL_HOME`（`/tmp` 下的短目录）。
- 真实往期的题目和内容不写进测试、图、文档和提交：仓库是公开的。
- 不要按项目名或路径批量杀进程（`pkill -f paddock` 这类）；停自己起的进程用起的时候记下的 PID。
- 不用脚本模拟系统按键或鼠标，不截全屏。
- 字段不够用、行为和约定不符，或者碰到别的要拿主意的事：停下来，在回复里写清问题、可选办法和你的建议，结束这一轮，等主控回复。主控的决定写进完成记录。
- 不合并到 main，不推送。只在 `p5-268-swarm-after` 上提交。

## 做完
在本文件末尾追加「## 完成记录」（在你的分支里提交）：做了什么、验证了什么（包括用 `shot --do` 走了哪几步、结果怎样）、拿主意的地方、没做的事、踩过的坑，各几句话；试不到、要留给用户的写明。回复里只写这几样，加上图放在哪、有没有要主控决定的事。命令都在前台跑完，全部做完后，回复最后一行写 DONE。

## 完成记录

**做了什么**
- 圆桌下面固定一条（`swarm_draw.rs` 的 `bar`），谈完才有，圆桌、留言板、结论三页和宽窄窗格都在；右上角的 `Close swarm` 和留言板底下谈完后的那句去掉，`Stop` 没动。
- `Send to…` 面板是新文件 `swarm_send_view.rs`，由窗口用 `corral send` 送。P5-148c 那套总是预选第一个 agent，不能直接用，所以只用了它的 `targets()`，它的行为没改。
- 解散：圆桌和左侧栏那一行共用一份状态，都就地确认；没全关掉时两边都写是哪几个，能再点。
- `shot` 加了 `--swarm unclosed`（第一次解散剩两个），假 corral 对正在干活的 `paddock/icons` 回 `not_idle`。DESIGN §13 加了 P5-268，改了 P5-270 里“解散了的只能看”那句；P5-265 没有写错的地方，没改。

**验证了什么**
- `cargo test --all-targets`（库测试 1184 条，审后加的那条另跑，另有 1 条原来就跳过）、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、`git diff --check` 都通过。现有测试没改。
- 新测试 11 条，都用假 ranch、假 corral，任务里列的 4 类都有。解散确认的文案那条是先跑红再改的；其余 10 条和实现一起写，没有先单独跑红，事后故意弄坏三处（不理用户的话、不认 worktree、讨论中也给 `×`），对应的测试都红了，再还原。
- `shot --do` 走了三趟，逐步看过图，结果都对：
  - `Send to…` → 往下换两次人 → 写一句 → 回车（对方正忙，写明原因，人和话都在）；另一趟用默认的主控直接送到，那一条写明送给谁、几点。送出的原文在 `shot` 的输出里核对过。
  - `Close swarm` → 确认 → 两个没关掉 → 再点 → 确认 → 解散后的那句。
  - 左侧栏移上去出 `×` → `Cancel` → `×` → 确认 → 写明没关掉的两个。

**拿主意的地方**
- 只有初稿时，解散的确认写 `The board and draft are kept.`，圆桌和左侧栏都是；结论和初稿都没有时写 `The board is kept.`（主控定，照样稿；上文“没有结论时只说 board”以这条为准）。
- 同一仓库有好几个主控时不预选。选中的 agent 退出后也不换成别人，写 `… is no longer running.`。
- 面板关掉再打开，没送成的话和选的人还在；paddock 退出就没了。面板在送的途中被关掉，没送成的原因写在下面那一条。
- corral 说不准有没有送到时，写 `Sent to …. corral can’t tell if it arrived. Check its pane.`。

**没做的事**
- 任务里“不做的”都没做。没跑真的 `corral send`、`ranch swarm close`。
- 留给用户试：真的送给一个 agent、真的解散一场、中文输入法没定字时的回车和 Esc、`×` 上的提示字。

**踩过的坑**
- agent 的目录只来自 `corral ls`，`status` 里的不用；假 corral 把目录写在 `status` 里，主控就认不出来。
- 面板可能比 agent 列表先出来，所以主控有变时要重新认一次，不能只在打开时认。
