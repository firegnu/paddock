# 任务：主控先配好 swarm 的题目和名单，用户点 Start 才开

2027-01-01，paddock/main 写。
类型：功能变更
依据：用户 2027-01-01：“agent的数量以及agent的种类以及第二条的model和effort，主控是否可以先决定，然后有一个默认的（主控经过思考后的结果）”。看过六个需求的分工和先后以后：“那就开始布置任务吧，先把你的任务排出来”
依赖：P5-275
执行：派出
（理由：控制命令、收件箱、开场窗口、看板、送结论五处都要改，还要做图、走一遍操作；规则和样稿都已定。）
交给：`paddock/dev-p5-277`（Claude Code，`opus[1m]` / high）。
路由：常规 / 交叉审查不要 / 影响面：改行为（路由：常规（置信 0.4）、拿不准（并发和事务 0.53）、拿不准（看得见 0.03）；命令只存一份建议，起不了 agent，开场仍要用户点；用户 10-19 定派活由主控直接审，审时重点看“不会自己开场”和“不盖掉用户正改的”）
提示：围绕已确认的使用目标完成变更，优先沿用现有机制。
你是被委派的 agent：照本文件做，不要再开别的 agent。

需要 ranch：一部分。paddock 的命令和界面不用等 ranch；主控“什么题配什么人”的说明由 ranch 写（R96，命令是 `ranch swarm guide`，印纯文字，正在做），没有它也能用，只是配得没依据。

## 在哪里干活
- worktree：`/Users/firegnu/Developer/personal_projs/paddock-worktrees/p5-277-swarm-suggest`，分支 `p5-277-swarm-suggest`（已从 main 建好）。只动 `app/` 和 `docs/`，不加第三方库。
- 编译目录：命令前加 `CARGO_TARGET_DIR=$HOME/Developer/personal_projs/paddock-worktrees/.target/p5-277-swarm-suggest`（已从 main 的复制好）。

## 先读
- `AGENTS.md`「规矩」一节。
- 样稿 `docs/设计稿/P5-277-主控先配好/`：README 和 `swarm.html`，浏览器打开，只看甲，上面一排按钮都点一遍。
- `docs/DESIGN.md` §13：P5-39（`paddock ctl`）、P5-87（收件箱）、P5-266、P5-268、P5-269、P5-275。
- 代码见下面「现在的代码」。

## 为什么
每次开场都要用户自己想开几个、用什么模型。主控了解这件活，可以先想好，用户看一眼、改一改就开。

## 做成什么
1. **主控把配好的交给 paddock**：加一条 `paddock ctl` 命令，带上题目、目录、看板任务编号（可以没有）、P5-275 那份名单（和 `--roster` 同一种写法）、每家几条、多久，和一句为什么这样配。
2. **只是建议，不会开场**：命令不起任何 agent。用户点 Start 才开。
3. **在铃铛里提醒，不弹窗**：弹窗可能打断用户打字。点开才出现填好的开场窗口，写明是谁建议的、为什么。
4. **用户什么都能改**，也可以不要这份建议。
5. **看板卡片**：主控给这件任务配过的，点蜂巢时直接填好；没配过的和现在一样。
6. **主控查得到结果**：还在等、开了（场号）、用户没要。
7. **谈完以后**：`Send to…` 先选中提建议的主控；它不在了就照现在的办法选。结论照旧由用户点了才送（用户 2027-01-01 再次同意）。开场时记下提建议的主控是谁，P5-279 里总组长有事要问它。
8. 同一个主控给同一件任务再配一次，新的换掉旧的。
9. 没有主控建议时，开场窗口和现在完全一样。

