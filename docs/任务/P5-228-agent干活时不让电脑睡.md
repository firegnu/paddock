# 任务：有 agent 在干活时，不让这台 Mac 自动睡眠

2026-12-27，paddock/main 交给 paddock/dev-p5-228（Codex，`gpt-6.3-astra` / high）。
路由：常规 / 交叉审查不要 / 影响面：改行为（路由：常规（置信 0.85）、拿不准、拿不准；主控定：不碰数据、隐私和核心规则，随时能用开关关掉，所以不交叉审查；会改行为）
类型：功能变更
依据：需求由 canter 主控 12-27 转来，出自用户拿 Alma 和 paddock 对比。本轮只做防睡眠和它的开关。
执行：派出
（理由：不大，但要加设置、写测试、实际核对系统状态；和 P5-227 改的不是同一批代码，可以同时做。）
提示：围绕已确认的使用目标完成变更，优先沿用现有机制。
你是被委派的 agent：照本文件做，不要再开别的 agent。

## 来源（canter 主控转述，没有另外向用户核实）
- 用户：“我觉得1，2可以做，但是1我不知道是什么意思？”（2 就是这件）“你直接发给paddock主控吧。这两个需求，并告诉其来源和上下文”
- 用户 12-27 直接和主控定的：做在 paddock（不做在 corral），开关在 Settings 的 Agents 页、默认开，用电池时也挡；“但是直接关掉paddock不是退出，应该没影响吧？”（主控看过代码答：有菜单栏图标时关窗口只是收起，照样有效；⌘Q 才失效）；“可以，派给 Codex 开始做吧”。
- 要的结果：有 agent 在干活时，Mac 不会因为没人操作而自动睡眠；全部停下后恢复正常。屏幕照样可以黑，合盖照样睡。
- Alma 也有这个功能，开关在 Settings › General。这句是转述的，paddock 主控没读到它的文档。

## 现状（主控 12-27 查过）
- paddock 代码里没有任何防睡眠的调用。
- 这台机器上 `pmset -g assertions` 看到的，除了系统自己的，只有几个 `caffeinate`。canter 主控说是 Claude Code 干活时自己起的，它自己已经挡住了。
- Codex 命令行有个 `prevent_idle_sleep`，是实验功能，默认关着；桌面版的设置管不到命令行。canter 没有。所以受益的主要是 Codex 和 canter，别的几家没查。

## 先读
- `docs/DESIGN.md` §13 里暂停 agent（P5-52）和 Settings 的几条。
- `app/src/agents.rs` 的 `Status` 和它怎么由 corral 的状态算出来；`app/src/sidebar.rs` 的 `poll`；`app/src/menubar*.rs`、`window_menubar.rs` 怎么跟着侧栏的数据走。
- `app/src/config.rs`、`settings.rs`、`settings_view.rs` 里 `read_replies_aloud` 这一项从头到尾怎么接的。

## 在哪里干活
- worktree：`/Users/firegnu/Developer/personal_projs/paddock-worktrees/p5-228-awake`，分支 `p5-228-awake`（已从 main 建好）。
- 编译目录：`CARGO_TARGET_DIR=$HOME/Developer/personal_projs/paddock-worktrees/.target/p5-228-awake`。
- P5-227 正在另一个分支改左侧栏的画法（`sidebar.rs`、`sidebar_workspaces.rs`、`card.rs`、`activity_view.rs`）。这几个文件能不动就不动，非动不可只加一两行。

## 要做的
1. **什么时候挡**：本机有任何一个 agent 在干活，就挡住“没人操作时的自动睡眠”；一个都没有了马上放开。
   - 算在干活：corral 报的状态是 `working` 或 `starting`，包括很久没输出、界面上标成 Stalled 的（长时间的编译、测试就是这样）。
   - 不算：等批准、等回答、空闲、出错停下、已暂停、已退出。
   - 只看这台 Mac 上的，远程机器上的不算。界面正在看远程机器时，本机的照样算。
2. **只挡自动睡眠**：屏幕照样能黑，合盖、手动点睡眠照样睡。用电池时也挡。
3. **怎么挡**：用系统接口（建议 `NSProcessInfo` 的 `beginActivityWithOptions`，只给 `IdleSystemSleepDisabled`；`objc2-foundation` 已经在用，多开一个特性就行）。不起 `caffeinate` 进程，不加新依赖。写给系统看的原因里带上 paddock 的名字，`pmset -g assertions` 里认得出来。整个应用只持有一份，窗口开几个都一样；窗口关了、最小化了、切到别的应用时照常有效；退出 paddock 就放开。
4. **读不到 corral 时**：连续读不到超过 5 分钟就放开，免得一直不睡；读到了照常算。
5. **开关**：Settings 的 Agents 页加一项，名字 `Keep this Mac awake while agents work`，说明 `The display can still turn off, and closing the lid still sleeps.`，配置键 `keep_awake`，默认开。改了立即生效，不用重开。
6. `shot` 和测试里不真的向系统申请。
7. `docs/DESIGN.md` §13 加 P5-228 一条；`HANDOFF.md` 不动，由主控改。

