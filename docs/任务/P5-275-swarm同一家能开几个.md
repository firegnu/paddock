# 任务：swarm 开场名单：种类、模型、强度、几个，都由用户定

2027-01-01，paddock/main 写。原来只做“每种开几个”，同一天用户又提了模型、强度和 pi、omp，改成一份名单一起做；用户当天定了样稿甲。
类型：功能变更
依据：用户 2027-01-01：“现在每场的agent每种只能有一个。你觉的合适吗？还是说每种agent的数量是可以定义的？”；“现在能选数量，但是model和effort呢？”；“omp，pi现在是否可以派进去？”；看样稿时：“甲中defaiultmodel是什么意思？”（所以默认要写出是哪个模型）；定甲以后：“可以接着往下做”
依赖：P5-271
提示：围绕已确认的使用目标完成变更，优先沿用现有机制。

需要 ranch：是。等 ranch 的 R95 合并、装到本机才派（ranch/dev-r95-1 正在做）。派之前问路由、定交给谁、建 worktree，并照 ranch 装好的那一版核对「ranch 给的」。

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
3. **强度**：照 `kinds`，选了模型又有自己的 `efforts` 就照它；换了模型、原来的强度不能选了就回到默认。不能选的写 `–`。`max`、`ultra` 不放出来（用户同意）。agy 先不能单独选：R95 里它是 `null`，paddock 不另外写死。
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
