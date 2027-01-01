# 任务：swarm 开场名单：种类、模型、强度、几个，都由用户定

2027-01-01，paddock/main 写。原来只做“每种开几个”，同一天用户又提了模型、强度和 pi、omp，改成一份名单一起做；用户当天定了样稿甲。
类型：功能变更
依据：用户 2027-01-01：“现在每场的agent每种只能有一个。你觉的合适吗？还是说每种agent的数量是可以定义的？”；“现在能选数量，但是model和effort呢？”；“omp，pi现在是否可以派进去？”；看样稿时：“甲中defaiultmodel是什么意思？”（所以默认要写出是哪个模型）；定甲以后：“可以接着往下做”
依赖：P5-271
执行：派出
交给：`paddock/dev-p5-275`（Claude Code，`opus[1m]` / high）。
路由：常规 / 交叉审查不要 / 影响面：改行为（路由：常规（置信 0.58）、拿不准（安全和隐私 0.53）、拿不准（看得见 0.03）；只多读两家设置里的模型和强度用来显示，不碰权限和数据；用户 10-19 定派活由主控直接审，不另开交叉审查）
提示：围绕已确认的使用目标完成变更，优先沿用现有机制。
你是被委派的 agent：照本文件做，不要再开别的 agent。

需要 ranch：是，R95，已装到本机（`8fd9b89`）。

## 在哪里干活
- worktree：`/Users/firegnu/Developer/personal_projs/paddock-worktrees/p5-275-swarm-roster`，分支 `p5-275-swarm-roster`（已从 main 建好）。
- 编译目录：命令前加 `CARGO_TARGET_DIR=$HOME/Developer/personal_projs/paddock-worktrees/.target/p5-275-swarm-roster`（已从 main 的复制好）。

## 为什么
- 现在每种 agent 只有选和不选，都用各家自己的默认模型，pi、omp 进不去。
- 数量、模型、强度、种类写在同一份名单里。P5-277（主控先配好）和 P5-279（分组）也用这份名单。

## 先读
- `AGENTS.md`「规矩」一节（编译目录、桌面窗口测试、截图不入库）。
- 样稿 `docs/设计稿/P5-275-swarm名单/`：README 和 `swarm.html`，浏览器打开，只看甲，上面一排按钮都点一遍。乙、丙没选上，不做。
- ranch 仓库 `/Users/firegnu/Developer/personal_projs/ranch/docs/CONTRACT.md` 的「ranch swarm」一节，只读，不改 ranch。
- `docs/DESIGN.md` §13：P5-265、P5-266、P5-267、P5-100（New Agent 的模型列表）。
- 代码：`app/src/` 下的 `new_swarm_view.rs`、`swarm.rs`、`models.rs`、`swarm_draw.rs`，`app/examples/shot/swarm.rs`。

## ranch 给的（R95，以装好后的 `docs/CONTRACT.md` 为准）
- 短写法 `--with claude,codex` 照旧。完整的写法是 `--roster <文件或 ->`，和 `--with` 二选一：

  ```json
  {"members":[
    {"kind":"claude","model":"opus[1m]","effort":"high","count":2},
    {"kind":"claude","model":"sonnet"},
    {"kind":"codex"}],
   "leader":{"model":"opus[1m]","effort":"high"}}
  ```

  `model`、`effort`、`count`、`leader` 都可以不写，不写就是默认。名单写错时退出码 2，写明哪里不对，一个都不开；模型名不查。
- `ranch swarm kinds`：`min`、`max`，和每一种的 `kind`、`efforts`（`null` 是不能选）、`model_list`。旧版没有这个命令，退出码 2。
- `ranch swarm models <种类>`：只有 `model_list` 是 `true` 的能问。`models` 里每个有 `id` 和 `efforts`（`[]` 是它不能选，`null` 是照 `kinds` 的）。最多等 15 秒，失败时退出码 1，写明原因。
- `show` 的成员多 `kind`、`model`、`effort`，组长也有；没写的、旧版开的是 `null`。