## 命令和规则（主控定）
1. **交建议**：`paddock ctl swarm suggest --file <文件或 ->`，内容是 JSON：`topic`、`why` 必填；`cwd`（不写用它自己的目录）、`task`、`members`、`leader`、`turns`、`minutes` 可以不写，不写就是开场窗口的默认。`members`、`leader` 和 `--roster` 同一种写法。返回 `suggestion`（编号）。
2. **查结果**：`paddock ctl swarm suggestion <编号>`，`state` 是 `waiting`、`started`（带 `swarm` 场号）、`declined`、`replaced`（被自己后来那份换掉）。重开 paddock 以后照样查得到。
3. **谁能交**：只收 corral 里标着主控（`role=controller`）、名字和实例都对得上的。别的拒绝，写明原因。
4. **写错当场拒绝**，写明哪里不对，什么都不存：缺题目或理由、不认识的字段、目录不在、名单不合 `ranch swarm kinds`、人数超出范围，以及开场窗口不放的强度。模型名不查。问不到 `kinds` 时照收，点开窗口后再照那时知道的显示。
5. **不动界面**：不弹窗、不抢焦点、不切标签页；用户正在操作时也照收，不用返回 `busy`。
6. **存盘**：放 `$XDG_STATE_HOME/paddock/swarm-suggestions.json`，照 `look-sends.json` 的办法写；还没决定的重开后还在。已经有结果的只留最近 50 份。文件坏了当作没有，不挡启动。
7. **开场失败**：建议还算没决定，窗口里写原因，和现在一样能再点。
8. **用户自己写了一半的题目不能被盖掉**：从铃铛打开建议是另一份窗口内容，用户自己那份 `New Swarm…` 留着；看板卡片上用户已经改过的也留着，照样稿问要不要换成主控的。

## 要一起改的
- `docs/DESIGN.md` §13 P5-39 写着 `paddock ctl` 只能开、摆放、关闭显示、查询、打开网址。要加上“交一份 swarm 建议，不能开场”，先改设计再写代码。
- `paddock` 技能：写上这条命令，以及只在用户说了要 swarm、或主控想建议时用。

## 现在的代码
- `app/src/control.rs` 的 `Operation`、`control_cli.rs`、`control_ui.rs`：命令、回执和按 `request_id` 查结果都是现成的，照 `browse` 那样加一种。
- `app/src/new_swarm_view.rs`：看板卡片开场时已经能预先填题目和目录（P5-266）。
- `app/src/swarm_send_view.rs`：`Send to…` 现在先选这个仓库的主控。

## 开工前
- P5-275 装好。
- 样稿 `docs/设计稿/P5-277-主控先配好/` 2027-01-01 画好了，用户当天定甲：“理由写在窗口最上面那条”。里面主控定的几处也给用户看过：铃铛里放 Needs you，打开看过就不再计数、挪到 Read，开了或点 Not needed 才拿掉；× 只是先不决定；正改着时主控又换一份，保留用户改的，问要不要换成新的。

## 怎么算做完
用户原话见上面「依据」。下面几条是主控加的：
- 「做成什么」9 条和「命令和规则」8 条都做到，样子和样稿甲一致，深色、浅色都看得清。
- 现有测试不改。只是点法变了、断言不用变的可以改，写进完成记录；断言要变的停下来问。先写测试看它失败再改，用假 `ranch`、假 `corral`，只测最容易错的：
  1. 交了建议：没有跑 `ranch swarm start`，没有弹窗，焦点没动，铃铛多一条。
  2. 点开，窗口里的题目、目录、名单、次数都对；点 Start 才开，开完查得到场号。
  3. 用户改了一半，主控又交一份：用户的还在，点 `Use the new one` 才换。
  4. 不是主控、名单写错：拒绝，什么都没存。
  5. 重开以后没决定的还在；点 `Not needed` 后不再提醒，查得到 `declined`。
- `cargo test --all-targets`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、`git diff --check` 各一次。觉得不够，在回复里说，不要自己加。
- 用 `shot` 画改前、改后的图（铃铛里那一条、填好的窗口、主控又换了一份、看板蜂巢的提示；深色为主，窗口加一张浅色），并用 `--do` 走一遍：铃铛点开、改一项、Start；再走一遍 `Not needed`。
- 改 `docs/DESIGN.md` §13 P5-39，加 P5-277 一条。

## 不做
- 主控自己开场，或者过一会儿没人理就自动开。
- 主控改已经开始的场。
- paddock 自己猜该配什么人。
- 开真的 swarm，碰用户正在跑的 paddock：`paddock ctl` 只对自己起的测试实例用。真的试由用户装上以后做。
- 不按名字批量杀进程（`pkill -f paddock` 这类）；停自己起的进程用记下的 PID。不碰 `corral ls` 里现有的 agent。
- 不合并到 main，不推送，只在自己的分支上提交。图不进仓库。不跑 `paddock install-skills`。
- 碰到要拿主意的事，停下来，在回复里写清问题、可选办法和你的建议，结束这一轮，等主控回复。不在自己窗口里问用户。

## 做完
在本文件末尾加「## 完成记录」，在分支里提交：做了什么、验证了什么、拿主意的地方、没做的事、踩过的坑（没有就写没有），各几句话，再写图放在哪里（放 worktree 外的临时目录，给绝对路径，改前、改后成对命名）。回复里只写这几样和要主控决定的事。命令都在前台跑完，全部做完后，回复最后一行写 DONE。