## 怎么算做完
- 有 agent 在干活时，`pmset -g assertions` 里能看到 paddock 的 `PreventUserIdleSystemSleep`，没有挡屏幕的那种；停下后它消失；关掉开关立即消失。
- 点红色按钮把主窗口收起来（菜单栏图标还在）、最小化、切到别的应用后，照样跟着 agent 的状态挡住和放开。先看代码确认收起后侧栏仍在按时读 corral（`sidebar.rs` 的定时 `poll`、`windows.rs` 的 `close_main`），能写成测试的写测试；要真窗口才看得到的，在完成记录里写明留给用户。
- 验证只做这些：
  - 先写测试再改：哪些状态算、哪些不算，只看本机，读不到 5 分钟后放开，开关关着时不挡；配置项读、写、默认值。
  - 写一个小例子或测试程序真的申请一次、用 `pmset -g assertions` 看到、再放开、再看到没了，把输出贴进完成记录。不起装好的 paddock。
  - `app/` 下 `cargo test --all-targets`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check` 各跑一次，`git diff --check`。
- 觉得不够，在回复里说，不要自己加。

## 不要做
- 不管别的程序的防睡眠（包括 Claude Code 自己的 `caffeinate`）；不改系统的节能设置；不要管理员权限。
- 不在标题栏、侧栏、菜单栏加“正在挡睡眠”的图标或提示。
- 不改 agent 状态怎么判，不多读一遍 corral，不另加定时读取。
- 不读、不改用户真实的 `~/.config/paddock/`、`~/.local/state/paddock/`；不碰 `corral ls` 里的任何 agent，不为了测试开真的 agent。
- 不要按项目名或路径批量杀进程（`pkill -f paddock` 这类）；停自己起的，用起的时候记下的 PID。
- 碰到要拿主意的事（例如窗口藏起来时侧栏不再读 corral，要改读的地方），停下来，在回复里写清问题、可选办法和你的建议，然后结束这一轮，等主控回复再接着做；不在自己窗口里问用户，不开着命令等，不要自己换别的办法。主控的决定写进完成记录。
- 不合并到 main，不推送。只在 `p5-228-awake` 上提交。

## 做完
在本文件末尾追加「## 完成记录」（在你的分支里提交）：做了什么、验证了什么、拿主意的地方、没做的事、踩过的坑，各几句话。踩过的坑指试了不行、换了办法的，工具或环境的行为和预想不一样的；没有就写「没有」，不要凑。回复里只写这几样，加上有没有要主控决定的事。命令都在前台跑完，全部做完后，回复最后一行写 DONE。

## 完成记录

- 做了什么：Settings › Agents 的 corral 组加了指定的开关和说明，`keep_awake` 默认开，保存立即生效。沿用本机侧栏的列表、上次成功读取时间和 100 ms 的 `poll`，没有增加 corral 调用或定时器。整个应用只持有一份 `NSProcessInfo` 活动，只用 `IdleSystemSleepDisabled`，不区分供电方式。最后一个停下、关掉开关或距上次成功读取满 5 分钟就释放，读到新列表重新判断。只给已有的 objc2-foundation 打开 NSProcessInfo 特性。设计记在 §13。
- 拿主意的地方：用 `Panel::shown` 的 Working、Starting、Stalled 判断，让 Paused 盖过原状态。开关沿用 Settings 的 Save 语义，重新打开时按已有读数立即生效。查过 `windows::close_main`，菜单栏图标还在时只把窗口移出屏幕；`Sidebar::new` 的定时任务与绘制、焦点和当前机器无关。防睡眠在这个任务里跟着本机走，远程侧栏不能申请或释放。没有需要主控另定的事。
- 验证：先看配置默认值、工作状态和断读期限、模拟窗口中的本机请求各自失败，再实现并通过。测试覆盖配置读写、暂停和停下、断读与恢复、看远程机器时本机开工、远程变化不影响请求、关掉后继续读也不申请、重新打开及收起主窗口后开始和结束工作。窗口测试用假 corral 和替代活动，shot 不安装防睡眠。
- 实机：在 app 下用 `cargo run --example paddock_awake` 直接调用正式的活动代码，申请和释放后分别读 `pmset -g assertions`，只保留该进程的行。持有时没有挡屏幕的请求，释放后没有该进程的行。输出如下。

```text
held: pid 44065(paddock_awake): [0x000192e400019a5e] 00:00:00 PreventUserIdleSystemSleep named: "paddock: local agents are working"
released: (none)
```

- 检查和踩过的坑：`cargo test --all-targets` 跑到库测试时，已有的 `view::links::tests::a_shell_s_relative_paths_are_from_where_it_has_gone_to` 超时，PATH 先找到了 ServBay 的 clear。照 P5-151 的记录把 /usr/bin 和 /bin 放在 PATH 开头，单独重试该项通过，接着用 `cargo test --bins --test '*' --examples` 补完此前没跑到的目标。合计 1356 项通过，1 项原有语音实测忽略。没有改老测试和超时。`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、`git diff --check` 通过。
- 没做的事：没起已安装的 paddock，没用真实 agent、用户配置或状态，没改节能设置。真窗口点红色按钮、最小化、切换应用及实际用电池、熄屏和睡眠的体验留给用户。没改 HANDOFF，没合并或推送。

## 主控审查

- 看了全部 diff：只加了一层，现有行为没变；侧栏只多一行调用。读 corral 失败时 `read_at` 确实不更新，5 分钟放开成立。退出、关开关、远程机器、收起窗口几条都有测试。`PADDOCK_NO_ACTIVATE=1` 的测试实例不申请，合理。
- 重跑：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings` 通过。`cargo test --all-targets --no-fail-fast` 为 1355 过、1 败、1 忽略。败的是 `tests/shell_marks.rs` 的 `bash_theme_resetting_ps1_after_paddock_keeps_command_marks`：Homebrew bash 自己打印了一行 `child setpgid (…): Operation not permitted`，混进了比对的画面。这个分支没改终端和这份测试；随后整份 `shell_marks` 单独跑 6 遍（两种 PATH 各 3 遍）全过。判为偶发，根因没修。
- 没有必须改的。真窗口收起后的效果留给用户装上后看。

结果：一次过