## 做成什么
1. **一行一种配置**：种类、模型、强度、几个、去掉。同一种能有几行。`Add agents` 里选种类，加在最后。组长单独一行，只有模型和强度，种类还是 Claude Code。
2. **模型**：claude、codex 用 New Agent 那份列表（`models.rs`），`model_list` 是 `true` 的用 `ranch swarm models`，别的没有列表。都能自己打模型名。问列表时不挡着别的操作；问不到时写明原因，照样能自己打。
3. **强度**：照 `kinds`，选了模型又有自己的 `efforts` 就照它；换了模型、原来的强度不能选了就回到默认。不能选的写 `–`。`max`、`ultra` 不放出来（用户同意）；`persistent` 也不放：codex 的这一档会自己去做没要求的后续工作，按 24 小时的预算干（主控定，01-01）。omp 的 `auto` 放，是它自己按题目选。agy 先不能单独选：R95 里它是 `null`，paddock 不另外写死。
4. **默认写出是什么**：claude（组长也是）、codex 写 `Default (opus)`、`Default (xhigh)` 这样，从它们自己的用户设置里读（`~/.claude/settings.json` 的 `model`、`effortLevel`；`~/.codex/config.toml` 的 `model`、`model_reasoning_effort`），只读这几项，每次打开窗口读一次。读不到的和别的几家写 `Default model`、`Default`，鼠标移上去说明用它自己的设置。项目里单独设过模型的不管，这是用户知道的。这只是显示：选默认时，名单里不写这一项。
5. **人数**：上面写一共几个，上下限照 `kinds`。到了上限不能再加，不在范围里不能开，都写明。
6. **不动名单时，跑的命令和现在一样**（`--with claude,codex,agy`）。每种一个、都是默认时都走 `--with`；别的走 `--roster`。
7. **开场以后**：圆桌、留言板、左侧栏、往期里同一家的几个写 `claude`、`claude-2`；`@` 能选到 `claude-2`，也不会把 `@claude-2` 标成 `claude`；圆桌上看得到某一个用的模型和强度（样稿最下面）。出错的那一个写出模型名，提示看看是不是写错了。
8. **ranch 太旧**（`kinds` 退出码 2）：只有现在四家，每种一个，2 到 4 个，不能选模型、强度、几个，写一句请更新 ranch。
9. 窗口从 600 加宽到 680，不然默认写不下；行多了窗口变高，屏幕放不下时里面滚动，`Start swarm` 一直看得见。
10. 菜单和看板卡片打开的是同一个窗口，都一样。关掉再开、换卡片时名单留不留，照现在题目和次数的规矩。

## 给后面留的余地
- 人数上限只从 `kinds` 来，不在 paddock 里另写一份（旧 ranch 那条除外）。
- 名单是一份能从外面填进来的数据，不和窗口控件绑死。P5-277 要用。现在不做填进来的入口。

## 现在的代码
- `app/src/swarm.rs`：`KINDS` 写死四家，`PICK` 是 2 到 4；`kind` 已经认得 `claude-2` 是 Claude；`start_on` 起命令。
- `app/src/new_swarm_view.rs` 的 `with`、`pick`、`who`：每种只有选和不选。数字框 `limit` 可以照用。
- pi、omp 的图标已经有了（`app/src/kind_icon.rs`）。
- `app/src/swarm_table.rs` 的 `Seats` 按人数分三档画。2027-01-01 用编的数据画过 10 个人加组长，宽窗、窄窗都排得开，圆桌不用改。真的多人场还没试过。

## 怎么算做完
用户原话见上面「依据」。下面几条是主控加的：
- 上面 10 条都做到，样子和样稿甲一致，深色、浅色都看得清。
- 现有测试不改；和要做的冲突的，停下来列出来问。先写测试再改，用假 `ranch`，只测最容易错的：
  1. 不动名单时跑的命令和现在一字不差；两行 claude 加组长时，交出去的名单对，没选的项不写。
  2. 换了模型，原来的强度不能选了就回到默认。
  3. 默认读不到、设置文件坏了时写 `Default model`，照样能开。
  4. 旧 ranch（`kinds` 退出码 2）只有现在四家，能照旧开场。
  5. 问模型列表失败，自己打的模型名照样交出去。
- `cargo test --all-targets`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、`git diff --check` 各一次。
- 用 `shot` 画改前、改后的图（默认、两个 Opus 加一个 Sonnet、10 个、旧 ranch、圆桌上点开一个），并用 `--do` 走一遍：加一行、选模型、打一个模型名、改几个、开场。
- 在 `docs/DESIGN.md` §13 加 P5-275 一条，并改 P5-265 里“选 2 到 4 家”这类不再对的话；§3 的表写上读 Claude、Codex 的这几项设置。

## 不做
- 换组长的种类，或者不要组长。
- 改默认的每家几条和时长。10 个人每人 4 条，粗算十来分钟，默认 20 分钟够用；要改由用户在窗口里改。
- 存常用的搭配、记住上次的名单（用户还没要）。
- 分组、超过 `kinds` 给的上限、主控预先填名单。
- 开真的 swarm：用假 `ranch`。真的 pi、omp 场由 ranch 那边和用户试。
- 不按名字批量杀进程（`pkill -f paddock` 这类）；停自己起的进程用记下的 PID。不碰 `corral ls` 里现有的 agent，不开窗口抢用户的前台。
- 不合并到 main，不推送，只在自己的分支上提交。图不进仓库。
- 碰到要拿主意的事，停下来，在回复里写清问题、可选办法和你的建议，结束这一轮，等主控回复。不在自己窗口里问用户。

## 做完
在本文件末尾加「## 完成记录」，在分支里提交：做了什么、验证了什么、拿主意的地方、没做的事、踩过的坑（没有就写没有），各几句话，再写图放在哪里（放 worktree 外的临时目录，给绝对路径，改前、改后成对命名）。回复里只写这几样和要主控决定的事。命令都在前台跑完，全部做完后，回复最后一行写 DONE。