## 完成记录

**做了什么**
- 命令：`paddock ctl swarm suggest --file <文件或 ->` 交建议，`paddock ctl swarm suggestion <编号>` 查结果（`waiting`、`started` 带场号、`declined`、`replaced`）。建议存在 `swarm-suggestions.json`，不动界面，也不会答 `busy`。主要在 `swarm_suggest.rs`、`control_swarm.rs`、`window_swarm_suggest.rs`。
- 界面照样稿甲：铃铛多一条，点开是填好的开场窗口，最上面写谁建议、为什么，多一个 `Not needed`；改到一半主控又交，保留用户的，问要不要换；看板卡片的蜂巢提示写明谁配好了，点开就是填好的。
- 由建议开的场，`Send to…` 先选交建议的主控，不在了照旧。谁建议的留在记录里，P5-279 可以用。
- `docs/DESIGN.md` 先改（§13 P5-39、P5-277），再写代码；`paddock` 技能加了一节；`shot` 加了 `--do 'suggest 文件'` 这一步。

**验证了什么**
- 「怎么算做完」列的 5 项各一个测试，写完先跑，5 个都因为还没有这个功能而失败，做完后通过。现有测试一个没改。
- 最终代码上：`cargo test --all-targets` 分成 lib 和其余两部分跑，1227 + 1545 过，0 失败，2 个忽略；`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、`git diff --check` 都过。测试和 clippy 比要求多跑了一次：第一遍全过之后又修了一处（见「踩过的坑」）。
- `shot --do` 走了两遍：
  1. 铃铛点开 → claude 加到 3 个 → 主控又交一份 → Start。用户改的还在，假 `ranch` 收到的是 3 个 claude，页面打开，铃铛里那条没了。
  2. 铃铛点开 → `Not needed`，铃铛里那条没了。另外试了只按 Esc：不算决定，挪到 Read，不计数，能再打开。
- 命令行到程序这一段没有自动测试，起了一个隔离的测试实例（自己的 HOME、假 `corral` 和 `ranch`，按 PID 停）手工试过：交、从标准输入交、查都对；强度写错、多写字段、不是主控、编号不存在都当场拒绝；重开后还查得到。

**拿主意的地方**
- 没写任务编号的建议各算各的，不互相替换；写了任务编号，目录就得在 Git 仓库里。
- 主控又交了一份，用户没换、照自己的开了：新那份也算 `started`，记同一个场号。
- 查结果不限是谁；交建议要主控。`Send to…` 按名字认主控，重开过的同名主控也算。
- 看板卡片的窗口用户自己已经改过时，点蜂巢仍打开用户那份，上面提示主控配好了一份，可以换。
- 打开窗口时 `ranch` 答不出能选什么，就和现在一样只显示种类；这时点 Start 也只按种类开，不会带着看不见的模型和强度。

**没做的事**
- 没开真的 swarm，没碰正在跑的 paddock，没跑 `install-skills`。留给用户装上以后试：真主控交一份，从铃铛打开、开场；`Send to…` 先选中那个主控（`shot` 没走到这一步，也没有专门的测试）。
- 用户改到一半的内容只在内存里，退出 paddock 就没了，建议本身还在。
- 900 点高的窗口里多了上面那条，`How long they talk` 要往下滚才看得到，`Start swarm` 一直在。

**踩过的坑**
- 第一次打开时 `ranch` 答不出，名单里的模型和强度会被清掉，再打开也回不来。已修：用户没改过的，每次打开都照建议重填；在第 2 项测试里补了这一步，先看它失败再修。

**图**（都在 `/private/tmp/claude-501/s/471501597162/scratchpad/p5-277/pictures/`，是编的数据）
- 铃铛：`01-bell-before-dark.png`、`01-bell-after-dark.png`；选中那条 `02-bell-preview-after-dark.png`；看过以后 `03-bell-read-after-dark.png`
- 开场窗口：`04-dialog-before-dark.png`、`04-dialog-after-dark.png`、`04-dialog-after-light.png`
- 主控又换了一份（改前没有这个）：`05-changed-after-dark.png`
- 看板蜂巢提示：`06-hive-before-dark.png`、`06-hive-after-dark.png`
- 走完以后：`07-started-after-dark.png`（假 `ranch` 回的是固定的一场，题目和人数对不上是正常的）、`08-not-needed-after-dark.png`
