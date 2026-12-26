# 任务：agent 因 API 出错停下时，马上看得到

2026-12-26，paddock/main 交给开发 agent（Codex，中档：gpt-6.3-astra / high）。
路由：常规 / 交叉审查不要 / 影响面：改行为（路由：常规（置信 0.94）、null 拿不准、null 拿不准；主控判断：不碰数据格式、并发和权限，按改行为）
类型：功能变更
依据：用户 12-26：“还有一个需求是现在如果某一个agent出现api error之类的错误的时候能够实时知道吗？”。ranch 的 R63 已部署（本机 corral `1f51ca6`），本轮把标红和显示原因一起做完。
依赖：P5-216
执行：派出
提示：围绕已确认的使用目标完成变更，优先沿用现有机制。
你是被委派的 agent：照本文件做，不要再开别的 agent。

## 用户已定
- 12-26（主控问：一直标红到发话或关掉，还是看过一次就不再算）：“一直标红，提交吧，P5-217排在后面”。
- 12-26：“好的，等ranch部署好再开工218”。

## 先读
- `/Users/firegnu/Developer/personal_projs/ranch/docs/CONTRACT.md` 的「出错停下的一轮（R63）」（只读）。
- `app/src/agents.rs` 的 `Status`、`status`、`shown`、`spell`、`said`、`new_reply`、`absorb`；`app/src/corral.rs` 的 `Agent`、`merge`；`app/src/attention.rs`。
- `app/src/inbox.rs` 的 `status`、`composer`、`line`、`pill`；`app/src/window_inbox.rs` 的 `act_inbox` 和回复上方的横幅；`app/src/overview.rs`；`app/src/card.rs`；`app/src/kanban.rs` 的 `Seen::of`、`needs_you`；`app/src/kanban_loop.rs`；`app/src/voice.rs`。

## 在哪里干活
- worktree：`/Users/firegnu/Developer/personal_projs/paddock-worktrees/p5-218-failed`，分支 `p5-218-failed`（已从 main 建好）。只动 `app/`、`docs/DESIGN.md` 和本文件。
- 编译目录：命令前加 `CARGO_TARGET_DIR=$HOME/Developer/personal_projs/paddock-worktrees/.target/p5-218-failed`。

## 现状
- 出错停下的 agent，corral 给 `state: "idle"` 加 `last_event: "StopFailure"`，新版再给 `failure`；paddock 两个都没读，显示成 Idle，和正常做完一样。
- paddock 的 `Status::Error` 现在只表示 corral 读不到那个 agent 或版本不兼容，这种不能回复。

## 要做的
1. **认出来**：`state` 是 `idle`，并且 `failure` 有值或 `last_event` 是 `StopFailure`，算“出错停下”。`failure` 形状不对时当作没有原因，不能让整个 agent 读失败。它和现在的 `Status::Error`（读不到）要在代码里分得开。
2. **到处标红**：侧栏卡片、标签页、铃铛和收件箱、总览页都显示红色 `Error`，算进“需要你”，排在现在 Error 的位置。看板上做这件活的 agent 出错停下时，卡片标 Needs you。
3. **一直标红**：到它收到新输入、又开始干活，或被关掉为止；看过不算。暂停中的照旧显示 Paused，恢复后仍是出错就再标红。
4. **写明原因**：一句短的英文，有 `message` 时再给原文（`truncated` 的末尾加 `…`）。

   | `category` | 界面上写 |
   | --- | --- |
   | `limit` | `Hit a usage or rate limit` |
   | `auth` | `Sign-in or permission problem` |
   | `network` | `Network problem` |
   | `server` | `Server error` |
   | `request` | `Request rejected` |
   | `unknown`、没见过的值、没有 `failure` | `Stopped with an error` |

   地方小的只写短句；收件箱回复上方的横幅和总览页“需要你”那一块写短句加原文。
5. **能回复**：收件箱里出错停下的照空闲的一样能回一句（回车是发送，不是跳到窗格），发出后和空闲的一样立刻显示 Working。读不到的那种仍写 `Can't reply while it is in error`。
6. **回复内容**：出错的 agent 照旧读回复、照旧看得到最后一句。那一轮没有新回复时（`corral reply` 给的可能是上一轮的），不标成新回复；分不清时宁可不标。旧回复末尾的 DONE 不能算这一轮做完。
7. **不变的**：看板 Loop 的行为和现在一样（出错停下的主控、开发 agent 在 Loop 里照空闲算）。语音：不把旧回复当新回复念，也不加新的播报；大主控出错停下后，照现在一样还能跟它说话。
8. 远程机器走同一套；远程是旧版、没有 `failure` 的，有 `StopFailure` 就标红、写 `Stopped with an error`，两个都没有就照旧，不猜。
9. `docs/DESIGN.md` §13 加 P5-218 一条。