## 完成记录

- **做了什么**：开场窗口的谁参加换成样稿甲的名单：一行一种配法（种类、模型、强度、几个），组长单独一行，窗口宽 680，行多了中间滚动、`Start swarm` 一直在。名单是独立的数据和规则，在新文件 `app/src/swarm_roster.rs`，不绑控件，P5-277 可以直接填。名单没动过时命令一字不差；每种一个、都用默认时仍是 `--with`；其余用 `--roster` 传临时文件，用完就删。圆桌座位的悬停提示多了模型和强度，`@claude-2` 不再当成 `@claude`。`shot` 多了旧 ranch（`--swarm old`）和圆桌上同种好几个（`--swarm models`）两个场面。DESIGN §3、§13 已改。
- **验证了什么**：
  - `cargo test --all-targets`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、`git diff --check` 各跑一次，全过。
  - 任务书列的五处都有测试（假 `ranch`）：名单没动过的命令、两行 claude 加组长的名单、换模型后强度回到默认、设置读坏了照样开、旧 ranch、模型列表问不到时自己打的名字照样传出去。窗口那几条是写完实现后补的，没有先看它们失败。
  - 用 `shot` 走过：加一行、选模型、打模型名、改个数、去掉一行、改组长、开场，假 `ranch` 收到的名单和界面一致；加到 10 个后不能再加，滚到底能看到全部；omp 的列表问不到时写原因，打的名字能用；圆桌上用 `@` 选 `claude-3` 送出去的是它；有题目时关掉再开名单还在，没题目时回到默认。深色、浅色都看过。
- **拿主意的地方**：
  - 主控定的五条：
    1. `a_swarm_goes_on_from_its_start_to_its_conclusion` 只改点法（点那一行的 ×，再从 `Add agents` 选 codex；加之前多等一步 `kinds` 回来），断言没动。
    2. `a_swarm_just_started_shows_its_table_though_asked_for_too_early` 删掉那一下 `new-swarm-claude`，别的没动。测试用的名字带行号，如 `new-swarm-row-0-model`，不重名。
    3. `kinds` 因为别的原因失败时，退回四家、每种一个，写真正的原因；没装 ranch 时照现在的写法。
    4. 圆桌上放进现有的悬停提示，点座位仍然打开它的窗口；看看模型名的提示只给自己选过模型的那个，它代替 ranch 那句笼统的“出错停下了”（座位下面照旧写着）。
    5. 别的现有测试只是点法变了的可以自己改：没有碰到。
  - 我定的：
    1. `kinds` 问到过，再打开时却失败了，就继续用上次的，不退回四家。
    2. 模型列表在第一次点开那一种的选单时才问，问失败了下次点开再问。codex 用 New Agent 手上那份，这个窗口不另外去问。
    3. 打的名字不在列表里时，选单里多一行 `Use “…”`，点它或按 ↩ 都行。
    4. 新 ranch 也会用退出码 2 表示名单写错，所以 `kinds` 问到过时，开场失败写 ranch 的原话，不写“请更新 ranch”。
- **没做的事**：没有开真的 swarm，只在本机读过一次真的 `ranch swarm kinds`。从看板卡片打开的窗口没有单独画图，是同一个窗口，现有测试都过。`shot` 里点开场后，桌上坐的是编好的三家，不跟名单走，名单要看它打印的命令。两个 Opus、十个、选人这几组没有改前图，以前做不到。
- **踩到的坑**：没有
- **图**：在 `/Users/firegnu/Developer/personal_projs/paddock-worktrees/.target/p5-275-swarm-roster/look-P5-275/`，同名的 `-改前`、`-改后` 成对：`默认`、`默认-浅色`、`旧ranch`、`旧ranch-浅色`、`圆桌`；只有改后的：`圆桌-浅色`、`两个Opus加Sonnet`、`十个`（各有深浅两张）、`选模型`、`模型列表问不到`、`圆桌选人`。这个目录在编译子目录里，清编译目录前先取走。

## 主控审查
- 名单规则（`swarm_roster.rs`）、交给 ranch 的写法、设置只读四项、窗口的每一步都读过，和 ranch `docs/CONTRACT.md` 的 R95 一节、样稿甲一致；没有必须改的。
- 现有测试只改了点法，断言没动；主控让去掉的那一下点击去掉了。菜单开着时点别处只先关菜单，不会删到别的行。
- 停下来问的五条、自己定的四条都同意。
- 建议改（不挡合并）：ranch 的 R96 装上以后，`@codex-请看` 也会叫到人，paddock 留言板上还不会标成名字；只影响颜色，以后顺手改。
- 主控重跑一次 `cargo test --all-targets`：1540 过、0 失败、1 忽略。
- 超出预算的验证：无
- 中途停下来问：1 次，一条现有测试的点法和样稿甲冲突
- 合并后补修：0 处
- 结果：一次过
- **用户验收**：2027-01-01 看过图：“可以”。装上后留给用户：真开一场，加一个 pi 或 omp，改模型和个数。