**`message` 是私人内容**：只在本机界面上显示。不写日志、不进诊断输出、不念出来、不经 `paddock ctl` 给出、不放进测试数据和提交（测试用编的文字）。

## 怎么算做完
- 上面九条都做到。
- 验证只做这些：
  - 先写测试，确认因为现在当成 Idle 而失败，再实现。至少覆盖：有 `failure`、只有 `StopFailure`、都没有三种怎么认；六个类别的文字；读不到的和出错停下的在收件箱里一个不能回、一个能回；重新干活后不再标红；没有新回复时不标新回复；Loop 对出错停下的主控和现在一样。
  - `cargo test --all-targets --no-fail-fast`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check` 各一次，`git diff --check`。
- 觉得不够，在回复里说，不要自己加。测试用假 `corral` 和编的数据，不靠真实 agent。

## 不要做
- 不做“正在自动重试”（ranch 草稿 R64），不做系统通知和声音，不做菜单栏（P5-217）。
- 不改布局、图标和别的状态的样子；不改 ranch；不加新的轮询。
- 不碰用户正在用的 paddock 和 agent：不对它们 `corral stop/send/keys`，不用脚本模拟按键和鼠标，不截全屏。要起测试窗口就用假 corral、临时 HOME 和 `CORRAL_HOME`、`PADDOCK_NO_ACTIVATE=1`，截图不入库。
- 不用 Python，不加依赖，不复制 Zed 的代码。
- 不要按项目名或路径批量杀进程（`pkill -f <项目名>` 这类）。停自己起的进程，用启动时记下的 PID。
- 碰到要拿主意的事，停下来，在回复里写清问题、可选办法和你的建议，然后结束这一轮，等主控回复再接着做。
- 不合并到 main，不推送。只在 `p5-218-failed` 上提交。

## 做完
在本文件末尾追加「## 完成记录」（在你的分支里提交）：做了什么、验证了什么、拿主意的地方、没做的事、踩过的坑，各几句话；没有就写「没有」。回复里只写这几样，加上有没有要主控决定的事。命令都在前台跑完，全部做完后，回复最后一行写 DONE。

## 完成记录

- 做了什么：按 R63 在现有轮询中识别出错停下的本机和远程 agent，单列 `Status::Failed`。侧栏、标签、铃铛、收件箱和总览持续标红，看板标 Needs you。收件箱能直接回复，发出即显示 Working。短句按类别显示，原文只用于收件箱横幅和总览提醒。补了 DESIGN §13。
- 验证了什么：先跑收件箱回归测试，确认原来显示 Idle、预期 Error。实现后 `cargo test --all-targets --no-fail-fast` 通过 1291 项、忽略 1 项，覆盖新旧协议、畸形字段、文案、暂停恢复、回复与旧 DONE、Loop 和语音。其余指定检查 `cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、`git diff --check` 均通过。Cargo 提示依赖 block 0.1.6 将来有兼容性问题。
- 拿主意的地方：非空但格式不对的 failure 只表明出错，显示通用短句。出错停下本身不触发未读或播报，仍显示最后一句，只有回复时间明确晚于本轮开始才当作本轮回复。暂停的失败轮次在看板上也显示 Paused，Loop 仍按空闲算。
- 没做的事：没有实机或窗口交互测试，没有新增轮询、通知、声音、菜单栏或重试提示。没有改 ranch，没有合并、推送或安装。
- 踩过的坑：语音大主控会等本轮回复播放，单独取消播报会让下一句话等到超时。失败轮次跳过这段等待，沿用没听到回复时的标记。
- 要主控决定的事：没有。

## 主控审查

- 12-26，paddock/main 直接审，看了全部改动。九条都做到，没做「不要做」里的事：状态单列 `Status::Failed`，和读不到的分开；原文只到收件箱横幅和总览提醒，`Agent` 的调试输出里也不带。
- 主控自己改了一处：出错停下时回车是发送回复，横幅按钮却仍写 `Open pane ↩`，改成 `Open pane`。
- 改后主控跑：`cargo test --all-targets --no-fail-fast` 1291 通过、0 失败、1 忽略；`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check` 通过；release 构建成功。
- 拿主意的地方都同意：格式不对的 `failure` 写通用短句；回复时间明确晚于这一轮开始才算本轮的；大主控出错时语音不等播报，能接着说话。
- 铃铛：有出错停下的变红；corral 读不到的照旧是琥珀色。
- 真的 API 出错和实际画面没试过，等用户装上看。

结果：一次过
