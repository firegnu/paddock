# paddock：设计

状态：第一、第二阶段与迁移 M0、M1 均已完成，第三阶段这一批（P3-1 至 P3-10）已合并；paddock 已打包装到 `~/Applications`（2026-10-05）。本文记录已定决定、与 Saddle 的关系和待定问题；完整调研见 `docs/调研/T76-GPUI桌面化详细方案.md`（Saddle 原文的副本，作依据，不随本文更新）。来历和用户原话见 `docs/背景与决策记录.md`。

## 1. 是什么

用 GPUI 重做 Saddle 界面的独立桌面应用：在原生窗口里查看 corral agent、运行真实交互终端，不再依赖外层终端程序。终端体验以 Zed 内置终端为参照（用户已认可该水平）。

paddock 与 Saddle 在代码上完全分开：用到的 Saddle 代码迁入 paddock 自己维护，不再依赖 Saddle 的库；Saddle 的界面逐步用 GPUI 重做。Saddle 本身（含 TUI、插件、`saddle ctl`）继续独立使用，用户转到 paddock 开发后留作保底版（§3“Saddle 保底”）。全局只能有一份的运行时（corral、遥测、dispatch 及插件协议）移到独立仓库 ranch，Saddle 和 paddock 都只是前端，通过 ranch 装好的命令使用它（§3）。

## 2. 已定决定

| 决定 | 依据 |
| --- | --- |
| 评估 GPUI 桌面化，先做详细调研 | T76 登记与 10-05 用户指示 |
| 终端以“GPUI＋alacritty_terminal 自己画”为路线，目标是 Zed 内置终端的水平；暂不追完整嵌入 Ghostty | 用户：“其实zed的终端我试过，是可以满足我的要求的” |
| 先做只有一个窗口、一个终端窗格的原型，在隔离环境开发 | 用户 10-05 批准 |
| 独立仓库 paddock，原型搬入，上下文写进本仓库 | 用户 10-05 决定 |
| paddock 与 Saddle 互不影响，尤其是 Rust 依赖 | 用户：“即使合并到主分支，也要隔离起来，不能两边互相影响。尤其是所使用的rust库。” |
| 原型体验通过 | 用户 10-05：“我觉得是过了” |
| 要有主题系统，像 Saddle 那样：预置主题＋用户覆盖 | 用户 10-05：“起码有一套theme系统，就像saddle那样。”细节见 §8 |
| 第一阶段范围：一个窗口、左侧 Agents 列表、右侧一个终端窗格，加主题系统 | 用户 10-05：“第一阶段范围就按你的建议”。细节见 §9 |
| **代码与 Saddle 完全分开**：用到的 Saddle 代码迁入 paddock 自己维护，不再依赖 Saddle 的库；所有界面用 GPUI 重做 | 用户 10-05：“paddock和saddle是完全分开的，或者paddock要把用的saddle的文件都迁移过来，所有saddle的界面都用gpui重做”，“按这个方向调整”。细节见 §3、§10 |
| **paddock 要能单独分发**（别人不装 Saddle 也能用）：分发前把 corral 运行时及所需插件迁入 paddock、随 paddock 打包 | 用户 10-05：“要”（问：将来是否要让 paddock 能单独分发）。细节见 §3、§6 |
| **全局只能一份的运行时**：不再两边各留一份。顺序见 §3“步骤”。（归属原定 paddock，已由下面“独立成库 ranch”取代） | 用户 10-05：“saddle现在的corral或者drover这种全局只能有一个的。移到paddock中，之后saddle使用paddock的”，“分四步走”，“drover最后再搬”。细节见 §3 |
| **dispatch 迁完就全部转到 paddock 开发**；Drover 在全部切换完成后才迁，在那之前不用任务流程，口头布置、主控拆分委派 | 用户 10-05：“等dispatch迁移进去之后，我就打算全部在paddock中开发我的项目了。saddle就会退出”；“drover在全部切换完成前，不会迁移，我暂时不会使用任务workflow。而是口头布置任务，主控拆任务委派。” |
| **Saddle 不放弃，定位为保底版**（改了上一条的“Saddle 退出”）：不再给 Saddle 加新功能，只保证它和运行时对得上、不会坏；paddock 改 corral、遥测、dispatch 时优先兼容，不兼容时写需求给 Saddle 适配；（用户 10-07 放松：Saddle 基本不用了，改运行时不再写对 Saddle 的影响，也不再写需求让 Saddle 适配，见 §3“Saddle 保底”）Drover 迁走后 Saddle 没有任务界面，新插件、新功能只在 paddock 里有 | 用户 10-05：“saddle我暂时不放弃。遥测，dispatch也一样。”对保底版的定位：“我倒是同意这个”。细节见 §3 |
| **运行时独立成库 ranch，Saddle 和 paddock 都只是前端**（方案 3；改了“归 paddock”）：corral、遥测、dispatch 及插件协议放进新建的 ranch 仓库，由 paddock 主控兼管；两个前端只调用 ranch 装好的命令。前期由 paddock 负责把 corral 做到 Saddle 和 paddock 都能用。先把 corral 从 Saddle 拉出去，直到 Saddle 能和新的 corral 一起工作，再转回 paddock 开发。ranch 建 GitHub 公开仓库，不加许可证 | 用户 10-05：“其实我还是想，两个版本都保留。我其实能够接受corral/dispatch独立出来一个。然后saddle和paddock都依赖这个repo。”“选方案3，新建仓库，paddock主控兼管，名字你来选一个合适的。paddock前期负责把corral做到saddle和paddock都能用的地步。”“先把corral从saddle中拉出去，直到saddle能够和新的corral一块工作（打到现在的状态），咱们再转过头开发paddock。”“ranch建公开远程仓库。不加许可证。”细节见 §3 |
| **要有插件系统**（已取消，见下面“砍掉遥测、Drover、插件系统”）；插件界面走“乙”：进程、命令、生命周期沿用 Saddle 的插件协议，界面由插件描述、paddock 用 GPUI 原生画 | 用户 10-05：“还是做插件系统吧。这是一个应用的必备。”“按乙”。细节见 §3 |
| **不依赖 ratatui**（含插件 SDK 和仓库里维护的插件） | 用户 10-05：“不能依赖ratatui”。细节见 §4 |
| **`saddle ctl` 也迁移**，做成 `paddock ctl` | 用户 10-05：“这个也要迁移。” 细节见 §3 第 5 步 |
| **dispatch 剥离到 ranch（不带遥测），之后再开发 paddock；不要遥测和 Drover**：遥测、Drover 不迁，留在 Saddle 原样不动（不用即可），paddock 路线里的遥测查看页、Drover 暂不需要；插件 SDK 不迁；插件协议这一轮不迁（dispatch 做成 ranch 的命令，用不到它）。用户以后很可能只用 paddock | 用户 10-05：“我要等saddle中的都剥离完了，而且saddle运行和现在一样，再开发paddock”；“那就先不迁移插件sdk和drover。先把插件协议，dispatch以及遥测剥离过去”；看到 M3（遥测连同 dispatch）的规模后：“dispatch能拆出去吗？我现在都不想要遥测和drover了”；“dispatch我觉得要拆出去。这也算是基础功能。后期我极有可能只用paddock。因为tui维护起来还有ui什么的做起来太复杂了” |
| **砍掉遥测、Drover、插件系统，Saddle 和 paddock 同一起跑线**：Saddle 删掉整个插件系统（宿主、SDK、协议、Drover、Diff、dispatch 插件、示例插件、Plugins 页、`ctl plugin`）和遥测（存储、查看页、开关、`saddle telemetry`、`saddle agent`），对应测试改或删；数据留在磁盘上不删。paddock 路线同样拿掉插件宿主、插件界面、遥测查看页、Drover，以后真需要再重新设计。两个前端都只剩 Agents 面板、终端、设置、ctl，底下用 ranch 的 corral 和 dispatch。`saddle ctl` 保留（去掉 plugin 子命令），`paddock ctl` 照旧 | 用户 10-05：“我想砍saddle的功能……遥测，drover还有插件系统的远吗都干掉。这样dispatch剥离出去之后，saddle和paddock就都处于一样的状态了……遥测和drover也只是我臆想出来的功能……绑定很深的遥测，sdk还有插件以及drover什么的，只是我觉得有用罢了。发不成产品反倒不合适。”作者建议四点（数据留着、paddock 路线也砍、Diff 随插件系统去掉、`saddle ctl` 保留），用户：“可以，四点都按你的建议”；“对应的测试也要改或者删” |
| **Diff 插件不搬**；以后需要时在 paddock 里原生做（可能内置） | 用户 10-05：“diff插件我觉得不要搬了，diff是照顾tui而生的，现在没必要了，会开发更好的（可能会内置diff）。” |
| **终端层守住能拆出去的边界**：终端层（`pty.rs`、`terminal.rs`、`input.rs`、`palette.rs`、`rows.rs`、`grid.rs`、`find.rs`、`damage.rs`、`segments.rs`、`view.rs` 和 `view/`）新加的功能不依赖 paddock 的侧栏、corral、看板、Settings 窗口；和 paddock 的往来走事件（如 `OpenLink`）或传进去的参数（如 `Options`）。已有的绑定（agent 暂停、名字签、`corral` 客户端、远程机器）留到真拆时（P5-146）再理 | 用户 10-20：“还是要把握住一个标准哦，以后也可以拆出来成为一个独立的terminal哦。” |

## 3. 与 Saddle 的关系

- **代码**：paddock 不依赖 Saddle 的库（M0 起，见 §10）。迁入的代码在 paddock 里自己维护，文件开头注明来源（Saddle 提交 `df1c727` 的哪个文件）。之后两边各自演化：Saddle 的修复不会自动进入 paddock，需要时作为 paddock 的任务手动移植。
- **只共享公开约定**：paddock 与 Saddle 生态只通过下面这些公开约定打交道，不读 Saddle 的内部状态和配置文件：

  | 约定 | 归属 | paddock 怎么用 |
  | --- | --- | --- |
  | `corral` 命令（`ls`/`status`/`attach`/`start`/`stop`/`reply`/`send` 等）及其 JSON 输出 | ranch（迁入前随 Saddle 安装） | 照公开格式调用，格式变化时 paddock 跟进。收件箱用 `send` 送用户打的字（§13 P5-87），干活中支持插话的 agent 用 `--steer`（P5-199）。总览页读 `ls`／`status` 的 `started_by`、`questions`、`command`，开着时一分钟读一次 `history`（ranch R61，旧版没有就不画以前的；§13 P5-216）。agent 窗格的聊天读 `transcript`，能不能读只看 `status` 的 `supports.transcript`（ranch R71，没有这个字段就当不支持），`Stop` 用 `keys <名字> esc`（§13 P5-230），模型和强度也从 `transcript` 来（ranch R83，旧版没有就用标签；§13 P5-241）。Voice 只在本机大主控空闲时送转写原文（P5-205b） |
  | `corral integration status`、`corral integration install\|uninstall --agent <种类> [--dry-run \| --yes]`（R6）、`corral install-skills --target <位置> --yes`、`ranch dispatch install-skills [--dry-run \| --target <位置> --yes]` 及其 JSON 输出 | ranch（R4 起，约定在 ranch `docs/CONTRACT.md`） | 只有 Settings › Agents › Integrations 用（§13 P5-94）：打开那一页、点 Refresh、装完后读；装技能、装／卸插件只在用户在确认框里点了之后跑（§13 P5-98）。不认识的 `hooks` 值照原样显示，不认识的技能状态当作没事可做 |
  | `ranch swarm start\|ls\|show\|tell\|ask\|answer\|approve\|reject\|limit\|stop\|close\|kinds\|models\|plan` 及其 JSON 输出（R86、R91、R95、R97、R97b、R98） | ranch（约定在 ranch `docs/CONTRACT.md`） | 圆桌页面用（§13 P5-265、P5-271）：读只用 `ls` 和 `show --after`，其余只在用户点了之后跑；打开开场窗口时问一次 `kinds`，点开某一种的模型选单时才问 `models`（P5-275）；主控交建议时也问一次 `kinds`，只为查名单写得对不对（P5-277）；`kinds` 有 `grouped_max`、选到超过 `max` 个时才问 `plan`，分了组的场另用 `<场号>/g1`、`<场号>/top` 读和说（P5-279），总组长的问题用 `answer` 答，`kinds` 的 `advisor` 是 `true` 时才给 `start` 带 `--advisor`（P5-279b）；任务弹框打开时问一次 `kinds`，有 `build`（R98）才能选 Swarm，不开场（P5-274）；几家一起写的场（`show`、`ls` 的 `mode` 是 `build`）另用 `approve`、`reject`、`limit` 和 `stop <场>/<成员>`，读 `close` 返回的 `kept`（P5-274b）、`show` 的 `notice` 和 `opened_by`（R101，P5-286）。看分法时第一次点开换人的菜单，也问一次 `kinds`（P5-285）。不认识的取值照原文显示，多出来的字段不理。哪些 agent 是哪一场的，看 `corral status` 的 `swarm` 标签 |
  | `~/.claude/settings.json` 的 `model`、`effortLevel`，`~/.codex/config.toml` 的 `model`、`model_reasoning_effort` | Claude Code、Codex（不是给 paddock 的约定，随时可能变） | 只读这四项，只给 swarm 的开场窗口显示默认是什么（§13 P5-275），每次打开读一次。不写、不存、不传给 ranch；读不到或读不懂就只写 `Default model`、`Default` |
  | 插件协议 | ranch（迁入前在 Saddle） | paddock 做自己的插件系统：进程、命令、生命周期部分沿用这份协议，界面部分 paddock 自定（下文“插件”） |
  | 遥测命令（迁入前是 `saddle telemetry …`）、Drover 的公开命令 | 遥测归 ranch；Drover 在 Saddle（第 8 步再定） | 需要时照公开命令调用 |
  | `cairn` 命令（PATH 上的 `cairn`）及其 JSON 输出 | 独立仓库 `../cairn` | 只调用 `cairn status --json`、`cairn show --json`、`cairn adopt` 三条（P5-55），和 cairn 0.3.0 起的 `cairn list --json --limit N`、`cairn show <ID> --json` 两条（P5-79）；不读它的数据库、配置和 hook 文件，不装不卸 hook。前三条的输出从 cairn 0.2.0 起是它的公开约定（cairn DESIGN §7.1，只加不改）：`status --json` 的 `agents.*.installed`、`agents.*.last_seen`（P5-78）、`project.status`、`spool.pending_json`，`show --json` 的 `text`、`record_ids` 和 `{"status":"no_data"}`，`adopt` 的退出码。后两条是 0.3.0 加进同一份约定的：`list --json` 的 `total` 和 `records` 里每条的 `id`、`created_at`、`agent`、`branch`、`kind`、`summary`、`source_id`（P5-110）、`session_id`、`line_path`（P5-214，只读，不收取暂存区）；`show <ID> --json` 的 `created_at`、`agent`、`session_id`、`branch`、`body` 和 `correction`（同样的字段；它会先收取暂存区）。不认识的字段忽略；0.1.0 没有 `last_seen`，0.2.0 及更早的 `list` 不认识 `--json`（退出码 2），都照样能用。cairn P1-27 起 `status --json` 多一家 `agents.canter`（同样的 `installed`、`last_seen`），`list --json` 的 `agent` 和账的 `created_by` 多一个 `canter`；没有 `agents.canter` 的旧版当作不知道（§13 P5-200） |

- **运行时要求**：机器上要有 `corral` 命令，由 ranch 安装（`~/.local/bin/corral` → `~/.local/share/ranch/versions/…/bin/corral`，10-05 起）；paddock 不需要 Saddle TUI 在运行。
- **单独分发**（用户 10-05 定）：paddock 要能不装 Saddle 单独使用，所需的运行时随 paddock 打包（见下一条）。
- **全局只能一份的运行时归独立仓库 ranch**（用户 10-05 定，原话见 `docs/背景与决策记录.md` §6g、§6j）：corral、遥测、dispatch 的数据和全局位置（`~/.corral`、`~/.local/bin/corral`、技能目录、遥测数据库）每台机器、每个用户只能有一个主人。它们放进新建的 ranch 仓库（`../ranch`），由 paddock 主控兼管；Saddle 和 paddock 都只是前端，地位对等。
  - **依赖方式**：两个前端都只调用 ranch 装好的命令（PATH 上的 `corral`、遥测命令等），不在 Cargo 里引用 ranch 的 Rust 包，各自的依赖、锁文件和工具链互不进入（§4）。插件协议的类型怎么共享（各自照协议文档实现，还是引用 ranch 的协议包）到第 4 步定。
  - **安装**：由 ranch 负责：装进自己的不可变版本目录，链接 `~/.local/bin/corral`，并安装 corral 技能（以后还有 dispatch 技能）。Saddle 和 paddock 都不再打包、安装这些。单独分发 paddock 时，打包带上 ranch 的某个版本（§7）。
  - **ranch 自己的规矩**：独立的 AGENTS.md、DESIGN、任务文件和编译目录，规矩照 paddock（Rust stable、不用 Python、不依赖 ratatui、依赖精确管理）。
  - **Saddle 侧的改动**（不再打包安装 corral 和技能、插件和配置改用 ranch 装好的 corral、Updates 页、遥测命令等）写成需求交给用户/Saddle 主控，在 Saddle 自己的流程里做；paddock 主控不改 Saddle 仓库。
  - **步骤**（用户 10-05：先定“分四步走”，之后定要做插件系统、dispatch 迁完就转到 paddock、Drover 全部切换后再迁；Saddle 不退出，留作保底版）。切换前只做能直接搬的，要重做的界面都放到切换之后：
    1. 第三阶段这一批（§12），已完成。
    2. **corral 进 ranch**：新建 ranch 仓库，迁入 Saddle 的 `crates/corral-core`（独立包、不依赖 Saddle 其他代码）。冻结点取 Saddle `a31dea2`，不另与 Saddle 主控约定（用户 10-05：当时只开着 paddock 的主控）。迁入方式同 §10，命令、JSON 输出和 `~/.corral` 登记格式不变。切换只改 `~/.local/bin/corral` 的指向，已在运行的 agent 不做 upgrade，继续由原来那份管理（§7 第 9 条），用户在场时做。前期由 paddock 负责做到 Saddle 和 paddock 都能用（用户 10-05）：paddock 本来就按 PATH 调用，不用改；Saddle 默认用自己打包的 corral（`src/agent_program.rs`，插件也是），要 Saddle 主控改成用 ranch 装好的。Saddle 的 AGENTS.md 已加一句“corral 由 paddock 维护”（用户要求，Saddle 主控提交推送），要改成 ranch。任务见 `docs/任务/M2-ranch与corral.md`。
    3. **遥测进 ranch**：存储与命令（Saddle `src/telemetry/`，约 2600 行）自成一体、不依赖 Saddle 其他代码，也不用 ratatui，照 corral 的做法迁入 ranch（新增依赖 `rusqlite`，Saddle 精确固定 0.40.2、内含 SQLite），数据库格式（含版本号和升级规则）不变。ranch 提供与 `saddle telemetry`、`saddle agent` 用法相同的命令（如 `ranch telemetry`、`ranch agent`，名字到时定），在 PATH 上找得到；技能和 dispatch 改为调用它；Saddle 保留 `saddle telemetry`、`saddle agent` 转发过去（Saddle 侧需求）。
    4. **插件协议与 dispatch 进 ranch；paddock 做插件宿主底层**：协议（Saddle `crates/plugin-protocol`）归 ranch；paddock 照搬宿主底层（见下文“插件”）。dispatch（Saddle 内置插件，约 1700 行，没有界面：`route` 路由命令用 `TYPESAFE_API_KEY` 请求外部模型服务，依赖精确固定的 `ureq` 3.4.2；并安装 corral-dispatch 技能）迁入 ranch，作为 Saddle 和 paddock 都能加载的插件：路由规则、请求格式、技能文件内容不变，只把技能里写的 `saddle …` 命令换成 ranch 的。技能目录同一时间只能放一个版本，从此归 ranch 安装和管理。
    - **切换**：第 4 步完成后，用户转到 paddock 开发；Saddle 留作保底版（用户 10-05，见下文“Saddle 保底”）。
    5. **`paddock ctl`**（用户 10-05：“这个也要迁移”）：Saddle 的 `saddle ctl` 让 agent 和脚本在运行中的界面里开 shell、显示或新建 agent、安排标签页和四向分屏、关闭显示，并查询结果。传输层（Saddle `src/control.rs`，418 行：每个实例一个私有 Unix 套接字，JSON 消息，有长度、超时和队列上限）和命令行客户端（`src/control_cli.rs`，253 行）照搬；界面端（`src/app_control.rs`，632 行）对着 paddock 的窗口和布局重写，复用 P3-4 的“新建 agent 再在指定位置打开”。paddock 用自己的运行目录（如 `$XDG_RUNTIME_DIR/paddock-ctl`）和自己的环境变量（如 `PADDOCK_INSTANCE`、`PADDOCK_PANE`，注入 paddock 开的 shell），不碰 Saddle 的；配套的技能（Saddle `skills/saddle/SKILL.md`）改写为 paddock 版。`ctl plugin`（调用插件方法）等插件系统完成后再跟上。
    6. ~~**遥测查看页**~~（已取消，用户 10-05 砍掉遥测）：Saddle `src/telemetry_view.rs`（约 3100 行，ratatui）用 GPUI 重做。
    7. ~~**插件界面（乙）**~~（已取消，用户 10-05 砍掉插件系统）：先设计描述界面的协议给用户看，再做显示层、插件启动器、设置里的 Plugins 页。
    8. ~~**Drover**~~（已取消，用户 10-05 砍掉 Drover）：全部切换完成后才迁（用户 10-05）；在那之前用户不用任务流程，口头布置任务、由主控拆分委派。它的界面用 ratatui 写，按“不依赖 ratatui”必须重写，成为新插件界面的第一个用户。数据核心怎么放未定，到这一步给用户看方案：A 整个仍是插件，移到 ranch 或 paddock 维护；B 拆出数据与派发核心、对外提供接口，界面原生；C 仍是插件但只提供数据、界面由 paddock 画。
- **搬迁完成前的兼容规矩**：在遥测、dispatch 等完成搬迁之前（corral 已于 10-05 搬到 ranch），正式的一份仍在 Saddle，paddock 照公开命令调用，不改它们的格式。
- **Saddle 保底**（用户 10-05）：Saddle（TUI）不放弃，留作退路（GPUI 仍是 pre-1.0；只有终端、经 SSH 的环境）。不再给它加新功能，只保证它和运行时对得上。
  - **10-07 放松**（用户：“saddle我基本不用了”“保底规矩放松吧，Saddle 不用再写影响了”）：Saddle 仍留作保底版、不加新功能，但改 ranch 时不再写对 Saddle 的影响、不再问 Saddle 跟不跟、不再写需求让 Saddle 适配，只写对 paddock 的影响（ranch DESIGN §2、AGENTS.md 同步改了，ranch `240b045`）。下面两条是 10-05 的原规矩，以这条为准。
  - Saddle 和 paddock 用的是 ranch 装好的同一份运行时。Saddle 改完之前（它默认用自己打包的 corral，插件也是），会有新旧两份 corral 同时操作同一批 agent（`~/.corral` 共用），这段时间兼容要双向：ranch 的 corral 开的 agent，Saddle 那份能看、能接入、能停，反过来也一样。
  - 改 ranch 时，任务文件写明对两个前端的影响：只改内部实现的，前端不用动；公开约定有兼容的新增，写说明交用户决定 Saddle 跟不跟；不兼容的先尽量改成兼容，做不到就先写好 Saddle 怎么适配，交用户/Saddle 主控，定好次序再合并 ranch。Saddle 的适配在 Saddle 自己的流程里做，paddock 主控不改 Saddle 代码。
  - 事先接受：Drover 迁走后 Saddle 没有任务界面；新插件、新功能只在 paddock 里有。
- **不改 Saddle**：不修改 Saddle 仓库。原先打算请 Saddle 新增的接口（§5 的缺口）改由 paddock 在自己的代码里解决；只有公开约定本身要变时，才写成需求交给用户/Saddle 主控。
- **Drover 并存**：Drover 每个用户只允许一个插件进程持有数据：在 paddock 迁入（上面第 8 步）之前，用户不使用它；迁入后由 paddock 持有数据。
- **插件**（已取消：用户 10-05 砍掉插件系统，Saddle 也删掉；下面留作记录）（Saddle `df1c727` 的插件系统设计）：
  - 插件是独立程序（目录里有 `plugin.toml` 和可执行文件），宿主启动它、按插件协议通信；插件自己用 ratatui 画字符画面，以结构化格子数据发给宿主显示。业务数据归插件自己管，宿主不碰。（以上是 Saddle 的做法；paddock 沿用进程和生命周期部分，界面部分另定，见下。）
  - 各插件的数据：Drover 有（`~/.drover/projects`、各项目的 `queue.md`、`tasks.state` 等），且每个用户的数据只允许一个 Drover 进程持有，第二个直接启动失败；Drover 记遥测要通过宿主调用 `saddle telemetry`，没有宿主路径时退回不记遥测、直接 `corral send`。Diff 读 git，dispatch 一问一答，都没有共享数据。
  - **paddock 的做法**（用户 10-05 定：要有插件系统；界面走“乙”；不依赖 ratatui）：
    - **照搬**：宿主底层（启动和管理插件进程、按协议通信、插件登记、资源安装、命令行入口，Saddle `src/plugins/` 中约 3500 行），不用 ratatui；协议包（`crates/plugin-protocol`，约 420 行）归 ranch（第 4 步）。paddock 用自己的插件登记（如 `~/.config/paddock/plugins.toml`），不读 Saddle 的。
    - **界面（乙）**：不再由插件画字符画面。插件只描述界面里有什么（列表、文字、按钮、表单等），paddock 用 GPUI 原生画，和 paddock 其余部分一个样子。这部分协议由 paddock 新定，先写设计给用户看。Saddle 现有插件的界面不能直接在 paddock 里显示，它们没有界面的命令照样可用。
    - **SDK**：不搬 Saddle 的 SDK（它带 ratatui）。paddock 提供自己的 SDK，只有协议和描述界面的类型，不带任何画图库。
    - Saddle 用 ratatui 画的插件显示层、插件启动器、设置里的 Plugins 页（约 2000 行）用 GPUI 重做。
  - **各插件**：Diff 不搬（用户 10-05），以后需要时在 paddock 里原生做（可能内置）；dispatch 按第 4 步，归 ranch，作为两个前端都能加载的插件；Drover 按第 8 步。
- **遥测**（Saddle `df1c727` 的 `docs/遥测使用.md`，用户 10-05 要求核查）：
  - 数据在 `~/.local/state/saddle/telemetry/`（SQLite `telemetry.sqlite3`，带格式版本号，现为 2；正文在 `blobs/`），默认关闭。写入方首次写入会把旧格式自动升级。
  - 使用者：`saddle telemetry` 命令、`saddle agent`、Drover（经宿主程序 `SADDLE_HOST_BIN` 调用前两者）、corral-dispatch 技能、Saddle TUI 的 Settings 总开关和遥测查看页。
  - 与 corral 同类：数据只有一份。搬迁（上面第 3 步）之前 paddock 不碰数据库，只调用已安装的 `saddle telemetry` 命令（JSON 输入输出）；搬迁时提供与 `saddle telemetry`、`saddle agent` 用法兼容的命令，否则技能和 Drover 的记录会失效。
- **许可**：Saddle 仓库目前没有许可证文件。代码属于用户本人，迁入没有问题；paddock 公开发布前，需要先为两边定好许可（§7）。

## 4. 依赖与工具链隔离

- 子进程描述符隔离（P5-126）：保证范围仅为命令的标准流管道和 PTY。paddock 自己的所有启动入口共用一把进程内锁，覆盖标准库创建输入/输出管道到 `spawn` 返回，以及 portable-pty 的 `openpty`、描述符复制到 `spawn_command` 返回；直接 `exec` 同样经过它。macOS 上管道和 PTY 创建与 close-on-exec 设置不是原子的，锁使别的 paddock 调用不能在这段空档启动并继承它们。启动返回即释放，读写、等待退出、超时和取消都在锁外，不把远程等待串到本机调用前面。paddock 自己的 ctl socket（`app/src/control.rs` 的建 socket、`bind`、`accept`）尚未经过此锁；GPUI 或其他库内部自行创建描述符/启动的进程也不经过此锁，均不在这个保证内。socket 隔离不在本次修复范围。
- 每个 Cargo 清单有自己的 `[workspace]` 和 `Cargo.lock`。
- 不再有 `saddle` 依赖（M0；锁文件因此少了 32 个包，其余版本未变）。`alacritty_terminal`、`portable-pty` 等库的版本由 paddock 自己决定，不再要求与 Saddle 一致；升级照常作为单独任务。`ratatui`、`crossterm` 已在 M1 去掉（锁文件又少了 68 个包），按键、鼠标、颜色改用 paddock 自己的类型。
- **不依赖 ratatui**（用户 10-05：“不能依赖ratatui”）：应用、插件 SDK 和仓库里维护的插件都不用 ratatui（也不用 crossterm）。别人写的插件程序在它自己的进程里用什么库，不算 paddock 的依赖。
- 编译目录：`$HOME/Developer/personal_projs/paddock-worktrees/.target/<子目录>`，不与 Saddle 共用；每个工作目录一个子目录（主仓库 `main`、任务 worktree 用分支名、审查用 `review`），避免并行 worktree 互相覆盖同名包的产物（用户 10-05 同意）。
- GPUI：`gpui-pre =0.3.8` / `gpui-pre-platform =0.3.8`（zed@279fe07 的第三方快照，发布者 huacnlee，Apache-2.0），特性 `font-kit`、`runtime_shaders`。所有 `gpui-pre-*` 一起精确固定、一起升级。
- `runtime_shaders`：本机 Xcode 27 缺 Metal 工具链组件；安装属于系统安装，未做，改为运行时编译着色器。代价实测（P5-62，10-09，M4 Max）：每开一个窗口编一次（主窗口、Settings、About 各一次）；同一份着色器第一次编约 130～180 ms，之后系统着色器缓存跨进程命中，约 1 ms，只有 GPUI 升级改了着色器、或系统清掉缓存后的第一次才付这笔。结论：不装工具链，`runtime_shaders` 保留。
- 工具链：本机默认 stable `rustc 1.96.0` 可以编过；暂未加 `rust-toolchain.toml`。写精确版本会让 rustup 另装一份同版本工具链，等 GPUI 要求更新的 Rust 时再与用户确定。

## 5. 原型结论（2026-10-05）

详见 `docs/原型实测记录.md`。

- **已验证**：
  - 合成样例渲染：中英混排、表情、表格与框线对齐、样式、颜色。
  - 窗口尺寸与 PTY 行列协商。
  - 交互 shell 启动与关闭。
  - 真实 Claude Code 接入：显示正确；关闭窗口后 agent 继续运行。
  - 大量输出不拖慢，约 100–120 帧/秒。
  - 用户实际体验：在 Claude Code 里中文输入和显示正常（10-05）。
- **原型发现的缺口**（原打算请 Saddle 新增接口；迁移后由 paddock 在自己的代码里解决，按需排期）：
  1. ~~没有“有新输出”的通知，原型每 8 ms 轮询~~：P5-143a 改成读线程有输出就唤醒窗格，其余按 100 ms 的低频节拍查。
  2. ~~网格读取与默认配色绑定 ratatui~~：paddock 只用自己的 `rows`、`palette`；M0 未迁 Saddle 的 ratatui 绘制部分。
  3. ~~输入编码函数参数是 crossterm/ratatui 类型~~：M1 已换成 paddock 自己的类型。
  4. `Session::spawn` 不能控制环境变量。用户体验时实际遇到：从 Claude Code 会话里启动原型，窗格中的 Claude Code 继承了 `CLAUDECODE`、`CLAUDE_CODE_CHILD_SESSION`、`CLAUDE_CODE_MESSAGING_*` 等变量，会话记录被关闭。T1 起 paddock 启动时按名单清理 17 个身份变量。
  5. ~~写入通道容量 64，可能在极大粘贴时返回 busy~~：P5-143a 改成不限量的队列，按顺序写完，不丢、不报 busy。
  6. ~~程序向终端查询颜色时，应答的是 xterm 默认值，不是 paddock 主题的调色板~~：P5-143a 改成答程序自己设的颜色，否则答当前主题的终端调色板。
  7. ~~输出里的网址、文件路径不能点~~：P5-143b 加了按住 ⌘ 悬停加下划线、⌘ 单击打开（`view/links.rs`、`view/press.rs`）。认 OSC 8 标的链接、`http(s)://` 网址、存在的文件路径（可带 `:行:列`，相对路径按窗格开时的目录，远程窗格不认路径）；查文件在不在、打开前的检查都在界面线程外。网址在右侧栏 Browser 打开；文件用 Settings 的 `open_files_with`（空就 macOS `open`，填了命令按空白拆开、接 `路径:行:列`）。默认 `open` 时拒绝应用和 bundle、脚本、安装包、`.fileloc` 等快捷方式、Finder alias、带执行权限的文件，免得借链接运行程序；`.url` 和 Finder 类型 `ilfi` 的无扩展名快捷方式没拦（用户 10-19 定不追）。不按 ⌘ 时点击、选择照旧；同一次 ⌘ 连击最多打开一次；打不开时在被点的窗格底部说原因。
  8. ~~光标不闪、移动瞬间跳过去、不用程序设的颜色~~：P5-143c1（`view/caret.rs`）。光标用程序 OSC 12 设的颜色画；默认闪（渐隐渐显，打字或移动后先常亮），程序用 `CSI 2/4/6 SP q` 要求不闪时不闪，`CSI ? 12 h/l` 不理（xterm terminfo 的 `cnorm` 会发）；移动时四角先后到位、带一点拖尾，跨 4 行以上、整屏重画、改大小、输入法组字、系统要求减少动态效果时直接到位。只有聚焦窗格会闪会滑；闪烁渐变约 30 帧/秒，其余时间不重画。Settings 的 `Blink cursor`、`Animate cursor movement` 可关。
  9. ~~回看历史时按行跳~~：P5-143c2（`view/glide.rs`）。触控板按像素跟手，惯性照 macOS 送来的事件走；鼠标滚轮每格 150ms 缓动滑过去（系统要求减少动态效果时直接到位）。整行仍由 alacritty 的 `display_offset` 管，不到一行的像素由 paddock 记着、画时整体下移并多画上面一行、裁到格子区域；鼠标定位、拖选、⌘ 链接、名字签、输入法候选框都跟着这个偏移。到顶到底停住，到底不留半行；打字、查找跳转回到整行。程序要了鼠标、全屏程序里照旧按行。Settings 的 `Smooth scrolling` 可关。拖到窗格外不自动滚（原来就没有）。
- **GPUI 方面的发现**：
  - 单独排版的宽字符上自带删除线不显示，原型自己画。
  - 窗口被完全遮挡时暂停绘制。

## 6. 路线

- **已定**：所有界面用 GPUI 重做（§2）。先做迁移（§10），再逐步补界面。
- **建议的顺序（未批准）**：
  1. 迁移：去掉 `saddle` 依赖，行为不变（M0，已完成）；再去掉 `ratatui`、`crossterm`（M1，已完成）。
  2. 第二阶段（已定，见 §11）：Agents 面板按 Saddle 做全、标签页和分屏、宠物、菜单栏和 `.app` 打包；外观不比 Saddle 差。
  3. 第三阶段：插件（先 Drover）、Attention、新建 agent、Settings 页、历史搜索、布局保存等。
  4. 全局只能一份的运行时移到独立仓库 ranch，并做插件系统（已定，§3“步骤”）：corral → 遥测的存储与命令 → 插件协议与 dispatch（进 ranch）、paddock 的插件宿主底层 → 切换到 paddock（Saddle 留作保底版）→ `paddock ctl` → 遥测查看页 → 插件界面 → Drover；单独分发的打包（签名公证等）见 §7。
- ~~**插件界面已定走“乙”**~~：插件系统已取消（用户 10-05）。

## 7. 待定问题

1. ~~原型体验是否达到要求~~：已通过（10-05）；第一阶段已完成，之后的阶段范围待定（§6）。
2. 生产用 GPUI 依赖渠道：固定官方仓库提交，还是继续 `gpui-pre` 快照。
3. pre-1.0 的 GPUI 是否符合“只用成熟、活跃维护的库”；是否接受工具链跟随最新稳定版 Rust。
4. ~~迁移路线~~：已定为全部用 GPUI 重做（10-05）。仍待定：是否引入 gpui-component；首期是否只做 macOS。
   - 组件库（用户 10-07 看到 Ely，问是否用；主控评估后用户：“记一笔吧”）：**暂不引入**。看过两家：Longbridge 的 gpui-component；Ely（github.com/ZacharyZhang-NY/Ely-GPUI-Components，MIT，2026-09-30 建，0.1.1、未发 crates.io，依赖 Zed 提交 `1a28cff` 的 GPUI）。原因：一个程序里只能有一份 GPUI，用它就得把 paddock 从固定的 `gpui-pre =0.3.8`（Zed `279fe07`）整体换到它的版本；Ely 刚一周、接口还在大改；依赖重且与现有做法重叠（`wry` 对 `WKWebView`、老 `objc` 对 `objc2`）；paddock 需要的组件已自己写好、按设计稿调过。可以参考它的代码（MIT，借用要注明出处），以后它稳定（发到 crates.io、接口不再大改）且 paddock 正好要升级 GPUI 时再评估。
5. ~~插件界面~~：插件系统已取消（用户 10-05）。
6. ~~paddock 与 Saddle TUI 同时运行时 Drover 的持有权~~：已定由 paddock 持有（§3 第 8 步，全部切换后）。布局文件各用各的（§12 P3-9）。
7. 许可（paddock 和 Saddle 都还没有）、应用名与标识、签名公证，以及何时建远程仓库。Clawd 是 Claude Code 的吉祥物形象：用户 10-05 选定公开仓库照原样带着它（“照原样公开”）；猫和卡皮巴拉是 Saddle 原创。远程仓库已建（10-05，`github.com/firegnu/paddock`，public）；不加许可证（用户 10-05：“不加许可证。”），即保留所有权利。
8. paddock 的任务是否纳入 Saddle 的 Tasks（Drover）管理。
9. ~~corral 切换的具体做法~~：已定（用户 10-05）：只改 `~/.local/bin/corral` 的指向，已在运行的 agent 不做 `corral upgrade`，继续由启动它的那份管理；用户在场时做（§3 第 2 步）。切换后 Saddle 完成剥离并部署，用户要求再升级现有会话：先用测试 agent 演练，`saddle/main`、`paddock/main` 已用 `corral upgrade` 接到 ranch 的 corral（10-05）。
10. ~~`saddle ctl` 是否迁移~~：要迁（用户 10-05），做成 `paddock ctl`，排在切换之后第一件（§3 第 5 步）；用户的工作方式在切换时用不到它。
11. ~~ranch 的远程仓库和许可~~：GitHub 公开仓库，不加许可证（用户 10-05）。

## 8. 主题

用户 10-05 定下（原话和选项见 `docs/背景与决策记录.md` §6）：

- **预置主题沿用 Saddle 的 Dune、Tide、Lagoon**。原先从 Saddle 公开接口读取界面色；用户 10-05 定为与 Saddle 分离，随迁移（§10）把 Saddle `df1c727` 中这三套的色值复制进 paddock，注明来源，此后独立维护，不再自动跟随 Saddle 的主题改动。
- **每套主题自带终端调色板**：16 个基本色，以及终端默认字色、底色、光标、选区。Saddle 的这些颜色由外层终端决定，paddock 没有外层终端，所以要自己定。Saddle 主题里的 `Reset`/默认值也要在 paddock 里换成具体颜色。
- **配置**：paddock 自己的配置文件，写法照 Saddle：`theme = "…"` 选预置主题，`[colors]` 覆盖单个颜色，最终颜色＝预置＋覆盖。不读写 Saddle 的配置文件。
- **第一阶段**只用配置文件，改完重启生效；不做设置页。
- **调色板**（用户 10-05 看截图后批准）：Dune 取 Gruvbox dark，Tide 取 Nord，Lagoon 取 Everforest dark（均 MIT，出处写在 `app/src/theme.rs`）；除 0 号外 15 色在底色上对比度 ≥3:1（有测试）。终端配色的 `[colors]` 键为 `terminal_*`，见 `app/README.md`。
- **terminal 主题**：不提供，写了报错。
- **字体**（T4）：`font`、`font_fallbacks`、`font_size`、`line_height` 写在同一配置文件；命令行参数优先。

## 9. 第一阶段（已完成）

用户 10-05 批准（原话见 `docs/背景与决策记录.md` §6）：

- 一个窗口：左侧 Agents 列表，右侧一个终端窗格。
- 点哪个 agent 就接入哪个（`corral attach`），也能开普通 shell。
- §8 的主题系统。
- 不做：分屏、标签、插件页面、Drover、布局保存、设置页。

第一批任务的划分（用户 10-05 同意）：

- 代码位置：原型提升为 `app/`，不另起新代码。原型 README 改存为 `docs/原型实测记录.md`。
- 侧栏：每个 agent 一行，显示状态色点、名字、状态（精简版）。以后逐步加强度、会话标题、分支和改动数，每样单独做；所以每一行做成独立组件，侧栏宽度可在配置中设置。（第二阶段改为直接按 Saddle 做全，见 §11。）
- 任务：T1 应用骨架、T2 主题系统、T3 Agents 侧栏、T4 字体配置，均已合并。任务文件见 `docs/任务/P1-T*.md`。

## 10. 迁移：去掉 `saddle` 依赖

目标：paddock 不再依赖 Saddle 的库，行为不变。

- **迁入范围**：paddock 现在用到的 Saddle 模块（Saddle `df1c727`，约 2200 行）：

  | Saddle 文件 | paddock 用它做什么 |
  | --- | --- |
  | `pty.rs`、`terminal.rs` | PTY 会话、alacritty 解析与终端查询应答 |
  | `viewer.rs` | shell 与 `corral attach` 的生命周期 |
  | `input.rs` | 按键、鼠标、粘贴编码 |
  | `corral.rs`、`agents.rs` | 取 agent 列表，排序、分组、判断状态 |
  | `theme.rs` | Dune、Tide、Lagoon 的界面色和颜色写法解析 |

  这些文件还引用了少量 Saddle 内部代码（`command::run`、`history::History`、`git` 的摘要类型、`layout_state::Content`）。只迁 paddock 实际走到的部分；只服务 TUI 的部分（如 `Screen::render` 写 ratatui 缓冲区、历史模式）不迁。
- **原则**：
- **界面文字用英文**（用户 10-06：“你都给我改成中文了。”）：样稿和讨论用中文，只定布局和样式；界面上的文字（状态、说明、按钮、详情）一律英文，和原有界面一致。
  - 迁移本身不改行为，现有测试照样通过；Saddle 里对应模块的测试一并迁入。
  - 每个迁入文件开头注明来源文件和提交号。
  - 分两步（用户 10-05 定）：第一步只迁移，`ratatui`、`crossterm` 类型照原样保留；第二步单独任务，换成 paddock 自己的类型，去掉这两个依赖。
- **之后**：AGENTS.md 中“只通过 git 依赖按固定提交号引用 Saddle”“升级 Saddle 引用”“与 Saddle 交换类型的库同版本”等规矩已在 M0 改写为 §3 的关系。
- **M0 结果**（10-05）：迁入 `pty`、`terminal`、`viewer`、`input`、`corral`（含 `command::run`）、`agents`、`preset`（原 `theme`）；Saddle 对应测试迁入 `app/tests/`，原 Python 假程序改为 shell 脚本。`agents::Panel` 中只服务 TUI 键盘操作的字段和方法暂时保留（`absorb` 依赖它们、迁入的测试覆盖它们），留待界面重做时再清理。
- **M1 结果**（10-05）：`input.rs` 定义 paddock 自己的按键、修饰键、鼠标事件和区域类型，`preset.rs` 定义自己的 `Color`，取值与原类型一致；删去 `ratatui`、`crossterm`，锁文件少了 68 个包，无新增。编码测试只改输入的构造写法，期望字节未改。

## 11. 第二阶段（已完成，10-05）

用户 10-05 定下（原话见 `docs/背景与决策记录.md` §6d）：

- **外观不比 Saddle 差**：以用户日常 Saddle 截图（10-05，未入库）和 Saddle `df1c727` 的实际实现为准，规格参考 Saddle `docs/设计稿/agents-panel-3a`。界面文字沿用 Saddle 的英文标签。
- **范围与顺序**（每件先写任务文件、做出截图给用户看，认可后合并）：
  1. P2-1 Agents 面板按 Saddle 做全：头部计数、分组标题、每个 agent 的多行信息（状态点与动画、哪家、强度格、状态、时间、会话标题、当前活动、git 分支与改动、目录、实例号与接入数与来源）、选中样式、折叠与排序。需迁入 Saddle 的 git 摘要代码，做法同 §10。底栏这次只做显示、折叠、排序；New、Stop 属于操作 agent，留到第三阶段。 **已完成（10-05，用户认可）**：原生卡片，信息与 Saddle 一致；不放 TUI 的 `[Attached]` 焦点提示；强度用三格信号图标；侧栏默认宽度改为 380 pt。用户补充的要求：“不一定复刻，但是信息不能少，而且我觉得可以做的更加漂亮”。
  2. P2-2 标签页与分屏：外观照 Saddle 的圆角标签和窗格边框（标题、边框上的按钮）；切走时 shell 不再结束。 **已完成（10-05，用户认可）**：按钮放在窗格标题栏右侧，弹框居中；活动窗格是运行中的 shell 时，侧栏点 agent 新开标签页；未做拖动调整大小。
  3. P2-3 宠物：Clawd、猫、卡皮巴拉，在标签栏右侧空地巡游；迁入 Saddle 的宠物逻辑和图片素材，用 GPUI 直接画像素图。配置照 Saddle 的 `mascot_enabled`、`mascot`；不要 Saddle 的“显示方式”（方块/图片）选项。用户 10-05 补充：只用图片版，不要方块字符版（“如果支持图片的话，就不需要再有兼容像素的画法了”）。 **已完成（10-05，用户认可）**：像素整 2 倍绘制，标签条加高到 48 pt。
  4. P2-4 菜单栏与 `.app` 打包。用户 10-05 选定：快捷键照 macOS 常见约定（⌘T、⌘N、⌘D、⇧⌘D、⌘W、⇧⌘W、⇧⌘[ ]、⌘1–9）；图标用猫的像素图；打好的 app 放 `~/Applications`；不签名、不公证（10-06 改为本机签名，见 §13 P5-23）。 **已完成（10-05，用户同意合并并安装）**：已装到 `~/Applications/paddock.app`；从桌面启动时向登录 shell 取 `PATH`，新 shell 开在主目录。
     - P5-180（10-24）：桌面／登录时自动打开，仍最多等登录 shell 3 秒再开界面；未取到就后台继续等同一次调用，总限时 60 秒。成功后在锁内替换子进程共用的 PATH，新终端（含 Agent shell）、命令调用和程序查找采用新值，已开的终端不变，不改多线程进程的环境变量。非零退出、无标记、空 PATH 或最终超时都算失败。侧栏沿用错误提示的位置和样式，说明等待中／失败时新终端和命令暂用启动时的精简 PATH、如何处理；恢复后提示消失。Diagnostics 的 PATH 状态随结果更新。从终端启动和 Agent shell 替身的独立进程仍用调用方环境。

## 12. 第三阶段（这一批已完成，10-05，待用户体验）

用户 10-05 定下（原话见 `docs/背景与决策记录.md` §6e、§6f、§6g）：继续把 Saddle 的组件搬过来；不涉及 corral 运行时、遥测、Drover 这类共享运行时绑定的，一次做完，不必每件等用户回复。

### 窗口与对话框按 macOS 做

用户 10-05：不必复刻 TUI 的 Esc 关闭，GPUI 有窗口。TUI 只有一块屏幕，设置页、表单只能盖在上面、按 Esc 退出；paddock 改用 macOS 的做法：

- **独立窗口**：设置、新建 agent、About 各是一个单独的窗口，用红点或 ⌘W 关闭；已开着时再次打开就提到最前。
- **系统提示框**：需要确认的事（停止 agent、关闭运行中的 shell、关掉有未保存改动的设置窗口）用系统原生提示框（GPUI `window.prompt`），不自己画弹层。
- **系统选文件夹对话框**：选目录时用（GPUI `prompt_for_paths`）。
- **仍可按 Esc 收起的**：性质上是菜单或浮动面板的东西——新标签、分屏时弹出的选择，Attention 列表，跳转搜索，终端里的查找栏。点外面同样收起。

### 范围与顺序

每件照例写任务文件、单独分支、自查后合并；用户 10-05 改为不逐件等回复，全部做完后一并汇报截图，并重新安装 `~/Applications/paddock.app`。

1. **P3-1 Settings** **已完成（10-05，用户认可）**：配置新增 `refresh_ms`、`corral`。
2. **P3-2 设置与 About 改为独立窗口**：**已完成（10-05）**。⌘, 打开设置窗口。保留草稿和 Save（用户 10-05 选定）：有未保存的改动时关窗，弹系统提示框 Save / Don't Save / Cancel；Save 失败（写错的值、文件被外部改过）时窗口不关，留在原处显示原因。退出程序时同样先问。About 改为小窗口。
3. **P3-3 关闭运行中的 shell 先确认**（Saddle 有，paddock 还没有）：**已完成（10-05）**。关窗格、关标签页、关主窗口、退出时，若会结束运行中的 shell，弹系统提示框列出这些 shell，Cancel 什么都不关；agent 窗格只是断开，不问。
4. **P3-4 新建、停止 agent**：**已完成（10-05）**；前缀默认取项目目录名。只调用公开的 `corral start`、`corral stop`（用户 10-05 同意算在这一批）。
   - 新建窗口照 Saddle 的信息：项目目录（从现有 agent 的工作目录里选，或用系统选文件夹对话框）、名字（自动建议，可改）、Claude 或 Codex、第一条消息（可选）、在哪里打开（当前窗格、新标签页、四个分屏方向）；Advanced 里是完整命令和将要执行的调用预览。失败时窗口不关、填的内容保留。
   - 停止：选中 agent 后菜单或侧栏按钮，系统提示框确认后调用 `corral stop`。
   - 开发测试只用假 corral；实测只开 `paddock/test-*`，用完停掉。
5. **P3-5 Attention**：**已完成（10-05）**；顺带修正了排第一的 agent 的新回复会被误清。等待中、出错的 agent 和有新回复（未看过的一轮结束）的 agent 列成一张清单；侧栏头部显示数量，点开是浮动列表，点一行就打开该 agent，不替它回答（P5-87 改成收件箱：点一行是选中，在弹层里读它最后一条回复、就地回一句，送的是用户自己打的字，paddock 仍然不替它回答，见 §13 P5-87）。插件来源已取消（用户 10-05 砍掉插件系统）。Saddle 的 Attention 同样只留 agent 一类；Saddle 原有的系统通知只属于 Drover（任务等待放行），随 Drover 删掉，agent 本来就没有系统通知。
6. **P3-6 跳转搜索**：**已完成（10-05）**，⌘P。按项目或名字过滤 agent，回车打开（已在某个窗格里就跳过去）；也能搜到设置的各页。浮动面板。
7. **P3-7 终端里查找**：**已完成（10-05）**。⌘F 在当前窗格顶部打开查找栏，在回看历史里搜索，⌘G / ⇧⌘G 下一处、上一处；照 Saddle 的历史查找逻辑迁入。
8. **P3-8 窗格放大**：**已完成（10-05）**，⇧⌘↩。有多个窗格时把当前窗格临时铺满终端区，再按一次还原（Saddle 的 Zoom / Restore）。
9. **P3-9 布局保存与恢复**：**已完成（10-05）**；带 `--attach` 或 `-- 程序` 启动时不恢复也不覆盖存档。退出时把标签页、分屏和每个窗格的内容（shell 及其目录、agent 名字）存进 paddock 自己的状态文件，下次启动恢复；shell 在原目录重新开，agent 重新接入，已不存在的 agent 显示说明。不读写 Saddle 的布局文件。P5-262 起恢复后先显示总览页，布局在后面。
10. **P3-10 Diagnostics**（用户 10-05 加入）：**已完成（10-05）**。设置窗口里的只读一页，显示 paddock 用的命令（corral、git、登录 shell）及其解析到的路径，最近一次读 agent 列表、读配置、保存和恢复布局的结果；打开该页或点 Refresh 时检查，只在内存里保留最近一次结果。

菜单新增 **Agent**：New Agent…（⇧⌘N）、Stop Agent…、Go to Agent…（⌘P）、Attention…（⇧⌘A）。Edit 加 Find…（⌘F）、Find Next（⌘G）、Find Previous（⇧⌘G）。View 加 Zoom Pane（⇧⌘↩）。快捷键都照 macOS 常见约定，和终端里程序常用的 Ctrl 键不冲突。

### 这一批不做

- 遥测、插件系统、dispatch、Drover（Tasks）：按 §3“步骤”做。
- Saddle 的 `saddle ctl` 控制接口（agent 用它开窗格）：做成 `paddock ctl`，按 §3“步骤”第 5 步做。
- Saddle 设置里的 Plugins 页（等插件宿主）、Updates 页（Saddle 的检查的是 Saddle 和 corral 的安装记录；paddock 自己的更新检查以后另定）。

## 13. 界面改版（10-06）

- **把终端颜色告诉 corral（P5-181）**（用户 10-24 转来 ranch R50 的需求，评估后定：“加第4条，现在就做，派出去吧”）：启动和 Settings 改变终端前景／背景时，调用公开命令 `corral terminal-colors --fg '#rrggbb' --bg '#rrggbb'`。取 `Theme::own_terminal()` 的原色，写成小写；所有窗口共用去重状态，只在成功送出且颜色没变时不再调，后台按顺序执行，每次最多 5 秒。失败（旧版 usage、找不到命令、超时等）不弹错、不阻塞操作，下次同步同色仍重试，Diagnostics 显示最近送出的颜色和结果。P5-180 的登录 shell PATH 变为 Ready 时，用当前主题再同步；排在进行中的调用后，根据它的成功结果去重，避免开机时 PATH 未就绪导致颜色一直未送出。远端开 agent 时，用连接时找到的 corral，在同一条 SSH 命令里先设颜色，丢弃该段输出、忽略失败，再执行原来的 start，回答照旧解析。Settings 主题处说明已运行的 agent 保留启动时的颜色，重开才跟随新主题。当前没有跟随系统深浅功能，本轮不加；以后在同一处同步。只影响下一次启动的 agent，不重开现有 agent；不改 ranch。

- **同仓库 agent 分组（P5-80，改名字前缀分组）**（用户 10-10：“jbfine的两个codex，codex-1委派任务的时候倒是成功了，但是没有在一个jb-finetune下。”；选择按仓库分组：“P5-80按甲来，写任务文件吧”；确认四项细节：“P5-80那四条都按你的来，派出去吧”）：按 `corral ls` 给的启动目录所属的主工作区分组，组名取主工作区目录名；worktree 和子目录归到同一个主仓库。不在 Git 仓库、目录不存在、Git 读不到或尚未读到时退回名字前缀，无前缀的照旧；组名相同就合并。归属随现有 Git 摘要在后台读取，不新增轮询、不在 UI 线程跑 git，不跟随 agent 后续 `cd`。临时 Git 仓库也用其目录名分组。P5-89 没改这条分组规则：组还是这么分，只是组能收起，组上面多了一层 workspace（见下面 P5-89）。
  - 左侧栏分组、排序、上下键顺序、窄条悬停分组名，以及 Attention、新标签／分屏弹层、命令面板的项目名共用该组名。⌘P 按项目认组名，按名字仍认 agent 全名。组头样式、按组名排序及组内排序规则不变。
  - agent 本名不变，卡片仍取第一个 `/` 后的短名，仅同组短名重名的卡片带各自前缀。头像字母、标签／窗格／Changes 标题的 `agent_name` 规则、新建前缀、Kanban 对应关系、Activity 仓库列表和 ctl 输出不变。
  - 主控审查补充：⌘P agent 行的 detail 只在组名非空且不同于名字的第一个 `/` 前缀时写组名；相同或没有额外组名信息时保留原来的状态与目录，避免重复。按组名和全名搜索均保留。

- **Agent shell（P5-61，用户 10-09 定）**：新建标签／分屏面板新增 Agent shell，仍是可正常使用的真 shell，敲 `claude`、`codex`、`pi`、`omp`、`amp`（P5-98 加）、`agy`（P5-88 加）、`kimi`（P5-179 加）、`canter`（P5-195 加）默认经 corral 托管；原 New Agent 浮层和普通 Shell 不变。只支持 zsh／bash，其他 shell 的入口禁用并说明。zsh 用私有 ZDOTDIR 的 `.zshenv` 恢复原 ZDOTDIR、读取用户 `.zshenv`，precmd／preexec 把替身目录放到 PATH 首位；bash 用私有 rcfile 读取 `.bashrc` 后经 PROMPT_COMMAND 保持替身优先。不写用户配置，私有目录 0700，每次启动重写脚本和程序符号链接。
  - 四个用户决定：启动后换成普通 agent 窗格（结束原 shell，不适用 P5-66 确认）；名字全自动（git 顶层目录名或当前目录名作前缀，`<前缀>/<种类>` 加 `--unique`）；一次性用法放行；传 shell 整个环境。corral 不继承调用方环境，须用 `--env` 显式传递，排除 CORRAL／PADDOCK／SADDLE 身份及终端、shell 临时变量，并从 PATH 去掉替身目录；环境值不进入日志，过长明确报错。非终端调用、打印／帮助／版本参数及已知管理子命令直接 exec 真程序，避免意外托管。真程序从去掉替身目录的 PATH 找到，传绝对路径，原参数不变。
  - `ctl agent-shell NAME` 只接受调用者自己的、仍活着的 Agent shell 窗格，按既有 PADDOCK_INSTANCE／PADDOCK_PANE 身份核对，并核对公开 `corral ls` 名单；不能指定别的窗格。换成 agent 后沿用普通接入与 P5-47 生命周期。ctl 不通时替身说明后前台 `corral attach`，采用它的退出码；start 失败保留 shell 并显示错误。
  - 普通 Shell 也注入（P5-149，10-24）：普通 Shell 是 zsh／bash 时，同样用私有 ZDOTDIR 的 `.zshenv`（恢复原 ZDOTDIR、读用户的 `.zshenv`）或私有 rcfile（读 `~/.bashrc`），但只发命令标记，不放替身目录；Agent shell 的两个脚本末尾也加同一段标记，替身优先等行为不变。上面“普通 Shell 不变”指 P5-61 当时。见「终端按命令分段（P5-149）」。

用户 10-06：“整体的界面你觉得还有没有可以调整的地方，已经用了gpui了，没必要在固定到tui上一些没法表现的地方了。我的要求就是优雅。还是优雅。”看过网页样稿（`docs/设计稿/P5-界面改版/`）后：“方向没问题，按区域拆活派出去吧，活一定要细，要优雅。你的方案没问题”。

- **原则**：层次靠字号、字重、颜色深浅，不靠边框和分隔线；只显示有用的信息，内部字段放进展开详情；控件平时安静（图标、悬停才出现）；一套字号阶梯、间距、圆角；取色只用主题，动效克制。
- **P5-1 侧栏**：卡片两行比例字体（状态圆点、名字、种类、时长；第二行目录和分支或状态说明），实例号、接入数、上次输入来源等放进展开详情；分组头小号大写字、不画横线；头部 Attention 铃铛一直在（有事时带数字、按紧急程度变色；用户 10-06 发现只在有事时显示就没了入口，P5-7 改）；没有 agent 时的空状态；工作中的圆点轻微呼吸。
- **P5-2 窗口与窗格**：去掉系统标题栏，标签放进标题栏和红绿灯同一行；标签的关闭悬停才出现、加号在末尾、去掉左右箭头；单窗格不显示窗格标题和边框（P5-59 改：每个窗格都有标题行）；分屏时每个窗格一条细标题，按钮换成小图标；当前窗格靠压暗其他窗格区分，不用粗边框。
- 这一轮不做：设置窗口的美化（排在最后）、更多动效。
- **P5-3 Command palette**（用户 10-06，排在 P5-1、P5-2 之后）：“之前的search功能没了。我记得之前saddle有两个search的。我觉得应该有一个类似command palette（zed那种）可以兼具这两个功能。这个也要做。你可以排在这轮之后。”现状：两个搜索都在，只是没有看得见的入口——Go to Agent（⌘P，找 agent 和设置页，对应 Saddle `src/search.rs`）和终端查找（⌘F，对应 Saddle 历史搜索）。做之前先出样稿给用户看；待定：打开的快捷键（⌘⇧P、⌘K，是否取代 ⌘P）、终端文字搜索只搜当前窗格还是跨窗格、要不要有看得见的入口。用户看过两个现有入口后：“我看到这两个入口了，ui我还是认可的。就是没找到入口。ui能调整的更加精细些最好。”——在现有样子的基础上合并、加看得见的入口、按 §13 的视觉规则做得更精细，不推倒重来。看过样稿：“我觉得设计是可以的。但是要有入口。”主控定下待定三项（10-06）：⌘P 什么都找、⌘⇧P 直接进命令模式、标题栏右端常驻 Search 入口；⌘F 查找栏保留；“/” 只搜当前窗口打开着的窗格。已做（P5-3）。
- **P5-4 弹出界面重新设计**（用户 10-06，排在 P5-3 之后）：“后面再拍一个任务，就是主窗体点击某些按钮弹出的界面，我觉得这些界面也要重新设计，你要统计一下。然后也要细调并作的优雅精细。”盘点（10-06）：窗口内浮层——新标签选择框（`+`、⌘T，`window.rs` `dialog` 的 `Popup::NewTab`）、分屏选择框（`Split ▾`、⌘D，`Popup::Split`）、Attention 列表（`attention_panel`）、Go to Agent 和终端查找（归 P5-3）、侧栏悬停说明（P5-1 在改）；独立小窗口——New Agent（⌘⇧N）、设置（⌘,，原排在最后，并进本件）、About；系统对话框——关闭运行中 shell 的确认、停止 agent 的确认、设置未保存的提示、选文件夹。范围建议：新标签选择框、分屏选择框、Attention 列表、New Agent、设置、About；系统对话框建议保留原生、只改文字（待用户定）。先出样稿，再拆细活。另并入：标签 × 的悬停淡入、分屏菜单贴着按钮弹出（P5-2 留下，用户 10-06 同意）。
- **用户 10-06 追记的四件**（原话：“agents区域最下面的几个按钮，我觉得可以合成一个稍微大点的。然后点击后出来一个展开的菜单列表，就是现在的这几个（settings按钮也加进来）”；“左侧和右侧现在没有分割线，感觉孤零零的，可以加一个单色的分割线，如果能把左侧做成可以收到左侧的更好。收回去的时候，可以只显示最简单的信息（收回的宽度你自己定）”；“每一个agents名字后面的agent的类型（claude，codex，pi，omp等等）最好能加上官方的logo，紧跟在agent的名字后面”；“再做一个右边的侧边栏，这个侧边栏弹出后是一个类似tab的页面，类似一个tab是浏览器，一个tab是具体的diff显示等等，你要设计一下”）：
  - **P5-10 侧栏底部合成一个按钮**：底部五个图标合成一个稍大的按钮，点开是菜单列表（排序、折叠、新建 agent、新建 shell、停止，加 Settings）。和 P5-4 的弹出界面同一套样式。
  - **P5-11 分割线与可收起的侧栏**：侧栏和右边之间加一条单色分割线；侧栏可以收到左边，收起时只显示最简单的信息（宽度主控定）。
  - **P5-12 agent 种类的官方 logo**：名字后面紧跟种类的官方 logo（claude、codex、pi、omp 等）。要先定 logo 的来源和使用条件（仓库是公开的）。用户 10-06：“最好有一个大小合适的官方logo”——先调研各家品牌指南、官方图形来源和使用条件，结论给用户看后再做。调研结论见 `docs/调研/P5-12-agent种类logo.md`。用户 10-06 定：pi、omp 用官方小标（许可明确）；Claude Code 和 Codex 不放官方 logo（公开仓库，条款要求事先许可、不许改色），“你来画一个接近的，这样也不涉及到侵权的问题”。主控定：这两个画原创图形，只借颜色和意思，形状不照抄官方标志；用户说现在自己用，分发时会处理这些图标。
  - **P5-13 右侧边栏**：弹出后是带标签的页面（如一个是浏览器、一个是 diff 显示），要先设计；浏览器要嵌入网页视图，GPUI 本身没有，要先调研可行性。用户 10-06 同意分两步：先调研浏览器嵌入的可行性（派发）并出侧边栏样稿；diff 标签页可以先做。次序：P5-4、P5-10、P5-11 一起出样稿。
  - **P5-13 样稿定下的（用户 10-06 看过 `docs/设计稿/P5-右侧边栏/`，“认可”）**：标题栏右端 分屏 · Search · 右侧栏开关；分屏图标重画成两半加 `+`，右侧栏图标和左侧栏收起图标左右镜像，避免把分屏图标看成右侧栏（用户担心的）；⌥⌘B 开关；打开时从右边推出、挤窄终端，1pt 分割线可拖宽；顶部 Changes、Browser 两个标签，右上角加宽和关闭；收起时整个藏起来；开关、宽度、当前标签随布局保存。用户 10-06：“diff和浏览器这一轮先不做，先把你的设计做出来，diff和browser留在后面”——这一轮只做外壳（P5-13a），两个标签先放占位。
  - **P5-13b Changes 标签（diff）**（用户 10-06：“kanban往后放一点。先把diff做了”；主控复述“实时显示所选 agent 所在目录的 git 变化”，用户问“对吧”，主控答对并列了五条细节；用户：“怎么显示，我认为这是一个非常成熟的方案……要做的优雅”）。主控对照 Codex review pane、Claude Code 桌面版 diff view、Zed Project Diff、Conductor、GitHub 的通行做法提了方案，用户：“可以，两个依赖都加，先只做看，出样稿吧”。已定：
    - 加依赖 `syntect`（语法高亮）和 `similar`（行内改词），用户 10-06 同意；git 仍走本机 `git` 命令，不加 git 库。
    - 第一步只做“看”：不做行上评论发给 agent、暂存、撤销、提交（第二步，另议）。
    - 先出样稿再写任务文件。样稿在 claude.ai 私有画布「P5-13b Changes 标签」，用户看过之前不派活。
    - 主控建议、未经用户逐条确认（样稿按此画）：跟随焦点窗格，普通 shell 窗格也显示（不在仓库里给空状态）；右侧栏开着且停在 Changes 时每一两秒刷新一次，收起不刷新；范围 Uncommitted（已暂存、未暂存、未跟踪，对 HEAD）和 Branch vs main 两种，默认 Uncommitted；窄面板 unified，加宽后可切 split。
- **P5-4、P5-10、P5-11 样稿定下的（用户 10-06 看过 `docs/设计稿/P5-弹出界面/`，“开工吧”）**：
  - 系统对话框（关闭运行中 shell、停止 agent、设置未保存、选文件夹）保留原生，只改文字（用户：“同意”）。
  - 分屏框改成一步：方向（四个小图块，默认 Right）和要打开的内容在同一个弹出框里选（用户：“可以”）。
  - 侧栏底部合成的按钮只放图标，不写字，旁边不写当前排序（用户：“只放图标”）。菜单向上弹出：New Agent…、New Shell、Sort（Status / Name）、Fold、Stop <选中的 agent>…、Settings…。
  - 设置窗口新加的两处英文保留：Fallback fonts 下的说明 “For characters the font lacks, in order”，Mascot 一项写成 “Show the mascot”（用户：“留”）。
  - 收起侧栏要快捷键，用 ⌘B（用户：“要”）。
  - 标题栏右侧、Search 左边常驻一个分屏图标（用户 10-06：“就是说上一次做的那个split对话框界面上没有入口”，“标题栏放一个常驻的分屏图标”）：单窗格不显示窗格标题，原来分屏按钮跟着没了。P5-14 做。
  - 主控定：收起后的窄条 52pt（首字母方块＋状态点，项目间短线隔开，悬停显示名字、种类、状态、分支）；分割线 1pt 单色，可拖动改宽度。
- **P5-16 侧栏头部上移、标题栏分割线**（用户 10-06：“左侧agents区域最上面 Agents 1 铃铛 左侧sidebar图标 这一行能够移到最上面和右边的标签保持对齐，这样的话，整个左侧就都是agents了”；“右侧宠物下方没有个分割线感觉像是在悬崖跳舞”）。样稿 `docs/设计稿/P5-16-标题栏/`，用户看过：“都按你推荐的来，开工吧”。定下的：
  - 侧栏展开时，头部那一行搬进标题栏、红绿灯右边，次序是 收起图标 · Agents 和数量 ……（空白）…… 铃铛；收起图标紧跟红绿灯，展开、收起时位置不动。侧栏下面从第一张卡片开始。竖分隔线从窗口顶一直通到底，左边成一整列。
  - 收起成窄条时：展开图标留在标题栏红绿灯后面同一位置；窄条顶上不再放展开图标，只剩铃铛。
  - 分割线：标题栏和终端之间 1pt，颜色同竖分隔线；侧栏展开时从竖分隔线画到窗口右边（右侧栏打开时也画过去），侧栏一侧不画；收起成窄条时横贯整个窗口。宠物站在线上；宠物关掉时线照样保留。
  - 侧栏窄到放不下这一行时，铃铛先收成小图标、数字放角上（和窄条里一样）；再放不下（界面字号大时），侧栏最小宽度跟着加大。
  - 全屏没有红绿灯时，这一行从左边 12pt 开始。
- **P5-17 窗格卡片风格**（用户 10-06 给了一张别的终端的截图：“像这种风格，你推荐吗？”）。主控建议部分借鉴，出样稿 `docs/设计稿/P5-17-卡片/`；用户问“卡片风会不会更加优雅”，主控答分屏时明显更好、单窗格也用卡片以免切换时跳动；用户：“我觉得要做就按照你前面的建议做”。定下的：
  - 窗格区（终端和右侧栏）放在外框上，每个窗格一张圆角卡片：圆角 10pt，卡片之间、卡片和窗口右边、底边都留 8pt；侧栏展开时卡片左边直接接侧栏（侧栏自带内边距），收起成窄条时左边也留 8pt。卡片底色取终端背景，外框取侧栏底色，卡片加一圈很淡的亮边；卡片里留内边距，终端内容不画到圆角上（GPUI 只能矩形裁剪）。（P5-59 改：窗格的圆角、亮边和外框底色见 P5-59；右侧栏卡片照旧。P5-59b 改：侧栏展开时左边也留 8pt 深色缝，侧栏的拖动把手在缝正中；用户 10-09：“agent区域和左侧的sidebar之间还是严密接缝的”。）
  - 去掉 P5-16 的横线和竖分隔线（含标题栏里那段）：卡片上沿就是宠物站的地面。拖宽侧栏、右侧栏的把手放在卡片之间的缝里，悬停照旧亮。
  - 单窗格也是卡片，照旧不显示窗格标题。分屏时窗格标题放进卡片顶部，不画底线：种类图标（状态圆点在图标右下角）、名字、目录；右边现有的分屏、放大、关闭按钮，非当前窗格悬停才出现。当前窗格之外的卡片照旧压暗，当前卡片的亮边加深一档。（P5-59 改：每个窗格都有标题行，单窗格、放大的也有；内容和按钮见 P5-59。）
  - 标签：状态圆点换成种类图标加右下角状态圆点（shell 用终端图标）。
  - 右侧栏打开时也是一张卡片，和终端卡片之间同样隔 8pt。
- **P5-18 侧栏 agent 卡片：收件箱样式**（用户 10-06 先说“总感觉agent的信息感觉不精细”，看过第一版后说“这个排版和布局有点死板，不灵光的感觉，不是给人眼前一亮的那种感觉”）。样稿 `docs/设计稿/P5-18-agent卡片/`（第二版 `Inbox*.dc.html`）。用户：“按推荐，但是信息不能丢。这些信息我都需要”。定下的：（P5-227 改：卡片的样子、行里的排法，见文末 P5-227。）
  - 把 agent 当对话读：左边 34pt 头像块（种类图标放在种类色浅底上，没有图标的种类用首字母），状态挂在头像右下角（干活中转圈、等你琥珀点闪、卡住橙色“!”、空闲小绿点；出错和退出红、启动中和未知淡色）。
  - 第一行名字、在此窗口打开的小点、强度；右边时间（在当前状态里待了多久）。第二行预览最多两行：干活中是工具名加它在做的事（终端标题），等你是它问的话，空闲是它最后一次回复（变空闲时读一次 `corral reply`，不反复读）。第三行是现在的位置行原样（目录 · ⎇ 分支、+增 −删、?未跟踪、↑领先）。没有预览时位置行上移到第二行。（P5-227 改：预览只留一行，有预览时不写分支，没有时写分支不写目录，时长的位置悬停时换成按钮，见文末 P5-227。）
  - 等你的卡片浅琥珀底加细边，带 Reply 按钮：显示这个 agent 并把键盘焦点放进它的窗格。空闲的名字和预览淡一档。分组头右边一条状态色细条。
  - 展开：分支和改动做成小药丸；状态、模型和强度、这一轮或空闲多久、开了多久、窗口、上次输入做成两列小格；全路径；Instance 原样显示并可复制；最后回复展开到六行；Stop…。（P5-136 改：展开时不画头部位置行，详情第一段上放界面字体淡色完整路径、下放分支和改动小药丸且未跟踪写成 `N untracked`，去掉底部等宽路径；头部与详情之间、格子与底部按钮行之间各加一条细分隔线；状态与时长合并成一格且预览已写工具名时不再重复，窗口数为 0 时省略 `Windows` 格；格子标签改成小号大写淡色不加粗，值里 `·` 后的次要部分用淡色；`Workspace` 去掉常驻底色、只在悬停或菜单打开时显示底色；Instance ID 与复制图标再淡一档、小一点。）
  - 信息一项不少：现在卡片和明细上的每一项（状态、工具、时间、名字、在此打开、种类、强度、目录、分支、增删、未跟踪、领先、模型、接入窗口数、上次输入、Instance）在新样子里都还看得到。
- **P5-19 左侧栏毛玻璃 / 液态玻璃**（用户 10-06：“我想把现在的整个左侧的agents变成那种毛玻璃或者mac液态玻璃的那种效果”；同意主控的排法：“可以，就这么排”）。
  - 分两层：毛玻璃 GPUI 现成支持（`WindowBackgroundAppearance::Blurred`，底下是系统的 `NSVisualEffectView`），左侧栏和标题栏底色改半透明、终端卡片保持不透明；真正的液态玻璃（macOS 26 的 `NSGlassEffectView`：折射、边缘高光）GPUI 没有接出来，先调研。
  - 次序：等 P5-18 合并、用户看过后，先做毛玻璃小试验（P5-19a），装上让用户在真窗口里看；方向对了再加浮动圆角面板和边缘高光往液态玻璃靠；同时派 Codex 调研能否接原生 `NSGlassEffectView`（P5-19r，结论给用户看再定）。
  - 要注意：文字可读性靠底色不透明度，三套主题各调，可考虑设置里给透明度；全屏时没有可透的，退回不透明；侧栏卡片的选中底、等你的琥珀底要跟着改半透明。
- **右侧栏加 Kanban 标签**（用户 10-06：“还有右侧的sidebar再加一个kanban的功能。现在定了有browser，diff，再加一个kanban。需求随后聊”）：右侧栏标签定为 Changes（diff）、Browser、Kanban 三个；Kanban 的需求待和用户聊，聊定之前不出样稿、不派活。同一天用户提过启动 splash（参照 AMP），随后说“splash不要了”，不做。
  - P5-19r 调研结论（`docs/调研/P5-19-液态玻璃.md`）给用户看过，用户 10-06：“先不开，按你的建议来”——原生液态玻璃试验先不做，先做 P5-19a 毛玻璃，用户在真窗口看过觉得不够再议。
  - P5-19a（GPUI `Blurred`＋半透明窗口底）装上后用户 10-06：“我觉得这是玻璃效果，而不是毛玻璃的效果。另外只是左边agents区域全部毛玻璃。不要延伸到右边去。”并给了一张别的应用的截图，指最左边侧栏的效果；用户说透过去的桌面“基本清晰”——GPUI 的模糊在 macOS 27.0.1 上没起作用。用户选定改用系统侧栏材质（P5-19b）：只在左侧一列（侧栏或窄条，连同其上方那段标题栏）放 AppKit 原生 `NSVisualEffectView`（sidebar 材质，透过窗口后面），保留系统的磨砂、提亮和饱和度；窗口其余部分恢复 P5-19a 之前的不透明。这改了 P5-19a 的“只用 GPUI 公开接口”：允许一小段直接调 AppKit 的桥接，只用于这个视图；仍不接 `NSGlassEffectView`。
  - P5-19b 用户 10-06 看过：“左侧栏不收的效果不错”；P5-19c 提亮了磨砂上的淡色字（用户：“有些字看不清楚 STAUS之类的”）。收起后：“系统的三个按钮被个开了”——窄条 52pt，红绿灯和展开按钮跨在交界上。用户在三个样子里选了倒 L 形（P5-19d）：窄条宽度不变、照旧从上到下磨砂，收起时最上面标题栏那一行的磨砂向右延伸到展开按钮为止。
  - P5-19d 装上后用户 10-06：“L不好看。我的理解是能不能把收起来的时候，系统的那个三个按钮所在的最上面不做模糊处理了，然后展开后保持模糊，还是说收起的宽度增大一点。”用户选“顶行不磨砂”（P5-19e）：收起时标题栏整行不透明，窄条从标题栏底下磨砂到底；展开时仍整列从上到下磨砂。倒 L 形撤掉。（P5-95 改：不是全屏时系统材质铺满整个窗口，收起时标题栏那一行也磨砂。）
  - P5-19e 装上后用户 10-06：“还可以吧。”——左侧栏磨砂这一轮到此为止；浮动圆角面板和边缘高光没做，要不要做等用户提。（P5-192 改：收起后窄条不再单独铺侧栏底色，和标题栏、窗格前的缝一起用外框层；展开时仍整列侧栏底色。）
- **P5-20 应用图标重画**（用户 10-06 给了一张白猫头带色散的图：“顺便重新按照这个做一下图标。做的精细一点。”；看过样稿后：“纯黑，自己找的素材，照现在这样做”）。样稿 `docs/设计稿/P5-20-应用图标/`：macOS 图标网格的圆角方块（824/1024，圆角 22.5%），纯黑竖向渐变底、淡亮边、顶部淡高光；白色猫头剪影（尖耳圆角、圆下巴、竖椭圆眼挖空），边缘青／品红色散，底下淡白光晕；32 及以下去掉色散和光晕。替换现在用宠物像素猫画的图标（`app/src/icon.rs`）。
- **P5-21 New Agent 记下模型和强度**（用户 10-06：“Model现在显示 -”；主控提议“New Agent 从命令里认出 `--model` 和 `--effort`，自动加上标签”，用户：“做吧”）：New Agent 拼 `corral start` 时，从命令里认出模型和强度（`claude` 的 `--model`、`--effort`；`codex` 的 `-m`/`--model` 和 `-c model_reasoning_effort=…`），加 `model=`、`effort=` 标签；认不出不加。标签记的是开的时候命令里写的，命令没写时 MODEL 仍是 “—”；卡片的显示规则不变。
- **P5-22 侧栏头部标题更优雅**（用户 10-06 给了截图：“这个地方能不能做的再优雅一点。那个Agents太突兀了。后面的数字也没有和agents对齐。先讨论一下设计”）。主控给了三个方向：A 降到标题栏层级、数字做成小胶囊；B 淡色常规粗细、“Agents · 2”；C 不要标题。用户：“按你的推荐 A 来，派出去做吧”。定下的：“Agents” 从 15pt 降到 13pt 半粗体（和标题栏标签同级），颜色不变；数量放进浅色小胶囊（高约 18pt、圆角为高的一半、底色是正文色加约 8% 不透明度、字号约 11pt、等宽数字），和标题垂直居中对齐，不再按基线对齐；侧栏开关和标题的间距从 6pt 放宽到约 10pt；界面字号 18 时不挤到铃铛。
- **P5-23 打包时给整个 app 签名，让屏幕录制授权跨版本有效**（用户 10-06：“派codex去调查一下，为什么paddock申请截屏和屏幕录像，总是失败，我已经把paddock加入macos系统的屏幕截屏和录制的可允许列表中了”；P5-23r 查明：agent 截图的权限算在 `paddock.app` 头上，它是 ad-hoc 签名，授权绑在某次构建的 cdhash 上，每次重新安装都失效，`bundle.rs` 也没对整个 app 签名）。主控给了两条路：A 重新授权当前 app（下次安装又失效）；B 打包时用钥匙串里已有的 Apple Development 证书签整个 app，之后授权一次长期有效。用户：“按你的推荐 B 来，派codex去做吧”。改变 P2-4 的“不签名”：只做本机签名，仍不公证、不分发。仓库公开，脚本里不写证书名、邮箱或证书指纹，自动找本机证书，可用环境变量指定，找不到退回 ad-hoc 整包签名。
- **P5-24 整体评审后的几处**（用户 10-06：“现在你可以截取现在的整体截图。看看哪块还做的不够优雅，提出来。咱么讨论”）。主控用测试 agent 截了 5 张合成数据的整体图，列了 7 条。用户：“关于agent的卡片信息，我现在觉得还不错。尤其是运行的时候的那个转动的圈圈。4.我同意。5.我同意 6 我同意 7 我同意。1，2，3我害怕你丢东西。”定下的：
  - **卡片信息不动**：状态记号、第三行（路径、分支、增删）、出错文字都保持现状（主控提的 1、2、3 不做）；干活时转动的圈圈保留。
  - 要做（样稿在 claude.ai 私有画布「P5-24 窄条、标签名、Lagoon 色温」，待用户看）：4 收起后的窄条用种类 logo 和卡片同款状态记号代替字母，铃铛数字不压图标，悬停说明带分组名；5 标签、窗格标题、右侧栏顶部的名字统一规则，“+N” 换成小的分屏图标；6 Lagoon 左侧栏和终端色温不协调；7 Changes 窄面板里 `+`／`−` 和行号、代码的间距对齐。
- **P5-25 卡片底部操作改图标、左下角菜单图标放大**（用户 10-06：“每一个agent卡片右下角那个什么Stop我觉得是不是换成一个图标更好。而且左侧面板中那个左下角的那个图标是不是稍微大一些，现在有点小。”）。主控建议：Stop 换成方块停止图标（平时淡色、悬停变红，悬停说明 “Stop agent…”，点了照旧确认；P5-136 改成描边的圆角方块，和 Pause 一样重）；Copy 一起换成复制图标（悬停说明 “Copy instance ID”），一行里不混用字和图标；左下角菜单图标从 14pt 放大到约 17pt，可点区域 32pt 不变，和卡片头像左对齐。用户：“我同意你的意见。copy也换”。规则明确，不出样稿。
- **P5-26 侧栏图标悬停动效**（用户 10-06：“左侧agents面板是不是涉及到4个图标？一个铃铛，agent中的一个复制一个停止还有左下角的settings。我想的是这几个图标加一个特效。哈哈。鼠标移动上的时候搞一个动画之类的。”）。主控出了可交互的演示（`docs/设计稿/P5-26-图标动效/`），用户试过：“批准，你设计的很好。”定下的：铃铛摆两下、复制前框推一下且点击后变成绿色 ✓ 约 1.2 秒、停止按下去并变红、设置的圆钮依次滑开滑回；鼠标进入时播放一次，不循环；系统打开“减弱动态效果”时不移动，只变颜色。用户又问“其他按钮还需要加动画吗？”，主控建议只给标题栏的全局入口（左右侧栏开关、新标签 `+`、分屏、搜索）加，不给重复出现、常点的按钮（窗格放大关闭、标签 ×）和文字按钮、菜单加；标题栏那几个先出演示给用户试，待定。
- **P5-27 标题栏全局入口的悬停动效**（用户 10-06：“可以，就加你建议的那几个，如果这批没有派出，接着再派出一个agent去做剩下的。”）。用户没要演示，主控照 P5-26 的风格定参数：左／右侧栏开关——图标里那条竖线朝这次点击会做的方向滑约 1.5pt 再回（收起时朝外、展开时朝内），360ms；新标签 `+`——转 90°，带一点回弹，320ms；分屏（只标题栏那个）——两半各向外分开约 0.9pt 再合上，`+` 跟着右半，380ms；搜索——放大镜绕镜片中心歪一下（0 → −14° → 8° → 0），420ms。只在鼠标进入时播放一次，复用 P5-26 的机制，尊重“减弱动态效果”。窗格标题上的分屏、放大、关闭和标签的 × 不加。和 P5-26 改同样的文件（`footer_icon.rs` 和动画机制），等 P5-26 合并后再派。
- **P5-28 右侧栏 Browser（WKWebView）**（用户 10-07：“明天集中精力弄brower和kanban”；看过 P5-13r 调研 `docs/调研/P5-13r-Browser嵌入.md` 后问“不能直接接一个rust写的brower吗？”，主控答 Servo 可作备选但首版代价大；用户：“暂时不要，还是优先webview。你的5条建议我都接受。”）。定下的：
  1. 依赖：正式加 `objc2-web-kit =0.3.2`（`objc2-foundation =0.3.2` 由传递变直接），直接用系统 `WKWebView` 作右侧栏里的原生兄弟视图（和 `frost.rs` 同一路数）；不用 `wry`（创建时会抢前台）。Servo 留作备选，不做。
  2. 浮层：palette、菜单、弹出框、悬停说明和网页相交时，以及拖动分割线时，暂时隐藏网页、露出面板底色；快照替身以后另议。
  3. 生命周期和数据：每个窗口一个网页；收起或切到别的标签只隐藏、不销毁（保留页面和前进后退历史）；用普通持久的网站数据（登录可保留）；不按项目隔离。
  4. 快捷键：⌘W、⌘T、⌥⌘B、⌘P、⌘B 保持 paddock 原意；网页里加 ⌘L 聚焦地址栏、⌘R 刷新；⌘C／⌘V 给当前正在编辑的地方（网页有焦点就给网页，不能落到终端）。
  5. 网址范围和开发者工具：首期支持本地开发地址（localhost、回环 IP）的 http 和任意 https，不放开任意 http；开发者工具用 Safari 的“开发”菜单（`isInspectable`，按系统版本判断），不用私有的内嵌 Inspector。
  - 拆活（照调研第 7 节，先后做，同一批文件不并行）：P5-28a 原生宿主＋布局跟随＋浮层隐藏＋样稿工具栏（能用起来）；P5-28b 焦点和快捷键交接（用户实测键盘、输入法）；P5-28c 打包的 ATS 项、网站数据、弹窗／文件选择／新窗口策略、Inspector。
  - P5-28c 的网页策略（用户 10-07：网页内 ⌘F 查找“我接受你的建议”；新窗口、下载、自签名证书、清除数据四条是用户在主控给的选项里选的）：
    - ⌘F 在网页有键盘时打开 Browser 自己的查找栏，搜当前网页，⌘G／⇧⌘G 下一个／上一个。
    - `target=_blank`、`window.open`：http(s) 在同一面板打开（可后退回来）；`mailto:` 等非网页地址交给系统。
    - 下载：存到 `~/Downloads`，同名自动改名；工具栏短暂显示文件名，点一下在 Finder 里显示。
    - 自签名或不受信任的 https 证书：不放行，显示失败状态并说明是证书问题，可一键用默认浏览器打开；不放松任何证书检查。
    - 网站数据：照第 3 条持久保存；**不加**“清除网站数据”入口（用户：先不加）。
    - JS 对话框（alert／confirm／prompt）和文件上传用系统原生的窗口内弹出面板（主控定，事后告诉用户）。
    - 本地开发地址放宽（用户 10-07：“尤其是本地的开发的页面一定要支持打开，coding agent本来就是给本地开发用的，我不会把它当作一个正经浏览器使用的”）：第 5 条的“本地开发地址”扩到开发服务常打印的全部地址：localhost、`*.localhost`、回环 IP、`[::1]`、`0.0.0.0`、局域网私有 IP、`*.local`；不写协议时补 `http://`；ATS 只加本地网络一类的项，公网 http 仍不放开。主控据此定，事后告诉用户。
    - 28c 实测后两条（用户 10-07 选主控建议）：WebKit 自己禁止 `0.0.0.0`、`[::]`（“restricted network port”，与 ATS 无关、无公开开关），打开时把主机换成 `127.0.0.1`／`[::1]`，端口和路径不变；`block2 =0.6.2` 加为直接依赖（已在锁文件、GPUI 和 `objc2-app-kit` 本来在用，锁文件不多包），用于 WebKit 的回调（对话框、上传、下载、查找）。
  - P5-28d 关闭页面（用户 10-07：“我导航到那个网址之后，我想关闭这个，就像chrome的空页面那种”；按钮位置和快捷键是用户在主控给的选项里选的）：工具栏最右加 ×（“Close page”），不配快捷键，⌘W 照旧关终端分屏。点了以后回到空白页：把网页整个丢掉，下次打开地址时再新建，前进后退记录一起清空；布局里记的网址也清掉；网站数据保留。这是第 3 条“只隐藏、不销毁”的例外，只在用户点 × 时发生。
- **P5-29 右侧栏 Kanban**（用户 10-07：“我还没想好。现在的卡片式的kanban任务系统集成在一个咱们这种系统中一般是怎么做的？派一个agent去调查。”调研 `docs/调研/P5-29r-Kanban集成.md`；主控推荐五问 1a 2a 3a 4b 5a＋d，用户：“可以，按你的推荐出样稿。”并认可主控的理由“等于在界面里重做一个主控，工作量大，还越来越像已经砍掉的 Drover”）。定下的：
  - 一张卡片是一件活（`docs/任务/` 里的一份任务文件），不是一个 agent。
  - 列：待派、在做、待审、已合并、已收尾（界面英文），全部从任务文件、git 分支／worktree、corral agent 状态、合并记录推出来，只能看、不能拖；以后有推错的再考虑“拖来纠正”。
  - 看板上不派活、不合并、不收尾，这些照旧由主控按流程做（不在界面里重做一个主控）。
  - 不新增数据；加一条约定：任务文件开头固定写一行 worktree 和分支，主控开 agent 时加 `--label task=<编号>`，卡片和 agent 靠它对上。
  - 只看焦点窗格所在的仓库（和 Changes 一致）；已收尾的保留最近几件。
  - 先出样稿（窄面板两种排法：竖着分组的列表、横向滚动的列；加宽后的样子），用户看过再派活。
  - 样稿（`docs/设计稿/P5-29-Kanban/`），用户 10-07：“按你的推荐，窄面板用 A，加宽用并排的列”。窄面板：按列分组的列表（五组上下排、可折叠、DONE 默认收起只留最近 5 件；卡片两行：编号、标题、时间；agent 种类图标和状态记号、agent 名、状态、分支、增删；悬停出现三个只读入口：打开任务文件、跳到 agent、看改动）；加宽到放得下（同 Changes 的阈值）时五列并排。待派的卡片写“等哪件”（任务文件里可选的 `依赖：` 一行）。约定写进 AGENTS.md「开发方式」。
  - 加强（10-07 讨论，主控提 A～F，用户：“A，C，D我觉得可以列到接下来要做的了”“E就满足我现在的需求”“F要做也是排在后面了”；B 主控认为暂不必要）：仍只读。
    - A“等你”标记：需要用户出手的卡片显示 “Needs you”。来源两种：agent 卡在权限框上（直接看 agent 状态）；任务文件里一行 `待用户：<什么事>`，主控写、处理完删（主控建议用明确标记、不靠“有手动清单没有用户实测”推断，以免旧任务冒出一片假的；**约定细节开工前和用户再确认**）。
    - C 草稿：主仓库工作区里有、main 上还没提交的任务文件显示成淡色 DRAFT 卡。
    - D 小修：增删为 0 不显示 “−0”；DONE 组头的数字和只列最近 5 件对上。
    - 不做：B 卡片详情（悬停“打开任务文件”够用，用下来常要开文件再说）；E 同时看多个仓库（跟焦点窗格的仓库走已够用）；F 能动手（新建草稿、拖来纠正、派活）排在后面。
  - 基本看板功能（用户 10-07：“我不想变成drover那么重，但是基本的看板的功能起码得有。调研一下吧。”调研 `docs/调研/P5-29r2-Kanban基本功能.md`；主控推荐五问 1a 2a 3a 4a 5a，用户：“按你的建议来。”）。改了上一条 F 里“新建草稿排在后面”，其余照旧：
    - 新建卡片：看板上 “New task”，填编号（预填下一个空编号，撞号不让建）、标题、用户原话，在主仓库工作区写一份**不提交**的任务文件草稿（只写首行和「用户原话」一节，其余由主控补），显示成 C 的 DRAFT 卡。只新建文件，不改已有文件、不提交。排在 C 之后。（P5-60b 起草稿的内容和弹框改了，见下面“任务弹框”一条。）
    - 不能拖（列是推出来的事实；拖来纠正或拖了就派活都会多出第二份状态，就是 Drover）。列内原本不排序；P5-60a 起 Queued 按任务文件里的优先级排（见下面“优先级”一条），其余列不变。
    - 不做了的活：主控补空提交 `收尾: <编号> 不做：<原因>`，看板放进 DONE、卡片标 Dropped。
    - 约定定下之前一条收尾提交写了好几件活的 9 件老任务（P5-8、P5-9、P5-10-11、T76、P4-3、P5-2、P5-4a、P5-4b、P5-4c）推错列：主控补收尾空提交修，不改看板。
    - 改已提交、未合并的任务文件会挡住合并：写进 AGENTS.md 看板约定，不改 “Open task file”。
    - 不做的线（调研 §4）：自己的状态或队列文件、拖了就派活、看板上合并收尾验收、人工覆盖状态、主控读看板的顺序或标记（P5-60a 起主控挑活看优先级，读的是任务文件里的 `优先：` 一行，不是看板自己的状态）、常驻自动推进、看板专属通知、统计记账、项目登记、跑验收命令、给主控的控制接口。
    - 用户 10-07 再定两条（主控给选项，用户选推荐项）：A 的第二种来源用任务文件里一行 `待用户：<什么事>`，写在「依据」之后，主控写完立即在 main 上提交、处理完删掉再提交（改的是文件开头，不和分支末尾追加的完成记录冲突；已合并、已收尾的活也能标）；New task 是窗口内小弹框，只填编号和标题，建好草稿后用默认编辑器打开，原话由用户在文件里写（不做多行输入框）。P5-60b 改了后半句：弹框里有多行正文，建好后不再自动打开编辑器（见“任务弹框”一条）。
    - 用户 10-07 看真窗口后再定三条（主控给选项，用户选推荐项）：
      - 窄面板空组变矮变淡：五组位置不变，空组只留一行紧凑的淡色组头，右侧那句说明（not started 等）移到组头的悬停提示；卡片上的 agent 一行和悬停三个按钮不动（用户：“里面的每一项任务关联着agent的那个特别好，千万别删掉那个展示（包括可以跳转的三个按钮）”）。
      - TO REVIEW 显示主控（用户：“进入To Review的时候，只显示了委派出去的agent，没有main的情况”，选“审查时显示 main”）：卡片在 dev agent 一行下面再加一行主控（标签 `role=controller`、目录在这个仓库的 agent），种类图标、状态照常，点这一行跳到主控窗格；悬停三个按钮仍对着 dev agent。
      - DONE 看得到全部（用户：“现在Done的只显示5个了？”，选“两样都要”）：组头写 `列出 / 全部`（如 `5 / 73`）；列表末尾一行 “Show all 73”，点了展开全部、再点收回；展开不存进布局。改了上面 D 的“组头数字和列出件数对上”。
      - 没有任务文件的仓库也显示 New task（用户 10-07：“显示，如果用户点击了New task，检查满足任务存储的条件不，不满足就建立文件夹之类”）：建草稿时缺 `docs/任务/` 就先建目录；不在仓库里、没有 main 的照旧。
      - 用户自己清掉 Needs you（用户 10-07：“我觉得要不加一个按钮，我可以自己清掉这个状态”，确认“点击按钮之后，need you就消失了”后：“好的”）：只给因 `待用户：` 而标的卡片，悬停出 Clear，卡片上就地确认后，删掉 main 上那份任务文件里的那一行并只提交这一个文件（不推送）；不在 main、合并／变基中、这份文件另有未提交改动、那一行已不在时不提交并说明。这是看板第一次改已有文件和提交，改了 P5-29r2 不做的线里“看板上不提交”，只限这一个动作。
  - 优先级和格式检查（P5-60a；用户 10-08：“我在评估任务是否可以加上优先级以及可以在queue中拖动的需求”“不然优先级自由写的话会容易解析出错”；10-09 选三档、卡片悬停菜单改档，主控派活照优先级、用户点名的为准，“之前的任务没有优先级这种呢？要考虑fallback”，“kanban还要检查格式”）：
    - 任务文件开头（第一个 `##` 之前）可选一行 `优先：高` 或 `优先：低`（半角冒号也认）；没写就是中，老任务全按中。中不写这一行，手写的 `优先：中` 也认作中；别的值按中排。有好几行时认第一行。
    - Queued 先按档（高、中、低），同档草稿在前，再按编号；其余列不变。Queued 和 DRAFT 卡片只给高、低打小标签（High／Low），中不标；其余列不显示优先级。
    - 改档：Queued 和 DRAFT 卡片悬停多一个 Set priority，卡片下方就地一行选 High／Medium／Low（同 Clear 的就地确认）。已提交的照 Clear 的条件改 main 上那一行并只提交这一个文件（`<编号>：优先级改为高`，不推送），不满足就不改并说明；草稿只改文件、不提交。新写的一行放在开头那一段末尾（第一个 `##` 上面的空行之前），已有的就地改，多余的删掉；改回中就删掉这一行。这是看板第二个改已有文件和提交的动作。
    - 格式检查只查 Queued、DRAFT、In progress、To review 的卡片，只查会让看板或主控读错的：首行不是 `# 任务：…`；`优先：` 的值不是高、中、低，或开头有好几行 `优先：`；`依赖：` 指向的编号在 `docs/任务/`（main 上和草稿）里找不到。缺可选的行不算问题。卡片上一个小警告记号，悬停写出问题。
    - 草稿卡也显示依赖（“Waits for …”）。
    - 不做：同档内任意拖动、队列文件；拖到档之间。
  - 任务弹框（P5-60b；用户 10-08：“就要涉及到添加任务那个对话框要做的精细一些了，现在就是标题+一段描述。我想的是要支持编号，优先级，md编辑器。不然优先级自由写的话会容易解析出错。”10-09：“任务对话框能够覆盖任务文件的格式，而不是让我自由修改”“要有md的编辑功能”，同意主控建议；“要考虑fallback”；看过样稿 `docs/设计稿/P5-60b-任务弹框/` 后：“选A，按你的建议走。”）：
    - New task 和卡片上的 Edit 共用一个弹框：主窗口压暗、中间浮起（照 New Agent 浮层，弹框自己画暗底，窗口只摆放）。文件开头的字段由程序按固定格式写，不让手写：ID（新建时预填下一个空编号，撞号、格式不对照旧不让建、就地说明；编辑时锁定）、Title（必填）、Priority（High／Medium／Low 三段，默认 Medium，写法同 P5-60a）、Waits for（下拉，默认 None，列出 `docs/任务/` 里 main 上和草稿的任务、可输入筛选，选了写 `依赖：<编号>`）。不做 Done by（执行方式）；P5-69 补上了，见下面 P5-69 一条。
    - 正文用已有的多行输入框（等宽），上面 Write／Preview 两个标签；Preview 用 pulldown-cmark（MIT，只用核心解析）渲染标题、段落、列表（含嵌套）、行内代码、代码块、粗体、斜体、链接（只显示文字、不能点），其余按段落文字显示。不做边写边高亮的编辑器，不做左右并排。左下角 Show file header 展开程序要写进开头的几行（只读、等宽、随字段变）。⌘↩ 写，Esc、Cancel、× 关。
    - 新建写出 `# 任务：<标题>`、空行、`<YYYY-MM-DD>，用户在看板上新建。`、选了才有的 `依赖：<编号>`、不是中才有的 `优先：高／低`、空行、正文（预放「用户原话」「要做的」「怎么算做完」三节）。照旧不提交、缺目录先建、不覆盖已有文件、撞号拒绝；建好后不再自动用外部编辑器打开（卡片照旧有 Open task file）。
    - 编辑只给 Queued 和 DRAFT 卡片（悬停多一个 Edit）：读出标题、开头的 `依赖：`和`优先：`，正文＝从第一个 `## ` 起到文件末尾。保存只改标题那一行、开头的 `依赖：`（有就地改、没有放在开头那一段末尾、改成没有就删）和 `优先：`（照 P5-60a，几行或认不出的规整成一行或删掉），正文整体换成输入框里的；开头其余的行（日期、类型、依据、`待用户：`、`执行：` 等）一字不动。已提交的照 P5-60a 的条件只提交这一个文件（`<编号>：编辑任务文件`，不推送），不满足就不改、就地说明；草稿只写文件。首行不是 `# 任务：…` 的卡片进不了弹框，Edit 换成用外部编辑器打开。这是看板第三个改已有文件和提交的动作。
    - 实现时定（P5-60b）：标题和 `依赖：` 的值没变就不重写那一行（`依赖：P5-1（等它合并）` 这类附注留着）；打开弹框后文件又被改过（提交了也算）就不存、就地说明，免得盖掉别人的改动；点暗处不关弹框，免得误点丢了正文；文件名不随改标题改。
- **左侧栏底部提示**（用户 10-07 截图：“总是感觉这两个不和谐”，指 “Started paddock/main” 一行和设置图标；主控给选项，用户选推荐项）：提示文字并到底部设置图标右边，同一行、垂直居中，太长省略；成功的提示（Started／Stopping／Stopped）几秒后淡出（“减弱动态效果”时直接消失），出错的红字留到下一条提示替换它。底部不再为提示多占一行。
- **主窗口记住大小**（用户 10-07：“退出paddock的时候再打开应该是退出之前的大小（仅仅是窗口大小）”）：主窗口宽高随布局保存（大小变了就存，因为从程序坞退出时拦不到），下次启动按这个大小居中打开；只记大小，不记位置、不恢复全屏；比屏幕大就缩到放得下；`--bounds` 照旧优先。
- **左侧栏活动格子图**（用户 10-07：“在左侧的agents面板中能否有一个类似github那种提交的那种展示的格格展示，可以在settings的上方占一点空间。要酷炫一点的。”样稿 `docs/设计稿/P5-32-活动格子图/`，主控推荐 A，用户：“按照你的建议来吧。先做出来。这块我觉得可以做的酷炫一点”）：agent 列表下、设置图标上一块小面板；每格一天，深浅＝当天在 agent 用过的仓库里的 git 提交数（现读 git，所有本地分支去重，按作者时间落天）；今天那格呼吸发光、首次显示时格子依次弹出、悬停卡片写日期／提交数／按仓库分／收尾件数，底部连续天数和图例；周数按侧栏宽度自适应；可折叠成一行、折叠状态随布局保存；“减弱动态效果”时不动。不选 B（仓库颜色会和侧栏状态色撞）、C（要新增本地活动记录，接近已砍掉的遥测）。新增数据只有状态目录里一份“agent 用过哪些仓库”的路径列表，不记任何活动。（P5-227 改：去掉边框和所有发光，见文末 P5-227。）（P5-243 改：格子换成三道山脊的远山，见文末 P5-243。）
- **agent 暂停（冻结）**（用户 10-07：“agent能否有一个pause的功能。pause就是暂停而不是停止……不让其对外有连接或者之类的行为”；主控给了“打断”和“冻结”两种，用户：“要冻结那种”。用法：“一般的暂停，我都会等全部任务都完成之后，打一个结了之后才会暂停……有的时候网络不好的时候或者晚上我要下班了不再开发了，我不想一个个agent关掉”。主控说明原理后用户：“明白了，按你说的做”；一键暂停管“全部”agent，包括主控自己（“同意”）；按钮位置选 B：“B，按你的推荐”）。定下的：
  - 冻结由 corral 做（ranch `docs/任务/R1-corral暂停与继续.md`）：pen 对 agent 的进程组和另开进程组的子孙进程发 `SIGSTOP`，继续发 `SIGCONT`；不改 agent 程序、配置和文件，对哪种 agent 都一样。`status`／`ls` 多 `paused`，原有 `state` 不变；暂停中 send／keys 拒绝、attach 输入丢掉，wait／`--after` 不当作做完，stop 先解冻。旧版 pen 不认，要先 `corral upgrade`（用户同意给开着的 agent 原地换新）。
  - paddock（P5-33）只调用 corral、显示：卡片 `Paused` 且变淡，卡片图标按钮加 Pause／Resume；侧栏头部铃铛左边一个一键图标（全部已暂停时变成继续），有 agent 在干活或状态不明时先列名字确认；暂停的窗格保留画面、不接受输入，浮一块 `Paused` 和 `Resume`。早上不自动继续。
  - 暂停状态处处一致（P5-33b，用户 10-07：“两个都改吧，按照你的建议走。”）：窗格标签的状态点、命令面板按卡片的 Paused 显示；暂停中的 agent 不计入铃铛（出错的照样计入）；暂停中的 working agent 不让活动格子图今天那格呼吸、也不让卡片转圈刷新。Kanban 仍按 corral 的 state。
  - 已告诉用户的代价：冻结期间远程连接（如 MCP）可能被对方断开，继续后要重连；重启电脑后冻住的 agent 和关掉一样没了；只退出 paddock 不影响，agent 仍冻着。
- **活动格子图改版（P5-34）**（用户 10-07 给了 GitHub 贡献图截图：“提交格子的样式能否再改一下，酷炫不足。感觉很平淡……或者你可以做的比他更好。”样稿 `docs/设计稿/P5-34-格子图改版/`，主控推荐 C，用户：“按你的推荐 C 来，派出去做吧”）：深浅不再用强调色加透明度，改为实色阶梯——空格子清楚可见，往上由深（强调色混进底色）到强调色再到白热（强调色混向主题正文色），最忙两档带强调色光晕；有提交的格子每 7 秒有一道光沿对角线扫过；今天那格光圈呼吸更明显。扫光只要窗口在前台就动（P5-34b，用户 10-07 同意：不依赖有没有 agent 在干活），今天那格的呼吸仍是前台且有 agent 在干活；“减弱动态效果”时都不动。仍只从主题取色（混色＋透明度），不新增主题颜色键。数据和统计不变。（P5-243 改：没有格子、深浅阶梯和扫过的亮光，见文末 P5-243。）
- **New Agent 重新设计（P5-37）**（用户 10-07：“new agent那个对话框再设计一下，现在的太初级了。”样稿 `docs/设计稿/P5-37-NewAgent/`，主控推荐“B 为主体＋C 的预设”，用户：“可以。同意你的建议。”）：打开就是“让它干什么”的大输入框（可留空），下面一排可点开的选项——项目（常用项目＋Other…）、种类（Claude／Codex／pi／omp）、模型、强度、打开位置、角色，每项选项带一句说明；输入框上方一排预设（默认 Controller：Claude opus[1m] high 主控（原为 xhigh，P5-107 用户 10-15：“我要变成high。”）；Developer：opus[1m] high；Codex builder：gpt-6-astra high；Quick look：sonnet medium），可把当前设置存成预设；打开时亮第一个 Controller 角色的预设，项目已有 `main` 或没有 Controller 预设时照旧设成普通 Claude（默认四个里亮 Developer）（P5-135，用户 10-17：“默认改为controller，现在是developer”，选了“有 main 就退回 Developer”，只看打开那一刻）；名字自动起、可点开改；⌘↩ 创建；原始命令收进 Show command。选了模型和强度就拼进命令并照 P5-21 打标签。
- **种类图标用真实原图（P5-37）**（用户 10-07：“现在的claude，codex，pi，omp的图标都是模拟的，我觉得直接上真实的吧。我自己用的。暂时不会分发。”主控指出仓库公开、图标文件进仓库等于分发，建议放本机，用户：“图标我同意你的做法”；pi、omp 用户让主控“直接搜”）：本机 `~/.config/paddock/icons/` 里有 `claude`／`codex`／`pi`／`omp` 的 png 或 svg 时，处处（卡片、窄条、标签、Kanban、New Agent）显示彩色原图；没有就退回仓库 `app/assets/kinds/` 的单色剪影。图标文件不进仓库；主控 10-07 已放好四个（来源见该目录 `SOURCES.txt`：Claude、Codex 取自本机 Claude.app、ChatGPT.app，pi 取自 pi.dev，omp 取自 omp.sh）。
- **标签名不被截短（P5-38）**（用户 10-07 问窄窗口时标签被截成“pa…”要不要处理，答：“你要给我你的设计”；样稿 `docs/设计稿/P5-38-标签名/`，主控推荐 A 加 B 兜底，用户：“按你的推荐 A 加 B 兜底，派出去做吧”）：放得下时照旧显示全名；挤的时候非当前标签先退到“能分辨的那段”（agent 名撞了时用组名，如 `paddock`、`ranch`；`dev-` 一类公共前缀去掉，如 `newagent`；shell 用目录名），再挤从中间省略（`new…ent`），每个标签不窄于约 78 像素（随界面字号）；连这个宽度都放不下时，放不下的收进标签栏末尾的“+N”菜单，当前标签始终在栏里。不选“收成两个字母”（常撞车，要靠悬停）。
- **paddock ctl（P5-39）**（§3 第 5 步已定照搬 `saddle ctl`；用户 10-07：“paddock ctl我觉得可以做”，看过方案 `docs/调研/P5-39-paddock-ctl方案.md` 后：“配，saddle 技能也卸掉，按你的方案派出去做吧”）：命令和 `saddle ctl` 一致（`inspect`、`instances`、`open`、`close`、`request`），另加 `browse URL`（在右侧栏 Browser 打开 http／https 网址）。安全边界同 Saddle：只能开、摆放、关闭显示、查询、打开网址，和交一份 swarm 建议（只存下来等用户看，不能开场，P5-277）；不能发按键、读屏、停 agent、读网页；关闭含运行中 shell 的窗格要用户确认；用户正在操作时返回 `busy`。命令是 paddock 程序的 `ctl` 子命令，用户在终端里建一次 `~/.local/bin/paddock` 链接；配一份 `paddock` 技能，经 `paddock install-skills` 装到 `~/.claude/skills`、`~/.agents/skills`，同时卸掉旧的 `saddle` 技能（都由用户在终端里跑）。分三件：P5-39a 传输层和命令行（含 install-skills）、P5-39b 界面端、P5-39c 技能文字；a、b 各交一次交叉审查。实现中定下的（主控 10-07）：调用者的旧身份失效靠“shell 在已有空窗格里启动时换新窗格 ID”，不加版本环境变量（不改 P5-39a 协议）；每次接入 agent 都算新的一代（窗格 revision 递增），旧的关闭凭据和在途请求随之作废，纯移动不变；对端身份两端都用 `getpeereid` 核对 UID；`paddock --attach` 启动时先经公开 `corral status` 取实例（最多 5 秒）。
  - **P5-39d 急修**（用户 10-07 退出后 paddock 打不开：Browser 的 WebKit 先在 `$TMPDIR/paddock` 建了 0755 的缓存文件夹，ctl 要求同名文件夹 0700 而拒绝，`main.rs` 又在 ctl 失败时退出整个程序；主控说明后用户：“可以”）：ctl 改用专用的 `paddock-ctl` 文件夹，不再和 WebKit 共用；ctl 起不来时 paddock 照常启动，左下角红字提示原因，shell 不注入 ctl 身份。
- **新增四套深色主题（P5-40）**（用户 10-07：“现在是三个主题，我想请你多做几个。就是现在比较流行的几种配色。你可以先考察一下。”看过候选 `docs/设计稿/P5-40-新主题/` 后：“现在的3套保留，另加几套深色的。”）：保留 Dune、Tide、Lagoon，另加 Catppuccin Mocha、Tokyo Night、Rosé Pine、Kanagawa（Catppuccin、Rosé Pine、Kanagawa 为 MIT；Tokyo Night 色值取自 folke/tokyonight.nvim（Apache-2.0），原作 enkia/tokyo-night-vscode-theme 为 MIT，只取色值；出处都写在代码里）。界面色和终端调色板都按各家官方色值映射到 paddock 的颜色键，状态色、危险色、四种 agent 色各取该配色里最接近的角色色；终端 15 色在底色上对比度 ≥3:1（同现有测试）。设置里的主题选择从三个并排按钮改成带色块预览的列表。浅色主题（Latte、Dawn）、Dracula、One Dark 暂不做。
  - 实现时定（P5-40）：Tokyo Night 的 night 配色和终端配色出自 folke/tokyonight.nvim，该仓库是 Apache-2.0（不是 MIT）；它沿用的原作 enkia/tokyo-night-vscode-theme 是 MIT。只取色值，两处出处都写明。活动格子图的白热仍是强调色往正文色混；正文色比强调色亮不了多少时（Kanagawa 的 carpYellow 对 fujiWhite，混到底也只有 1.16:1），再往白色混到比强调色亮 1.18 倍为止，扫光的亮色同样处理。Dune、Tide、Lagoon 本来就够，不受影响（有测试）。
- **浅色主题暂不做**（用户 10-07 问 Latte、Dawn 是不是不好集成；主控说明后用户：“先不做了”）：能做，但比深色多两层工作——paddock 自己要改格子图方向（浅底上越忙越深，白热的亮度计算要按底色翻转）、补浅色磨砂下的对比度、逐个调 Changes 增删底色、暂停变淡、像素宠物、阴影和终端调色板的角色；更大的顾虑在 paddock 之外：终端里的 Claude Code、Codex、pi、omp 用自己的配色，默认按深色终端设计，要各自切到浅色主题（支持程度不一），否则 agent 输出在白底上看不清。以后要做，作为单独一件：先改 paddock 那几处、加 Latte 和 Dawn，再实测四种 agent 并写明怎么切。（P5-175 改：先加 Catppuccin Latte 一套，见下一条。）
- **加浅色主题 Catppuccin Latte（P5-175，改上一条的“浅色主题暂不做”）**（用户 10-23，主控说 paddock 没有浅色主题、可以加 Catppuccin 的浅色版 Latte：“可以添加一个浅色主题尝试看看。”看了三种浅色样稿 `docs/设计稿/P5-175-浅色主题/`（Catppuccin Latte、Rosé Pine Dawn、Tokyo Night Day）：“先弄第一个。弄出来我看看。settings里面要有对应的选择哦”）：新增 `theme = "latte"`，显示名 Catppuccin Latte，排在 Catppuccin Mocha 后；Settings 的主题卡片照 `Preset::ALL` 生成，它的缩略图是浅色的，点了立即换上、写进配置。界面各角色照 Mocha 的取法换成 Latte 的对应色；终端 16 色和光标取 Catppuccin 的 alacritty Latte 配色，选区照样式指南取 overlay2 30%（MIT，出处写在代码里）。达不到对比度的只往黑色调到刚好够，注释写明从多少到多少：终端的绿、黄、品红、亮黑（对底色 3:1）；界面的 muted、侧栏的 dim／dimmer、绿红蓝黄、沙箱青，以及卡住（peach）、启动中（lavender）两种状态色（对各自的底 4.5:1，dimmer 3:1）。
  - 终端区和右侧栏的底色改成 Tokyo Night Day 那种冷灰（P5-188，改上面“界面各角色照 Mocha 的取法”里终端用 base 那一点；用户 10-25：“现在我觉得有点白”，看了水泥灰样稿后：“我想要的是tokoy night day那种背景色”，看过样稿 `docs/设计稿/P5-188-Latte底色/` 听主控推荐选“甲 #e1e2e7，直接改 Latte 预设”）：Latte 的 `bg` 从 base `#eff1f5` 改成 `#e1e2e7`，终端区、右侧栏、凸起框的面和窗格之间的缝一起变；不另留原版 Latte。底色变暗后照上面的做法只往黑色压到刚好够：终端的绿、黄、品红、青、亮黑（3:1），muted（4.5:1）；右侧栏也用侧栏的安静字和状态字（dim／dimmer、绿红蓝黄、卡住），它们按左侧栏 mantle 和这个底中更暗的一个压到 4.5:1（dimmer 3:1），新测试 `right_sidebar_text_reads_on_the_terminal_ground` 对浅色主题把关；选区按新底重算为 overlay2 30%（`#c3c4ce`）。强调色（mauve）按任务不动，右侧栏链接在新底上约 4.2:1。
  - 两个底色再改成浅蓝灰（P5-189，改上一条的 `#e1e2e7` 和最上面左侧栏用 mantle 那一点；用户 10-25 发一张纯色图，取色 `#e5e9f3`：“右侧底改为这个颜色。左侧的颜色背景也随之调整（你来定）。主要针对这个主题。不要动其他的。”）：`bg` 从 `#e1e2e7` 改成 `#e5e9f3`，终端区、右侧栏、凸起框的面和窗格之间的缝一起变，选区按新底重算为 `#c6c9d6`。左侧栏 `agents_bg` 由主控定为 `#edf0f7`，同一色相、比右边亮一小步：mantle `#e6e9ef` 和新底几乎一样亮，左右会分不开；往暗走一步（试过 `#dfe3ee`）会让左侧栏的沙箱青和标题栏胶囊的字低于 4.5:1。两个底都比 P5-188 时亮，之前压深的字和终端色保持不动、对比度只会更够。左侧栏透出桌面多少由用户自己的透明度设置决定，不在这条里。
  - 界面里按深色写的地方改成按主题深浅走：深浅看终端底色的 HSL 亮度（`Theme::is_light`），只有 Latte 是浅的；七套深色主题的结果和原来完全一样，每处按深浅分支的地方都有测试比对原来的算法。外框压暗得少（保留 92%，深色 55%）；阴影和遮罩在浅色下减半（`Theme::shade`）；失焦去色（P5-162）在浅色下亮度往白色收、保留 88%，底色只略变白、字变浅，像素宠物同样；终端的暗字（SGR 2）在浅色下往白色淡，不往黑色；侧栏卡片和看板、Cairn 的浮起框在浅色下用白色做面和顶边亮线（深色用文字色）；标题栏胶囊、右侧栏标签的几档底色和名字往正文色提的比例在浅色下另取一组（过原有的胶囊对比度测试）；活动格子图在浅色下越忙越深，最忙一级往黑色走到比强调色暗 1.18 倍；标签跑马灯的头在浅色下是工作色往黑色加深，不是近白；New Agent 面板下方那行按键提示在浅色下用正文色（遮罩加面板阴影把它的底压成中灰，淡字看不清）。
  - 浅色磨砂上的实心面（实现时查实）：GPUI 混合时透明度相加（Metal 的 alpha 混合因子是 One、One），半透明层叠在侧栏半透明的底色上，会比该有的更多地挡住磨砂、混进黑色；深色磨砂上看不出，浅色上半透明的白色卡片面反而比侧栏还暗、发灰。所以浅色主题在磨砂上，卡片的面（静止、悬停、选中）和活动面板的底是叠在侧栏底色上的实心色，不透出磨砂；暂停的卡片整张半透明画，浅色时不画自己的面，平躺在侧栏上（深色时它的面本来也几乎和侧栏一样）。系统磨砂按侧栏底色深浅切成浅色外观，核实无误。Latte 的磨砂参数：wash 0.45、lit 0.10、waiting 0.14、dim 0.64、dimmer 0.53，安静的字在最暗的选中卡片面（#d7cdef）上约 4.6:1、3.6:1。
  - 没做：终端里各家 agent 自己的配色（上一条的顾虑）不在本轮；Rosé Pine Dawn、Tokyo Night Day 不做，也不跟随系统深浅自动换主题。
- **再加三套官方浅色主题，Settings 里深色、浅色分两组（P5-176）**（用户 10-23 看了 Latte：“太cool了，还有两个事情，1: 把另外两个也做了，做好能和现在dark mode的数量一样（light theme的数量和dark theme的数量），2: Settings中dark theme和light theme最好能分开，你理解我意思吧？评估一下工作量。”主控建议先做三套官方浅色版、Settings 分组，Dune、Tide、Lagoon 的浅色版先出样稿：“接受你的建议。”确认 Dune、Tide、Lagoon 也要做浅色版：“对”。Settings 分组发来截图（上一组 Light Mode、下一组 Dark Mode，各一排主题卡片）：“类似这种。”选法和卡片：“只是分组摆放，还是选一个”；“保留现在的小窗口缩略图”）：
  - 新增 `tokyonight-day`（Tokyo Night Day，folke/tokyonight.nvim 的 day 配色，Apache-2.0，原作 enkia 的 MIT）、`rosepine-dawn`（Rosé Pine Dawn，MIT）、`kanagawa-lotus`（Kanagawa Lotus，rebelot/kanagawa.nvim 的 lotus，MIT），出处写在代码里。界面各角色照深色版的取法换成浅色版的对应色，终端 16 色、光标、选区照各家发布的浅色终端配色（tokyonight 的 kitty、rose-pine 的 alacritty、kanagawa 的 alacritty 和 kitty 光标）；达不到对比度的只往黑色调到刚好够，注释写明原值和新值。P5-175 的浅色处理按 `Theme::is_light` 对三套同样生效，没有给单个主题开特例、没加颜色键。
  - 实现时定（P5-176）：Rosé Pine Dawn 的侧栏用 overlay（#f2e9e1），不照 main 用 surface：Dawn 的 surface（#fffaf3）几乎是白的，卡片的白面浮不起来（P5-175 样稿也是 overlay）。Tokyo Night Day 和 Kanagawa Lotus 的侧栏底（bg_dark、bg_m3）比 Latte 的 mantle 暗，三套侧栏正文（`agents_text`）都压暗到标签胶囊上的名字够 4.5:1；Tokyo Night Day、Rosé Pine Dawn、Kanagawa Lotus 的强调色（`agents_accent`）压暗到右侧栏选中标签的图标够 3:1（Lotus 另为活动格子图一级比一级远）。终端的正文色照官方不变（P5-187 改了 Tokyo Night Day 的：用户 10-25：“tokoy night day其他都还好，就是字体蓝色的太多了”，看过样稿 `docs/设计稿/P5-187-TokyoNightDay正文色/` 选“甲 #343b58”。正文 `text`、亮字 `bright` 和终端第 15 色（亮白）从官方的蓝 #3760bf 改成 #343b58，即原作 enkia 的浅色版 Tokyo Night Light 的正文色；光标、链接、强调色和状态色照旧。Latte 照用户说的不动）。
  - Settings 的 Appearance 页：主题选择分上下两组，上面 `Dark` 七张、下面 `Light` 四张，小标题和现有分组标题一样，卡片样子不变，两组同样的列数；浅色组按它们深色版在深色组里的顺序排（`Preset::light` 配对、`Preset::groups`），Dune、Tide、Lagoon 的浅色版（P5-177）加进来时只是往前补，上下一一对齐。整个 Settings 仍只选一个主题。
  - 没做：Dune、Tide、Lagoon 的浅色版（P5-177）；跟随系统深浅；终端里各家 agent 自己的配色。
- **Dune、Tide、Lagoon 的浅色版，浅色主题凑齐七套（P5-177）**（用户 10-23：“1: 把另外两个也做了，做好能和现在dark mode的数量一样（light theme的数量和dark theme的数量），2: Settings中dark theme和light theme最好能分开”；主控确认 Dune、Tide、Lagoon 也要做浅色版：“对”；看了样稿 `docs/设计稿/P5-177-Dune-Tide-Lagoon浅色版/`：“接受你的设计”）：
  - 新增 `dune-light`（Dune Light）、`tide-light`（Tide Light）、`lagoon-light`（Lagoon Light），paddock 自己的主题。界面的底、侧栏、正文、两级淡字、线照样稿；选中底取样稿选中卡片叠在侧栏上的颜色；强调色、状态色等照深色版的角色从出处的浅色版取（Dune ← Gruvbox light 的 faded 色，强调是它的橄榄色 faded green；Tide ← Nord，强调是调深的霜蓝 nord8；Lagoon ← Everforest light，强调是调深的 aqua）。终端：Dune Light 用 Gruvbox light（常规色照样稿也取 faded，和亮色相同）；Tide Light 用 Nord（样稿调深的绿、黄、紫、青）；Lagoon Light 用 Everforest light 按 Lagoon 的槽位排（黑 bg3、两灰 grey2/grey1、白 fg；Everforest 自己的浅色终端黑白对调，白在浅底上看不清）；Tide、Lagoon 的亮色由常规色往黑色调 25%（深色版是往白色）。光标、选区照样稿。
  - 对比度照现有规矩只往黑色调到刚好够，注释写明原值和新值；样稿 Lagoon 的两级淡字（#5f7a73、#829a93）在侧栏上不够，调到 #566e68、#758a84；Tide、Lagoon 的强调色为过右侧栏选中标签图标 3:1 和活动格子图，从 #3b8ba3、#2f9474 调到 #33788d、#2a8367。P5-175 的浅色处理按 `Theme::is_light` 对三套同样生效，没有开特例、没加颜色键。
  - Settings 的 Light 组变成七张，Dune Light、Tide Light、Lagoon Light 排最前，和 Dark 组上下一一对齐（`Preset::light` 配对，测试按七对七逐位核对）。
- **各主题配色修正，只改颜色值（P5-190）**（用户 10-25：“你看一下主题的颜色搭配，看看还有什么地方不合适的。一块统计给我”，“我的想法是只改配色，不该任何代码中的东西。另外所有的主题都要查一下”；看过样稿 `docs/设计稿/P5-190-各主题配色修正/`：“照你的推荐写任务文件。”）：主控按代码里的颜色查了 14 套主题，只改颜色值、不动哪类东西用哪个颜色。Changes 的代码关键字（`agents_purple`）、代码正文（`agents_branch`）和强调色在浅色主题的左右两栏都到 4.5:1：关键字 Tide Light、Lagoon Light、Tokyo Night Day、Rosé Pine Dawn 压深到各自“启动中”那个色，Latte 改用压深的粉 `#9b4e87`（淡紫压深后和函数名的蓝挨得太近）；Tokyo Night Day 的代码正文 `#6172b0`→`#4d5a8b`；强调色 Latte、Tokyo Night Day、Rosé Pine Dawn、Lagoon Light、Tide Light、Kanagawa Lotus 往黑色压到刚好够，Dune Light 不改（压深后正好等于它的绿色）。光标对终端底要 3:1，Latte、Rosé Pine、Rosé Pine Dawn 改用各自的正文色；选区 Dune Light、Tide Light、Lagoon Light 往黑色压到和底色差 1.35 倍。测试 `code_links_cursor_and_selection_read_on_their_grounds` 把关。没做：浅色主题的黄色偏棕、字符串和数字色太近、agent 种类单色图标偏淡、Tokyo Night Day 类型名和函数名几乎同色、深色主题的两处灰字。
- **Memphis、Memphis Light 两套主题，深浅八对八（P5-194）**（用户 10-27 发了一张孟菲斯配色截图（黄 #FFC93C、粉 #FF8DB5、钴蓝 #2E5BE6、珊瑚红 #FF5A5F、薄荷绿 #A9E6C6、天蓝 #8DD3F6、淡紫 #D3BEFF，深靛描边 #25214A）：“能否增加一个额外的浅色主题。具体的color你可以从这个里面取。我的意思是增加一个light theme。”“另外能不能在设计一套对应的dark 孟菲斯。这样颜色就对齐了。”看过样稿 `docs/设计稿/P5-194-Memphis主题/`：“乙，深色照丙，写任务文件吧”）：
  - （深色版的颜色 P5-260 精调过，下面的深色取色是当时的，见文末 P5-260。）新增 `memphis`（Memphis，深色）和 `memphis-light`（Memphis Light，浅色），paddock 自己的主题，取色出自用户给的孟菲斯配色，照样稿：深色版（丙）深靛当底（终端 #1f1b3d、左侧栏 #25214a、选中卡片 #3a3466），暖白正文，亮色原样当状态色和终端色，钴蓝提亮成 #7a9bf5 当强调；浅色版（乙）暖白终端底、左侧栏整块奶黄 #ffe7a6、选中卡片淡紫 #f1e8ff、深靛正文，亮色只做大块的底，字和状态用同色相深一档，钴蓝当强调。只换颜色，孟菲斯的描边、硬投影、圆点花纹不做。
  - 对比度照现有规矩只调到刚好够，注释写明原值和新值：浅色版在奶黄侧栏上的空闲绿、出错红、卡住粉往黑色压一点；选区黄 #ffe39a 和底差不到 1.25 倍，往配色的黄挪到 #ffdc82（往黑色压会发灰）；`agents_purple` 从 #6d4bd1 微调到 #6f4bd1，让远程机器标记和钴蓝强调色隔开 30°。深色版磨砂的 `lit` 取 0.10（同 Dune；暖白正文太亮，0.12 时活动格子图的空格子和第一级分不开）。P5-175 的浅、深色处理按 `Theme::is_light` 自动生效，没有开特例、没加颜色键。
  - Settings 两组各八张，Memphis、Memphis Light 排在各组最后，上下对齐（`Preset::light` 配对）。
- **New Agent 改成主窗口里浮起的输入面板（P5-43，取代 P5-37 的独立窗口）**（用户 10-08：“新建agent的面板，选择了controller/Developer/Codex bulder之类的，再选下面的强度。上面的选定的焦点就丢了。而且我还是觉得这个新建agent的不好看，总给人一种10年前对话框的感觉。”主控截图指出旧感来自独立系统窗口（标题栏、固定 640×600 下半截空着）、框套框、描边方块预设、无含义的小色块、Cancel／Create 底栏、辅助文字多；出两种样稿 `docs/设计稿/P5-43-NewAgent浮层/`，用户：“选A”）：不再开系统窗口，主窗口压暗、中间浮出一块面板（照命令面板的做法），高度随内容。上面一行轻量预设标签（无方框，选中有底色）、右边名字小字可点开改；中间无内框的大输入框；底边胶囊：项目、合并的“种类图标 模型 · 强度”（点开一个弹出框里选种类、模型、强度；P5-99 起拆成种类、模型·强度两块）、打开位置，角色做成 Controller 开关；右下角 `</>` 看命令、圆形发送按钮（⌘↩）；去掉 Cancel 和底栏，Esc 关。预设记住点的是哪个：改了其中一项仍选中、标“edited”，可 Update preset 存回。P5-37 的功能（预设增删、项目列表、手改命令同步、标签规则、真实图标）照旧。
- **Settings 重新设计（P5-44）**（用户 10-08：“settings对话框也有这个问题。你也要重新设计一下，但是不要丢失任何现有的功能”；主控截图并盘点现有全部功能，出两种样稿 `docs/设计稿/P5-44-Settings再设计/`——A 精修的独立窗口、B 主窗口浮层——推荐 A，并建议 Colors 改名 Appearance、Advanced 并入新的 Agents 页（Refresh interval 一起挪过去）、Terminal 加实时预览、Revert／Save 改成只在有改动时浮出的保存条；用户：“选A，按你的建议，写任务文件吧”）：仍是独立窗口。左侧栏四页 General／Appearance／Agents／Diagnostics，配置文件路径放左侧栏底部；分组标题不再全大写，行在浅底卡片上、分隔线不通栏；数字改成步进器；Fallback fonts 改成可删的标签加 “+ Add”；Terminal 组上方实时预览（选中的终端字体、字号、行高）；改过的行前一个小圆点和 “Reset to <默认值>”（取代 `custom` 标记和 Default 按钮），要重启的标 “after restart”；主题改成七张缩略窗口卡片；自定义颜色默认只列改过的，“Show all” 展开全部分组；Diagnostics 两栏、每行状态点、Refresh 移到右上角；保存条（几处改动、Revert、Save ⌘S）只在有改动时浮出，Saved／Not saved／重启提示／磁盘冲突（Keep my edits／Discard my edits）显示在同一位置。现有功能一项不丢（清单见任务文件）。
  - 实现时定（P5-44）：保存条、关闭时的 Save／Don't Save／Cancel 都按“草稿和文件真的不同”算（数字按数值、列表按逐项比），改了又改回去的不算未保存；“和默认值不同”同样按数值比，带圆点和 Reset。颜色框清空即回到跟随主题（以前清空会在 Save 时报 invalid color）。输入不合法时，该行的框变红、标签下写出 Save 会给的原因（和 Save 用同一套检查）。保存条里 Saved／Nothing to save／Keep 之后的提示 4 秒后消失；Not saved、配置文件有问题这类错误留到下次编辑或点 ×，磁盘冲突留到点 Keep／Discard。步进器步长：界面字号、终端字号 1（最小 6），侧栏宽度 10，行高 0.1（最小 0.5），刷新间隔 250 ms（最小 250）；中间照样可以直接输入别的值。
- **界面样式统一（P5-45，改 P5-1 起的“分组头小号大写字”）**（用户 10-08：“按你的建议，统一改成首字母大写，写任务文件吧。另外2，3也做了”）：界面上的分组标题和小标签不再全大写，只首词首字母大写（命令面板和新标签／分屏弹层的分组、侧栏卡片小标签、Activity、Kanban 列名和 New task、Draft、Changes 的文件数）；左侧栏项目分组和命令面板 `/` 搜索的窗格分组是名字，原样显示。键帽、缩写和专有名词不变。新标签、分屏弹层、命令面板、Attention 里每个 agent 行名字前画种类图标（和标签页徽标同一画法），状态点挂在图标右下角；没有图标的种类仍只画状态点。命令面板里 Settings 的四页用各自在 Settings 侧栏里的图标。
- **agent 停掉后窗格自动关闭（P5-47，改“最后一个标签关掉后留一个空窗格”和“agent 不在了窗格里说一声”）**（用户 10-08：“停掉某一个agent之后。就停在一个空页面（有一些红字要attach之类的），我觉得这个体验很不好”“其实我就是不想右边出现空白+红字。”）：agent 一停，显示它的所有窗格（不论在哪个标签、怎么停的、同名重开的旧实例）自动关闭，照手动关窗格的规则（标签空了一起关、焦点移到相邻的）；左下角状态行提示 “<名字> ended”，几秒后消失。窗口里一个窗格都不剩时（含手动关最后一个标签）开一个 shell，目录同 ⌘N。启动时恢复布局，已不在的 agent 的窗格同样关掉。
  - 实现时定（P5-47）：只在 corral 成功读到名单时判断，名单里该 agent 已 `exited`、不在了、或同名换了实例（窗格知道实例时才比）才算停了；读名单失败不判断、不关。只看接入已经结束的窗格（接入中或接入着的不算），所以新开 agent 后一次早于它开始的读取不会关掉它的窗格；接入结束时立即再读一次名单，窗格一般在一秒内关掉。接入结束到关掉之间，窗格最多 3 秒不显示提示文字；corral 在接入前说 agent 已退出或换了实例，不再算失败（不用红字）。代价：崩溃时最后的输出看不到。
- **标签栏改成胶囊（P5-48）**（用户 10-08：“右边的tab标签太平淡了，我想换成胶囊式的。你要给我出一个设计”；主控出三种样稿 `docs/设计稿/P5-48-标签栏胶囊/`——A 实心胶囊、B 轨道分段、C 按状态着色——推荐“A 为主，加 C 的等你提醒”，用户：“标签栏按照你的建议走”）：主区域标题栏的每个标签是一颗浅底胶囊（全圆角），种类图标右下角挂状态点；选中的底色更亮、加一圈强调色细边，带分屏数和 ×；没选中的悬停时底色变亮、出 ×；等用户的 agent（Needs you）标签加琥珀色细边；暂停的变淡并带暂停符；溢出的 “+N” 也是胶囊，里面有等用户的就带琥珀点；“+” 新标签是圆形按钮。
- **标签胶囊改成按状态着色（P5-49，取代 P5-48 的“中性底＋只有等你的琥珀细边”）**（用户 10-08 看过 P5-48 后：“不是说那个胶囊颜色会随状态变化吗？”主控说明当时选的是 A 为主、只取 C 的等你提醒；用户：“C，然后现在没选中的还是之前的样子，这个可以改吗？”）：照样稿 `docs/设计稿/P5-48-标签栏胶囊/C-Status.dc.html`，胶囊底色跟 agent 状态走——干活中偏蓝、等用户偏琥珀（加细边）、有新回复偏绿、出错偏红、shell 和其余状态中性；没选中的胶囊底色要明显看得出是一颗胶囊；选中的用同色更深一档加同色细边（中性的用强调色细边）；颜色从主题的状态色取。
- **应用图标换成可爱多彩的马头（P5-58，取代 P5-20 的白猫头）**（用户 10-08：“logo依然需要设计，参考superlogical的”；10-09 给了 superlogical 图标截图，要“动物主题的”，主题从 cairn、saddle、paddock、drover 这几个项目名来；风格二选一：“要么是我给你的这种可爱多彩的类似superlogical这种的logo，要么是现在的这宗极简主义的。”看过马、高地牛、公羊 × 两种风格的样稿后：“1: 甲 2: 马 3: 可爱多彩”；看过四组配色 × 尖、圆鬃毛后：“Candy，圆鬃毛”；32 及以下用简化版、改用 SVG 加 resvg 画是主控建议，用户：“都同意，开始做吧”）：样稿 `docs/设计稿/P5-58-应用图标/`。macOS 图标网格的圆角方块，深靛蓝竖向渐变底；朝右的马头侧面，脸奶黄 → 粉 → 紫、后耳和圆头鬃毛粉 → 紫 → 蓝，一绺额毛垂到额头；柔和投影、左下暗、额头柔高光、右上亮边、鬃毛投在脸上的阴影；大黑眼睛两个亮点、腮红、鼻孔。32 及以下用简化版（去掉腮红、高光、亮边、脸上阴影，眼睛放大）。图标存成两份 SVG（`app/src/icon/`），用 GPUI 已锁的 resvg 画成像素；About 跟着变（P5-46）。**P5-72 换成彩色底**（用户 10-09 给了一张深蓝紫底、带亮光的图标截图：“现在的logo背景色是黑的。能不能做成这种类似彩色的？但是背景又不影响那个彩虹马”；看过 A 宝蓝、B 海蓝、C 暮紫三种底后：“好，按 A 做吧”，样稿 `docs/设计稿/P5-72-图标彩色底/`）：底改为亮靛蓝 `#4a47d8` → `#2b2496` → 深蓝紫 `#1a1260` 竖向渐变，左上一团淡蓝白亮光、右下一点紫光，亮边 12% 提到 18%；马一笔不动。底仍比马暗一截（最亮的亮光处也比脸暗），靠原有投影托出马；B 的青蓝底和鬃毛下端的蓝太近，所以没选。（P5-203 整个换成白底黑马镫，见下面 P5-203。）
- **退出和关窗格只在 shell 里有程序在跑时才确认（P5-66，改照 Saddle 的“有活着的 shell 就问”）**（用户 10-08 嫌 ⌘Q 每次都弹 “Quit paddock and end the running shell?”，选 B：只在 shell 前台有程序在跑时才问，停在提示符直接退出；10-09 看过主控的调查和方案后：“都按你的建议，开始做吧”）：⌘Q、主窗口关闭按钮（P5-220 起仅在没有菜单栏图标时，有图标时只收起、不问）、关窗格、关标签都只在 shell 里有程序在跑时才问——前台进程组不是 shell 自己（前台程序），或 shell 有自己进程组以外的子进程（后台任务，退出时会被一起结束；主控建议也算）；停在提示符、启动中、排队中的 shell 直接关。确认框每行写“窗格标题 — 程序名”。不设忽略单（`less`、`top` 在前台也问）。`paddock ctl close` 不跟着改，仍对每个活着的 shell 要确认（给 agent 用，关用户的 shell 前先问更稳妥）。
  - 关窗格的非 shell 子进程发 SIGHUP，shell 照旧向其进程组发 SIGHUP，3 秒后 SIGKILL 兜底保留；应用退出在 `on_app_quit` 中先向所有窗口、所有机器（含未显示的）的窗格子进程发信号，再逐个回收，各窗格的 3 秒宽限期重叠，不再每个窗格重新等 3 秒（仍有逐个回收的少量开销，不是整个退出的严格上限）；agent 只断开 attach，仍留在 corral 中运行（P5-138，不改变退出确认）。
- **Kanban 显示主控自己做的活（P5-67）**（用户 10-09：“现在主控干活的时候，kanban看不到是主控在干活。”主控列了三种认法，用户选“A 任务文件写一行”，显示选“头像加实时状态”）：主控自己做的活在任务文件开头写一行 `执行：主控`（只认开头，和 `依赖：`、`待用户：` 一样）。这件活在 In progress、又没有带 `task` 标签或在它 worktree 里的 agent 时，卡片把这个仓库的主控当作它的 agent 显示：头像、名字、实时状态，主控等用户时卡片标 Needs you。只影响显示：卡片在哪一列照旧由 worktree、完成记录、合并、收尾决定，主控的回复以 DONE 结尾不会把卡片推进 To review。卡片的悬停按钮对主控只给 Go to agent，不给 Show changes（Changes 显示 agent 自己的目录，主控的是主仓库，不是这件活的 worktree）。主控同时挂着几件活时，每张卡片显示的都是主控此刻的状态。
- **任务弹框选执行方式，卡片按优先级加左边色标（P5-69，补上 P5-60b 没做的 Done by，扩 P5-67 的 `执行：` 一行）**（用户 10-09 看过 P5-60b 后：“我记得之前咱们讨论过要加自己做还是派出去做的，这个也可以写到任务表里面，我觉得这个是不是也要拿出来让用户选”；主控给“默认派出去”和“三个选项”，用户选“三个选项”。又问“现在任务的重要性什么的有没有可以一眼能看出来的”，主控给四种，用户选“卡片左边一道色标”）：
  - `执行：` 一行三种状态（只认文件开头，半角冒号也认）：没写＝主控定（主控逐件判断派不派，老任务照旧）；`执行：主控`＝主控自己做（P5-67 的显示照旧）；`执行：派出`＝派给 agent，看板显示和没写一样（不把主控当它的 agent）。别的值按没写处理，开头有好几行按第一行算；两种都照 P5-60a 的格式检查在该查的卡片上标问题（说明应写 主控、派出 或 swarm）。第四种 `执行：swarm` 见 P5-274。
  - 任务弹框在 Priority、Waits for 旁边加 Done by 三段：Controller decides（默认）／Controller／Agent，样子照 Priority。新建写在 `依赖：` 之后、`优先：` 之前，主控定不写这一行；编辑时读出现有的值，改了照 `依赖：` 的做法就地改、补到开头那一段末尾或删掉，没改就不动那一行（认不出的值没改也留着）。Show file header 跟着变。
  - Queued 和 DRAFT 卡片（窄面板的行、加宽后的方块）左边缘一道竖条：高用 High 小标签的红，低用 Low 小标签的淡色，中不加；High／Low 小标签保留，其余列不加。
- **Settings 改了立即生效，去掉 Save（P5-56，改 P5-44 的保存条和关窗确认）**（用户 10-08：“settings现在修改之后还要save。我需要修改就起效。”10-09：“注意下坑，有些如色彩这种不一定修改的有效，要注意fallback（不但是颜色可能其他也有）。”四项都选主控建议）：点选类（开关、宠物、主题卡片、字体列表、步进器、Reset、Fallback 标签增删）点了就写进配置文件、主窗口立即用上；输入框类（数字、颜色、corral command）敲的时候只在 Settings 里预览，回车、离开输入框、关窗口、退出时才生效，Escape 退回正在用的值。每次都套在磁盘上此刻的文件上写（只写改过的键、保留注释、整份校验通过才写），别处改过的内容保留，不再有磁盘冲突提示；Settings 回到前台时重读文件。不合法的值不写，离开时框里退回正在用的值，保存条写 “Not valid, so not changed: <名字>.”；配置文件本身坏了（打不开、不合法、有不认识的键）绝不覆盖，改动退回、保存条说明。数字除步进器的下限外加上限：界面字号 6～24、终端字号 6～72、行高 0.5～3、侧栏宽度 10～560（和拖动侧栏的上限一致，P5-68；原定 800）、刷新间隔至少 250 ms，直接输入超出算不合法。侧栏宽度比当前界面字号下的最小宽度窄时按最小宽度写入，Settings 显示的就是实际宽度。换主题照旧清掉自定义颜色（点当前主题也算），保存条写 “Switched to <主题>; <N> custom colors cleared.” 加 Undo，点了恢复原主题和原自定义颜色，下一次写入后 Undo 消失。没装的字体（Fallback 标签、终端或界面字体）标 “not installed”，照样写进文件。去掉 Save／Revert、⌘S、关 Settings 窗口和退出时的 Save／Don't Save／Cancel、磁盘冲突的 Keep／Discard；保存条只剩提示（要重启的、换主题清了颜色的、不合法、文件坏了、写不进去）。要重启的两项照旧标 “after restart”。
- **窗格改成独立面板，每个窗格都有标题行（P5-59，改 P5-17 的窗格卡片和“只有分屏才有窗格标题”）**（用户 10-08：“现在主界面几个区域的轮廓线还是不明显（或者说不优雅），照着superlogic的图做。”10-09 给了 superlogical 截图：“p5-59这个我其实想要的是图中这个terminal中几个区域的这种分割。”看过样稿 `docs/设计稿/P5-59-窗格面板/`：“选A，单窗格也要标题行”）：
  - 侧栏列以外的窗口底色（窗格周围和窗格之间、旁边的标题栏一段；收起成窄条时标题栏整行）比终端底色暗一截：终端底色各通道乘 0.55，七套主题都比终端暗（`Theme::frame`）。侧栏列照旧是侧栏底色（或系统侧栏材质）。（P5-95 改：系统材质在时这一层和侧栏连成一片磨砂，深色外框只在全屏时用。）
  - 每个窗格一块 12pt 圆角面板，底色取终端背景；面板之间的缝和面板到窗口右边、底边都是 8pt（拖缝调大小、双击恢复对半照旧）；亮边用文字色，9%，有多个窗格时当前窗格 20%。右侧栏卡片、左侧栏、标题栏上的东西、标签胶囊不变。
  - 每个窗格都有标题行（单窗格、放大的窗格也有），高度照旧：种类图标带状态点、粗体名字（照标签的短名规则）、淡色的会话题目、更淡的目录。会话题目是窗格里程序用 OSC 0／2 设的终端标题（Claude Code、Codex 设成会话主题），去掉开头的状态符号（转圈的点字、✳、◐、· 之类和空白），没有就不显示；只 agent 窗格有。shell 窗格写前台在跑的程序名（P5-66 的检测，取第一个），停在提示符写 shell 名。挤的时候先从中间截短题目（剩不到三个字就不显示），名字始终完整，再从开头截目录。
  - 右边四个按钮：左右分屏、上下分屏（各打开分屏框并默认那个方向，框挂在按的按钮下）、放大／还原、关闭；当前窗格的照常亮，其余窗格的很淡（40%），悬停窗格时变亮。
- **侧栏 agent 卡片浮起来（P5-51，改 P5-18 卡片的底和等你的边）**（用户 10-08：“整体界面再次美化细化（左侧agents中的每一个agent的卡片按照superlogical的界面做）”；10-09：“我现在是觉得左侧的agents区域中的各个agent现在比较flat。没有那种浮在上面的层次感。”看过样稿 `docs/设计稿/P5-51-agent卡片层次/`：“选A。”）： 磨砂侧栏上（P5-51b，用户 10-09 看截图后同意）：卡片的面是半透明的，GPUI 的外投影铺在整张卡片底下会透出来、把卡片压暗，所以磨砂下不加外投影，改用面里顶边亮线、底边暗线表现立体，面的亮度提到 1.45 倍；全屏（面不透明）照旧带投影。（P5-227 改：没有卡片框、投影和平时的底了，见文末 P5-227。）
  - 每张卡片有自己的面：文字色 5.5%（全屏时叠在侧栏底色上成实色，状态点的圈照旧和面同色）、文字色 7% 的细边、顶边内侧一道 1pt 文字色 7% 的亮线（GPUI 的内阴影，和顶边叠在一起，顶边比两侧亮）、下方一道紧的和一道柔的黑色投影（下移 1／6pt，模糊 2／14pt，30%／18% 量级）。卡片之间 8pt（原来 2pt）；分组头离上一张卡片、离自己第一张卡片的距离不变。
  - 选中：磨砂时主题色（`agents_accent`）11% 的面，全屏时照旧用主题的选中色（Lagoon 下两者几乎一样，和窄条方块一致）；主题色 42% 的细边；亮线 10%，投影更深更远。
  - 悬停（非选中）：面 8.5%、边 11%、亮线 9%，投影更大更远，靠投影显出微微上浮；卡片本身不移动，布局不跳；悬停是直接切换、没有动画，所以“减弱动态效果”下也一样。
  - 等你：琥珀边 34%（原来 22%），面在普通卡片的面上照旧加琥珀，其余同普通卡片；选中又等你时用琥珀边。暂停：没有投影和亮线，面 3%、边 5%，整体照旧变淡（P5-33）。
  - 头像、状态点、文字和排版不动；窄条方块、侧栏头部、底部、Activity 格子图不动。圆角照旧 12pt。B（不透明实色面、上亮下暗两道边、大投影、光晕）没做。
- **Activity 叠在 agent 列表上、半透明（P5-70，改 P5-32 的“agent 列表下”一块面板）**（用户 10-09 给了侧栏截图：“注意下被那个提交记录的卡片挡住的。我想让这个提交记录的卡片投下去，能模模糊糊的看到被挡住的agent。”主控说明 GPUI 没有模糊身后内容的功能，出样稿 `docs/设计稿/P5-70-Activity毛玻璃/` 三张，推荐方案 1，用户：“好，按方案1做”）： 底栏（设置图标那一行）也叠在列表末尾上，用和面板一样的半透明底，卡片滑到底栏后面也隐约可见（P5-70b，用户 10-09：“提交记录的那个卡片下面还有一截，那一截能半透明吗？”）。磨砂侧栏上改回（P5-75，用户 10-09 给了截图：“我箭头最底下的也在左侧但是没有和上面的保持模糊的效果”，同意主控建议）：磨砂时侧栏透明，78% 的深底成了一条暗带，而 GPUI 不能模糊身后内容，所以磨砂时底栏不画底色、透出磨砂，卡片列表到底栏上沿为止（不滑到底栏后面，照旧滑到 Activity 后面），列表末尾留出的高度少一行底栏；全屏照 P5-70b。（P5-227 改：面板去掉边线，底比 workspace 的再深一档，见文末 P5-227。）（P5-243 改：不再是盖在列表上的面板，列表到它的字上面为止，见文末 P5-243。）
  - 列表一直延伸到底部 footer 上面，Activity 叠在列表底部之上，位置和原来一样；列表末尾多留出 Activity 的高度和原来的间距（列表自己的 10pt 加面板上方 4pt），最后一张卡片能完整滚到 Activity 上方。面板高度由各行的固定高度算出（标题行、脚注行按字号的 1.3 倍取整固定），折叠／展开、界面字号、侧栏宽度变了，留出的高度跟着变。
  - 面板底色改成侧栏底色稍往文字色靠（全屏 2.5%，磨砂取 `lit` 的 0.35 倍），78% 不透明，磨砂和全屏一样；后面滚过去的卡片隐约透出，格子、文字、边照旧。
  - 面板上沿原有一段 28pt 的渐变（面板底色从透明到 78%），P5-73 去掉：GPUI 没有遮罩，渐变只能画成和面板同宽的直角长方形，卡片面比面板底亮时就是压在卡片上的一块暗色（用户 10-09 给了截图：“agent卡片滑下来的时候，提交记录卡片会出现我箭头所示的一块黑色。”）。现在卡片直接滑进面板后面，面板靠自己的圆角、细边和半透明底与卡片分开。
  - 鼠标：点在面板上的不会穿到下面的卡片，在面板上滚动也不滚列表（和原来一样）；面板自己的悬停卡片、折叠、点击照旧。
  - 没做方案 3（错开的淡影）；卡片、窄条、footer 不动。
- **Kanban 改成卡片（P5-71，改 P5-29 起窄面板的行和加宽后的方块；卡片、标记胶囊、草稿虚线框、等你的琥珀边和两行底块、底部细线、DONE 里的大卡片已由 P5-113 改成框里的条，见下一条）**（用户 10-09 给了现状截图：“kanban这边的界面能否再美化一下。要精细，要优雅。”主控列了现状的问题——没有卡片、附属信息漂着、标记不统一、`..` 和 `…` 混用、空分组箭头不一致、“1 need you”、长说明顶到边被切——出样稿 `docs/设计稿/P5-71-Kanban美化/` 两张，用户：“A”）：
  - 每件活一张卡片，窄面板和加宽五列用同一套：照左侧栏卡片在磨砂上的样子（P5-51b）：文字色 5.5% 的面、7% 的细边，面里顶边一道 7% 的亮线、底边一道黑色 25% 的暗线，不加外投影（面是半透明的，外投影会从底下透出来）；悬停面 8.5%、边 11%、亮线 9%，卡片不动。圆角 10pt，卡片之间 6pt，内边距上下 10、左 14（留给优先级色标）、右 12。
  - 卡片里：第一行编号小标签（等宽小字、淡底）、格式警告（P5-60a）、右边时间；标题最多两行，长了 “…”；标记统一成胶囊排在标题下一行：Draft（细边）、High（红底）、Low（淡底）、Waits for（淡底带链接符号）、Dropped（细边，悬停写原因）。草稿：虚线边框、面 3%、边 12%，不带亮线暗线，标题稍淡，不再整张变淡（GPUI 支持虚线边）。Queued 和 DRAFT 的优先级色标照旧在左边缘（P5-69）。
  - 在做、待审、已合并：卡片底部一道细线隔出 agent 一行（头像带状态点，点的圈取卡片的面；名字、状态、分支、增删），待审再一行主控（P5-29d）。悬停时右上角一个小底托放按钮（打开任务文件、跳到 agent、看改动，Clear、Set priority、Edit 照旧的规则），时间让给它：有 agent 一行的移到那一行末尾，没有的悬停时不显示。Clear、改档的就地确认照旧在卡片里。
  - 等你：卡片一圈琥珀边（34%）、面带一点琥珀；卡片里一块淡琥珀底，粗体 “Needs you” 后面跟 `待用户：` 的内容，一段字、最多两行、长了 “…”；只因 agent 等用户而标的只写 “Needs you”。标记里不再有 Needs you 胶囊。
  - Done：普通的是一行紧凑行（编号、标题、时间，不是卡片），等你的、Dropped 的仍是卡片；组头件数写 “3 of 130”（原来 `5 / 73`）；Show all 是一颗胶囊按钮（带箭头），点了照旧展开、收回。
  - 分组标题：折叠箭头、色点（P5-114 改成圈）、名称、件数胶囊；空分组只留一行淡标题，不带箭头、点了不折叠（组头悬停的说明照旧）。
  - 顶部：“1 needs you”（2 以上 “need”）放进淡琥珀胶囊；“+” 做成圆按钮；仓库名照旧，main 放进等宽小胶囊；in progress、to review 的计数照旧。
  - 和别的文字挤在一行的字（Done 行的标题、agent 名、分支、状态）由 paddock 量好宽度自己截、用 “…”：GPUI 自己的省略号在和别的东西共用一行时会算错，露出 `..`（左侧栏早就这样做）；挤的时候分支先让，留到所在空间的四成再让名字，最后才截状态。单独占行的（标题、等你那段）交给 GPUI 截。
  - 列怎么推、读什么、写什么都不变；不做 B（精修列表）、不加拖动。
- **看板卡片收成框里的条（P5-113，改 P5-71 的卡片；竖条、草稿虚线小圈、Dropped 胶囊、编号的样子已由 P5-114 改，见下一条）**（用户 10-15 发来截图：“现在的卡片给人感觉太空了。重新设计一下”；主控查到编号、标题、记号各占一行，只有一个 Draft 的卡片也三行高，DONE 里一行和大卡片混着，P5-90 的 Needs you 第二行右边被切、没有 `…`；样稿 `docs/设计稿/P5-113-看板卡片收紧/` 甲（卡片收紧）、乙（一栏一个框），用户：“选乙。我喜欢乙”，样稿外主控拿主意的几处用户：“都同意”）：
  - 窄面板每个分组展开后一个框（文字色 3.5% 的面、7% 的边、圆角 10），里面每件活一条，条间一道细线，鼠标所在那条一层 4% 的淡底、它上下的细线不画；不再有每件一张卡片、亮线暗线、草稿虚线框、等你的琥珀边和面。DONE 不加框，条和细线照样，左右缩进和框里对齐。加宽五列：每列本来就是框，里面照样是条和细线。
  - 一条：窄面板里编号单独一栏（等宽小字、淡色，宽度取看板上最宽的编号，标题对齐），标题在右（最多两行），最右边格式警告、Dropped、时间；加宽后格子太窄，编号和这几样放在标题上面一行。标题下面的东西从标题左边缘起排。
  - 草稿：编号前一个虚线小圈（悬停说明 Draft），标题淡一些。优先级只用左边那道色标，不再写 High、Low 胶囊。
  - Waits for：标题下一行，链接符号加字，小字、淡色。Needs you：标题下一行，琥珀粗体 “Needs you” 后面跟 `待用户：` 的内容，一行，由 paddock 量宽度截、加 `…`（GPUI 自己截两行时字会跑出底块），悬停说明写全文。
  - 在做、待审、已合并：agent 一行和待审的主控一行放在标题下面，不再用细线隔出底部。DONE 一律一行（Dropped 的标题更淡、时间前写 Dropped 小胶囊；等你的下面加 Needs you 一行）。
  - 悬停按钮的小底托、就地确认、点一条的行为、分组标题、顶部、读什么和列怎么推都不变。
- **看板每件活前面的圈表示状态和优先级（P5-114，改 P5-113 的竖条、草稿小圈、Dropped 胶囊和编号，P5-71 分组标题的小点）**（用户 10-15：“kanban中的任务编号不好看清和识别。而且Queued In progress To review Merged Done我觉得几个状态也不太明显。另外不需要要最左边的竖状条了……把颜色挪到那个圈圈上。你觉得如何？”样稿 `docs/设计稿/P5-114-看板圈和编号/` 甲（圈只管优先级）、乙（圈管状态），用户：“可以的，但是要注意适配不同的主题哦。我选乙”）：
  - 每件活编号前一个 13pt 的圈，样子跟着栏：Queued 空圈（草稿虚线），颜色是优先级（High 红、中 `muted`、Low `dim`）；In progress 蓝色半圈；To review 黄色大半圈；Merged 绿色实心带勾；Done 灰色实心带勾；Dropped 灰圈带斜线，不再有 Dropped 胶囊。悬停圈：草稿写 Draft，Dropped 写原因，别的写状态（Queued 有优先级的写 `Queued · High`）。去掉左边竖条，优先级只在圈上。
  - 主题：颜色全取主题的角色色；勾是图形里镂空的（SVG mask），透出所在位置的底色，不另取背景色。7 个内置主题都截图对过。
  - 编号：等宽 12 号、`muted` 色、稍粗。分组标题和加宽后的列头前面换成同样的圈（空分组淡到 45%），名字 13 号。
  - DONE 不再整条变淡（P5-114a；用户转来提醒：“DONE 栏整条照旧变淡到六成左右……R8、R7 这类编号可能还是偏淡”）：编号和别的栏一样亮；标题只靠颜色变淡（`dim`，Dropped 再淡到七成，等你的照旧 `muted`）；圈、时间照旧，不叠透明度。
  - 窄面板分组的外框照 Cairn 的外框（P5-116；用户：“kanban中queued的那个外框和cairn中的那个外框样式不一样。”“我说的只是那个外框的样式，里面不用动”）：离面板边 8pt（原 12），边加深到文字色 12%（原 7%）；颜色留灰，不用强调色（强调色在 Cairn 里专指下个会话会带上的那几条）；分组标题和 Show all 的位置不动，框里不动，加宽五列不动。（框的样子已由 P5-117 改成凸起，见下一条。）
  - 分组的框和 Cairn 的 Next session 框一样凸起来（P5-117，改 P5-116 的框和 P5-110 那个强调色的框；用户：“我想要的是那种凸出来的感觉。不管是kanban的还是cairn的。理解吗？”“为什么两个不能一致呢？”看过样稿 `docs/设计稿/P5-117-外框凸起/` 的轻、重：“重的。开始做吧”）：两处共用 `app/src/raised.rs`，都是灰的。面不透明，是右侧栏卡片底色（终端底色）上叠 5.5% 的文字色；边文字色 12%；顶边内侧一道文字色 12% 的亮线、底边内侧一道黑色 40% 的暗线（照 P5-51b 左侧栏卡片）；框外两层投影：近的往下 2pt、糊 3pt、黑 45%，远的往下 8pt、糊 20pt、黑 35%（P5-186 用户 10-24：“我觉得右侧sidebar这个z太大太突兀了……不要这么突兀。”看过样稿 `docs/设计稿/P5-186-右侧栏凸起框减轻/` 选“甲 · 轻”，深色也一起改：近的改为往下 1pt、糊 2pt、黑 20%，远的往下 3pt、糊 8pt、黑 12%，浅色主题照旧再减半；面、边、内侧两道线不变）。框里的条悬停时的头像底跟着换成这个面。只改窄面板的分组框和 Cairn 的 Next 框；加宽五列、Cairn 别的记录、框里的东西（包括 Cairn 框里强调色的条间细线和 `→ Next session starts from these` 那行）都不动。
  - 窄列表为 0 的栏并成一行、Queued 行尾小标（P5-185，改上面“空分组只留一行淡标题”；用户 10-24：“那就使劲想一下这个主界面。看看还有哪些可以更加精细调整的地方”，看过样稿 `docs/设计稿/P5-185-看板空栏并行和优先级小标/`：“6 乙 7 甲”）：In progress、To review、Merged 中为 0 的不再各占一行，并成一行 12 号淡色小字，每栏是它 11pt 的淡圈加 `<栏名> 0`（悬停说明照旧），放在其中第一栏原来的位置，各栏先后照旧；哪栏有活回到自己的一行，三栏都有活时没有这行；Queued、Done 为 0 时照旧。Queued 组里的行（不含 Loop 框）在行尾加小标：草稿虚线框的 `Draft`，High 红底、Low 淡底，中不标，`Draft` 在前；圈照旧，标题照原规则截断。加宽五列不变。
- **Queued 里写了 `待用户：` 的任务合成一组（P5-191 归组，P5-193 改成不分理由；用户 10-26 先看过同因归组、逐件一行和只列前 5 件三种样稿后选甲，canter 的理由写法各异、分出好几组后说“现在的needs you太乱了，各种needs you”“不要搞这么复杂”，同意“所有 Needs you 合成一个组，不按理由文字分”）**：
  - 只归 `listed(Queued)` 里 `Card::asks` 有内容（去空白后非空）的任务，草稿参加，Loop 框不参加；只因 agent 等用户而没有文字的不参加。不比较理由文字，全部归进同一组；两件以上才成组，单件照旧。Queued 的排序不变：组占最早成员的位置，成员在组内保持原顺序，其余任务相对顺序不变。
  - 组头是淡琥珀底、琥珀细边和圆角的一整块可点区域：折叠箭头、粗体琥珀 `Needs you`、琥珀件数小签，不写理由，不带悬停说明。默认收着，下面一行淡色小字按成员顺序用 ` · ` 连接标题，放不下截断。展开状态只记在本次运行里，重启收着。
  - 展开后成员一件一行，标题一行截断，不再各画 Needs you 和 Waits for 行；标题悬停写这件的理由全文（`Needs you: <理由>`）。窄列表仍有圈、编号及行尾依赖、`Draft`／`High`／`Low` 和格式警告，加宽五列是圈、编号和标题。成员的悬停操作及就地确认照旧，确认行留在该成员下面；清到不足两件自然散组。Queued 整栏收起时仍只列 Needs you，并使用同样归组。顶部计数、Needs you 来源、Loop、其他栏和 DONE 都不变。
- **侧栏 agent 卡片加展开箭头（P5-74，补 P5-1 的“点选中的卡片展开详情”）**（用户 10-09：“我点中这个收缩的agent之后，还要再点击一次才能展开，这个有没有更好的交互设计？”“反之也是一样的道理”。主控给了 A 展开箭头、B 选中即展开、C 点一下切换并翻转三种，推荐 A；用户：“我觉得A可以，但是箭头的位置和样式要搞的和现在的比较和谐。”看过三种放法的样稿 `docs/设计稿/P5-74-卡片展开箭头/`：“我喜欢1.”）：卡片第一行最右边、时间后面一个小箭头（18pt 方块、圆角 5、淡色细线，悬停一层文字色 8% 的淡底，悬停说明 Show details／Hide details）。收起的卡片朝下，只在鼠标在卡片上时出现；展开的朝上，一直出现；位置一直留着，时间不挪，名字的可用宽度扣掉它。点箭头只展开或收起这张卡片，不切换 agent，选没选中都一样；点卡片别处照旧（没选中的切过去，选中的再点切换展开）。没选 B：选中跟着展开会让列表随切换跳动、用标签栏或快捷键切换时侧栏也跟着伸缩，也不能同时展开几张。
- **分屏的标签把各窗格的图标叠成一摞卡片（P5-76，改 P5-48 的“种类图标＋分屏数”）**（用户 10-09 给了一张别家标签栏的截图：“如果右侧开了多个窗口，每一个窗口都是一个agent或者agent和shell之类的混合着，我需要这个pan的胶囊里面使用stack的方式显示这个pane中所有的图标。”主控问了五处，用户：“1: 可以去掉，但是现在谁激活就把对应的图标放在最前面 2.接受你的建议 3. 接受你的建议 4.接受你的建议 5. 接受你的建议”；样稿 `docs/设计稿/P5-76-标签图标叠放/` A 卡片摞、B 剪影错开，用户看第一版 A：“你再好好看看我给你的截图，是有一定倾斜角度的。显得比你的设计灵动”，改成前卡歪着后：“可以，按 A 写成正式任务文件”）：
  - 标签里有两个及以上窗格时，胶囊最左边是一摞卡片：每个窗格一张，18pt 见方（随界面字号）、圆角 5、描 1.5pt 深色边。当前窗格的卡片在最前面、逆时针歪 6°；其余按分屏位置（从左到右、从上到下）立着排在后面，各往右错开 4pt。最多 3 张（前 1 后 2），窗格再多不再加宽；第三张压暗两成。焦点换到别的窗格，最前面的卡片跟着换。
  - 前卡：原图本身是方块的（app 图标）就画原图；单色剪影画在种类颜色的底上，剪影用浅色；不带底的彩色原图（如 Pi）画在浅底上；shell 是深灰底、浅色终端；空窗格和没有图标的种类只有底色。后面的卡片只是色块：方块原图取它像素的平均色，其余用种类颜色，shell 用中性灰。
  - 颜色从主题取：深色边取窗口底框色和文字色里较深的一个，浅色取文字色和终端底色里较浅的一个，浅色主题下边也是深的。
  - 状态点只挂在前卡右下角，不跟着歪，颜色照旧；等用户的标签照旧靠胶囊的琥珀色细边。去掉标题后面“分屏图标加窗格数”的小胶囊，“N panes” 悬停说明移到这一摞上。选中和没选中的标签都这样画；只有一个窗格的标签照旧。标签宽度按这一摞算（18pt，每张后卡加 4pt），不再算小胶囊。
  - 画法：GPUI 不能旋转普通元素，卡片用路径画旋转后的圆角方块，剪影用 SVG 元素的旋转，原图在包成 SVG 文档时加旋转、圆角也在文档里切。
  - 不做 B；“+N” 菜单、窗格标题行、侧栏卡片里的图标不变；不加动画。
- **开始打字时，在输入框角上亮出正在给哪个 agent 打字（P5-77；位置、亮起的样子和亮多久已被 P5-77c 改掉，见下）**（用户 10-10 先提：“假如左侧有很多agent。我的希望是当前选中的agent自动展开。其他没选中的如果是展开状态就自动收缩起来。”主控提醒这是 P5-74 没选的 B，用户：“我现在的痛点主要是有时候有多个agents（有idle的有working的）的时候，我还是有时候会把本来要送给某一个agent的prompt敲给另外一个了。如果不用这种方案，你也可以像一个更好的”“假如我现在激活的是agent1， 但是我突然想在agent2中有一个想法和他讨论，这时候我会下意识的输入到agent1中，而不是先切换到agent2,然后输入。这是我的主要痛点”。主控提出在开始打字的那一刻、输入框旁边亮出“这是谁”，样稿 `docs/设计稿/P5-77-打字对象名字条/` A 底边名字条、B 输入框角上的名字签、C 只在开始打字时出现，用户：“我觉得B比较好。你觉得呢？”主控说明 B 只能跟终端光标走、“停了一阵”定为 10 秒没在这个窗格打字、不加 Settings 开关，用户：“确认用B，写任务文件吧”）：
  - 名字签：当前窗格（键盘输入去的那个）显示的是 agent 时，在它的终端区域上叠一枚胶囊，22pt 高（随界面字号）。平时很淡：半透明的种类图标和 agent 的完整名字（如 `paddock/main`），底色取终端背景，细边是文字色的 14%，字 11pt，用最淡的那档文字色。亮起：底色是强调色 22% 盖在终端背景上，边是强调色 60%，带一点投影；内容是强调色的 `To`、种类图标、粗体亮色的名字、`· 会话题目`（和窗格标题行的题目同一个来源；没有题目就只有名字）。太宽时题目从中间用“…”截，名字始终完整，整枚不超出终端区域。颜色都从主题取：强调色、文字色、标题行题目的颜色、最淡的文字色。
  - 什么时候亮：这个窗格 10 秒以上没有打字，或者换了打字对象（P5-77b，见下一条），再打下第一个字的那一刻亮起，保持 1 秒，再用 0.4 秒淡回平时的样子（亮的那枚盖在平时那枚上面淡出）；接着连续打字不再亮，每个窗格各算各的。算打字的是从键盘送进程序的文字：按键打出的字母、数字、符号、空格，输入法组字和上屏，⌘V 粘贴。不算：只按修饰键、带 ⌘ 的快捷键、方向键、功能键、回车、Esc、Tab、退格、Control 组合键（这些不带文字，由终端自己编码），鼠标操作（拖文件进来也不算），程序自己的输出。
  - 放在哪：paddock 看不到程序画的输入框，只知道终端光标在哪一格，所以位置只能跟光标走，不去认终端里的画框字符。名字签贴着终端区域右边留 10pt，竖直居中在光标所在行的上一行（Claude Code 单行输入时骑在输入框的上边框上）；光标在第一行、或往回翻历史时光标那一行不在画面里，放在终端区域右下角。光标换行时跟着走。
  - 不碍事：名字签不接鼠标（点击、拖选、滚动照旧落到终端上），不改终端的行数列数，不拦按键。shell 窗格、空窗格、不是当前窗格的窗格、agent 已经不在的窗格没有；窗口不在前台时照平时的样子画，不亮。
  - 没做：A、C；原先提的“选中的卡片自动展开、其余收起”（用户说明痛点是敲错对象后，改用这一条）；Settings 开关；不切换就把话送给别的 agent 的输入框。左侧栏卡片的展开规则、标签栏、窗格标题行不变。
- **换了打字对象之后的第一个字一定亮（P5-77b，补 P5-77 的“每个窗格各算各的”；P5-77c 起每次开始打字都亮，这条只剩“换对象时收回”）**（用户 10-10 用过 P5-77 后：“感觉有时候该亮的时候没有亮。”“现在paddock倒是还挺好用的，但是隔壁的codex-1一直都不行。其他的两个claude时好时坏。就是这种问题通常发生在切换agent之后。”原因：只有一个窗格时，在侧栏点别的 agent 是同一个窗格换着显示，而“上次打字的时间”按窗格记，在一个 agent 里打完字 10 秒内换成另一个再打字不亮。主控提了改法，用户：“可以，开始做吧”）：打字对象是“当前窗格和它显示的 agent”；键盘交给当前窗格时对象和上一次不同（同一个窗格换成另一个 agent、切标签、分屏里换焦点、关掉窗格后焦点移到相邻的），这个窗格接下来的第一个字一定亮，不管隔了多久；对象没变时照旧是停满 10 秒后的第一个字亮。没加“每按一次回车，下一条的第一个字也亮”。
- **名字签亮起时跟着光标、变大、滑出，打字期间一直亮（P5-77c，改 P5-77 的位置、亮起的样子和“亮 1 秒”，取代 P5-77b 的“换对象必亮”；位置已被 P5-77d 改回右边，见下）**（用户 10-10 用过后：“现在可以了，感觉还可以，就是现在弹出的位置还有效果不太明显。这个要讨论一下。”主控分析名字签在窗格最右边、离光标一千点左右，亮起只是颜色变一点，只亮 1 秒；用户：“做一张能打字的样稿吧”。样稿 `docs/设计稿/P5-77-打字对象名字条/D-Try.dc.html`，用户试时问“这个灰色的会一直顺着字走吗？”，主控答可以拆开；用户：“我觉得D那个还不错。”“D，跟着光标”。其余选项用户没提，按样稿默认值；任务文件给用户看过：“可以，开始做吧”）：
  - 平时那枚（灰色的）：样子不变，从右端挪到左端（离终端左边 10pt），不跟着字走。
  - 亮起的那枚：左边对齐光标所在的那一格，打到哪跟到哪，快到右边时整枚往左让，不超出终端区域。28pt 高、13pt 字、图标 14pt（随界面字号）；底色是实心的强调色，字、图标剪影用终端背景色（`To` 和题目八成不透明，名字粗体），带投影。亮起时从下面 10pt 处滑上来并淡入，0.2 秒，先快后慢；GPUI 的元素不能缩放，样稿里那一点放大的弹性没做。
  - 亮多久：只要在打字就亮着（算打字的照 P5-77：按键打出的字、输入法组字和上屏、⌘V）；停 3 秒没打字，或按了回车（不带 Shift、Option、Control），用 0.4 秒淡回。淡回途中又打字，直接亮回来、不重新滑。换了打字对象（P5-77b 的判断）时正亮着的立刻收回，不淡出，免得在旧对象的位置上写新对象的名字。“停 10 秒后的第一个字”“换对象后的第一个字必亮”两条规则去掉：每次开始打字都亮。
  - 不压字：样稿的输入框只有一行，看不出输入折到第二行以后光标上一行是自己刚打的字。两枚都放在光标上方最近的一条空行上：从光标上一行往上找，最多 6 行，名字签要占的那几格全是空格或画框线字符（U+2500–257F）的第一行。Claude Code 单行输入时是输入框的上边框，多行时还是上边框，只是离光标远几行。找不到、光标在第一行、或光标不在画面里，照旧放终端区域右下角。只看格子里有没有字，不去认输入框。
  - 竖直方向：名字签比一行矮时在那一行居中；比一行高时底边对齐那一行的底边、往上多出去，不伸进光标所在的行（输入法组字的字画在那里）。
  - 不重画整窗：只在滑出和淡回的那零点几秒按帧重画；亮着不动的时候不请求帧，到该淡回时由窗格视图自己的轮询叫一次。
  - 没做：窗格的边亮一下、Settings 开关、缩放动画。
- **名字签不跟着光标，固定在输入框右上角（P5-77d，改 P5-77c 的位置）**（用户 10-10 用了 P5-77c 之后：“稍等，咱们再回到之前的那个agent提醒，现在追随光标我觉得有点影响我。我想使用右边那个方案。你还记得吧？”即样稿 D 的 Tweaks 里 `position` 的“右边（现在）”那一档；任务文件给用户看过：“可以，开始做吧”）：平时和亮起的两枚都贴终端区域右边（留 10pt），不随光标在哪一列而动；仍放在光标上方最近的一条空行上（P5-77c 的不压字规则，检查的是名字签左边到终端右边的那几格），找不到时照旧在右下角。亮起的样子、滑出、打字期间一直亮、停 3 秒或回车淡回、换对象收回都照 P5-77c 不变。位置回到了用户最初嫌“不太明显”的地方，靠变大、实心底色、滑出和一直亮着来醒目；还不够的话可加样稿里“窗格的边同时亮一下”。
- **右侧栏第四个标签 Cairn（P5-55）**（用户 10-08：“paddock写cairn的面板”；10-10：“那就开始P5-55 这个任务，来确定cairn工作正常。咱们俩先确定一下scope。之后再委派”。主控列了第一版范围后，用户：“如果没接入cairn的情况你是不是要考虑，或者监测到cairn但是没adopt这种，是否提供adopt接入。但是不给安装cairn或者hook的选项。这个要讨论一下”；主控按状态给了建议，用户：“都按你的建议来，出样稿吧。”看过样稿 `docs/设计稿/P5-55-Cairn面板/` 后问“hooks是不是不支持？”，主控答面板不装也不卸 hook，用户：“加一句提示命令的文字吧，然后写任务文件”）：看 cairn 在不在工作、下次会话会接到什么。
  - 位置：排在 Kanban 后面，带一个叠石小图标。右侧栏的最小宽度从 320 改为 426，四个标签加右边两个按钮仍在一行（按系统字体 12.5pt 量出的四个标签字宽算）；首次打开的宽度 420 没改，比最小宽度小，实际按 426 打开。旧的布局文件照常读，里面比 426 窄的宽度原样留着、按 426 画。
  - 跟着当前窗格的目录（和 Kanban 一样）；只在右侧栏开着、正显示这个标签时读：显示出来时读一次，窗格换了目录再读，之后每 5 秒读一次，切走或收起就停。命令在后台跑，5 秒超时。
  - 只用 cairn 的三条命令（§3）：先 `cairn status --json`（`agents.claude.installed`、`agents.codex.installed`、`project.status`、`spool.pending_json`）；只有 `project.status` 是 `adopted`、且至少一家装了 hook，才跑 `cairn show --json`（它会先把存了没收的记录收进 cairn 的数据库，所以没采用的仓库里不跑；采没采用只看 `status`）。`project.status` 还有第三个值 `no_data`（cairn 还没有数据库，比如刚装好），当作没采用，和 `not_adopted` 一样处理（主控 10-10 定）。仓库名和分支另用只读的 git 命令：仓库名取主工作区的目录名（worktree 里也是仓库的名字，和 cairn 按整个仓库算采用一致），不在仓库里就是目录名；分支是窗格所在工作区的，没有就不画。
  - 各状态：
    - 找不到 `cairn` 命令：`cairn is not installed` 加一句说明，没有按钮。
    - 命令退出码非 0、超时、JSON 读不出要用的字段：`Could not read cairn` 加 `cairn <命令>: ` 和错误的第一行，没有按钮。
    - 其余都有头部（仓库名、分支、绿的 `Adopted` 或灰的 `Not adopted`）和状态行（`Hooks`，`Claude`、`Codex` 各带一个勾或一道变淡的短横；已采用时右边 `N uncollected`，0 时很淡，不是 0 时黄色小胶囊），下面：
    - hook 一家都没装：`cairn's hooks are not installed`、一句说明、两行等宽字的命令文字 `cairn install --agent claude`、`cairn install --agent codex`（只是文字）；不给 Adopt，也不跑 `show`。
    - 没采用，在 Git 仓库里：一段说明、仓库路径（主目录写成 `~`）、`Adopt…` 按钮。
    - 没采用，不在 Git 仓库里：`This folder has not adopted cairn` 和 `Adopt is offered inside Git repositories only.`，没有按钮。
    - 已采用，还没记录（`show` 返回 `no_data`，或 `record_ids` 为空）：`No records yet` 加一句说明。
    - 已采用，有记录：正文。
  - 正文：`show` 的 `text` 从第一个以 `### ` 开头的行起显示（前面是写给 agent 的约定说明），找不到这样的行就全文；按 Markdown 画（`markdown.rs`），能上下滚动，不解析里面的内容。cairn 的标题层级是反的，所以三级标题画成淡的分节小标题加一条细线，其余级别画成加粗小标题。段落和列表项里的换行照换行画（“现场对比”一行一条事实），`markdown.rs` 为此加了一个入口，Kanban 的 Preview 仍把换行并成空格。很长的词在行尾任意处折行。
  - Adopt：点 `Adopt…`，说明换成确认卡片（标题带仓库名、仓库路径、立即生效的那段话、派出去的 agent 不受影响和用 `cairn unadopt` 撤回、`Cancel`／`Adopt`）；点 `Adopt` 才在这个窗格的目录里后台跑 `cairn adopt`，跑完马上重读（成功后卡片上写 `Adopted`，等重读回来换成已采用的样子）；失败就在卡片里显示错误的第一行，卡片留着，可以再点 `Adopt` 或 `Cancel`。点 `Cancel`、窗格换了仓库、切走标签或收起右侧栏，卡片收起。这是面板唯一的写操作。
  - 不做：Unadopt、更正／撤回／删除记录、安装或卸载 cairn 和 hook 的按钮、手动刷新按钮、设置项、`cairn` 路径的配置项。（历史记录列表、点开单条记录当时也不做，后来由 P5-79 做了；上面“只用三条命令”和“正文”两条也以 P5-79 为准。）
- **Cairn 标签的状态行写出每家 hook 最近一次触发离现在多久（P5-78）**（用户 10-10 做 P5-55 时要“来确定cairn工作正常”；P5-55 的勾只说明 hook 写进了配置，分不出“装了但没触发”，比如 Codex 的 hook 没在 `/hooks` 里信任。cairn 那一半用户让主控直接在 cairn 仓库做：“我觉得你直接再cairn中干吧…问题不要最小化操作。就是一次解决。”，即 cairn 0.2.0 的 `last_seen`。面板的画法主控给了建议，用户：“P5-78都按你的建议来，开始做吧”）：
  - 读 `cairn status --json` 里每家的 `last_seen`（当前仓库里四种 hook 事件各自最近一次被 cairn 处理的时间，没有是 `null`），取四个里最晚的一个，不分开列。
  - 只在已采用的仓库、装了 hook 的那一家画：有时间，勾后面用淡色写离读取时多久，写法和卡片上的时长一样（`45s`、`2m`、`3.0h`、`10d`）；四个都是 `null`，勾换成黄色的 `never`。没采用的仓库 cairn 什么都不记，所以不画 `never`，照 P5-55 的样子。
  - 旧版 cairn（没有这个字段）、时间读不出来：当作不知道，照 P5-55 的样子画，不算出错。
  - `never` 不一定是 hook 坏了（cairn DESIGN §8.7）：带 `CAIRN_DISABLE=1` 的会话不记（派出去的 agent 都带），hook 触发了但处理出错也不记。面板不解释（用户定），不放心时跑 `cairn status`。
  - 时间跟着面板每 5 秒一次的读取更新：读的时候算成文字，文字变了才重画，不另起定时器；所以最多晚 5 秒。
- **Cairn 标签认 canter（P5-200，改 P5-55、P5-78 的“两家”）**（cairn P1-27 把 canter 接成第三家 agent；canter/main 转来需求，用户 11-11：“你来转吧”，看过任务文件和主控另提的三条：“都按你的建议来，开工吧”。需求全文抄在 `docs/任务/P5-200-Cairn面板认canter.md`）：
  - 只看 `cairn status --json` 的 `agents.canter`，不读 canter 的状态目录、配置，也不查 `canter` 命令在不在。三种：装了、没装（`installed: false`，没装 canter 也是这样，cairn 分不出）、不知道（旧版 cairn 没有这一项）。
  - 三家里任一家装了钩子就照“装了”读：采用、记录、账照常；三家都没装才是 `cairn's hooks are not installed`。
  - 标签头 `Hooks` 在 Claude、Codex 之后画 `Canter`，装了画勾和最近触发时间（照 P5-78），没装画淡色短横；不知道时不画这一项，免得像“查过、没装”。三家的时间加上未收取数在最窄的右侧栏里放不下时，这一行折到下一行。
  - canter 存的记录、加的账，“谁存的”“谁加的”写 `Canter`，和 `Claude`、`Codex` 一样。
  - 采用卡片的说明在 canter 装了钩子时写 `Claude, Codex and Canter sessions`，否则照旧。没装钩子时的提示和两条 `cairn install` 命令不改：加上 canter 的话没装 canter 的机器也会多一条。
- **Cairn 标签正文改成一条条记录的列表，点开看单条（P5-79，改 P5-55 的“正文”）**（用户 10-10 看了 P5-55 的整段原文后：“这块的界面要整理一下，现在的太乱了。我不知道展示的是什么信息。而且没有cairn中的我理解是不是一条条的item，然后可以按照时间点开看这种。而且你要让我看得懂，这条记录是什么时间之类的。这个你要好好规划一下展示”；更早一次对同一块：“我看不懂这个”。主控出了样稿 `docs/设计稿/P5-79-Cairn记录列表/`、列了三处要定的事（就地展开、cairn 那一半交给 cairn 主控、现场对比只留在底部原文里），用户：“都按你的建议来，写任务文件吧”）：
  - 读：`status --json`、`show --json` 和各状态的判断照 P5-55。已采用、至少一家装了 hook、`show` 不是 `no_data` 时，在 `show --json` 之后（它会收取刚存的记录）再跑只读的 `cairn list --json --limit 50`；列表里只留 `kind` 是 `checkpoint` 的，更正、撤回、恢复和不认识的种类不画。点开某条时才跑 `cairn show <ID> --json` 读全文。
  - 旧版 cairn（`list --json` 退出码 2）：不算出错，正文照 P5-55 的样子只画那段原文，不折叠。`list` 退出码 1、读不出 `total`／`records`、某条记录的时间读不出：和别的命令出错一样画 `Could not read cairn`。
  - 顶上两行和没装 cairn、没装 hook、没采用、出错、Adopt 确认这些状态不变。已采用但 `record_ids` 为空、列表里也没有一条 checkpoint：照旧 `No records yet`。
  - 标题一行 `Handover notes`，下面一行小字说明。不写条数：cairn 的 `total` 把更正、撤回也算在内，对不上画出来的条数。
  - （P5-110 改：按会话收成一行，会接续的另成一块，见下一条。）
  - 记录按本机时区的日期分组，新的在上。组头：今天 `Today`、昨天 `Yesterday`，后面淡色写日期（`Sat, Oct 10`）；更早的只写日期；不是今年的带年份（`Wed, Dec 31, 2025`）。
  - 每条第一行：折叠箭头、本地时间 `17:44`（等宽字）、今天的记录后面淡色写离读取时多久（写法同 Hooks 那行再加 ` ago`，更早的不写）、右边哪家（`claude` 写 `Claude`、`codex` 写 `Codex`、`local` 写 `Manual`，别的值原样写）和分支小签（没有分支不画）；下面是摘要，最多两行，没有摘要就不画这一行。
  - `show --json` 的 `record_ids` 里的记录（下次会话会接到的）画成高亮卡片：强调色的淡底和细边，顶上一行 `→ Next session starts from this`，摘要最多三行。（P5-110 改：合进一个框、标题只写一次。）
  - 点一条就地展开（摘要换成全文），再点收起，同时只开一条；窗格换了仓库就收起，`Show older` 加出来的条数和底部原文的展开也一并复位。展开后先 `Saved`（`Oct 10, 2026 at 17:44:51`）、`By`（`Claude, session bfb02923`，没有会话编号只写哪家）、`Branch`（没有分支不画这一行）、`Record` 几行，再是正文，按 Markdown 画（画法同 P5-55 的正文，小标题和正文一样大）；`body` 是 `null` 就只有那几行。有更正时正文后加一条细线、一行淡色的 `Corrected` 加更正的保存时间，再画更正的正文。全文没读到时写 `Loading…`；读失败在展开处写 `cairn show <编号>: ` 加错误第一行，列表照常，收起再点开会重读。
  - 读到的全文留着，标签开着期间不重复读；切走标签或收起右侧栏就放掉，回来时开着的那条重读一次（更正是后来才有的，这样能看到）。
  - 列表末尾：`records` 的条数比 `total` 少时一个 `Show older`，点了把 `--limit` 加 50 马上重读。（P5-110 改：一页 200 条。）
  - 最下面一行收起的 `Exact text the next session receives`：列表短时贴在面板底部，点开在它下面画 P5-55 的那段原文（画法原样，含“现场对比”），再点收起；主界面不单独画“现场对比”和“之后观测到的事件”。列表、展开的全文和这段原文在同一个滚动区里。
  - 离现在多久的文字和 P5-78 一样在读的时候算好，读到的东西变了才重画，最多晚 5 秒。
  - 不做：被撤回、被取代记录的显示和筛选；更正、撤回、删除记录；搜索、按 agent 或分支筛选；点开底部原文或某条记录时自动滚到它。
- **Cairn 标签的记录按会话收，会接续的合进一个框（P5-110，改 P5-79 的分组、高亮卡片和每页条数）**（用户 10-15 发来 Cairn 标签截图：“现在的太长了。……一眼望去密密麻麻。”主控查到主要是同一个会话 0.4.0 之前每个回合 `cairn save` 的 26 条旧记录一条条列着；用户问“Next session starts from this 这种条目呢？”，主控答照旧单独一块、标题只写一次；看过样稿 `docs/设计稿/P5-110-Cairn按会话收/` 甲、乙：“选甲，写任务文件吧”；主控加的三处（一页 200 条、读不全时 `+`、框里不是今天的时间前加日期）和两条验收：“都同意，开始吧”）：
  - 分组：`list --json` 的 checkpoint 按 `source_id`（cairn DESIGN §7.1）分组，每个会话一行；没有 `source_id` 的旧 cairn 退回用 `agent` 加 `session_id`，`session_id` 也是 `null` 的各自一行。一行以组里在 `record_ids` 里的那条为代表，没有就用最新的；其余是它“更早的记录”，新的在上。
  - 代表在 `record_ids` 里的会话进最上面一块：一行强调色 `→ Next session starts from these`（只写一次），下面一个强调色淡底细边的圆角框（P5-117 改成和看板分组一样凸起的灰框，见上面看板那条），框里每个会话一条、条间强调色细线；每条：折叠箭头、时间（不是今天的前面加 `Oct 14`，不是今年的再带年份）、今天的带 `ago`，右边更早记录的条数小签、哪家图标、分支小签，下面摘要整段换行、只露前两行，多的藏起来、不加 `…`（P5-137a 改：原来用 GPUI 的 `text_ellipsis`+`line_clamp` 截成两行，它按字宽估算截断，中文摘要会多留、最后一行比框宽，右边被切掉且看不到省略号）。
  - 其余会话在 `Earlier` 小标题下，按代表的本机日期分组（组头照 P5-79）；每个会话一行：折叠箭头、时间、一行摘要（截断）、条数小签、哪家图标、分支小签。
  - 条数小签写 `26 earlier`；还有更早的记录没读（`records` 比 `total` 少）时，读到的最旧那条所在的会话可能没读全，写 `26+ earlier`。
  - 哪家：有 agent 图标的（`kind_icon`）画图标，在左侧栏的颜色；认不出的（`local` 等）照 P5-79 写字（`Manual` 等）。分支小签：和顶上那行显示的分支一样时不画，不一样或顶上没有分支时才画。
  - 点一行就地展开代表那条，画法照 P5-79；会话有更早记录时，下面一条细线、`Earlier in this session · 26`，列前 3 条（时间、一行摘要），多的时候加 `Show all 26`，点了全列。点其中一条在它下面展开那条全文，再点收起；同时只开一条更早的记录，会话那一行保持展开。一次只开一个会话，换一个会话时里面开着的和 `Show all` 都复位；换仓库时照 P5-79 复位。
  - 每页取 200 条记录（一个会话可能有几十条旧记录）；`Show older` 每次多一页。
  - 不做：区分开局给全文和只给一行的会话（用户 10-15 经 cairn/main 转达说这次不要求）。
- **Cairn 标签显示项目的账（P5-118）**（cairn 0.5.0 加了项目的长期记忆“项目的账”，cairn/main 10-16 经用户转达请面板展示，约定见 cairn DESIGN §7.1，只加不改；用户定写的命令不做、只读；看过样稿 `docs/设计稿/P5-118-Cairn项目的账/` 甲、乙：“甲，不加 Show closed，开始做吧”）：
  - 读：和记录一样，只在采用了、至少一家装了 hook 的仓库里读；`show --json` 之后、`list --json` 之后跑 `cairn ledger --json`（不带 `--all`）。`show` 说还没有数据库时不跑，当空账。`show --json` 的 `ledger_item_ids` 标出下个会话会带上的条目，旧版本缺这个字段当空。账的毛病只算账的：退出码 2（0.5.0 之前没有 `ledger`）是“这个 cairn 不记账”，别的失败、读不懂的输出在账那一页写原因，记录照常显示。
  - 状态行下面一个 `Notes | Ledger` 切换（只在读了账时出现），选中的那半是凸起面的颜色；Ledger 后面写有效条目数。选哪页在 paddock 开着时一直记着，换仓库不变（不存盘）。
  - （P5-118a 改：用户“样式我觉得不好，现在就是平铺。能否改的精致一些”，看过样稿 `docs/设计稿/P5-118a-账切换精致/` 选丙）切换改成靠左、按字宽的小胶囊：槽是文字色 5% 的底、8% 的细边，全圆角；选中的那颗强调色字、强调色 12% 的底、38% 的细边；Ledger 的条数是小胶囊，选中时强调色。原来顶上那段说明去掉，在 Ledger 页时切换右边一行小字 `Kept across sessions by cairn`。
  - Ledger 页：有下个会话没带上的条目时，顶上一行小字写几条。按 State、Open、Conventions 分组（cairn 以后加的类归 Other，排最后），每组标题后条数小签，每组一个照 P5-117 凸起的灰框，条间细线。每条：折叠箭头、`#编号`（等宽、右对齐）、标题；正文淡色最多两行；下个会话没带上的标题画淡。点一条就地展开：正文全文照 Markdown 画，下面 Added／Updated（改过才有）／By（`You`，或 `Claude, session 1b7df66c`）／Entry 四行；没带上的再加一行 `Left out of what the next session receives.`。同时只开一条，换仓库复位。
  - 空账写 `No ledger entries yet`，说明 cairn 会在会话结束后自己加、也可以用 `cairn ledger add`；不当出错。
  - 不做：写账的命令（add/edit/close/reopen/delete）；`--all` 看已了结、已删除的条目。
  - （P5-121 加：cairn 0.6.0 加了经验沉淀，`ledger --json` 的条目多了 kind `lesson`，字段同账、编号同账、排在账的三类之后，`ledger_item_ids` 也包括经验；cairn/main 10-16 转达用户：经验和会话记忆、项目的账并列，单独一组或一个标签，不混进账的三类；用户选甲“第三个胶囊”）切换变成 `Notes | Ledger | Lessons`，Lessons 后面带经验条数，Ledger 的条数不再算经验。Lessons 页画法同 Ledger 页的条目，只是只有一组、不画组标题；右边小字 `Learned across sessions by cairn`；没带上的条数写 `lesson(s)`。没有经验写 `No lessons yet`（旁路模型会记，也可以 `cairn ledger add lesson`）；0.5.0 之前写 `This cairn keeps no lessons`，账读不出来写 `Could not read the lessons` 和原因。cairn 以后再加的类照旧进 Ledger 页最后的 Other。只读。
  - （P5-121a 改：用户“三个胶囊看起来很不明显”“整体外框……既要明显又要精致”，看过样稿 `docs/设计稿/P5-121a-三胶囊醒目/` 选 switch 甲、track 一）外框改成凹槽：面板底色压暗（深色底 38% 黑、浅色底 7%），里面顶上一道内阴影和一圈暗边，外沿下面一道亮线、外面一圈文字色 6% 的细边。选中的那颗实心强调色、面板底色的字加粗，顶内亮线、底内暗线、小投影和淡强调色光；没选中的用正文色、悬停变亮；条数小签跟着换色。字号 12.5，胶囊左右 14、上下 4，槽内边 3。
  - （P5-132 改：Lessons 页新的在上）Lessons 页按编号从大到小排，新记的不用往下翻。
  - （P5-133 改：用户“Ledger和lessons的显示现在是完全平铺，随着item越来越多，会不会显得很长？你要设计一下”，看过样稿 `docs/设计稿/P5-133-Cairn列表变长/` 选 A：“选 A，只展开 State，组内新的在上”）Ledger、Lessons 两页变成一行一条、分组可收起、加过滤框：
    - 一行一条：折叠箭头、`#编号`（等宽、右对齐）、标题（一行，过长省略号）、右边淡色日期（Added 的日子，`Oct 16`；不是今年的写 `Nov 3, 2025`，按本机时钟）。不再画两行正文预览。点开照旧：正文全文、Added／Updated／By／Entry、没带上的那行；同时只开一条；没带上的标题画淡。
    - 组内新的在上：Ledger 每组也按编号从大到小（Lessons 照 P5-132）。
    - 分组可收起（Ledger 页）：组头整行可点，前面 `▾`／`▸`，后面条数小签；收起时只剩组头。默认只展开 State，Open、Conventions、Other 收着。点过的收起状态每个仓库（主 worktree 的路径）各自记住，存在本机状态文件 `cairn-folds.json`（和 `layout.json`、`recent-remote-dirs.json` 同一目录，各管各的），点一下立即写；读不到或坏了当没有，用默认。Lessons 页只有一组，不画组头，不可收。
    - 过滤框（两页各一个）：在切换下面，放大镜、占位字 `Filter <N> entries`（Lessons 页 `Filter <N> lessons`，一条时单数），右边 `⌘F`。按标题和正文（Markdown 原文）过滤，不分大小写，按子串，前后的空格不算。有字时框描边用强调色，右边 `<命中> of <总数>` 和清除 `×`；组头条数写 `<命中> of <该组总数>`；标题里命中的字用淡黄底高亮；没有命中的组不显示；收着的组有命中时照样展开（不改记住的收起状态，过滤时组头不能点，清掉后恢复）。一条都没命中写 `No entries match “<字>”`（Lessons 页 `No lessons match …`）。
    - 键盘：在 Cairn 标签里点一下，键盘就归这个标签（点过滤框归过滤框）；这时 ⌘F 进当前页的过滤框并全选里面的字（Notes 页不做事），Esc 或点 `×` 清掉当前页的过滤。键盘在终端、Browser 时 ⌘F 照旧是它们的查找。Esc 借用查找栏的键位上下文 `PaddockFind`（`CloseFind`）。
    - Ledger、Lessons 的过滤字各自记着，换仓库清空（照换仓库复位开着的那条），不存盘。
- **右侧栏顶上四个标签改成标题栏同款的胶囊，下面加分隔线（P5-82）**（用户 10-11 给了右侧栏停在 Changes 的截图：“我是觉得上面4个功能是不是不明显，容易被下面的内容才能从感官上冲掉？”主控的判断：主要不是标签小，而是标签行和正文看不出是两层——同一块底、没有分隔线，选中的圆角底色块和紧挨着的 `Uncommitted｜Branch vs …` 切换是同一种画法，没选中的三个又是面板里最暗的。样稿 `docs/设计稿/P5-82-右侧栏标签行/`：现状、A 只加线和提亮、B 选中改下划线、C 胶囊；主控先推荐 B，用户指出下划线会和 10-08 特意要的标题栏胶囊（P5-48、P5-49）成两种画法，主控改推荐 C，用户：“按 C 来，写任务文件吧”；看过任务文件和主控另加的三处后：“都按你的来，开始吧”）：
  - 标签行下面一条 1 点的通栏线（`agents_rule`），行高仍是 40。
  - 每个标签是一颗全圆角胶囊，照标题栏中性胶囊的规则取色（同一组数，`window.rs` 的 `capsule_grounds`、`RING_ACTIVE`、`NAME_LIFT`），底色从右侧栏那张卡片的底色（终端底色）算：没选中的走 10%，字是 `muted` 向文字色提一半，图标 `agents_dim`；悬停走 15%、字变文字色；选中的走 17%，加一圈 1 点的强调色细边（50%），字半粗，图标强调色。
  - 高 26（标题栏的 28，矮一点分出主次）；标签之间 5 点；两端各是细边 1 点加内边距 9 点，没选中的细边画成透明的，选中时字不跳。字号 12.5、图标 12 不变，不放大（放大会把最窄宽度推高）。四个标签加两个按钮一行要 425.04 点，最窄 426 不变。
  - 不照搬标题栏胶囊的状态色、×、状态点和琥珀细边：这四个标签没有状态。
  - Changes 里 `Uncommitted｜Branch vs …` 那排不动；改完还觉得它抢再另开一件活。
- **看板可以切到别的仓库看，焦点不用挪过去（P5-85，改 P5-29 起“看板只看焦点窗格所在的仓库”）**（用户 10-11 谈 P5-83 时：“我现在又不想每次都要打开这个repo才能知道我的未立项的想法”，同时担心 paddock 将来分发时和“家”这类概念捆在一起；主控提了一个和“想法仓库”无关的通用做法，用户：“我觉得还挺实用的，但是这个切换你打算怎么做？切换的只限制在左侧agents所在的所有repo还是？”“这块其实也是paddock新增功能，也是可以独立分发的吧？”主控答了做法和两处建议，用户：“都按你的建议来，出样稿吧”；看过样稿 `docs/设计稿/P5-85-看板切换仓库/`：“样稿可以，写任务文件吧”；主控另想加的五处：“接受你的建议”）：
  - 入口：看板顶上的仓库名做成按钮（文件夹图标、名字、小箭头，悬停有底色），点了在它正下方弹菜单，左对齐；点外面、按 Esc、键盘焦点去了别处或窗口退到后面时关掉。菜单开着时它拿着键盘（为了 Esc），关掉时还给原来的地方；活动窗格不变。
  - 菜单三段加一行：`Follow focused pane`（右边淡色写焦点窗格所在仓库的名字，没有就不写；跟着焦点时打勾）；`Open now`（左侧栏每个 agent 和开着的 shell 窗格所在的仓库，worktree、子目录都算进主仓库，和 P5-80 的分组一个读法；同一个只列一次，不在 Git 仓库里的不列，已在 Kept 里的不重复）；`Kept`（选过的仓库，前面图钉，悬停时行尾出 ×，提示 `Remove from this list`）；最下面 `Choose folder…`。两段都按名字排，同名的再按路径；没有可列的那一段连标题不画。不跟焦点时正在看的那一行行尾打勾。每行悬停提示完整路径。
  - 选了之后：点 `Open now` 或 `Kept` 里的一行，看板改看那个仓库、不再跟焦点，这个仓库记进 Kept（已在就不重复）；点 `Follow focused pane` 回到跟焦点；点 × 从 Kept 移掉，移的正是在看的那个时同时回到跟焦点（菜单不关）。`Choose folder…` 弹系统的选文件夹窗口，选的目录所在的仓库进 Kept 并切过去；不在 Git 仓库里的不加，菜单重新弹出来，在那一行下面写 `<目录名> isn't in a Git repository`。列表没存上时在菜单底下照这一行写 `Couldn't save the list: <原因>`（P5-131），下一次存成功后这句消失。
  - 不跟焦点时的顶行：仓库名按钮带强调色的淡底（10%）和细边（45%），文件夹换成图钉；原来写概况的位置是 `Back to <名字>` 按钮（焦点窗格所在仓库的名字），点了回到跟焦点；没有焦点窗格、焦点窗格不在仓库里、或它就在正看的这个仓库时写 `Follow focus`。切走时看不到概况（用户看过样稿 3）。放不下时仓库名先省略，这个按钮和 New task 不缩。
  - 没东西可看的几种情形（`No pane in focus`、`Not in a repository`、`No main branch`、`No task files`、`Git couldn't be read`，以及第一次还在读）也画顶行：只有仓库按钮（读得出名字写名字，读不出写 `No repository`），不跟焦点时再加回去的按钮；没有 `main`、概况和 New task（`No task files` 的 New task 仍在说明下面）。不跟焦点时选的目录已经不是仓库：`Not a repository`／`This folder is no longer a Git repository`，不提 focused pane。
  - 只切看板：Changes、Browser、Cairn、左侧栏、标题栏、终端都不变。看板上的动作（New task、Edit、Set priority、Clear、Open task file）都落在显示的那个仓库上；Go to agent、Show changes 照旧把那个 agent 的窗格带到前面，看板仍停在选的仓库上。从菜单切换时先把上一个仓库的卡片撤掉再读新的，免得旧卡片顶着新名字、按钮还落在旧仓库上。
  - 记住什么：Kept 列表存在本机，和布局文件放在一起（`kanban-repos.json`，只存路径；读的时候目录已经不在的留在文件里，只是不列出来，P5-131，沿用 `activity.rs` 存仓库列表的读写）；每次开菜单、加、移之前先重读这份文件，别的窗口改过的不会被盖掉。不进仓库，不进设置页。看板停在哪个仓库不存，重开后回到跟焦点。
  - “哪个目录属于哪个仓库”由看板自己在后台读（`activity::main_repository`，每个目录读一次记住；读出不在仓库里的，下次开菜单时再读一遍），只在 Kanban 标签显示时读，不在画界面的线程里跑 git。窗口每次画时多给看板一份开着的 shell 窗格的目录。
  - 这是 paddock 的通用功能：看板能看任何一个仓库。不加“家”“想法仓库”的概念，不认任何特定的仓库名。
  - 不做：切 Changes、Browser、Cairn；设置页、命令面板、`ctl` 的入口；键盘上下选菜单项；记住上次停在哪个仓库；改看板读任务文件的规则和各列的判定。
  - P5-131（修 P5-85 的 Kept 列表）：读的时候目录暂时不在的仓库（外接盘没插、目录改了名）留在文件里，不因为加、移被删掉，只有点 × 才是把它从列表里删；不在的照旧不列、不数，等它回来自动又出现。格子图的仓库列表（`activity-repos.json`）和看板共用 `activity.rs` 的读写（`load_repos` 不再过滤掉不在的，谁计数谁自己跳过），所以发现新仓库时也不丢不在的。格子图存失败不提示：没有地方写，也没丢已经记下的，下一轮还会再发现。
- **看板草稿排进队列（P5-151）**（用户 10-20：“是这个意思”“开始P5-151”）：草稿悬停时在 Delete draft、Drop task 旁加 `Queue task`，沿用 Drop 的资格检查（有编号、首行是标题、没有同编号卡片）。卡片下方就地确认，`Cancel`、`Queue`，不用理由；确认后在后台只提交这一份任务文件（`任务: <编号> <标题>`），不推送，别的暂存和草稿不动。与草稿 Drop 共用提交函数及拒绝规则，被拒就地说明。成功后重读看板，DRAFT 变 Queued，虚线圈变实线，优先级保留。退回草稿见 P5-153。
- **看板排队任务退回草稿（P5-153）**（用户 10-20：“把进入queue的弄进草稿”“可以，记成任务派出去做吧”）：已提交、仍在 Queued 且符合 Drop task 条件（没有 worktree、agent 或同编号卡片）的卡片悬停时增加 `Move to draft`。卡片下方就地确认，`Cancel`、`Move`，不用理由；后台从 HEAD 构造仅取消跟踪该文件的提交（`<编号>：退回草稿`，沿用 Drop task 的 `commit-tree`，不运行提交钩子），不推送、不改历史。磁盘文件原样保留，包括未提交改动；其他暂存、草稿和工作区改动不动。不在 main、合并／变基／cherry-pick／revert 中、文件不在 main 上时拒绝并就地说明。成功后重读看板，变回 DRAFT 和虚线圈，优先级保留，可以继续 Edit draft、Queue task。推送过的任务退回草稿后再推送，远端仓库会少这份文件。
- **看板 Loop：把选进 LOOP 的任务一件接一件送给主控开工（P5-106）**（用户 10-15 提，10-20 逐条定，样稿选 A；做法全文见任务文件「用户定的」）：
  - 是外循环：loop 只管“这件收尾了就送下一件”，用 `corral send`（不加 `--force`）给这个仓库唯一的主控送一句 `开始做 <编号>（<标题>）：照 docs/任务/<文件名> 和你的派活规矩做。— paddock loop`；派活、审查、等用户、合并、收尾照主控现在的规矩，paddock 不开开发 agent，不改 ranch、corral 和公开约定，不做并行。
  - 做完只认 git：main 上出现这件的收尾提交（含 `不做`）才送下一件；主控回复里的 DONE 不算。送出的那件有 `待用户：` 时等着、标 Needs you。送话的条件：开关开着、正好一个主控、In progress／To review／Merged 都没有卡片（不管是不是 loop 送的）、LOOP 里有能开工的（Queued、在 main 上、依赖做完、没有 `待用户：`）；排前面的不能开工就送后面能开工的。`not_idle`、`human_active` 30 秒后再试；别的拒绝和报错标 Needs you、给 Retry；`merged_with_draft` 不重送、收件箱一条；送出后主控 idle、这件的开发 agent（`task=<编号>`、不是主控）也都不在 working 或停在提问上，满 15 分钟算卡住，从送出、Nudge、主控和这些开发 agent 最后一次状态变化里最晚的算起（返工 1，用户 10-20 同意），给 Nudge、Skip。15 分钟、30 秒和那句话都在 `kanban_loop.rs` 开头。
  - 状态存在 paddock 的数据目录，不进 git：`kanban-loops.json`，和 `kanban-repos.json` 放一起，按仓库（主工作区路径）一份：开关、LOOP 里的编号和次序、送出的是哪件和什么时候、送话失败的原因、做完了几件。看板每次读都对一遍 git：做完、Drop、退回草稿、文件没了的从 LOOP 拿掉；不是 loop 送出就开工了的留在 LOOP 里、带 Loop 标记，挡住送下一件。LOOP 空了自己关上。
  - 谁来送：窗口里那一个看板，不管 Kanban 标签显不显示、切到哪个仓库，开关开着的仓库每 5 秒在后台读一次 git 来推进；paddock 启动后先等 5 秒（agent 列表读出来）再读，所以重开不会立刻送。要用户处理的（没有主控、多个主控、送话失败、卡住、等用户）和不用处理的（全部做完、`merged_with_draft`）在收件箱各一行，铃铛也数；点了关掉收件箱、右侧栏切到 Kanban 并转到那个仓库。不用处理的那几条只在内存里，点过就没了。
  - 界面怎么排（P5-158，用户 10-20：“loop的这个ui能否再设计一下，我觉得稍微有点乱”“我也同意A”）：标题行只有循环箭头、`Loop`、个数（Now 那一件加排着的）和开关，不再有单独的状态行和 `Needs you` 胶囊。框分两段：上面 Now，是送出去还没收尾的那一件，不管它在哪一栏都留在框顶（记号是转着的小弧，要你处理时换成琥珀色的 `!` 圆圈、框边也变琥珀色），标题下一行写它现在怎样（`Sent to <主控> · <多久>`，开工后换成和普通卡片一样的 agent 行，等用户、卡住、提醒发不出去、没有主控时是琥珀色的字，卡住下一行 Nudge、Skip，提醒发不出去后面跟 Retry）；下面 Next，一条细线加小号 `NEXT`，列排着的，记号 ①②③。没有送出去的那件时，框顶放一行淡色小字说 loop 在等什么（`Stand::words`，琥珀色的是要你处理的，送失败后面跟 Retry），不画 `NEXT` 线。关着：自己做完是一行 `Finished · N done. Add queued tasks to run another loop.`（一件没做完时 N 为 0，改说空的那句，P5-184 用户 10-24），手动关着只列排着的，空的是 `Add queued tasks to the loop.`。各栏里那张卡的 `Loop` 标签不变。排法由 `kanban_loop::face` 决定，列表和展开成五列共用。
- **看板上删草稿、把排队的任务标成不做（P5-86，改 P5-29r2 不做的线里“不人工覆盖状态”，只限“标成不做”这一个动作）**（用户 10-11：“现在还有一个问题，kanban现在的任务我不能改状态以及删除任务，对吗？”主控答是，并提了最小范围的两样；用户：“可以，你建议的这两个最小范围加到一个新的draft任务中，如果可以并行派那就也派出去做”；主控补的六处细节：“都按你的建议来”。同日看了“标成不做只给已提交的卡片”后问：“我没搞清楚，现在任务我理解应该都是再queued中的状态才能修改，对吗？”主控说明草稿只能删、留不下 Dropped 的记录，提了“先替用户提交这份文件，再补收尾提交”，用户：“要加，按你的建议来”）：
  - 删草稿：只给 DRAFT 卡片，悬停多一个 `Delete draft`；卡片下方就地确认（同 Clear 的画法：一句说明、`Cancel`、`Delete`）。确认后把主工作区 `docs/任务/` 下那份文件移进系统废纸篓（`NSFileManager` 的 `trashItemAtURL`，打开已有依赖 `objc2-foundation` 的 `NSFileManager` 部分，不加新的库），卡片消失。不提交、不碰别的文件，暂存区也不动。文件已经不在：照常算删掉、不报错。移不进废纸篓：不删，就地写原因。这份文件这时已经在 main 上（读看板之后被提交了）：不删，就地说明。进废纸篓而不是直接删，因为草稿没进 Git，删了找不回来。
  - 标成不做：给还在 Queued 的卡片（没有 worktree、没有 agent），已提交的和草稿都给，而且编号认得出、`docs/任务/` 里（main 上和草稿）没有别的任务文件和它同号——收尾提交只写编号，同号的会一起被收掉；草稿另外要首行是 `# 任务：…`（提交说明要用标题）。悬停多一个 `Drop task`；卡片下方就地一行：原因输入框（可以不填，↩ 确认、Esc 取消）、`Cancel`、`Drop`，草稿多一句 “Commits this draft to main first.”。确认后在主工作区的 main 上补一条空提交 `收尾: <编号> 不做：<原因>`，没填写 `收尾: <编号> 不做：未写原因`，不推送；卡片照 P5-29r2 的规则进 DONE、标 Dropped、带上原因。
  - 草稿标成不做是两条提交，都不推送：先只提交这一份任务文件（`任务: <编号> <标题>`，标题取首行 `# 任务：` 后面的字；走看板现成的只提交一个文件的写法，照常跑提交钩子，暂存区和工作区里别的改动不动也不被带进去），再补上面那条空提交。草稿只能删的话留不下 Dropped 的记录，所以加这一种；当时没有单独的“提交草稿”按钮，P5-151 增加了上面的 Queue task。第一条没成：一条都不提交，没暂存过的草稿也不留在暂存区。第一条成了、第二条没成：文件留在 main 上，卡片变成普通的 Queued，就地说明（“The draft is on main now, but it wasn't dropped: …”），可以再点一次 `Drop task`。这份文件这时已经在 main 上：不提交，就地说明，等卡片变成 Queued 再点。
  - 那条收尾提交是真的空提交：用上一条提交的树直接造（`git commit-tree` 加 `git update-ref`，main 还在原处才挪），不经暂存区，所以暂存区和工作区里别的改动原样不动、也不被带进去。代价是不跑仓库的提交钩子（主控 10-11：接受）。
  - 条件照 Clear：主工作区不在 main 上、正在合并／变基／拣选／回退、Git 读不了时不提交（草稿的两条都不提交），就地用现成的说法说明；已提交的卡片 main 上没有这份任务文件的也不提交。
  - 两个问题都和 Clear、Set priority 一样：鼠标离开卡片就收回，一张卡片同时只问一件。例外（主控 10-11 定）：原因输入框里填了字就不收回，`Cancel`、Esc 照旧能收回；没填字时照旧。原因输入框全看板只有一个：在另一张卡片上点 `Drop task`，前一张的问题连同填的字收回。卡片不再符合条件（草稿被删了或被别人提交了又派出去、排队的被派出去了）时问题收回、键盘还给原来的地方。问着的时候 `paddock ctl` 照旧返回 `busy`。
  - 不做：别的改状态（拖动、标成完成、单独把草稿提交成 Queued）、在看板上撤回（标错了手动处理那条提交，所以先就地确认）、In progress 和 To review 的卡片（有 worktree、分支或 agent 要清，仍由主控照流程收）、删已提交的任务文件、改任务文件内容、推送。
- **收件箱（P5-87，改 P3-5 的“点一行就打开该 agent”、P5-1 起铃铛数的是什么、P5-45 的名单画法）**（用户 10-11 谈 P5-84 时：“我的注意力主要是来回在各个主控之间切看消息。”主控提议不加 agent，把铃铛点开的名单做成收件箱；用户：“同意，出样稿吧，入口在哪还有展现是如何的，你要弄清楚”；看过样稿：“看起来还是不错的”；谈范围：“都按你的建议来，写任务文件吧”；问怎么判断主控，主控答只看 `role=controller` 标签：“按你的建议来，只认标签，派出去吧”）：
  - 入口不变：铃铛和 ⇧⌘A。弹层换成收件箱（约 860×560，照旧挂在铃铛下面，窗口放不下时跟着缩，名单栏宽度不变）。窗口窄到两栏排不开（原文栏不到 320）时名单排到原文上面，最多占弹层高度的四成。菜单项和命令面板里的 `Attention…` 改名 `Inbox…`。
  - 左边名单三组，空的组不画：`Needs you`（等待中、出错的 agent 和 corral 读不出来，任何 agent 都列，排法同以前）、`New replies`（有新回复没读的主控）、`Read`（其余的主控）。是不是主控只认 `role=controller` 标签，不看名字。不是主控的 agent 只在等待或出错时出现。每行在名字、项目、图标、时间下面多一行：回复的第一句（去掉 Markdown 记号）、等待或出错的原因、或 `Working`。点一行是选中，不跳窗格。
  - 弹层开着时行不换组，只会往更急的组挪：读过、回过的留在原处、变淡，新回复照常加进 `New replies`；agent 没了（或 corral 又读得出来了）那一行才走。关掉再开按当时的状态重排。
  - 右边是选中的 agent 最后一条回复的原文，按 Markdown 排；`Open pane` 关掉弹层、把它的窗格带到前面。显示出来就算读过（从 `unread` 去掉，铃铛、卡片、标签胶囊跟着变）。弹着提问或出错的 agent 上面多一条提示和 `Open pane`（提问、等批准的写出内容，见下面 P5-222），这时 ↩ 就是 `Open pane`，下面仍显示它之前说的那条；为此等待中的 agent 也读一次 `corral reply`，读到的最后一条回复在它接着干活时仍留在内存里给收件箱看（同一个实例之内）。
  - 回复框：只有空闲的 agent 能回，别的状态框换成一句说明（P5-199 改：能插话的 agent 干活时也能回，见下面 P5-199）。↩ 发送、⇧↩ 换行、输入法选字时的 ↩ 归输入法；框随内容长到 6 行，再多就滚。发送是在后台调 `corral send <全名> <文字>`，文字原样作为一个参数，不加 `--force`、`--after`，不在画界面的线程里等；送的只有用户自己打的字，paddock 不替 agent 回答、不加工回复。发出去后框清空，原文下面留一块 `You · sent …` 和发的那句，原来那条回复变淡，立即催一次 corral 读取；它这一轮结束、新回复读到后换成新回复，那一块撤掉。被拒绝或失败时字留在框里、下面写原因，不强送。没发的字按 agent 留着（切行、关弹层再开都在），只在内存里。
  - 键盘：⌃Tab／⌃⇧Tab 换行，回复框空着时 ↑↓ 也换行；Esc、点外面关掉。弹层开着时键盘归回复框或弹层自己，不会落进终端。
  - 铃铛的数字是 `Needs you` 加 `New replies` 的行数，颜色规则不变；不是主控的 agent 的新回复不再让铃铛亮，卡片和标签胶囊上的记号照旧。
  - Markdown 认表格（pulldown-cmark 的表格开关）：表头加粗、行间细线、格子里的字换行、不横向滚，列宽按各列最宽一格的字数分（每列至少算 6 个字宽、至多算 40 个）。画 Markdown 的那段从 `kanban_view.rs` 挪进 `markdown_view.rs`，收件箱和看板任务弹框的 Preview 共用，Cairn 标签的表格也用它。
  - 不做：“显示全部 agent”的开关、右侧栏的 Inbox 标签、双击跳转、摘要或让模型加工回复、存回复和发过的话（不落盘、无历史、无搜索）、在原文里选字复制、链接点了打开、设置页入口、`ctl` 命令、系统通知；不改卡片和标签胶囊怎么显示，不改 `corral reply` 多久读一次（只加等待中的也读一次）。
- **仓库能收起、workspace（P5-89，在 P5-80 的分组上面加一层，分组规则不变）**（用户 10-14：“现在的左侧的agents是按照repo来列的。我想记一个所谓的workspace的概念。我是这么想的，这个workspace我可以新建一个workspace。这个workspace下我可能会加多个repo，这多个repo是一个大项目，例如一个workspace下有cairn，paddock，saddle， cairn这几个。然后还有可能没建立workspace的可能就是现在的样子。我还可以新建一个repo，然后选择将现在的那些已经开的repo加入到这个workspace中。……注意下兼容现在的样子（以及前两天修复的委派出去的agent和主控开在同一个repo下）。”看过第一版样稿：“现在的同一个repo下的多个agents可以按照repo收缩起来。workspace我理解也一样的效果”“可以选择将已经开的repo下的一个或者多个agents加入到某一个worspace下。”看过第二版样稿和主控的做法、建议：“都按你的建议来，写任务文件吧。”看过任务文件和主控另拿的九条主意：“九条都同意，派出去吧”。样稿在 `docs/设计稿/P5-89-workspace/`）：
  - 做法：谁归哪个 workspace、名单怎么存、名字合不合法、浮层里怎么勾，放在不依赖 GPUI 的 `workspaces.rs`；行怎么排在 `card.rs`（`Line` 多了 workspace 标题、没有 agent 的仓库、空 workspace 三种行）；收起状态在 `agents.rs` 的 `Folds`；画法和菜单、浮层在 `sidebar.rs` 和它的子模块 `sidebar_workspaces.rs`。归属只用 P5-80 已经在后台读到的主仓库路径，不新增轮询、不在画界面的线程里跑 git（`Choose folder…` 选了目录后在后台问一次 git）。
  - 仓库收起：点仓库小标题收起这一组，只剩小标题一行，再点展开；个数和状态细条照旧（个数画成小签、后面一条细线连到细条：P5-201 改了，见下面 P5-201）。鼠标停在小标题上或组收着时，个数后面出小箭头（展开朝下、收起朝右），箭头的位置一直留着，不挤动名字和个数。收着的组里有活动窗格的那个 agent 时，箭头后面多一个强调色小圈。不自动展开（里面的 agent 等待、出错，或从别处打开它的窗格，都照旧收着）；上下移动跳过收着的组；收成窄条时不管收起。哪些组收着跟布局一起存（布局文件的 `sidebar_folded`：不在 workspace 里的组、收着的 workspace、workspace 里的组各一份），旧布局文件打开是全展开。View ▸ `Fold Agents` 是另一回事，没动。（P5-227 改：有的仓库不画小标题，主控那一行收不掉，见文末 P5-227。）
  - workspace 是什么（P5-105 改成只按仓库收，单个 agent 不再入组，见下面 P5-105）：用户起了名字的一组成员。成员两种：整个仓库（按主仓库路径记，这个仓库现在的和以后开的 agent 都算，worktree、子目录也算）和单个 agent（按全名记，只算这一个）。一个仓库只在一个 workspace 里，一个 agent 的名字也只单独记在一个里，加到另一个就是挪。一个 agent 归哪：先看名字有没有被单独记着，没有再看它的主仓库，都没有就不在任何 workspace 里。单独记的 agent 停掉以后记录留着。按名字前缀分组的 agent（读不到仓库）：前缀和某个 workspace 里一个仓库的目录名相同、且只有一个 workspace 有这个名字的仓库时，跟着进去；这样的组不能整组加，里面的 agent 可以单独加。
  - 存在哪：只在本机，paddock 状态目录里、布局旁边的 `workspaces.json`（一个数组，每项是名字、仓库路径、agent 全名）。坏文件、读不出来当作没有 workspace。每次改之前先重读一遍（别的窗口可能改过），每读一次 corral 也重读一遍。不写进任何仓库，不同步，不改 agent 的名字和标签。
  - 怎么显示（托盘画法）：workspace 排在最上面，按名字排；下面是不在任何 workspace 里的组，和以前一样；一个 workspace 都没有时左侧栏和以前一样。每个 workspace 一个托盘（圆角；展开和收起的画法 P5-91 改过，见下面 P5-91；标题行、淡光 P5-201 又改了，见下面 P5-201）：标题行是箭头、图标、名字、agent 总数，下面是它的各组小标题和卡片。整个仓库在里面但现在没有 agent 的，留一行淡的 `<仓库名> No agents`；一个可显示的都没有时托盘里只写 `No agents`；agent 全停了 workspace 也还在（这时列表里是各个托盘，不再是中间那块 `No agents yet`）（P5-134 改成收到列表末尾的 `Idle workspaces`，见下面 P5-134）。一个仓库一部分在里面、一部分在外面时，仓库名出现两次。点标题收成一行：名字、总数、右边所有 agent 的状态细条（展开时标题上不放细条）；收起的规矩同仓库收起，里面的组各自还能收。窄条里 workspace 之间、workspace 和下面的组之间用更长更亮的分隔线，格子的悬停提示里组写成 `<workspace> › <组名>`。（P5-227 改：一块底，没有边；不在 workspace 里的也有一块没标题的底，见文末 P5-227。）
  - 新建（浮层里展开勾单个 agent 一项 P5-105 去掉）：四个入口（P5-92 又加了两个，见下面 P5-92）——不在 workspace 里的仓库小标题上的按钮菜单里的 `New workspace…`（带上这个仓库）、卡片详情 `Workspace` 一格菜单里的 `New workspace…`（带上这个 agent）、View ▸ `New Workspace…`、命令面板 `New Workspace…`。浮层 `New workspace`：`Name`（必填，去掉首尾空白，不分大小写不能重名；不行时 `Create` 不可点、下面写原因）；`Repositories and agents` 每个当前的组一行，主仓库的组前面的勾是整个仓库，行尾个数和箭头，点开可以只勾其中的 agent，只勾了一部分时勾是“部分”的样子、个数写 `1 of 2`；前缀组没有整组的勾。已在别的 workspace 里的写 `in <名字>`，勾了就是挪过来。`Choose folder…` 用系统的选目录框，取那个目录的主仓库加一行并勾上，不在 Git 仓库里时写一句说明、不加。Esc 取消，名字合法时 Return 就是 `Create`。
  - 加入、挪、移出（卡片详情 `Workspace` 一格 P5-105 改成挪整个仓库）：不在 workspace 里的主仓库组，鼠标停在小标题上，细条前面出按钮（提示 `Add to workspace`），菜单 `Add <组名> to` 列各 workspace（加的是整个仓库），最下面 `New workspace…`。workspace 里的组同一位置的按钮，菜单是 `Move to` 加其余 workspace 和 `Remove from <workspace>`：整个仓库进来的挪和移出的是整个仓库，单独加的几个 agent 就是这几个。展开的卡片详情多一格 `Workspace`：值是 workspace 名或 `None`，按钮点开列各 workspace（当前的打勾）和 `New workspace…`，选另一个就把这个 agent 单独记到那边；只有单独加的 agent 菜单里才有 `None`。
  - workspace 自己的菜单：鼠标停在标题上行尾出 `⋯`（提示 `Workspace options`）：`Rename`（名字就地变输入框，Return 确认、Esc 取消，名字规则同新建，成员和收起状态跟着）；`Add repositories…`（同一个浮层，不带名字栏，标题 `Add to <名字>`，勾的是现在的成员，按钮 `Done`；单独记着、现在没在运行的 agent 列在最下面 `Not running`，去掉勾就是忘掉）；`Remove workspace`（下面小字 `Agents keep running. Its repositories go back to the list.`，点一下在菜单里变成确认，再点才去掉；去掉的只是分组）。
  - ⌘P 搜 agent 时也匹配 workspace 名，行上的项目名照旧是组名。收件箱、新标签页和分屏的 agent 列表、命令面板里的 agent 行、看板、Activity、右侧栏、`paddock ctl` 都不变。
  - 不做：拖动归类、手动调 workspace 先后、同时在两个 workspace、workspace 套 workspace、颜色或图标（颜色 P5-201 改成按名字自动配色的字母签，不让用户选，用户 11-24 同意，见下面 P5-201）、按 workspace 过滤看板或收件箱、在“没有 agent 的仓库”那一行开 agent、设置页入口、`paddock ctl` 命令；不把 workspace 写进任何仓库，不同步；不改 P5-80 的分组规则，不改卡片的内容和画法（只在详情里加 `Workspace` 一格）。
- **workspace 收起时画成一摞、图标换成 agent 的叠卡，展开时托盘做成凹槽（P5-91，改 P5-89 的托盘画法）**（用户 10-14 看过装好的 P5-89 后：“1: 展开和收缩的图标一样，我觉得应该改一下。2: 展开的情况下，workspace的展开状态（ui层面不明显，不好看出来这是一个展开的workspace）。3: 收缩情况下现在ui太普通了。能不能做一个类似之前agent区域的tab按钮的那个stack的效果。”看过收起甲、乙两种画法的样稿：“收起用7甲乙，展开用8二，写任务文件吧”；看过任务文件和主控另拿的五条主意：“五条都同意，派出去吧”。样稿在 `docs/设计稿/P5-91-workspace收起展开/`，采用 `7ab-FoldAB` 和 `8-2-OpenWell`）：（P5-243 改：叠卡换成并排的小图标，见文末 P5-243。）
  - 收起：那一行画成一摞卡片。最上面一张实底（不透下面，比侧栏底色多一档文字色，边比原来明显），里面照旧是箭头、图标、名字、个数、活动 agent 在里面时的小圈、右边的状态细条。下面露出别的卡片的下边：每往下一层左右各缩进一点、往下错开一点、颜色更接近侧栏的底；2 个 agent 露一层，3 个以上露两层，1 个或没有不露。露出来的层算在这一行的高度里，不压下一行。（标题行的排法、最上面一张的淡光和亮线 P5-201 改了，见下面 P5-201。）（P5-227 改：去掉边线，底跟着新的底走，见文末 P5-227。）
  - 收起时标题前的图标是这个 workspace 里 agent 的小卡片叠起来，画法和分屏标签的叠卡（P5-76，`tab_stack`）一样：最多三张，最前面一张往左歪，后面的每张往右错开，卡上是 agent 种类的图标和颜色，不挂状态点（右边的细条已经说了状态）。最前面一张是活动窗格显示的那个 agent（它在这个 workspace 里的话），否则是列表里的第一个；后面的按列表先后。只有 1 个 agent 时画一张，照样歪着。没有 agent 的用层叠图标，顶上那片填实，和展开时的空心区别开。哪几张、谁在前由 `card.rs` 算（`Tray::stack`），标签和左侧栏共用 `tab_stack` 里凑卡面（`Face::of_kind`）和颜色（`Inks::of`）的代码，标签的样子不变。
  - 展开：托盘是凹下去的槽，底比侧栏底色深一档（压一层黑，浅色主题压得少些，也看得出比底色深），边比原来明显；标题行是箭头（亮一点）、空心的层叠图标、名字、个数（P5-201 改了：字母签、名字、星、`N agents`、最右箭头，加淡光和亮线，见下面 P5-201）。槽里的仓库小标题、卡片、`No agents` 不变；卡片和槽外的一样亮：侧栏是实色时卡片本来就是实底，盖住槽；透出系统材质时卡片是半透明的，槽里的卡片按侧栏底色估算、把槽压暗的那部分补回来。（P5-227 改：没有边，浅色主题的底比侧栏浅；右边只写数字，`⋯` 和箭头悬停才出现，见文末 P5-227。）
  - 鼠标停在上面、菜单打开时照原来的做法变亮一点（收起时是最上面那张卡，展开时是槽的底和边）；`⋯` 按钮、点标题展开收起、就地改名都不变。不在 workspace 里的仓库小标题、仓库的收起（P5-128 改了：收起时名字前也画 agent 的叠卡）、左侧栏收成窄条、卡片本身都不变。
  - 不做：给 workspace 配颜色或图标、展开收起的动画、点叠卡里某一张跳到那个 agent。
- **仓库小标题收起来时，名字前也画 agent 的叠卡（P5-128，改 P5-91 的“不在 workspace 里的仓库小标题、仓库的收起……都不变”）**（用户 10-17：“左侧agents一个repo下有多个agents且不在一个workspace中的时候，收缩起来是icon stack，但是在workspace就是完全收起来了。行为不一致。这个任务依然派omp来做”；主控查明仓库小标题收起来从来没有叠卡后，用户发来截图（收起的 workspace `My-Harness` 名字前的叠卡、收起的仓库 `global-mesh` 只有一行）：“我想要上面箭头那种效果，但是那个效果只在workspace收缩的时候。我要的是左侧sidebar只要有收缩agents的行为都要有那种stack的效果。”）：（P5-227 改：只剩画小标题的那些组还有叠卡，见文末 P5-227。）（P5-243 改：叠卡换成并排的小图标，见文末 P5-243。）
  - 仓库小标题收起来时，名字前面画这一组 agent 的叠卡：画法、大小、张数和收起的 workspace 标题前那个一样（最多三张，最前面一张是活动窗格显示的那个 agent，它在这组里的话，否则是列表里的第一个，后面的按列表先后；只有 1 个 agent 时画一张）。workspace 里、外的仓库小标题都这样。
  - 哪几张、谁在前照 `card.rs` 的 `Heading::stack`，和 `Tray::stack` 共用 `stacked`；画叠卡的代码和 workspace 标题共用一处（`sidebar_workspaces.rs` 的 `Sidebar::stack_mark`），不复制一份。
  - 展开时仓库小标题照旧（没有图标）；箭头、个数、强调色小圈、右边的状态细条、悬停、点击收起展开、按钮和菜单都不变。收起的 workspace 照旧；不给仓库加 workspace 那种一摞卡片的底。
  - 不做：改卡片、workspace 的托盘和一摞底、分屏标签的叠卡样子、左侧栏收成窄条时的画法。
- **左侧栏标题栏那一行常驻一个新建 workspace 按钮（P5-92）**（用户 10-14 用过 P5-89 后一开始找不到新建 workspace 的入口；主控提议加常驻入口，用户：“我觉得要加”；三个位置里选了“标题栏那一行”；看过任务文件：“都按你的建议来，开始吧”）：
  - 标题栏那一行右端、暂停全部的按钮前面（没有暂停键时在铃铛前面）一个按钮，图标是层叠加号，大小、颜色、悬停底色同暂停全部的按钮，悬停提示 `New Workspace…`，点了打开和 View ▸ `New Workspace…` 一样的新建浮层（什么都不勾）。一直在，没有 agent、没有 workspace 时也在。左侧栏收成窄条时放在暂停全部的按钮下面（没有暂停键时在铃铛下面）。
  - 侧栏最窄宽度和铃铛什么时候变成紧凑的都把这个按钮算进去：默认字号下最窄从 254 变成 284；配置里存的宽度比这窄的，显示时按最窄画，下次拖动时存回。
  - 左下角 `⋯` 菜单 `New Shell` 下面多一行 `New Workspace…`，同一个图标。
  - 不做：快捷键；新建浮层、workspace 规则、View 菜单那一项、仓库小标题上的按钮都不变。
- **在 workspace 里直接新建 agent（P5-93）**（用户 10-14 发来新建的空 workspace 的截图：“新建一个workspace之后，看起来没法快速创建一个agent”；入口：“按照你的推荐走”；归属选“只把这个 agent 记进来”；看过任务文件：“都按你的建议来，开始吧”）：
  - 三个入口，都打开平常的 New Agent 面板：workspace 标题 `⋯` 菜单最上面的 `New Agent…`（目录预填它按名字排第一个的仓库，没有仓库时照平常）；空 workspace 那行 `No agents` 后面的 `New Agent` 按钮（同上）；workspace 里没有 agent 的仓库那行（`<仓库> No agents`），鼠标停上去右边出 `+`（提示 `New Agent in <仓库>`，目录预填这个仓库）。面板再次打开时平常保留上次填的，从 workspace 开的除外：目录换成 workspace 说的那个。
  - 归属（P5-105 改成把仓库带进来）：从这三处开的 agent 开起来后，后台问一次 Git 它的目录属于哪个主仓库；照现有规则已经归这个 workspace 的什么都不记，否则按全名单独记进这个 workspace（在别处单独记着的挪过来；它的仓库留在原处，同仓库别的 agent 不动）。以按 Start 那一刻面板是从哪开的为准，开起来之前面板被别处再打开不影响。从左下角菜单、⇧⌘N 等别处开的照旧，不记。
  - 不做：面板里选加入哪个 workspace；改面板的样子和字段、workspace 的归属规则和存盘格式。
- **窗口底层整片磨砂（P5-95，改 P5-19b 的“窗口其余部分恢复不透明”、P5-19e 的收起时标题栏整行不透明、P5-59 的深色外框）**（用户 10-14 发来整体界面截图：“现在的左侧的agents区域的最底下是类似磨砂背景，但是右边是实在的背景……这些区域都按照现在的渲染，但是最底下那一层能否和左边的agents区域对齐。”主控提了甲（底层整片和侧栏一样）、乙（右边外框深一档），并问和 10-06“不要延伸到右边去”冲不冲突；用户：“不冲突，选甲，直接做出来装上看”）：
  - 不是全屏时，系统侧栏材质铺满整个窗口（跟着窗口大小变），底层整片叠同一层淡淡的侧栏色（`wash`），看不出侧栏的边界；侧栏展开、收起都一样。（P5-95c 改：右边的底比侧栏暗一截，见下。）窗格面板、右侧栏卡片、标题栏里的标签胶囊和 `+N` 照旧不透明，浮在磨砂上。
  - 标题栏右半边的按钮（`+`、分屏、Search、右侧栏开关）在磨砂上照侧栏按钮的做法：亮起和悬停的底色用文字色的半透明（主题的 `lit`），Search 里的字提亮（P5-19c 的 `frosted`），快捷键小块的底同样半透明；图标颜色不变。
  - 全屏时照旧整窗不透明：侧栏底色、深色外框（P5-59），样子和以前一样。
  - （已撤，P5-95c）侧栏和窗格之间一条细线（P5-95b，用户 10-14 看过 P5-95：“整体不错……左侧的agents区域和右边的区域如果不加一条线或者其他的一些改变。感觉有点碎。”选了主控推荐的甲：“按你的推荐，选甲，线只在卡片那段，直接做出来装上看”）：磨砂时，侧栏（或窄条）和窗格卡片之间那条 8pt 缝的正中一条 1px 竖线，文字色 9%（和窗格面板的亮边一样），上下和卡片对齐（标题栏下沿到离底边 8pt），标题栏那一行不切开；拖动把手悬停、拖动时照旧亮出更亮的线盖在上面。窄条旁边也有（那里没有把手）。全屏不画。右侧栏卡片前的缝不画。
  - 右边的底比侧栏暗一截（P5-95c，撤掉 P5-95b 的线；用户看过 P5-95b：“线有点丑啊。”线离卡片左边 4pt，和卡片的亮边像双重边框；主控建议改做乙，用户：“好，撤掉线，改做乙，直接做出来装上看”）：磨砂时底层分两块，形状和全屏时一样（侧栏那一列；其余是外框，侧栏收成窄条时标题栏整行也是外框）：侧栏列照 P5-95 叠淡色，外框在磨砂上叠 65% 不透明的深色外框色（P5-59 的 `frame`），比侧栏暗一截、仍透出一点磨砂。分界在侧栏右边沿，靠深浅不靠线；两边透出的是同一片背景，深浅差一直在。（P5-96：两层的不透明度可在 Settings 调，见下。）
  - Settings 里调两层的不透明度（P5-96；用户 10-14 看过 P5-95c：“能否把左右两边的透明参数放到settings中，可以随时调，随时看到效果。我理解其实就是透明度的调整”；主控提了做法，用户：“两件都按你的建议做。改变用滑块。”）：配置 `sidebar_opacity`（侧栏那一列叠的侧栏色）、`frame_opacity`（右边叠的外框色），0–100 的整数百分比，超出范围或不是整数时配置读不进（和别的设置项一样报错指出键名）。不写时侧栏用主题自带的 `wash`（现在七套都是 45），外框用 65（P5-166 起改成 0：用户 10-22 要右边比侧栏还透明，“改”）。Settings 的 General 页 `Interface` 下面一节 `Translucency`，两行 `Sidebar`、`Frame`，各一个滑块（和步进框同样的底色、圆角、高度），右边写当前百分比，步进 1%；卡片下一行淡字 `Only while the window isn't full screen`。拖动时主窗口底层跟着实时变（Settings 发 `Preview`，不写文件），松手写进配置文件；点轨道跳到那个值并写入；松手的值和在用的值相同（例如只点了一下旋钮）不写。写过的（哪怕等于默认）前面有圆点和 `Reset to 45%`，点了删掉这一项，侧栏回到跟着主题。换主题时没写的跟着新主题，写了的保留。全屏时两项不起作用。
  - 系统磨砂本身可调强度（P5-169；用户 10-23：“我想要右边的agent区域的背景能够调整的再透明一些，有点像是apple的磨砂玻璃那种的调整，但是现在已经是0了。没法调整了。”主控先误做了 P5-168（CLI 面板变透明，按不做收尾），用户看了：“我说的是背景变，为什么agent的cli背景也变了”，“就是最底下的那一个背景层，不是上面agent cli或者其他地方的”，“不用单独调右边，整体调都可以，因为现在左边右边分开不好做”；主控说了做法，用户：“可以，P5-168 不做，开始干吧”）：配置 `material_opacity`，0–100 的整数百分比，不写时 100（和以前一样），校验、写回照 `frame_opacity`。整扇窗户那一块系统磨砂按这个比例变薄（AppKit 视图的 `alphaValue`）：100 是原来的样子，越往下磨砂的模糊、提亮、着色一起越淡，后面的桌面越清楚；0 时系统磨砂不见，剩下窗口自己那层不着色的模糊（P5-170 起；原来 0 时像透明玻璃）。（P5-174 改：不再调整块视图的 `alphaValue`，模糊和提饱和度始终满的，Material 只调着色薄膜，见下。）左侧栏、缝、标题栏一起变，不分左右。Settings 的 `Translucency` 在 `Sidebar`、`Frame` 下面加一行 `Material`（全名 `Material opacity`），同一种滑块：拖动时主窗口实时跟着变，松手写进配置，写过的显示 `Reset to 100%`。点击不穿透：窗口明确设成接收鼠标（AppKit 的 `ignoresMouseEvents` 设为 false），整个窗口范围里的点击都落在 paddock 上，哪怕那里什么都没画、磨砂是 0；不设时 AppKit 让看得透的窗口在透明处把点击漏给后面的窗口。GPUI 画的各层（侧栏底色、外框、CLI 面板、卡片、标签）和 `sidebar_opacity`、`frame_opacity` 不变；磨砂的材质种类、深浅跟主题、常亮（P5-24b）不变；全屏时照旧没有磨砂、窗口不透明。
  - Material 调低时保留模糊（P5-170；用户 10-23 看了 P5-169：“看了，可以，但是我最想要的是那种磨砂质感的透明度。而不是现在到0之后全透明了。这个好做吗？”主控先提加 Blur 滑块，用户：“等一下，岂不是再加滑块变成4个了？”主控改提只用 Material 一个滑块，用户：“可以，就用一个滑块，你自己做吧”）：磨砂时窗口背景用 GPUI 的 `WindowBackgroundAppearance::Blurred`（原来是 `Transparent`）：GPUI 在窗口最底下垫一块常亮的系统磨砂，去掉着色和提亮的饱和度，只留模糊；系统磨砂在它上面照 Material 淡出。于是 Material 只管着色多重，模糊一直在，0 是只模糊、不着色的磨砂玻璃，不再调得出全透明。模糊强度固定（系统的），不加滑块，不用私有接口。全屏照旧不透明；点击不穿透、GPUI 画的各层、三个滑块都不变。（P5-174 查实：在 macOS 27 上 GPUI 垫的这块用 Selection 材质，里面只有一层空的 CALayer，没有模糊层，所以它什么都不显示，上面“模糊一直在、0 是磨砂玻璃”不成立，Material 调低时背后能看清形状。`Blurred` 留着无害，模糊改由系统磨砂自己保持，见下。）
  - Material 滑块只管着色，模糊始终保持（P5-174；用户 10-23 发来 macOS 苹果菜单截图（后面的橙色、蓝色窗口糊成一团团柔和的颜色，颜色仍然鲜艳）：“Apple的这种质感是不是很难达到？”“我要的就是最底下的那层能达到这个效果，现在第三个滑块material变得太快了，到80%的时候就是那种镜面的效果了。我要的在模糊的基础上的透明度。不知道我描述清楚没有”；主控复述（不管滑块在哪都保持菜单那样强的模糊，滑块只管磨砂上的颜色多浓），问“镜面”是能看清形状还是糊着但发暗：“对，就是第一种，背后能看清形状了”；主控提议两种材质都打包对比，用户选了“两种都打包对比”）：整块系统磨砂视图始终完全不透明，它的模糊（高斯半径 30）和提饱和度始终满的；Material 只调模糊上面那层着色（颜色薄膜和变亮/变暗的色调层）的不透明度，按比例线性：100 是系统原来的样子，往下拉背后那团模糊的颜色透得越多，0 时只剩模糊和提饱和度，背后是一团团柔和、鲜艳的颜色，看不清形状。着色层是 `NSVisualEffectView` 内部的层，AppKit 不公开：按类名找到 `CABackdropLayer`（模糊和提饱和度的滤镜），它上面的同级层（除了 `CAChameleonLayer` 桌面淡色，那层照系统的）就是着色；层名随深浅外观变，不按层名找。找不到就什么都不改，磨砂保持满强度。AppKit 换外观、重新显示时会重建这些层（新的是满强度），所以 GPUI 每画一帧都按 Material 重新设一次，换外观和显示时先让视图立刻重建再设。材质种类收在 `frost.rs` 的 `MATERIAL` 一个常量里，默认侧栏材质（Sidebar），菜单材质（Menu）改这一行就是；两种在深浅外观下层结构相同，都按上面工作。用户两版对比后定默认。不加设置项和配置键，不用私有接口；GPUI 画的各层、`sidebar_opacity`、`frame_opacity`、Settings 里 Material 滑块的样子和 `material_opacity`、默认 100、跟主题深浅、常亮、点击不穿透、全屏不透明都不变。
  - 磨砂时标题栏右端是分段胶囊（P5-171；用户 10-23 发来 Material 87% 的标题栏截图：“这块在透明度87%的情况下有些看不出来了。”第一轮把搜索框改成深色输入框（“可以，深色输入框，你自己做吧”）；用户看了又发来截图：“这三个不能作为一个整体做成一个胶囊嵌进去吗？先出设计图吧。”主控出了甲乙丙三种，用户选甲：“甲 交给omp去做”）：分屏按钮、Search、右侧栏开关合成一整块胶囊，高 28、圆角 8、1px 边框，两条 1px 宽、14 高的淡竖线隔成三段，比边框还淡一点；按钮段宽 30，搜索段 208，整块 270。磨砂时胶囊底用外框色（`frame`）60% 不透明、边框整色 `agents_rule`；不磨砂（全屏）时用标题栏的淡白底一半、边框 60%。搜索段的字、放大镜、⌘P 键帽照旧，按钮图标平时 `muted`、亮着 `agents_text`。某段悬停、或按钮亮着（分屏面板从它挂出来、右侧栏开着）时整段铺色：两端的段贴着胶囊外侧的圆角，内侧直边，隔开它的竖线不画；按钮段铺标题栏的悬停色（`bar_ground`），搜索段磨砂时再深一档（75%），全屏照旧。全屏时同样的结构；三段的点击、提示框、动效（分屏两半分开、放大镜倾斜、侧栏图标位移）、分屏面板挂的位置和快捷键都不变，标签让位时按胶囊的实际宽度扣。
  - 标题栏右端胶囊和选中标签同一块料（P5-173；用户 10-23 发来标题栏截图，指着右端胶囊：“我还是觉得最右边的那几个工具胶囊和整体的这个上面的条条不协调”；主控出了三种样稿 `docs/设计稿/P5-173-标题栏胶囊和标签协调/`，用户选甲：“甲 交给omp去做”）：去掉 P5-171 的描边，底色换成选中标签接面板时的实心终端底色，磨砂和全屏一样，看起来和选中标签是同一种料；高 28、圆角 8、整块 270 不变，去掉的 1px 边框分给两端的按钮段（各 31），搜索段照旧 208（P5-216 让出一段给总览页，改成 177）。两道竖线比原来淡一半（`agents_rule` 30%）。三部分悬停、亮着时的底色改用没选中标签悬停时那种淡底的做法（文字色 7% 叠在胶囊底上），不再用 `bar_ground`，搜索段磨砂时也不再单独加深。Search 右边的 ⌘P 不画键帽方块，改成一行淡字（`agents_dimmer`，比 Search 字更淡），命令面板里的键帽不动。胶囊和标签、`+` 一样下沉 `bar_drop`，落在同一条线上；分屏面板从胶囊挂出来的位置跟着胶囊走。三部分的图标、文字、悬停动效、点击、提示都不变。
- **磨砂上的标签胶囊半透明（P5-97，改 P5-95 的“标签胶囊和 `+N` 照旧不透明”）**（用户 10-14 发来标题栏截图：“没被选中的tab看起来稍微有点丑。”主控看图：没选中的标签是磨砂标题栏上唯一一块不透明的深色实心胶囊，像挖了个洞；提议改成侧栏卡片那样的半透明面，用户：“两件都按你的建议做。”）：
  - 磨砂时标签和 `+N` 的底改成半透明：同样的几档（没选中、悬停、选中；带状态色的照旧用状态色），直接是文字色或状态色的那个不透明度，不再叠在侧栏底色上；没有彩色圈的胶囊加一圈文字色 7% 的淡边（和侧栏卡片一样）；选中的照旧亮一档、带彩色圈。
  - 磨砂时每个标签的 `×` 都在行内（和选中的一样）、给它留出位置，没选中的照旧悬停才显出来；标签因此宽一点（多 17pt），标题不会被透出来的 `×` 盖住。`×` 平时不画底，悬停时一圈淡色。
  - 图标右下角状态点的圈照旧用不透明的那个颜色，好把点和图标隔开。
  - 全屏时照旧不透明，样子和以前一样。右侧栏卡片里的胶囊不变。
- **Settings › Agents 加一节 Integrations：每家 agent 接没接好、一键装技能（P5-94）**（用户 10-14 谈 P5-88 时：“我的理解是我想做成settings。然后里面列出一些agent，然后类似用户一键适配这种。”“就是settings里面用户能够一键配置agent”；看了 herdr 后：“其实我的最终目的是要想herdr的settings里面的一个agent适配的功能一样。”“那么我们是不是也可以这么做？（限于omp，pi，claude code以及codex这种）。”为此 ranch 先做了 R3（corral 恢复一家一个适配器）和 R4（只读 `corral integration status`）。主控出了样稿 `docs/设计稿/P5-94-Integrations/`，用户：“样稿可以，写任务文件吧”；看过任务文件和主控另拿的四条主意：“四条都同意，开始吧”）：
  - 和 herdr 的不同：corral 每次启动 agent 时自己把钩子挂上，不往 agent 的全局配置里装东西，所以状态那一列没有要装的，显示 `Built in`；要点的只有技能（往 `~/.claude/skills`、`~/.agents/skills` 写文件，要用户同意）。以后像 agy、amp 那样只能装全局钩子的，这一列才会有按钮（amp 见 P5-98，agy 见 P5-88；kimi 的钩子是共享配置文件里 corral 的一段，见 P5-179）。
  - 名单和顺序照 `corral integration status`，paddock 不写死；显示名 Claude Code、Codex，其余照种类名。每行三列：名字和版本（没版本写 `Installed`，没找到写 `Not found`、整行变淡、后两列写 `—`）；Status（`launch` 是绿色的 `Built in`，不认识的值照原样）；Skills。
  - Skills 把 `corral`、`corral-dispatch`、`paddock` 三个技能在这家会读的位置（status 里的 `skills[].target`）合成一个状态：都最新 `Up to date`；有缺的或不同的给一个按钮，全都没装是 `Install`，否则 `Update`，旁边一句黄字说哪个技能 `missing`／`changed`；只剩不归它们管的文件（`foreign`）是 `Not managed`。位置是几家共用的（`~/.agents` Codex、pi、omp、kimi（P5-179）都读，Claude 的设置目录 Claude Code、omp 都读；agy 只读 `~/.gemini/config/skills`，status 里是 `gemini` 位置，照列表画、照同样的流程装，P5-88），所以一处变了，几家一起显示 Update，装一次几家一起变成最新。找不到 `ranch` 时 `corral-dispatch` 不算进去，旁边写 `ranch not found`（出错是 `ranch didn't answer`）。
  - 点按钮先弹确认框：要写的文件（新的、替换的）、写在哪个技能目录、还有哪几家也读这个目录，提醒开着的 agent 重开才用上。确认后在后台照顺序跑 `corral install-skills --target <位置> --yes`、`ranch dispatch install-skills --target <位置> --yes`、paddock 自己装，只装这家读的位置里缺的或不同的；结果在底部消息条报一句（`Updated 1 file for pi`，失败红字带原因），然后重读。不做卸载。
  - 什么时候读：打开 Agents 页、点 Refresh、装完之后，在后台读（corral 要等各家 `--version`，一两秒）；读的时候标题旁写 `Checking…`、上次的结果变淡留着；不放进每秒刷新。corral 找不到或回答不认识时这一节只有一句红点错误。调的是 paddock 在用的 corral 命令（Settings 的 `corral command`，或启动时的 `--corral`），ranch 用 PATH 上的。
  - paddock 自己的技能和 corral 一样认 `CLAUDE_CONFIG_DIR`：设了就装到 `$CLAUDE_CONFIG_DIR/skills`，命令行 `paddock install-skills` 同样。
  - P5-104（用户 10-15 同意）：paddock 技能也支持 `gemini` 位置 `~/.gemini/config/skills/paddock/SKILL.md`，agy 的 Skills 列把它算进去，沿用列文件、确认、安装和重读的流程。`paddock install-skills` 默认包含这个位置，Claude Code、Codex 的位置不变。
- **集成 amp（P5-98）**（用户 10-14：“再加一个draft task，我还有amp需要集成”；R5 调研的五条：“按你的建议，五条都同意”；ranch R6 接入 amp、装全局插件后，看过样稿 `docs/设计稿/P5-98-amp/`：“接受你上面的建议，但是AMP的图标，你最好用真的。”“选B，样稿可以，开始吧”）：
  - amp 不能在启动时挂钩子，corral 在 amp 自己的配置目录装一个插件（`~/.config/amp/plugins/corral.ts`），status 里它的 `hooks` 是 `global`、带 `install{path,status}`。Integrations 的 Status 列照 `install.status`：`create` 是 `Install`，`same` 是绿色 `Installed` 加一个安静的 `Uninstall`，`overwrite` 是 `Update` 加 `plugin changed`，`foreign` 是 `Not managed` 加 `corral.ts isn't corral's`、不给按钮。版本号去掉 amp 自带的 `(released …, 3h ago)`，它放着会过时。
  - 点了先确认：装／更新写明那一个文件、只在 corral 启动的 amp 里起作用（用户自己开的、桌面版 Amp 可能也加载，但什么都不做）、每个加载它的 amp 多一个闲置插件进程、开着的 amp 要重开；卸载写明会删哪个文件、corral 开的 amp 会一直 Starting。确认后先 `--dry-run` 看它还是确认时的样子（变了就什么都不写，报 the file changed），再 `corral integration install|uninstall --agent amp --yes`；没写成也报原因。卡片下多一句说明，名单里有 amp 才显示（P5-88 起按家各一句）。
  - New Agent 多一种 amp（命令 `amp`，没有模型和强度）。amp 不收 `--prompt`，用户选 B：Prompt 照常填，下面一句 `amp starts first; paddock sends this once it is idle.`；start 时不带，窗格照常打开，后台 `corral wait <名字> --timeout 60` 到 `idle` 再 `corral send`。送不出去（一直 starting、等到的是 blocked、send 被拒）时侧栏底部红字说原因，原文放进剪贴板。选到 amp 时后台读一次 status，插件不是 `same` 就黄字提醒并给 `Open Settings`，不拦着 Start；面板重开时重读。
  - 图标用 Amp 真的：本机 `~/.config/paddock/icons/amp.png`（取自 ampcode.com 的 app-icon，不进仓库）；仓库 `app/assets/kinds/amp.svg` 是 paddock 自己画的剪影（三根电平条），只在本机没有原图时用。主题多一个 `amp` 颜色，七套各取一个暖黄，和另外四家分得开。Agent shell 的替身多一个 `amp`：`-x`／`--execute`、`--no-tui`、`-V` 和 amp 的管理子命令直接跑真程序，`threads continue` 照样托管。
- **集成 agy（P5-88）**（用户 10-14：“加一个draft 任务，集成agy agent”；ranch R8 接入 agy 后转达用户：“主要是想通过agy加进来读屏幕的能力，agy很少用。”照 amp 的做法接，不另做花样；10-15 用户定了图标、Prompt 必填的做法和验收：“五条都同意”）：
  - P5-104（用户 10-15 同意）：选 agy 时 New Agent 底部不显示 `empty task starts it idle`；`⌘↩ start`、`esc close` 和其余种类的提示不变。
  - agy 也是 `hooks:"global"`，插件是一个目录 `~/.gemini/config/plugins/corral`（corral 写 `hooks.json`、`plugin.json` 两个文件，ranch CONTRACT）。`install` 多一个 `enabled`，只有 agy 有：`false` 是用户在 agy 里停用了插件，这时 Status 列是黄色 `Disabled`，下面小字 `Run agy plugin enable corral`，仍可 `Uninstall`；`true`、`null` 或没有这个字段都不算停用（别家没有这个字段，不能当成 `false`）。其余状态和 amp 一样。
  - 确认框照 amp 的样子，文字按 agy：装／更新 `Writes 2 files in ~/.gemini/config/plugins/corral:` 列出那两个文件（`--dry-run` 只报目录，文件名照 CONTRACT），说明只在 corral 启动的 agy 里起作用、用户自己开的 agy 每个事件多跑一次 `sh` 什么都不记、Antigravity IDE 可能也加载但什么都不做、开着的 agy 要重开；卸载写明删那个目录、corral 开的 agy 会一直 Starting。卸载带回 `warnings`（目录没删掉）时消息条照原文接在后面。卡片下的说明按家各一句，名单里有该家才显示。
  - New Agent 多一种 agy，排在 amp 后（命令 `agy`，没有模型和强度，预设能存）。agy 不带第一句就一直 Starting，所以 Prompt 必填（用户选）：Prompt 下一句 `agy needs a first message to start.`，Prompt 空（只有空白也算）时 Start 变灰、⌘↩ 不起作用；有字照常 `corral start … --prompt <首句> -- agy`。选到 agy 时和 amp 一样读一次插件状态，没装、旧了、被停用各有一句黄字和 `Open Settings`，不拦着 Start；先选 amp 再选 agy 会重读。
  - 图标照 amp 的路子：本机 `~/.config/paddock/icons/agy.png`（Antigravity 官网的 apple-touch-icon，不进仓库）；仓库 `app/assets/kinds/agy.svg` 是 paddock 自己画的剪影（离地的折角），只在本机没有原图时用。主题多一个 `agy` 颜色，七套各取一个蓝，和另外五家分得开。Agent shell 的替身多一个 `agy`：`--prompt`（`--print` 的别名）和 `agy --help` 列的子命令（`agent`、`agents`、`changelog`、`help`、`install`、`mcp`、`mic-serve`、`models`、`plugin`、`plugins`、`remote-control`、`update`）直接跑真程序。等批准时 agy 报 `blocked`，来自 corral 读屏，界面不另标。
- **集成 kimi（P5-179）**（用户 10-24：“同时你也新建一个draft task：kimi的图标”；“我理解应该和claude code/codex一致的方法，我记得是官方的留在本地。”“顺带 New Agent 也能选 kimi”；主控问的四处用户逐条选：Settings › Integrations 给 kimi 一行、New Agent 钩子没装时提醒“要”；Agent shell 里敲 `kimi` 经 corral 起“要”；New Agent 选 kimi 时模型“不选，用 kimi 默认”；远程机器的 New Agent 也能选 kimi“要”。照 P5-88 接 agy 的做法接，不另做花样；ranch R48c 已让 corral 支持 kimi）：
  - 图标和 claude、codex 一样：本机有 `~/.config/paddock/icons/kimi.png`（或 `.svg`）时画它（Kimi 官网的 PWA 图标，不进仓库）；仓库 `app/assets/kinds/kimi.svg` 是 paddock 自己画的剪影（弯月和一颗星），只在本机没有原图时用。主题多一个 `kimi` 颜色，每套各取一个玫红／粉，和另外六家分得开，Colours 页的 Agent kinds 一组里可改。
  - kimi 也是 `hooks:"global"`，但不是 corral 自己的文件或目录：status 的 `install.format` 是 `marked-block`，`install.path` 是 kimi 和用户共用的配置文件（`$KIMI_CODE_HOME/config.toml`，没设时 `~/.kimi-code/config.toml`），corral 只增删其中首尾有标记的一段，没有 `enabled`。paddock 按 `install.format` 认装法，不按种类名猜；不认识的 format 照文件或目录处理。Status 列照 amp 的规则（`create` Install、`same` Installed 加 Uninstall、`overwrite` Update 加 `corral block changed`、`foreign` Not managed 加 `corral block in config.toml isn't corral's`），没有 Disabled。
  - 确认框按一段写：装／更新的标题 `Install corral's hooks for kimi?`（`Update …`），说明 `Adds corral's marked block to this shared file; nothing else in it changes:`，下面列那个文件（`~` 缩写照现有做法），标 `add block`（更新时黄字 `replace block`）；再一句只在 corral 启动的 kimi 里起作用、用户自己开的 kimi 什么都不记，和开着的 kimi 要重开。卸载标题 `Remove corral's hooks for kimi?`，说明 `Removes only corral's block from <路径>; the file and everything else in it stay.`，再一句卸了之后 corral 还认得出 kimi 就绪、但看不到它的每一轮和回复。消息条写 `Installed corral's hooks for kimi` 等。卡片下多一句 kimi 的说明，名单里有 kimi 才显示。确认后照旧先 `--dry-run` 再 `--yes`。
  - New Agent 多一种 kimi，排在 agy 后（标签、命令都是 `kimi`，没有模型和强度，预设能存）。Prompt 可选，同 claude、codex：有字带 `--prompt`，空着起成 idle，底部照常 `empty task starts it idle`。选到 kimi 时和 amp、agy 一样读一次 status，不是 `same` 就黄字加 `Open Settings`，不拦着 Start。文字照 ranch CONTRACT 写实际后果，不照抄 agy 的 “stay Starting”：kimi 的编辑器就绪由 corral 读屏认出，钩子没装也会显示就绪，但之后的 working、blocked、完成和回复都要靠钩子（带首句起的会一直 Starting），所以写 `corral's hooks for kimi aren't installed; corral won't see kimi working or replying.`，改过时 `corral's hooks for kimi have changed; update them in Settings.`。
  - Agent shell 的替身多一个 `kimi`：非终端、通用的 `--help`／`-h`／`--version`、kimi 的 `-V`、`-p`／`--prompt`（一次性打印），和 `kimi --help`（2.3.1）列的子命令 `export`、`fork`、`provider`、`session`、`acp`、`web`、`server`、`rc`、`remote`、`login`、`doctor`、`vis`、`install-desktop`、`app`、`migrate`、`upgrade`、`update` 直接跑真程序，其余经 corral 托管。
  - 远程 New Agent 也列 kimi，排在 omp 后（见 P5-124）。
- **接 canter（P5-195）**（用户 11-03 看完 canter 的调研报告后：“其他我都没有异议，可以按照你的建议走”；“也就是说这一版不做pause和fence，其他都会做，包括paddock相关的。”“如果其他agent委派出canter，要使用--yolo开出。”之后：“paddock 也加”；“我的意思是功能不能反向依赖，而不是开发顺序。以后canter要能独立运行的”。范围是 canter/main 交来、用户确认的需求单第 1～3 条。照 P5-179 接 kimi 的做法接，不另做花样）：
  - 图标：本机有 `~/.config/paddock/icons/canter.svg`（或 `.png`）时画它，规则和其它几家一样；canter 是用户自己写的 agent，没有官方标志。P5-204 起（用户 12-07：“paddock中canter的图标。你换成马蹄的那个。具体的，你可以问rein的主控”）用 rein 里 canter 的马蹄：仓库 `app/assets/kinds/canter.svg` 是 rein 侧栏标志 `HorseshoeMark` 那只马蹄的剪影（马蹄尖朝左、前倾 14°，八个钉孔镂空，没有槽线）；用户本机的 `~/.config/paddock/icons/canter.svg` 是 rein Dock 图标的样子：满格白底，黑马蹄带白槽线和白钉孔，不进仓库。两者都是 rein/main 12-06 照用户“白底+黑色马蹄”的要求手画的，用户同意进公开的 paddock 仓库。之前：P5-195 是一只 paddock 自己画的马蹄铁；P5-198 换成小马头（用户 11-03 联调后说“图标不对”，canter/main 答唯一的形象是终端欢迎头的像素小马；先做像素版，用户嫌和其他图标不协调，改画平滑的小马头，本机彩色版是较深绿底），P5-204 不再用。主题多一个 `canter` 颜色：另外七家没有用绿色，每套取它自己的绿（Rosé Pine、Rosé Pine Dawn 的调色板没有绿，取一个灰绿／橄榄绿），和另外七家分得开，Colours 页的 Agent kinds 一组里可改。
  - New Agent 多一种 canter，排在 kimi 后：标签 `canter`，命令 `canter --yolo`（用户：paddock 新建的 canter 也用 `--yolo`）；没有模型和强度，用 canter 自己的配置；预设能存。手改的命令（`canter`、带路径的、带别的参数的）读回成 canter；手动删掉 `--yolo` 照用户改的起，同 codex。canter 的 `-m` 不读成模型，也不打 `model=` 标签。Prompt 可选，同 claude、codex：有字带 `corral start --prompt`，把首句放进 canter 的位置参数是 corral 的事，paddock 不自己拼；空着起成 idle。canter 不用装插件或钩子，不读 status、不出提醒。
  - Agent shell 的替身多一个 `canter`，经 corral 托管时照用户敲的参数起，不自己加 `--yolo`。非终端、`-h`／`--help`、`-V`／`--version`，和 `canter --help`（0.1.0 · 16fb98c）列的管理和一次性子命令 `serve`、`service`、`upgrade`、`rollback`、`usage`、`exec`、`stats`、`mcp` 直接跑真程序；交互的 `canter`、`canter <首句>`、`--resume`／`-r`、`-c`／`--continue`，以及带 `-m`、`--tag`、`--yolo`、`--add-dir` 等选项的交互启动经 corral 托管。
  - 终端接管照现有 attach，不改。真实 canter 起成 corral agent 要等 ranch 让 corral 认得 canter。
  - 留给 P5-196（等 ranch 定 corral 的接口）：需求单第 4、5 条，暂停、沙箱按能力显示，Settings › Integrations 的 canter 一行。这一版也不做远程机器 New Agent 的 canter（没定）、Settings › Instructions 里 canter 的说明文件；Settings › Instructions 的名单不随替身多出 canter。
  - 需求单第 4、5 条（P5-197，照 ranch R56 的公开约定；用户 11-03 选：暂停按钮“变灰，悬停说明”，停 canter 有没关掉的会话“底部提示一句”）：
    - 能力字段：`corral ls`／`status` 的 `unsupported`（canter 是 `["pause","sandbox"]`，别家不带，当作空）读进 `Agent`。列着 `pause` 的、没在暂停的 agent，卡片上的暂停按钮变灰、点不动，悬停写 `Pausing isn't supported for <kind>`；暂停中的照旧能继续。「暂停全部」不算它：不去暂停它、不因它一直显示“还有没暂停的”，只剩它时按没有活 agent 处理。
    - `corral pause|resume` 报 `unsupported_kind` 时底部写 `Couldn't pause <name>: not supported for <kind>`；老 corral 的 `unsupported` 仍写 `needs corral upgrade`。窗口菜单的 Pause 项和卡片按钮同一个判断：不能暂停、没在暂停的变灰点不动，暂停中的仍是 Resume（主控 11-03 定）。
    - 沙箱：fence 档案选择器照 `fence profiles` 的 kinds，canter 不在里面，不给档案，带档案的 canter 预设也不带 `--sandbox` 起。canter 自带的沙箱 corral 不报，paddock 不显示；卡片的锁只看 `sandbox`（只指 fence），canter 恒为 null，不出锁。
    - Integrations：canter 一行照 `hooks:"launch"` 显示 Built in、排在 kimi 后、没有装卸按钮，不加状态来源说明。
    - 停止：`corral stop` 的回答带非空 `remaining_sessions` 时，底部写 `Stopped <name>; N canter sessions may still be open`，不弹框、仍算停成功。
    - 状态 `exiting`、`unknown` 照不认识的状态显示成 Unknown，不算在干活。
- **New Agent 底边把种类和模型·强度分成两块（P5-99，改 P5-43 的合并小块）**（用户 10-14 试 P5-98 后：“我是一直觉得那个地方是选模型和effort的地方”；选甲，看过样稿 `docs/设计稿/P5-99-种类和模型分开/`：“照你的设计作”）：P5-43 把种类、模型、强度合在一块（只有 Claude、Codex 两家时合理）；五家里三家没有模型可选，合在一块时 Claude、Codex 只显示 `模型 · 强度`、别家显示种类名，看着像选模型的地方。现在种类小块写“图标 种类名”，点开只列五家，选了就关；旁边模型小块写 `模型 · 强度`，点开只有 Model、Effort 两排，开着可连着选；种类没有模型时模型小块不显示。切换种类、预设、`edited` 的规则不变。顶上预设那排用户说“暂时不用改”。
- **New Agent 标出这个仓库上次开的 agent（P5-210）**（用户 12-16：“我在某一个repo中开了某一个agent，但是完成任务关掉之后，下一次再开，我就忘记上一次使用的是哪一个agent了……能否下一次开的时候，有一个标识之类的标识出上一次这个repo开的agent是哪个？”主控问的三处用户都选推荐的：只标识、不改默认；只算从 New Agent 开的；记种类、模型和强度）：
  - 在 New Agent 按 Start、`corral start` 成功后，按项目目录（展开 `~`、去掉末尾 `/`）记下种类，Claude、Codex 再记模型和强度；每个目录只留最后一次，最多记最近 32 个目录，存在 `~/.local/state/paddock/last-agents.json`（`recent-projects.json` 旁边）。写的时候先读文件再合并，别的窗口记的不会被盖掉；面板重开时重读。文件不在或读不懂就当没有记录。主控派的、命令行 `corral start` 开的、远程 New Agent 开的都不记；Controller 和普通 agent 都记，不记角色。
  - 当前项目目录有记录时，底边上方一行淡色小字 `Last here: <种类图标> Codex · gpt-6.3-astra · high`（没有模型的只写种类）；种类下拉菜单里上次那一项名字后面一个小 `Last` 标签。换了项目目录跟着换，没有记录什么都不显示。只是显示，点了没有反应，打开时选什么默认值照旧。
- **New Agent 开主控时选接着哪个会话（P5-214）**（用户 12-25：“我觉得需要用户自己选。”“这个我觉得如果不选就是现在的流程吧”）：
  - 只在本机开 Claude、Codex 主控时显示 `Continue from`。第一项也是默认值 `New session`，照旧启动，cairn 注入照旧。换项目目录、换种类、切回普通 agent、重开面板都重置；预设和 Last here 都不记会话。
  - 点开时在后台读已采用 cairn 的项目的 `list --json`，只列 `line_path` 和项目目录相同、`agent` 和种类相同、有 `session_id` 的 checkpoint。每个会话取最新一条，按时间倒序最多 20 条，时间照 Cairn 页，摘要只露一行。末项 `Choose in Claude…` 或 `Choose in Codex…` 在终端里用各自的列表选。没有 cairn、没采用或读不到都只留首尾两项。
  - 选了会话才给 Claude 加 `--resume <编号>`、Codex 用 `codex resume … <编号>`，在终端里选就不带编号。不用按目录接最近一次的 `--continue`，免得接到同目录派出去的 agent。模型、强度照表单，Will run 显示实际命令，手写的续接参数优先（包括 Claude 的 `-r`、`-c`，Codex 的 `-c` 仍是配置）。`Choose in Codex…` 时空着 First message 才能启动，否则 Codex 会把第一句话当会话编号，面板提示清空或直接选会话。选定编号和 Claude 自带列表照常接受第一句话。
  - 只有实际用了列表里的编号启动，才在后台反复查 `corral status`，最多 10 秒。`not_found` 或同名实例已更换就保留表单，提示会话可能已清掉，可以改选。状态一离开 `starting` 就开窗格。仍在 `starting` 或查询失败时隔 350 毫秒再查，到时照常开窗格，以便处理信任框等询问。
- **New Agent 的模型和强度从配置文件和 Codex 取（P5-100，改 P5-37 起写死的列表）**（用户 10-14 问模型是不是写死的，调研后定：“能否改为从配置文件取？……codex一天一次还是频繁。我觉得一个月一次都可以。……codex娶不到要有回退到写死的fallback。配置文件codex和claude都写，取到就覆盖codex，取不到就fallback到codex的配置文件。”同意取到的另存缓存、不写回配置、加 Refresh；`opus[1m]`：“那是我经常用的”，留着排第一；Settings 样稿 `docs/设计稿/P5-100-模型来源/`，用户：“就放 Settings 里，开始做吧”）：
  - 三层，前一层没有才用后一层。Codex：paddock 自己存的 `codex debug models` 结果（`~/.local/state/paddock/codex-models.json`，旧了也照用）→ `config.toml` 的 `[agent_models.codex]` → 写死的。Claude 没有列模型的办法：`[agent_models.claude]` → 写死的。`[agent_models.<种类>]` 写 `models`、`efforts` 两个列表，第一个模型是默认（Codex 例外，见下）；写错（空、不是字符串、多出的键）照配置出错报。paddock 只读配置，不写回。
  - 写死的：Claude `opus[1m]`、`fable`、`opus`、`sonnet`、`haiku`；Codex 照 10-14 的目录 7 个（用户看过后：“gpt-5.5 去掉吧”）；强度 low～max。
  - Codex 默认 `gpt-6-astra`、`high`（用户 10-14：“默认设为astra high”）：不管列表从哪来，里面有 `gpt-6-astra` 就默认它，没有才用第一个。
  - 问 Codex：打开或重开 New Agent 时，距上次问满 30 天（问失败也算问过）就在后台跑 `codex debug models`，不挡面板，答了就换上。只取 `visibility` 为 `list` 的、按 `priority` 排，各带自己的强度（有的有 `ultra`）。失败（没装、没登录、输出看不懂）不打扰，沿用上次的，记下原因。不读 Codex 自己的缓存文件。New Agent 和 Settings 同时只有一个在问。
  - 强度随模型：只列选中模型支持的；换模型时原强度新模型也有就留，没有用 `high`，再没有用最后一个。命令里手写的、不在列表里的模型给通用的 low～max。模型选单两个一行、强度一行最多六个，列表变长也不挤。
  - Settings › Agents 在 corral 下面加 Models 一节：Claude、Codex 各一行写列表（多于五个写前三个和 `+N`）、来自哪（`codex, Oct 14`／`config.toml`／`paddock's list`），Codex 一行有 `Refresh`，问着时写 `Asking codex…`，上次失败黄字写 `Couldn't ask codex: <原因>`。配置改了下次打开 New Agent 生效，不在 Settings 里编辑。
- **New Agent 模型选单改成一列、强度改成带动画的滑块，Settings 的 Models 一节重画（P5-101，改 P5-99／P5-100 的样子）**（用户 10-14 看了 P5-100：“这几个页面不能做的更加好看精致一些吗？”；样稿 `docs/设计稿/P5-101-模型选单精修/`，用户：“effort改成滑块，滑动的时候随着effort的大小最好有点动画。要兼容claude和codex的effort调整。codex默认astra high. claude code默认opus5.5。 settings就按照你的设计出”，选“A 一列”、Claude 默认“opus[1m]（照旧）”，看过可交互的滑块样稿：“可以，写任务文件开始做吧”）：
  - 模型一个一行、名字靠左，选中的淡强调色底加勾，默认的写小字 `default`；选单顶上右边写列表从哪来（`from codex, Oct 14`／`config.toml`／`paddock's list`）。
  - 强度是滑块：轨道上每档一个点，下面是档名，右上角是当前档；按、拖轨道或点档名都行，只停在档上。档位跟着模型（Claude 五档，Codex 有 `ultra` 的六档）。换档时拇指 280ms 滑过去、略冲过再回来；颜色按档名从主题的强调色经黄变到红（同名同色，两家一致），已走过的轨道、档点、档名、底边小块里的强度字都跟着；档越高拇指越大、光晕越强；从 `high` 起拇指外圈一圈圈扩散，越高越快。打开选单时拇指就在当前档，不从上次的位置滑进来。
  - Settings › Agents › Models：去掉表头；名字下面写来源，Codex 来自 codex 时前面绿点、上次问失败时黄点加 `Couldn't ask: <原因>`，问着时写 `Asking codex…`、标签变淡、`Refresh` 变灰；模型是可换行的小标签，全显示，默认的那个强调色加 `default`；`Refresh` 带刷新图标；说明缩成一句。
- **New Agent 底边去掉边框、分出主次（P5-102，改 P5-43／P5-99 的底边胶囊）**（用户 10-15：“下面那一行按钮在模型名字比较长的情况下，controller那个按钮会被挤到最下面”；看过两行等三版：“我总觉得这个设计还是不够优雅，主要是ui，不是逻辑。”选了去掉边框加分出主次，看过样稿 `docs/设计稿/P5-102-底边重排/`：“照丁做吧”）：原来五个同样描边的胶囊排一行、放不下就换行，分不出主次，Controller 看着也不像开关。现在底边一行不换行，都不描边，平时没底色、悬停出淡底、选单开着时亮着：左边主块是种类和模型·强度合在一块淡底里，中间细竖线分成两个点击区，各开各的选单（P5-99 的拆分不变）；旁边项目是淡色文件夹图标加名字，太长截成“…”；右边打开位置、Controller 只剩图标，悬停有提示：打开位置的图标按选择填满整格、顶上小标签或分屏那半边，选单从右边对齐挂出；Controller 是皇冠，开时强调色带淡底；一条细竖线后是 `</>` 和开始按钮。
- **收件箱重画（P5-103，改 P5-87 收件箱的样子，逻辑不变）**（用户 10-15：“notification这块的ui我觉得也不精致。总觉得弹出来之后怪怪的。功能没问题……请重新设计一下这块。再重申一下，逻辑没问题”；看过甲（挂在铃铛下浮起来）、乙（像 New Agent 在中间浮出）：“选甲，照你的设计做吧”；样稿 `docs/设计稿/P5-103-收件箱重画/`）：原来弹层底色和周围几乎一样、阴影浅，像贴在窗口上；固定 560 高，回复短时空一大片；底下是描边输入框加一行快捷键，像表单。现在照旧挂在铃铛下，底色比别的弹层再亮一点、细亮边、两层更深的阴影、圆角 14；高度跟内容，最低 300、最高照旧 560（窗口放不下时跟着缩）。名单栏底色稍深、不画分隔线；顶上 `Inbox` 大一号、个数是强调色小圆角数字、⇧⌘A 画成键帽；分组名 `Needs you` 黄、`New replies` 强调色、`Read` 淡；行圆角 10，选中淡强调色底，没读的新回复时间后一个强调色小圆点；名单栏底部 `⌃Tab next`、`Esc close`。右边头部不画线：agent 图标放在淡色方块里、名字，下面一行“状态 · 多久前”；`Open pane` 淡底带外跳箭头。原文和名字左边对齐；提示条和 `You · sent` 那块去掉描边。回复框收成一块圆角输入区，右下 `⇧↩ new line` 和圆形发送键（有字时强调色），不能回时这块里写原因。
- **收件箱回复框能对干活中的 agent 插话（P5-199，改 P5-87 的“只有空闲的 agent 能回”）**（用户 11-09 对 ranch：“现在委派出去的agent在工作的时候是没有办法send过去东西的，也就是说不能插话。我的理解是这块设计的有问题，我理解的是是可以插话的。”corral 做完 `send --steer`（ranch R57b）后让 ranch/main 把需求转给 paddock；看过任务文件和主控另提的两条：“都按你的建议来，开工吧”。需求原文 ranch `docs/需求/paddock-回复框能对干活中的agent插话.md`，命令和退出码以 ranch `docs/CONTRACT.md` 的 R57b 一节为准）：
  - 能不能插话只看 `corral status` 的 `capabilities.steer` 是不是 `1`（`Agent::can_steer`）；没这个字段（旧 corral、远程机器上的旧版）就不能。哪家 agent 支持（目前 Claude Code、Codex、omp）由 corral 发的时候说，paddock 不按种类先拦。
    - P5-233 改：corral 从 ranch R75 起另给 `supports.steer`，是 `false` 时就算 `capabilities.steer` 是 1 也不能插话（pi、agy、Kimi、amp），收件箱和聊天的输入框照旧关着，只写 `Working… you can reply when this turn ends`，不劝人升级。没有这一项的旧 corral 照旧，发的时候才知道。
    - P5-239 改：corral 说 `ok:true`、`confirmed:false`（已送出，没法确认收到；ranch R75 起给 pi 送 `!`、`/` 命令是这样）时，收件箱清空输入框，但不当成在干活，不等这一轮结束，框照样能用，下面写 `Sent, but corral can't tell if it arrived — check its terminal`；`Send to` 面板送完的提示也写明。都不自动重发。没有 `confirmed` 的旧 corral 照旧当成收到了。聊天里 `!`、`/` 开头的本来就不发，没有改。
    - P5-234 改：改文件的步骤 `failed` 又带行数，是只改成了一部分（ranch R77，omp），步骤行尾写 `+4 −1 failed`，也算进这一轮的合计；没有行数的失败照旧只写 `failed`、不算。合计里的文件按 agent 的目录补成完整路径再比，omp 写入时给相对路径、修改时给完整路径，是同一个文件就只算一个
  - 回复框：空闲时和以前一样，`corral send <全名> <文字>`。在干活（含 Stalled）且能插话时框照常可用，灰字提示换成 `Add to its current turn…`，发的是 `corral send <全名> <文字> --steer`；其余照 P5-87（文字原样一个参数，不加 `--force`、`--after`，后台发，同一个 agent 一次只发一条）。在干活但不能插话时框照旧关着，说明多一句 `(upgrade it to reply while it works)`。等你点框、启动中、暂停、出错照旧。
  - 结果（`inbox::outcome`）：成功同以前，框清空、留 `You · sent …`，新回复等这一轮全部做完才有。3 `draft_not_submitted`（字写进了对方输入框但没提交）：框清空、字不留，框换成琥珀色一句 `Written into its input box but not submitted — check it in its pane` 和 `Open pane ↩`（这时 ↩ 就是它）；corral 会把那段草稿和下一次 send 一起提交，所以这个 agent（同一个实例）的回复框一直关着，直到在收件箱里点了它的 `Open pane`（头部的也算）；它重启或不在了这条就作废。别的拒绝字都留在框里、下面写原因：`not_delivered` 照旧是 corral 的原话；`state_changed`、`unsupported_steer`、`unsupported`、干活时以 `/`、`!` 开头被 corral 以 usage 拒绝、PATH 上的 corral 太旧不认 `--steer`，各有一句英文说明，都让人等这一轮结束再发；不退回普通 send、不改用 `keys`、不自动重发。以为它空闲、按普通 send 发出去却被 `not_idle` 拒绝（它刚开始干活）时，能插话的说明是“再发一次就插进这一轮”。
  - 不改：Kanban Loop、新建 agent 的首句、终端选中送给 agent（P5-148c）这几处的 send，Esc、打断这类按钮，收件箱别的样子。
- **收件箱里直接看到 agent 在问什么（P5-222，改 P5-87 收件箱里等待中的那一行和横幅）**（用户 12-26 同意收掉 P5-215 时：“可以，收掉215，新建222和223”。只显示，不在收件箱里回答问题、批准命令；`composer` 的规则、↩ 就是 `Open pane` 都不变）：
  - 数据和总览页是同一份：`overview::asked` 从 `corral status` 的 `questions`、`command` 整理（题目用同一个 `questions`，命令按行截断用同一个 `command_lines`）。只在状态是等待时用，等待一结束就换回平常的样子；远程机器的一样。两样都没有（Codex、pi、omp 等，旧版 corral）时，左边照旧 `Waiting for input`，右边照旧 `It is showing a prompt in its pane`。
  - 左边那一行：提问写第一题的题目，命令写 `Wants to run <命令>`；换行并成空格，只占一行，放不下截断，琥珀色。corral 截短的命令末尾加 `…`。
  - 右边的横幅：提问逐题列，题目最多 6 行，下面是这一题的选项；选项只有细边、没有底色，也没有悬停和点击，和按钮区别开。命令写 `Wants to run a command`，下面用等宽字体原样按行显示，最多 12 行，特别长的一行折开，折出来的也算行；再多写 `+N lines`，N 也按折过的行数。corral 截短了的，在最下面固定的那一行里先写一句 `Incomplete — all of it is in the pane.`。
  - `Prompts can only be answered there.` 和 `Open pane ↩` 是横幅最下面固定的一行。横幅放在原文的滚动区外面，最高只到右栏减去头部、回复框和留给原文的一点；内容再多在横幅里自己滚，按钮不动。窗口小到排不下时，先让出原文，再让出最下面那块说明。
- **workspace 只按仓库收，同一仓库的 agent 永远挂在一起（P5-105，改 P5-89 的成员规则和 P5-93 的归属）**（用户 10-15 发来截图：主控在 My-Harness 里、委派出去的 `dev-agy-1` 落在外面另一个 paddock 组；查明是 My-Harness 只按名字记了两个主控。用户：“我觉得这样会不会复杂了点？哈哈”“不管agent开在workspace里面还是外面开了单独的agent（不再workspace下），我的理解就是一个repo下的所有agent都要挂在这个repo下。”从 workspace 里 New Agent、仓库还不在任何 workspace 时：“选甲”，把仓库带进来）：
  - 规则：workspace 的成员只有整个仓库（按主仓库路径），一个仓库只在一个 workspace 里。一个 agent 归哪只看它的主仓库；同一仓库的 agent 在左侧栏只出现在一处（一个仓库小标题下），不会一部分在 workspace 里、一部分在外面。读不到仓库、按名字前缀分组的 agent 照 P5-89 的前缀规则跟着走（前缀和某个 workspace 里一个仓库的目录名相同、且只有一个 workspace 有这个名字的仓库时跟进去），不能手动加入。
  - 入口：新建和 `Add repositories…` 浮层每个仓库只有一个勾，不再展开勾单个 agent，也不再列 `Not running`；前缀组不列。卡片详情的 `Workspace` 一格选某个 workspace 就把这个 agent 的整个仓库挪过去，`None` 把整个仓库移出；前缀组的 agent 这一格只显示、不能改。仓库小标题上的按钮照旧（本来就是整个仓库）。
  - 从 workspace 里开（P5-93 的三个入口）：agent 开起来后，它的仓库不在任何 workspace 里就把整个仓库加进这个 workspace；已在别的 workspace 里就不挪，agent 跟着仓库在那边；读不到仓库的什么都不记。
  - 旧名单：`workspaces.json` 里按名字单独记着的 agent，读到 corral 里它正在运行、知道它的主仓库时，换成它的仓库（仓库已在别的 workspace 里就只去掉这个名字）；不在运行或读不到仓库的名字不再起作用，下次改名单时去掉。存盘格式不变（`agents` 字段留着、读进来，写出时为空）。
  - 实际做法（P5-105 做完补）：`workspaces.rs` 判断归属只看主仓库路径（读不到时照前缀），不再看名字；`join` 带的是仓库；旧名单换算是 `adopt`。`agents.rs` 的 `named_read` 判断名单里的名字对应的、正在运行（照 P5-89 的读法：在 `corral ls` 里）的 agent 的仓库 Git 是不是都读到了（读到“不在仓库里”也算），`adopt_named` 按读到的换算。改名单都走 `Panel::edit_workspaces`：先重读文件、按已读到的换一遍，再做这次的改动。这次改动本身改变了名单就存盘（名单里剩下的名字随之去掉，这是改名单的既定规则）；没改变时，只有换过、而且名单里剩下的名字都读到了才存盘，否则内存退回读到的样子、不写文件。这样从 workspace 里开的 agent 的仓库已在别处、读不到仓库、那个 workspace 已被删等没变化的回调，不会把只换了一部分的名单存下去，免得还在等 Git 的名字被去掉（返工 R1）。左侧栏刷新时名单里还有名字就走一次空改动，名字都读到了才真正存盘。按 workspace 名字的顺序换，同一仓库的名字记在两个 workspace 里时归先换到的那个。成员浮层的 `Done` 只按浮层打开以来勾上、勾掉的仓库改（`Picks` 记着打开时的成员，`set_picked`），其余照文件现在的样子；浮层开着时换算或别的窗口加进这个 workspace 的仓库，浮层跟着勾上（`Picks::follow`），`Done` 不会撤掉（返工 R2）。浮层的列表按主仓库路径一项一行（`Panel::repositories`），同名不同路径是两行、分别勾（返工 R3）。
  - 界面细节：新建和 `Add repositories…` 浮层的列表标题从 `Repositories and agents` 改成 `Repositories`，下面的说明去掉 “Tick single agents to add only those.”，只剩 `A ticked repository brings every agent in it, and any started there later.`；每行是一个主仓库：勾、仓库目录名、个数（或 `in <名字>`，按这一个路径算），没有展开箭头；个数只数 Git 读到在这个仓库里的 agent，按前缀分组的不算。两行目录名相同时，名字后面多一段淡色的上级目录（`~` 开头，太长时中间省略）来区分；左侧栏的同名组照 P5-80 仍合成一组（返工 R3）。卡片 `Workspace` 一格：`None` 只在它的仓库在某个 workspace 里时出现；菜单里的 `New workspace…` 带上这个仓库；前缀组的 agent（仓库还没读到的也一样）这一格画成和别的格子一样的字，不是按钮。菜单里 workspace 名后面的淡字只数仓库（`Empty`、`1 repo`、`3 repos`）。
  - 不做：同一仓库分在两个 workspace、按 agent 挑成员、给前缀组单独记成员。
- **Settings 加一页 Instructions：看、改各 agent 的全局设定（P5-119）**（用户 10-16 经 cairn/main 转达：“是否可以在paddock的setting中显示出来各个agent的全局设定。而且可以切换到编辑。不管是claude的，还有codex和现在接入的所有的agent。”主控列了几条（只管主文件、安全保存、写明生效时机、没有就新建、omp 写明还读别家的、只管本机），用户都点了头；agy 选“只管 GEMINI.md”；看过样稿 `docs/设计稿/P5-119-agent全局设定/`：“那就甲。开始吧”）：
  - 放哪：Settings 左边 Agents 和 Diagnostics 之间新的一页 `Instructions`（图标用 Document），命令面板的 Settings 一组跟着多这一页。
  - 管哪些文件：`agent_shell::KINDS` 里每家只管一个主文件，路径照下表算（设了环境变量且不为空就用它指的目录）。Claude 的 `@` 引用、auto-memory、各家自带的记忆文件、其余配置和 agy 的另外几处、pi 的 `AGENTS.override.md` 都不读不碰；不管远端。

    | agent | 主文件 | 环境变量 |
    | --- | --- | --- |
    | Claude Code | `~/.claude/CLAUDE.md` | `CLAUDE_CONFIG_DIR` |
    | Codex | `~/.codex/AGENTS.md` | `CODEX_HOME` |
    | pi | `~/.pi/agent/AGENTS.md` | `PI_CODING_AGENT_DIR` |
    | omp | `~/.omp/agent/AGENTS.md` | 无 |
    | amp | `~/.config/amp/AGENTS.md` | 无 |
    | agy | `~/.gemini/GEMINI.md` | 无 |
    | kimi | `~/.kimi-code/AGENTS.md` | `KIMI_CODE_HOME` |
    | canter | `~/.canter/AGENTS.md` | `CANTER_HOME` |

    kimi、canter 是 P5-196 加的（用户 11-03：“1、2 都加”）：名单从此是 `instructions::KINDS` 自己写明的八家，排在 agy 后，和 New Agent 一样。kimi 的路径以本机装的 kimi 2.4.1 自带说明为准（官网定制页写的 `~/.kimi/AGENTS.md` 是旧版布局），它还读 `~/.agents/AGENTS.md`，卡片下写一句；canter 照 canter `docs/DESIGN.md` 第 20 条，只读这一份。

  - 看：顶上一排六家胶囊，有文件的带绿色实心点，没有的带空圈，选中的强调色淡底细边；点哪家下面换成哪家（编辑中其余几家变淡、点不动，免得丢了改动）。下面一张卡：头上主文件路径（家目录写 `~`，是软链接的后面淡色写 `→ <指向的文件>`）、大小（`3.7 KB`，按 1000 算，空文件 `Empty`）和 `changed Oct 15`（不是今年的带年份），右上 `Edit`；正文照 Markdown 画（`markdown_view`），只读，在卡里滚动；空文件写 `This file is empty.`；读不出来的（权限、不是 UTF-8）写原因，不给 `Edit`。卡下面一行：`<名字> reads this file when a session starts.`，omp 接一句 `It also reads other agents' global files, such as ~/.claude/CLAUDE.md and ~/.codex/AGENTS.md.`，agy 接一句 `Gemini CLI reads this file too.`，最后 `Changes apply to sessions started after you save; agents already running keep what they read.`（编辑中和没有文件时只留最后一句）。这一页不放进可滚动的列表，卡片占满剩下的高度；底部消息条出现时给它留出位置，不盖住卡片的按钮。
  - 改：点 `Edit` 先重读文件，正文换成等宽的多行编辑框（`TextInput::wrapping(true)`，原文，不渲染），头上黄色 `Editing`；底下左边一句改了几行（`1 line added`、`2 lines added, 1 removed`、`No changes`），右边 `Cancel`（丢掉改动）和 `Review changes…`（没改动时变淡、点不动）。
  - 对比：`Review changes…` 显示前后对比（`similar` 按行比），加的绿底 `+`、删的红底 `−`，前后各留 3 行，其余没变的折成 `⋯`；行号删的用旧文件的、其余用新文件的；长行折行。头上黄色 `Review`。底下写 `The current file is copied to <备份路径> first.`，`Back to editing` 和 `Save`。
  - 安全保存：
    - 进对比时定下备份名 `~/.config/paddock/backups/<agent>-<文件名>.<本地时间 YYYYMMDD-HHMMSS>`；存的时候先把这次核对过的原文件内容复制过去（只新建，名字被占了就加 `-2`、`-3`…，不覆盖已有备份），备份不成功就不写。备份文件建的时候就是 `0600`；`backups` 目录要新建时是 `0700`，已有的目录不改权限。
    - 编辑时记下 agent 的主路径和点 `Edit` 时解析到的文件。从读进来到保存，文件变了的都算冲突：进对比时、Settings 回到前台时、按 `Save` 时都从主路径重新解析一次，解析到的文件和打开时不同（链接改了指向、普通文件变成链接或反过来）、它不是普通文件、或内容和读进来时不同。冲突时卡片顶上黄条 `This file changed on disk after you opened it.`，`Save` 变淡点不动，只给 `Copy my text`（编辑框全文放进剪贴板）和 `Reload`（丢掉自己的改动，从主路径重新解析、读新版接着编辑；文件没了就回到看）。
    - 主文件是软链接的，一路跟到最后指向的文件，写那个文件，链接本身不动。
    - 先写同目录的临时文件（建的时候就是 `0600`，写完 `fsync`，再设成原文件的权限）；改名换上去之前，从主路径重新解析、再读一次要被替换的文件并比较，变了就删掉临时文件和刚做的备份、按冲突处理，不写、编辑框内容保留；没变才改名换上去。中途失败删掉临时文件和刚做的备份，原文件不动。没有加锁，这最后一次比较和改名之间（几个系统调用）别处的改动仍会被覆盖，备份里是核对过的内容、不是那次改动。
    - 写失败（备份或写入）在底部消息条红字写原因，编辑框里的内容和对比都留着；写成功回到看，消息条写存了哪个文件、旧的备份在哪。
  - 没有文件：卡头路径加 `Not created`，正文写 `<名字> has no global instructions file yet` 和 `<名字> reads <路径> when a session starts.`（omp 接上面那句别家的），给 `Create file`：建好目录和空文件（不覆盖已有的）后直接进编辑。
  - 什么时候读：打开这一页、点某一家、点 `Edit`、Settings 回到前台时，在界面线程上直接读（一家一个小文件）；不放进每秒刷新。
  - 实际做法：`app/src/instructions.rs`（路径、读、跟软链接、备份、整份替换、新建、对比行和大小日期的说法），`app/src/settings_instructions.rs`（这一页，照 `settings_integrations.rs` 挂在 `settings_view.rs` 下）。测试只测看的一侧（路径和环境变量、文件不存在、软链接指向、读出的内容和大小，`app/tests/instructions.rs`）；编辑、备份、保存、新建不写测试（用户：“测试的时候不要加编辑的测试，但是要有可以编辑的功能。”）。
- **远程机器上 corral 托管的 agent：看、attach、回复、停和暂停恢复（P5-90 甲层；乙＝在远程开 agent、丙＝远程的 git／Changes／Kanban／Cairn／Activity 不做）**（用户 10-14：“我要能在paddock中加载远程的corral托管的agent”；10-15：“本地的agents和远程的agents隔离开，远程的就是远程的，本地的就是本地的。开agent和左侧agents显示区页隔离开”，定了一窗切换、切走保持连着、收件箱铃铛合并、New Agent 先只在本机；10-16 同意停、暂停恢复并进甲，远端已有窗口接着时远程只读接入、本机照旧拒绝；调研见 P5-90a）：
  - 配置：`~/.config/paddock/config.toml` 里用户手写 `[[machines]]`：`name`（小写字母、数字、`-`，不重复，不能叫 `local`）、`ssh`（交给 ssh 的目标，不空、无空白和控制字符、不以 `-` 开头）、可选 `corral`（远端路径，`~` 换成那边的 `$HOME`）。写错的那一条不进 paddock，左侧栏底部写一句原因，配置其余部分和本机照常。没写 `[[machines]]` 时界面、布局文件和以前一模一样。
  - 传输（`app/src/remote.rs`）：只用系统 `ssh`，登录全听用户自己的 ssh 配置，paddock 不读 `~/.ssh`、不存凭证。每台机器一条 paddock 自己的复用连接，控制套接字在 `/tmp/paddock-<uid>/`（0700、查属主、不是链接、路径守住 macOS 104 字节），命令行带 `ControlMaster=auto`、`ControlPersist=600`、`BatchMode=yes`、`ConnectTimeout=10`、`ServerAliveInterval=5`、`ServerAliveCountMax=3`，目标前 `--`。连上时先做引号自检（带 `'`、`$()`、反引号、换行、中文的一段字原样回来，不对标 `Shell not supported`），再找 corral：配置写的，否则 ssh 跑命令的 shell 里 `command -v corral`（得是绝对路径），否则 `$HOME/.local/bin/corral`；`corral --version` 的 contract 不是 `"1"` 就标出来、不读列表。远端每个词都用自己的 POSIX 单引号写法（`'` 写成 `'\''`），收件箱里打的字也一样；没用 `shell-words` 的 `quote`，它让 `{}`、`!`、`^` 不加引号。ssh 退出码 255 按它写的话分成认证失败、host key 不认识、连不上；另有找不到 corral、contract 不对、shell 不支持、本机起不来 ssh。
  - 轮询：每台一个自己的线程（`Poller::remote`），每秒看一次该不该读：在线时 2 秒一轮，一轮两次远端调用（`corral ls`；各 agent 的 `corral status` 合成一条命令，各答之间一行只有 `\036`，再按它拆开）。没选常驻远端 shell：两次调用已经在实测的 1 秒左右，常驻 shell 要自己管它的生死和输出边界，断线时更难收拾。读不到时退避：1 秒起翻倍，最多 60 秒；墙上时钟比单调时钟多走 5 秒以上（Mac 刚睡醒）立即试；点切换栏上出错的机器、或要求刷新时也立即试。ssh 和远端调用都在后台线程，界面线程只读通道和快照。
  - 隔离：每台机器自己一套左侧栏（`Sidebar`，带 `remote`）、窗格布局和窗格。远程的左侧栏不读本机任何目录：没有 Git 摘要、按仓库分组（按名字前缀分组）、workspace、Activity，路径按那台的 `$HOME` 写 `~`。窗口里显示的那台用原来的字段，别的机器停在 `seats` 里照样连着、照样轮询，读到新列表时它们的窗格照本机规矩放掉结束的 agent。看板的 agent 认领、New Agent 的目录候选、Diagnostics 的 `Latest corral ls`、退出时问的 shell、`paddock ctl` 一律只看本机那套；看着远程时 `paddock ctl` 照样作用在本机那套（`open`／`close`／`inspect` 等照常回答、照常生效，晚到的 `corral start` 结果也照常放下），切回 This Mac 时看到结果，busy 仍只在用户手上正有事时；`--focus` 不切换机器，只让那个窗格成为本机那套的当前窗格，切回时拿到键盘。不在用户眼前的那套（等着的机器，或为 ctl、晚到的启动结果临时请进来的本机那套）新建窗格不拿键盘，活动窗格里的新回复也不算已读；本机 New Agent 晚到的启动结果整件落在本机那套；停、暂停恢复的结果提示和刷新回到发起时那台。
  - 切换栏：配了远程机器时左侧栏顶上一条（收成窄条时竖排，各写名字前两个字）：`This Mac`、各机器名；每台写要用户看的 agent 数（同铃铛口径）、在线一个绿点，不在线写 `Connecting…`、`Reconnecting in 8s`、`Can't sign in`、`Host key unknown`、`corral not found`、`corral contract 2, needs 1` 等，悬停写原因和要做的事（如 `Run ssh <目标> once in Terminal`）。点哪台换成哪台；点出错的那台立即重试。（窄条的画法由 P5-192 改成浅槽里的机器图标，点击、重试和悬停说明不变。）
  - 布局：本机的照旧存在 `layout.json` 原来的字段，每台远程机器另存一份（`machines.<名字>`：标签、窗格、折叠的组），没有远程机器时这一项不写；某一份坏了只丢那一份。重启后远程窗格先写 `Connecting to <机器>…`，那台读到这个 agent、实例没变时自动 attach；读到它已不在或实例变了照本机「agent 结束」关掉。配置里暂时去掉的机器，它那份留着。
  - 远程视图：右侧栏 Changes、Kanban、Cairn 只写 `<agent> runs on <机器>; this tab reads this Mac only.`，不读本机；Browser 照旧。左侧栏下面没有 Activity、没有 New Workspace。New Shell、新标签面板里的 Shell／Agent shell 只在本机，不悄悄开到本机（P5-122 戊改成小卡）；面板里不列 shell。New Agent 起初也只在本机，P5-124 起在显示着的那台上开（见 P5-124）。命令面板只列这台的 agent。
  - attach：远程窗格在本机 PTY 里跑 `ssh -tt -e none -S <套接字> <保活参数> -- <目标> '<corral 绝对路径>' 'attach' '<名字>'`。attach 前照本机核对实例；`attached` 不是 0 时远程只读接入，窗格顶上一条 `Read-only: attached elsewhere`，那台读到只剩这一个时自动能打字；本机照旧拒绝。ssh 自己退出 255 时窗格写 `Lost connection to <机器> — reconnecting…`、不收键盘，那台再读到这个 agent 且实例没变就自动重接。
  - 断线：那台读不到时 agent 留着上次的样子、画暗，错误一行写原因和 `read <多久> ago`，不算消失、不关窗格。
  - 收件箱和铃铛：所有机器的合在一起，远程的行在项目名前写机器名，右边标题写 `<名字> · <机器>`；某台读不到时这台一行 `corral · <机器>`。点 `Open pane` 切到那台再定位；就地回复走那台的 `corral send`。铃铛数所有机器的。
  - 停、暂停恢复：走显示着的那台的 corral。停的确认框写 `Stop <名字> on <机器>?`。一键暂停只管显示着的那台（它的按钮只看得到这台的 agent），要问时确认框加一行 `These agents run on <机器>; only they pause.`。
  - Diagnostics：每台远程机器一行：连没连上（或问题）、corral 路径、版本和 contract、最近一次错误和时间。
  - 测试（`app/tests/remote.rs`、`remote.rs` 里的单元测试、`config.rs`、`tests/layout_state.rs`）用假 `ssh` 脚本把命令交给本机 `sh -c`、配假 corral，不连任何机器；按用户 10-16 “不要测试任何断网的测试”，断线、重连只做功能、不写测试。
- **远程视图的界面优化（P5-122，改上一条 P5-90 的切换栏、断线、远程视图三处的画法和提示；连接、重连、attach、只读判断不变）**（用户 10-16：“继续远程agent的接入，可以在paddock新建远程agent等功能以及paddock上远程显示的界面优化”；新建远程 agent 用户定不做：“paddock只需要列出来远程机器corral托管的agent就好了”；界面优化“主控先出一版样稿”，看过样稿 `docs/设计稿/P5-122-远程界面/`：“甲乙丙丁一戊都要”；丁二不做）：
  - 甲 切换栏：左侧栏顶上改成和 P5-121a Cairn 切换同一套画法（凹槽、实心胶囊的阴影抽到 `app/src/sunk.rs`，两处共用）：一道压暗的凹槽（磨砂时是半透明的黑），每台一颗胶囊，按字宽再平分余下的宽；显示着的那台实心强调色、侧栏底色的字加粗，它的状态点、`●n`、短状态也用底色字（短状态 75%）；别的正文色、悬停变亮，状态点绿、`●n` 琥珀、短状态出错红、否则淡。（返工 1 加：用户“remote那个胶囊上最好能够显示里面有没有agents”，选“写个数”）远程机器的胶囊写那台 corral 托管的 agent 总数（返工 2 试过样稿 `G-Count.dc.html` 三“小图标加数”，返工 3 用户改选一“计数小签”：状态点或短状态之后、`●n` 之前，数字放在 Cairn 切换同款的条数小签里（`sunk::count`，两处共用），没选中正文色字、文字色 12% 的底，显示着的那颗底色字、底色 18% 的底；不在显示的那台也从它自己的侧栏取，读不到时是最后读到的数，一个没有时不写）；`This Mac` 和窄条不写。短状态、悬停说明、点出错的那台立即重试照旧。放不下时折行，凹槽圆角固定 15（一行时是全圆）。收成窄条时的竖排不变。（P5-139 改：宽的切换栏不再有凹槽、外框和阴影，左右和下面的 workspace 框、卡片列表对齐，上面留出余量；每台一个按字宽的小格、靠左排，放不下照旧折行；没选中的用淡一档的正文色、悬停变亮，选中的只有一层淡强调色（18%）的圆角小方底、没有细边，字亮、中等粗细。显示的信息、点击和右键菜单都不变。窄条由 P5-192 改成浅槽里的机器图标。）
  - 乙 远程窗格标机器：远程 agent 窗格的标题行，名字前（状态图标后）一枚机器小签：圆点加机器名，11 号半粗，底色是机器色 14%。机器色取主题的 `agents_blue`，它和强调色色相差不到 30° 而 `agents_purple` 更远时取紫色（Tokyo Night 的强调色就是那个蓝、Tide 的两色很近，都用紫）。输入框右上角的名字签名字后跟机器名，放在一个小方块里：静止时机器色字、文字色 8% 的底，亮起时底色字、底色 18% 的底；宽度计算算上它。本机窗格不画。只读条照旧。
  - 丙 读不到、连接中：读不到时左侧栏列表顶上一条红色细边的横幅：第一行是切换栏短状态带机器名（`Can't connect to <机器>`、`Can't sign in to <机器>`、`Host key of <机器> unknown`、`corral not found on <机器>`、`corral contract 2 on <机器>, needs 1`、`Shell on <机器> not supported`、`Can't start ssh for <机器>`；ssh 连得上而 corral 那边出错时 `Can't read <机器>`），第二行 `Showing what was read <t> ago.`（读到过时）加悬停说明里的建议（如 `Trying again by itself.`；corral 出错时是原因），右边 `Try again`，点了和点切换栏那台一样。卡片照旧整张变暗，原来列表顶上那行红字不再画；读不到又从没读到过 agent 时只有横幅、不画空状态。刚切过去、那台还没答过时写 `Connecting to <机器>…`，下面三张渐淡的灰卡。读到了、没有 agent 照旧 `No agents on <机器>`。
  - 丁一 右侧栏说明卡：远程视图里 Changes、Kanban、Cairn 换成居中的虚线框说明卡：标签自己的图标（机器色、机器色 12% 的方底），`<标签> reads This Mac`，`<agent> runs on <机器>. Changes, Kanban and Cairn read only this Mac's repositories for now.`（没有当前 agent 时 `Agents here run on <机器>. …`），`Show This Mac` 按钮切回本机。标签本身不变；Browser 照旧。
  - 戊 只在本机能做的（规则在 `app/src/local_only.rs`）：远程视图里底部菜单的 `New Shell`、`New Workspace…` 变灰、点不了，右边写 `This Mac`（不写快捷键）。从快捷键、菜单栏、命令面板等别的入口要这两样时，不再写红字，左侧栏底部上方一张小卡：`Shells open on This Mac.`／`Workspaces are on This Mac.` 加 `Switch to This Mac`；点了切回本机（同切换栏），再照常做那件事（New Shell 开 shell、New Workspace 打开新建 workspace）。New Agent 原来也在这里（变灰、`New agents start on This Mac.` 小卡），P5-124 起改成在那台上开，不再给切换。小卡不自己淡掉，下一条消息、点它的按钮、或切到别的机器时去掉。新标签、分屏面板在远程视图本来就不列 Shell／Agent shell；万一被要也走同一张 `Shells open` 卡，换回本机后开普通 shell。
  - 样稿底部菜单里的 `Pause all on 5090`、`Refresh` 和侧栏底部 `+ New Agent` 是凑样子的，没有加（paddock 侧栏底部本来只有菜单按钮，没有 `+`）。
  - 测试只测规则：`local_only.rs`（本机照常、菜单不灰；远程菜单变灰、要的时候给切换；点切换先换到本机、再做那件事，做的时候已在本机、不再给切换），`window.rs` 的机器小签只给远程 agent 窗格、机器色在每个预设里离强调色够远，`to_tag.rs` 名字签带机器名，`remote.rs` 横幅的字。界面画法不写测试，不起窗口截图，留给用户实际看。
- **远程机器能改名、藏起来、放回来、删掉（P5-123，在 P5-90、P5-122 之上；连接、重连、attach、只读判断和 `name` 的规则不变）**（用户 10-16：“我想能够配置显示不显示某一个remote。”“提供可以删除某一个remote的入口”“我觉得remote的名字也可以定制”；入口放 Settings 加一页再加右键，藏起来的机器当成没配；看过样稿 `docs/设计稿/P5-123-远程机器/`：“都按你的来，照样稿做吧”）：
  - 配置：`[[machines]]` 每条多两个可选键。`label` 是显示名：去掉首尾空白后不为空、不含控制字符、最多 40 个字符，没写就显示 `name`；写错了这台不接、说明哪台哪个键（同别的键）。`show = false` 是藏起来，没写或 `true` 是显示；paddock 放回来时删掉这一行，不写 `show = true`。`name` 照旧是身份：保存的窗格布局、连接的 socket、内部的查找都按它。
  - 改写 `config.toml`（`settings::edit_machine`）：每次读文件现在的样子，用 `toml_edit` 只动那一条的那个键（别的键、注释照旧），文件读不成配置、那台已不在文件里、或者文件里有两条以上同一个 `name` 时（返工 1：分不清要改哪条，删一条会让另一条顶上）不写并提示 `Not changed: …`，运行中的机器也不动；别台写错不妨碍管这一台；改完立即在主窗口生效，Settings 的那份也换成新文件。手改照旧（重开生效）。
  - Settings › Machines（排在 Agents 后）：页头说明、每台一行（状态点、显示名、ssh 目标，设了 `label` 时后跟 `· id <name>`，状态 `Online · <n> agents`／切换栏短状态／`Hidden`／手加还没接的 `Connects after a restart`，`Show` 开关，`Remove…`）、页底 `To add a machine, write a [[machines]] entry in config.toml.`；一台没有时写 `No other machines are set up.`。点显示名就地改名：Return 或点别处存，Esc 取消，清空或写回 `name` 就删掉 `label`；两台显示名一样时那一行写 `<另一台> is shown by this name too.`。
  - 胶囊上右键（远程机器的，宽窄都有；`This Mac` 没有）：`Rename…`（打开 Settings › Machines 进那一行的改名）、`Hide <显示名>`（立即藏）、`Remove <显示名>…`（打开 Settings › Machines 出确认）、分隔线、`Machines Settings…`。胶囊里的显示名最宽 120，截断加省略号，悬停说明第一行写全名。
  - 删掉的确认在 Settings 窗口里（同 Integrations 的确认框画法）：`Remove <显示名>?`、样稿 B 的正文，没藏的机器多一句 `To keep it for later, hide it instead.` 和 `Hide instead` 按钮；`Cancel`、红色 `Remove`。
  - 藏起来 = 当成没配：正显示着它时先切回 This Mac；它的窗格关掉（那台的 agent 照旧跑），切换栏、收件箱、铃铛里没有它，全藏了切换栏不画；它的布局按它现在的样子留在保存的布局里，放回来时按配置里的顺序回到原位、恢复窗格。删掉同样拆下，但布局一起忘掉，`[[machines]]` 那条从文件里删掉。拆下时（返工 1 改）先封住新的请求和 attach，停掉这台已在进行的请求（attach 的窗格已随窗格关掉），等它们都结束后，由最后结束的那个在后台对本机的 ssh 控制 socket 发 `ssh -O exit` 关掉主连接（不连那台机器）；拆下时什么都没在进行就立即关（返工 2 改）。过了一次请求的时限还有没结束的（包括登记了还没起来的），先关一次，最后那个结束时再关一次，因为登记过的请求或 attach 起得再晚也可能用 `ControlMaster=auto` 重新建起主连接；attach 的窗格在进程结束前一直算在进行中。同一次运行里放回来的机器用一个新编号的 socket（第一次照旧用原来的名字，重开后照样复用），旧连接还没关完也碰不到新的。
  - 显示名用在所有把机器写给人看的地方：切换栏、窗格机器小签和名字签、收件箱、读不到的横幅、连接中占位、停和暂停的确认框、右侧栏说明卡、Diagnostics、连接出错的提示。改名后已经写在窗格里的一次性提示（`Connecting to …`、`Lost connection to …`）到下次刷新才换。
  - 测试：`settings.rs` 的改写（加删 `label`、加删 `show`、删一条别的不变、删对那条、文件被别处改过时照现在的文件改、读不成或那台不在时不写），`config.rs` 新键校验，`roster.rs`（藏和删之后不在座位上、放回来窗格布局还在且回到原位、给人看的是显示名而身份是 `name`），`seating.rs` 座位插入和拿出。界面画法不写测试，不起窗口截图，留给用户实际看。
- **在远程机器上开 agent，简单版（P5-124，在 P5-90、P5-122、P5-123 之上；改 P5-90／P5-122 戊的“New Agent 只在本机”；连接、重连、attach、只读判断、改名藏删不变）**（用户 10-16：“remote也可以启动agent（但是功能比较简单的那种，就是能启动一个就行）”；10-17 主控列的五条建议“全照建议”，5090 只用 pi、omp 的规矩不写进代码；看过样稿 `docs/设计稿/P5-124-远程开agent/`：“照样稿做吧。做的精致一些。”）：
  - 入口：远程视图里 New Agent 的各个入口（底部菜单那一行、⇧⌘N、菜单栏、新标签／分屏面板的 `Agent…`）不再变灰、不再出 `Switch to This Mac` 小卡，打开那台的精简对话框；那台机器胶囊的右键菜单最上面加 `New Agent on <显示名>…`，分隔线下是 P5-123 的四行，点了先切到那台（同切换栏）再打开同一个对话框。那台没连上（连接中、连不上）时底部菜单那一行变灰、右边写切换栏的短状态（`Connecting…`、`Can't sign in` 等）；别的入口这时在左侧栏底部写 `Can't start an agent on <显示名> now: <短状态>`。New Shell、New Workspace 照旧只在本机（戊）。规则在 `app/src/local_only.rs`（`new_agent`、`new_agent_row`）。
  - 对话框（`app/src/remote_agent_view.rs`，样稿 C、D）：标题 `New Agent on` 加机器小签（机器色，同 P5-122 乙）。只填三样，标签列等宽、控件左缘对齐：
    - Agent：打开时经那台的登录 shell 查一次 `claude codex pi omp kimi`（每种 `command -v`，找得到的写一行种类名），只列找得到的，按 Claude、Codex、pi、omp、kimi 的顺序，凹槽胶囊（同 `sunk.rs`），默认第一种；查的时候写 `Checking…`，一种都没有时写 `No Claude, Codex, pi, omp or kimi found on <机器>.`，查不成时写原因，这两种 Start 不能点。amp、agy 不列（一个要装插件、一个必须带第一句话）。kimi 是 P5-179 加的（用户 10-24 选“要”）：它也要装钩子，但不装也能起来、编辑器就绪由 corral 读屏认出；远端钩子装没装这里不查，不出提示。
    - Directory：默认 `~`，可手填，只收绝对路径、`~`、`~/…`，别的（空、相对路径、`~user`、控制字符）当场在框下写原因、框标红、Start 不能点。不浏览远端目录。`~` 用连接时拿到的那台 `$HOME` 展开，不用本机的。最近用过的目录按机器分开记 5 个（`recent-remote-dirs.json`，在布局文件旁，键是机器的 `name`），和本机 New Agent 的 `recent-projects.json` 不混，框下 `Recent` 一排小签，点了填进去。
    - Name：可留空，占位字写会用的名字：`<目录最后一段>/<种类>`（目录是 `~` 时是 `home`，最后一段照本机前缀的规则把空格等换成 `-`）；手填的照本机规则（`前缀/名字`，不带空白，两段都不以 `-` 开头）。不管留空还是手填都加 `--unique`，以 corral 返回的名字为准。
    - 不选模型、强度，不填第一句话，不出插件提示，不做 Controller 开关（一律 `role=regular`），不选摆在哪。
  - 远端怎么起（`app/src/remote_start.rs`）：经那台的连接跑 `exec "${SHELL:-/bin/sh}" -l -i -c '<corral 绝对路径> start <名字> --unique --cwd <目录> --label role=regular -- <种类的命令>' </dev/null`：用远端用户自己的交互登录 shell，profile 和 rc 里加到 PATH 的都找得到（P5-124b：5090 的 nvm 写在 `~/.zshrc`，zsh 只在交互时读它，原来的 `-l -c` 找不到 pi）；查种类也走同一个 shell；内外两层每个词都用 `remote::quote` 的单引号写法。corral 路径用连接时找到的那个。超时 120 秒，同本机。corral 答 `ok: false` 时把它那行 JSON 原样显示在对话框里（登录 profile 先打印的字略过），`bad_cwd` 时目录框标红；没有 JSON 时显示 stdout、stderr 原文；ssh 自己的失败写 P5-90 的原因。对话框不关、填的都留着；改了目录或名字，错误框和红边收起。
  - 起好后：对话框关掉，新 agent 照本机 New Agent 的默认摆放（当前窗格；从新标签、分屏面板来的照那里），窗格 attach 到那台的这个 agent（照 P5-90 的远程 attach），那台的侧栏立即刷新一次。这时已切到别的机器的话，落在那台的那一套里（同本机晚到的结果落在本机那套），键盘留在用户手上；那台已藏起或删掉就不开窗格。按了 Start 后 Esc 关掉对话框也照样落地；这时再要 New Agent 回到那个还在起的对话框。
  - 精致：尺寸、字号都走 `ui.px`；颜色全从主题取。每个控件有悬停、按下、不能点；三样有键盘焦点环（强调色细边加一圈淡强调色）；Start 按下后写 `Starting…`、不能再点，它的宽度固定，Cancel 不挪。键盘：打开时焦点在 Directory，Tab／⇧Tab 在 Agent（有可选的时候）、Directory、Name 之间转，Agent 胶囊有焦点时 ←→ 换，⌘↩ 开始，Esc、⌘W、Cancel、点暗处关掉；输入法选字时的按键先给输入法（GPUI 自己这样做）。对话框宽度固定，`Checking…` 和各条说明占同样的高度，长目录在框里折行，长错误在框里折行、太长时框里滚动。
  - 测试：`remote_start.rs` 的单元测试（登录 shell 包装；目录、名字带空格、引号、`$`、`;`、反引号时引对；`~`、`~/x` 按远端 HOME 展开；留空名字的默认名和 `--unique`；目录校验拒掉相对路径、空、`~user`；名字校验；`command -v` 的输出到可选种类；corral 的回答和错误原文；最近目录按机器分开、和本机的不混），`app/tests/remote_start.rs` 用假 ssh、假登录 shell（读 `.profile` 才找得到 agent）、假 corral 走一遍查种类、起、目录不在，`local_only.rs`（远程视图里 New Agent 不再给切换而在那台开、菜单那一行按连没连上变灰，New Shell、New Workspace 照旧）。不连任何机器；界面画法不写测试，不起窗口截图，留给用户实际看。
- **远程 New Agent 自己配命令（P5-124c，在 P5-124、P5-124b 之上；入口、探测、交互登录 shell、目录和名字的规则不变；本机 New Agent 不变）**（用户 10-17 试 P5-124 后：“我觉得是不是可以诶用户提供一个自己配置远程agent的方式（remote new agent那个对哈框中）”；选了“Command 行 + Custom…胶囊”；看过样稿 `docs/设计稿/P5-124-远程开agent/` 的 F、G：“可以。按照设计做吧，但是要精致”）：
  - Command 行：在 Agent 和 Directory 之间，等宽 mono 输入框，长命令在框里折行。选探测到的那种时预填它的命令（`Tool::command()`，这台改过的就填改过的），可以直接改，清空时占位字是那种自己的命令。框下固定两行（换胶囊时高度不变、按钮不挪）：第一行 `Runs through your login shell on <显示名>.`；第二行按情况写：命令和那种自己的逐词不同时 `Edited, kept for <显示名> ·` 加 `Reset to <种类>` 链接（点了填回那种自己的命令）；引号没配对或带控制字符时写原因、框标红、Start 不能点；没改过时空着。对话框里换来换去时每颗胶囊打过的字留到对话框关掉。
  - `+ Custom…`：Agent 那排最后一颗。选它时 Command 是空的（占位 `amp, or ~/bin/my-agent --flag`），键盘焦点落到 Command；第二行写 `Once it starts, <胶囊名> is kept for <显示名> next to the others.`（还没写命令时 `it`）；胶囊名正好是这次探测到的种类时改写 `Once it starts, it is kept as <种类>'s command for <显示名>.`（返工 1）。Command 空着时 Start 不能点。Agent 那排下面：有自己加的时写 `Found on <显示名>, and the ones you added.`，没有时 `Found on <显示名>.`；一种都没找到、查不成时照 P5-124 写，这时自己加的和 `+ Custom…` 照样能选（没探测到也没自己加的时默认选中 `+ Custom…`）。查的时候凹槽里先写 `Checking…`，自己加的和 `+ Custom…` 已经能点。
  - 自己加的胶囊：起成功后才有，排在探测到的后面、`+ Custom…` 前面；名字取命令第一个词的最后一段，照名字前缀的规则把空格等换成 `-`（`~/bin/my-agent --fast` → `my-agent`），同名的后来者替换先来的、位置不动；名字是某个已知种类（`amp`、`/usr/local/bin/amp` 都是 `amp`）时用那一种的图标，否则虚线小方框；名字最宽 160，截断加省略号。不去远端探测，一直列着。胶囊右边留着 `×` 的位置（不显示时也占着，胶囊不跳），悬停那颗或凹槽有键盘焦点且选中的是它时显示；点 `×` 或在凹槽上按 ⌫／Delete 从这台的记录里删掉（不确认），删的正是选中的那颗时选回第一颗。选中自己加的那颗再改命令：名字不变时算改过（`Edited, kept for … · Reset to <名字>`，起成功后替换它），名字变了时起成功后另成一颗。
  - 和探测到的种类同名（返工 1，主控 10-17 审查定）：自己写的命令名字正好是这次在那台探测到的种类（claude、codex、pi、omp 之一，`/opt/bin/claude` 也算）时，起成功后记成那一种的改过命令（同在那颗胶囊上改，等于它自己的命令时删掉改过的），不加自己的胶囊，下次选那一种预填它；这次没探测到那一种（比如 pi 装在别处、写了全路径）才照旧记成自己的胶囊。显示时自己的胶囊名字和这次探测到的种类同名的不另画（`Commands::shown`），记录留着，那一种没探测到时它又出来；查种类时点了这样一颗、查完它被藏起时，改选同名的那一种。
  - 记在哪（`app/src/remote_start.rs` 的 `Commands`）：本机状态文件 `remote-agent-commands.json`，和 `recent-remote-dirs.json` 放在布局文件旁、各是各的文件，不写 `config.toml`。按机器的 `name` 分开，每台记 `edited`（探测到的那种改过的命令，按种类）和 `custom`（自己加的命令，按先后）。只在 corral 答起成功以后记（`remote_start::keep`，同时记最近目录）：探测到的那种用改过的命令起成功就记在那一种上，用回它自己的命令起成功就删掉改过的（Reset 后起一次即等于删掉）；自己加的照上面替换或加在后面。删 `×` 当场写。文件读不到、坏了或不是这个样子，当成空的；手改的里头读不成的命令略过。
  - 怎么起：Command 照 shell 写法拆词（`shell_words`，同本机 New Agent），每个词开头的 `~`、`~/` 换成那台的 `$HOME`（corral 不经 shell 直接 exec 这些词，不换就会去找名叫 `~` 的目录），再照现有的 `command_line`/`quote` 引起来，经 P5-124b 的交互登录 shell 跑 `corral start <名字> --unique --cwd <目录> --label role=regular -- <这些词>`。名字留空时用 `<目录末段>/<胶囊名或种类>`。有问题的请求（命令拆不开、空着）不发到远端。起不来时 corral 的错照 P5-124 显示在框里，改了命令也收起。amp、agy 的插件、第一句话照旧不做：自己填 `amp` 能起，没有插件提示和第一句话。
  - 精致：对话框宽度改成样稿 F、G 的 560（原 480）；Command 标签列同另外三行等宽、输入框左缘对齐；凹槽里的胶囊放不下时整齐换行（凹槽圆角按一行胶囊的高度，不撑宽对话框）；尺寸字号走 `ui.px`，颜色全从主题取。胶囊（含自己加的和 `+ Custom…`）、`×`、`Reset to …` 都有悬停、按下、键盘焦点（凹槽的焦点环；`×` 在键盘焦点下是淡强调色底；链接有焦点环）、`Starting…` 时不能点的样子（变淡、不响应）。键盘：Tab／⇧Tab 走 Agent → Command →（有 `Reset to …` 时）它 → Directory → Name，链接上 Return、Space 等于点它，点完焦点回 Command；←→ 在所有胶囊间换（换到 `+ Custom…` 时焦点落到 Command）；⌘↩ 开始、Esc 取消；输入法选字时的按键先给输入法。
  - 测试：`remote_start.rs` 单元测试（拆词后再引号：空格、单双引号、`$`、`;`、反引号原样、`~` 换成远端 HOME；引号没配对、空、控制字符报到 Command 上，有问题的不发；胶囊名的取法和图标；逐词比较算不算改过；记住的规则：按机器分开、改过的记在那一种上、用回自己的命令删掉改过的、同名替换不挪位置、删掉一颗只删这台的；状态文件读写、和最近目录互不干扰、坏文件当成空的、手改的读不成的略过），`app/tests/remote_start.rs` 用假 ssh、假登录 shell、假 corral 走一遍自己的命令原样到 corral 且远端没执行任何东西、改过的命令照样起、引号没配对时不连远端、起失败不记起成功才记。界面画法不写测试，不起窗口截图，留给用户实际看。
- **凹槽里选中的胶囊改淡（10-17，改 P5-121a、P5-122 甲的“选中的实心强调色”）**（用户 10-17 看 P5-123 装好的版本：“左侧sidebar上面的胶囊颜色太重了（This Mac， 5090）”，主控直接改了切换栏；用户接着：“右侧sidebar的cairn下的notes ledger还有lessons三个胶囊的颜色也是实心的，和刚才的不一致，改为一致吧”，派 P5-127）：凹槽照旧；选中的那颗是淡强调色（18%）的底、一圈强调色细边（同右侧栏选中标签的 `RING_ACTIVE`），亮色字加粗，不再有实心胶囊的亮线、暗线、投影和光；它里面的状态点、短状态、计数小签都和没选中的一样。左侧栏机器切换栏和 Cairn 的 `Notes | Ledger | Lessons` 共用这一套（`app/src/sunk.rs`）。
- **仓库小标题的名字调大（P5-129，改 P5-91／P5-128 的仓库小标题和 `No agents` 那一行的字号；字号之外都不动）**（用户 10-17 看 P5-128 装好的版本：“repo的名字是不是太小了，显得不和谐啊。你掂量一下。明确之后，交给omp处理”）：（P5-227 改：画小标题的那些组照旧，没开 agent 的仓库改成 12，见文末 P5-227。）
  - 仓库小标题（`cairn`、`paddock` 这些）的名字从 10.5pt 到 11.5pt，名字后面那个个数从 10.5pt 到 11pt（和 workspace 标题后面的个数同一档）；workspace 托盘里没有 agent 的那一行 `<仓库名> No agents` 同样（仓库名 11.5、`No agents` 11），免得和旁边有 agent 的仓库小标题大小不一。
  - 加粗、颜色、间距、箭头、强调色小圈、右边的状态细条、名字前的叠卡（P5-128）大小都不变；层次是卡片名字 14 > workspace 标题 13 > 仓库名 11.5。
  - 字号写成 `app/src/sidebar.rs` 字号阶梯里的常量（`GROUP_NAME_SIZE` 11.5、`GROUP_COUNT_SIZE` 11），替掉原来只服务这两处的 `LABEL_SIZE`；调用处不写数字。
  - P5-129a：先做的是 12pt，用户 10-17 看了说“我觉得这个repo还是怪怪的。你再次衡量一下吧。跳到多少合适？”，再改成 11.5pt（和卡片第三行的目录、右上角时间 `NOTE_SIZE` 同一档）；12pt 只比 workspace 标题（13pt）小 1pt、层次说不清。个数 11 和 `No agents` 11 照旧。
- **没有 agent 的 workspace 收到列表末尾的 `Idle workspaces`，有 agent 的 workspace 里没 agent 的仓库合成一行（P5-134，改 P5-89 的“agent 全停了 workspace 也还在”的画法；成员、归属规则和 `workspaces.json` 不变）**（用户 10-17：“如果我有一个workspace中有好几个agent，但是我如果把这些agent都关闭的话，界面上就会留一个空的workspace很难看。但是如果选择了关闭wokspace，下一次启动的时候就得重建workspace。”主控给了甲（空了自动收到底部）、乙（手动 Close）、丙（只画小），用户：“甲的话先出一个设计图”；看过样稿：“选甲·二，规则都按你的来，附图也要，写任务文件吧”。样稿在 `docs/设计稿/P5-134-空workspace收到底部/`，采用 `A2-Group`、`A3-Open`、`B-IdleRepos`）：
  - 闲着：workspace 标题上的 agent 个数是 0（照现有归属规则算，包括按名字前缀跟进来的）。闲着的 workspace 不在上面画托盘，统一放进列表最末尾（不在 workspace 里的组之后）的一个小组：上面一条淡分隔线（侧栏的 `rule` 色），标题 `Idle workspaces <个数>`，字号、颜色、悬停、箭头（个数后面，鼠标停上去或收着时出现）同仓库小标题，点标题收起、展开。没有闲着的 workspace 时小组和分隔线都不画。没有任何 agent 时中间照旧是 `No agents yet`（在小组上面剩下的地方居中），小组照样在末尾；corral 还没读到时不画。（细线、`Idle workspaces` 标题这处画法 P5-164 改成底托盘，见下面 P5-164。）
  - 小组里按名字排（同上面 workspace 的排法；P5-201 改成标星的在前、其余按上次在用，见下面 P5-201），每个一行：空心层叠图标（`agents_dimmer`，不用强调色）、名字（12.5 中等粗细，过长省略号）、右边淡字成员数（`Empty`、`1 repo`、`3 repos`，同菜单里的写法）。鼠标停上去整行变亮、行尾出 `⋯`（提示 `Workspace options`，按钮和 workspace 标题上的是同一个），菜单同标题上的（`New Agent…`、`Rename`、`Add repositories…`、`Remove workspace`），`Rename` 就地在这一行改。（这行的画法 P5-164 改成底托盘里的一行：没有图标，右边写仓库名、不再写 `N repos`，见下面 P5-164。）
  - 任何一个仓库里有了 agent（不管从哪开的），它自动回到上面，照它记着的收起状态画；最后一个 agent 停掉，马上回到底下。
  - 点开：点小组里的一行，它回到上面按名字该在的位置，展开（照 P5-91 的凹槽），里面照旧：每个仓库一行 `<仓库> No agents`、鼠标停上去 `+`；没有仓库的 `No agents` 加 `New Agent`。（放上来的空托盘画法 P5-201 改了：虚线框、`Put back`、`Nothing running here` 和仓库胶囊，见下面 P5-201。）点开时它记着的收起状态一并改成展开（点开就是要看它；这样里面开了 agent 以后不会突然收成一摞）。新建的 workspace（不管从哪个入口建）也这样留在上面、展开；建的时候带进来的仓库已经有 agent 的，就是普通的有 agent 的 workspace。留在上面的空 workspace 点标题时回到底下，不记成“收着”，记着的收起状态不变；里面开了 agent 以后照常：有 agent 在上面，agent 全停了回到底下。哪些是点开留在上面的只在内存里记（`Panel` 的 `opened`），不存盘，paddock 重开后空的都在底下；改名跟着改，删掉跟着去掉。
  - 合成行：有 agent 的 workspace 展开时，没有 agent 的仓库有两个以上，就不再一个仓库一行夹在各组中间，改成这个 workspace 最后的一行：箭头 `▸`、仓库名按名字用 `, ` 连起来（过长省略号）、`No agents`，整体淡色（平时 0.75 透明度，鼠标停上去变亮；字号同 `<仓库> No agents` 那一行：仓库名 11.5、`No agents` 11）。点这一行箭头变 `▾`，下面照旧一个仓库一行（`+` 照旧），再点收起。只有一个没 agent 的仓库时照旧一行、按名字夹在组中间。留在上面的空 workspace 不合成。（展开后的画法 P5-164 改过：标题 `No agents <个数>`，下面每行只写仓库名，见下面 P5-164；分隔符改 ` · `、加细线、箭头挪到最右 P5-201 改了，见下面 P5-201；P5-202 又改了画法：虚线空位、箭头紧跟字后、整行能点，见下面 P5-202。）（P5-227 改：只有一个没开 agent 的仓库也排到最后，见文末 P5-227。）
  - 记住的：`Idle workspaces` 收没收着、哪些 workspace 的合成行展开着，跟别的收起状态一起存在布局文件的 `sidebar_folded` 里（`idle`、`vacant_open`，是默认值时不写，旧文件照旧原样写回）；旧布局文件没有这些字段时小组展开、合成行收着。workspace 改名、删掉时跟着改、跟着去掉。
  - 别的：上下移动照旧只走 agent，这些新行不算；左侧栏收成窄条时闲着的 workspace 不占地方、不画分隔线，合成行不出现；远程视图本来没有 workspace，不变。
  - 实际做法：`card.rs` 的 `Line` 多了 `Idle`（小组标题）、`IdleWorkspace`（小组里一行）、`Vacancies`（合成行），`Tray` 多了 `opened`（点标题是放回底下而不是收起）；`agents.rs` 的 `Folds` 多了 `idle`、`vacant_open`，`Panel` 多了 `raise`／`lower`／`opened`／`rename_workspace`／`forget_workspace`，每次读到 corral、读到 Git、改名单后把已经有 agent 的从 `opened` 里去掉。画法在 `sidebar_workspaces.rs`（`idle_heading`、`idle_workspace`、`vacancies`，`⋯` 按钮和标题共用 `options_button`）。收起的 workspace 现在一定有 agent，`LAYERS_FILLED`（收起又没有 agent 时的图标）实际不会再画到，代码留着。
  - 不做：手动 Close、拖动排序、给 workspace 配颜色（P5-201 改成按名字自动配色的字母签，不让用户选，用户 11-24 同意，见下面 P5-201）；不改卡片、托盘、叠卡的画法，不改 View 菜单、命令面板、⌘P、看板、收件箱。
- **闲着 workspace 的小组改成列表末尾一个淡托盘，合成行展开后不再重复仓库名（P5-164，改 P5-134 的画法；谁算闲着、点开放上来、点标题放回去、哪些收着记在布局里都不动，成员和 `workspaces.json` 也不动）**（用户 10-21：“这个sidebar的 Idle workspace能否重新设计一下？我觉得这个功能对我帮助很大，但是总感觉这个ui的设计有点问题。”主控画了甲（收紧成清单）、乙（休眠托盘）、丙（底托盘）三种，推荐丙；“选丙，重复那行也一起改，写任务文件吧”。样稿在 `docs/设计稿/P5-164-IdleWorkspaces底托盘/`，采用 `C-Shelf`）：
  - 淡托盘：闲着的 workspace 不再是细线下一行行散着，装进列表末尾的一个托盘（不在 workspace 里的组之后），外框圆角、内边距、边线粗细同展开的 workspace 托盘；底色和边线比在用的托盘淡一档（从主题取：黑遮罩 14%／4%、边为 `agents_text` 的 0.09，对在用的 26%／7%、0.17；浅色侧栏用另一档），一眼看出是“放着不用的”。和上面的距离同两个 workspace 托盘之间（列表的间距 + 4，头一个 8）。没有闲着的 workspace 时托盘不画。
  - 托盘标题照 workspace 标题的样子和高度（30）（P5-201 改了，见下面 P5-201）：箭头、空心层叠图标（`agents_dimmer`，不用强调色）、`Idle`（字号同 workspace 名 13、颜色淡一档 `agents_dim`）、个数（11、`agents_dimmer`）。点标题收起、展开（`fold_idle` 不变）；收起时只剩标题这一条，仍在淡托盘里，不画成一摞。（P5-227 改：和 workspace 同一种底，去掉标题前的图标，见文末 P5-227。）
  - 托盘里每个闲着的 workspace 一行，按名字排（排序和这一行的画法 P5-201 改了，见下面 P5-201）：前面不要图标；名字左对齐托盘里仓库小标题的字（11.5、半粗、`agents_dim`），行高约 26（跟着界面字号缩放）；右边是它的仓库名（取仓库目录名，同合成行的取法），按名字排、用 `, ` 连起来（11、`agents_dimmer`、靠右），没有仓库的写 `Empty`，不再写 `N repos`。放不下时先省略仓库名，再省略 workspace 名（名字过长省略号）。
  - 行上悬停（P5-201 改了，见下面 P5-201）：整行淡底变亮，名字亮到 `agents_text`、仓库名亮到 `agents_dim`，行尾出 `⋯`（提示照旧 `Workspace options`），`⋯` 占的是仓库名让出来的地方；平时不给它留空位，仓库名一直贴到右边；菜单打开时这行保持亮着。菜单内容、`Rename` 就地改名、点行放上来都照旧。
  - 合成行展开后不重复（分隔符、细线、箭头的位置 P5-201 改了，见下面 P5-201）：收着时照旧 `▸ 仓库名, … No agents`（0.75 透明，悬停变亮）；展开后这一行变成 `▾ No agents <个数>`（`No agents` 的字号、字重同原来仓库名那段 11.5 半粗 `agents_dimmer`，个数同仓库小标题的个数 11、更深一档），不再列仓库名；下面每个仓库一行，只写仓库名，缩进到和箭头后面的字对齐（左内边距 4 + 箭头 9 + 间距 6，箭头和间距跟界面字号缩放），鼠标停上去右边 `+` 照旧。只有一个没 agent 的仓库（不合成）、点开放上来的空 workspace 里一个仓库一行，这两种照旧 `<仓库> No agents`。
  - 照旧：没有任何 agent 时 `No agents yet` 和这个托盘的摆法（托盘在列表末尾，`No agents yet` 在上面剩下的地方居中）；左侧栏收窄条时这些都不出现；上下移动只走 agent；远程视图不变。
  - 实际做法：`card.rs` 的 `IdleWorkspace` 带上按名字排好的仓库名、`Vacant` 多 `grouped`（合成行展开后的行）；`sidebar_workspaces.rs` 的 `idle_heading` 换成 `idle_shelf`（标题和行装进同一个托盘画），`well` 旁边多 `shelf` 给淡托盘的面色，`options_button` 多 `compact`（不占位、悬停才让出 22pt 给 `⋯`）。测试在 `app/tests/workspaces.rs`。
  - 不做：改 P5-134 的规则和布局文件里的字段、`workspaces.json` 的格式和成员规则；改在用的托盘、卡片、叠卡、仓库小标题；改 View 菜单、命令面板、看板、收件箱；加主题键或依赖。
- **机器切换栏胶囊上的提醒按最急的那种换记号和颜色（P5-130，改 P5-90／P5-122 甲的 `●n` 一律琥珀色圆点）**（用户 10-17 截图问 `This Mac ●1` 的黄点是什么意思；主控说明后用户：“这个晃点能改成根据你上面列的三种情况换成不同的图标吗？先讨论，不实现，等我指令再实现”；主控给了建议和三个问题，用户：“按照你的建议来，派agy出去做，我要测试一下agy的能力”）：
  - 每颗胶囊只放一个记号，按这台机器上要用户看的事（`sidebar.ringing()`）里最急的那种来画，后面的数字是总数（四种加起来，同原来）；没有事时什么都不画。最急的先后：`Error`、`ReadFailed` > `Waiting` > `Reply`（`attention::capsule`）。
  - 记号沿用收件箱的 `Kind::mark()`，颜色配法：有 `Error` 或 `ReadFailed` 画红色的 `!`（`agents_red`）；否则有 `Waiting` 画琥珀色的 `?`（`agents_yellow`）；只有 `Reply` 画强调色的 `•`（`agents_accent`，同标题栏铃铛只有新回复时）。宽的胶囊和左侧栏收成窄条时的竖排都照此画，字号、粗细、位置不变。（P5-192 改：窄条不再写记号和数字；远程机器有提醒时，右下角的状态点改取这里的颜色，优先级不变。）
  - 胶囊的悬停说明在原有内容后面加一行分项，只写有的几种，单复数照英文，`Error` 和 `ReadFailed` 分开写（如 `1 error`、`1 read failed`、`1 waiting · 2 new replies`）。标题栏铃铛、收件箱都不改。
- **委派的 agent 放进 sandbox：paddock 里的界面（P5-120；墙本身在 ranch R17，叫 fence）**（用户 10-16：“委派的agent放到sandbox中，要设计一套sandbox”；10-17：“对，搬到ranch。这边只留界面的东西”；10-19 看过样稿 `docs/设计稿/P5-120-sandbox界面/`：“其他我都同意”“我的理解是不要动ranch的代码。其他都同意”）：
  - 和 fence 只走公开命令（`app/src/fence.rs`）：`fence --version`（只认 `contract` 为 `"1"`）、`profiles`、`check`、`denials`，一行 JSON，不认识的字段不管；都在 UI 线程外跑，10 秒超时，并且都能中途取消（`fence::Cancel`，交叉审查返工 1）：左侧栏释放时 Watcher 停掉正在跑的 fence 并回收子进程；New Agent 和 Settings 换了选择、回到 None、关掉面板或离开那一页时，还在跑的检查和查找 fence 立即停掉，被停掉的调用的回答不采用。没装 fence 或约定号不对时，New Agent、卡片都不出现任何 sandbox 的东西，Settings › Sandbox 一句话说明。不读 `~/.fence/`、corral 的 `meta.json`。理由：fence 归 ranch 管，paddock 只做界面。
  - New Agent（样稿 A、A2）：角色按钮左边一把锁，默认 None（暗的开锁）；选了档案锁亮、写档案名。菜单列 None 和每个档案（名字、`built in`／`yours`、说明原文、读不了的标出来），底下一行检查结果和 `See the rules`（打开 Settings › Sandbox）。选了档案就对“档案 + 种类 + 目录”跑 `fence check`：换档案、换种类立即查，只改目录等 250 毫秒再查，同一组不重查；警告在底栏下面照原文、锁上一个黄点；失败锁变红、写错误码和 fence 的原话。选了档案时，只有当前“档案 + 种类 + 目录”的检查明确通过才能 Start：还没查、正在查（含 250 毫秒等待）、失败都不能按，Start 按钮和 ⌘↩ 用同一个判断；不选 sandbox 时照旧（返工 1）。Controller 不能套（锁灰、悬停说 corral 在墙里被挡住），切到 Controller 回到 None；`kinds` 里没有的种类锁灰、回到 None；Command 手改成 paddock 认不出种类的程序时同样回到 None、锁灰（悬停 `No sandbox for this command: fence's rules are by kind`），参数里也一定不带 `--sandbox`，改回认得的种类不自动恢复（返工 1）。`--sandbox <档案>` 放在标签之后、`--prompt`／`--` 之前（不挪 cwd 在参数里的位置），Will run 里看得到。corral 回 `sandbox_unavailable`／`sandbox_failed` 时照原有的启动失败显示，带上 fence 的错误码和原话。远程的 New Agent 是另一个界面，不加锁。
  - 预设记住 sandbox：`agent_presets` 里可选的 `sandbox` 字段，没有就是 None，旧配置照旧读；只给 Regular 存。改锁算改了预设（出现 Update preset）。套用预设时档案已不在、种类不支持就回到 None；没装 fence 时保留预设里的值不动，免得一次没找到 fence 就把预设改掉。“还在找 fence”和“没有 fence”分开：面板刚打开、fence 还没回答时点了带 sandbox 的预设，这份选择先记着（预设不算改过，Start 等着），fence 回答且允许时再用上；等待期间切 Controller、换种类或选 None 的，以用户的为准（返工 1）。**退回旧版 paddock 之前要先去掉配置里各预设的 `sandbox` 字段**（或恢复旧配置备份）：旧版的预设不认未知字段，整个配置会读不了、启动报错（交叉审查第 8 条，只记录不改）。
  - 卡片（样稿 B）：corral 给了 `sandbox` 的 agent，名字和强度后面一颗 sandbox 小胶囊（P5-145 改，原来是一把暗色小锁）：主题色 `agents_sandbox` 的淡底，里面实心小锁和档案名，network + file-write 的条数大于 0 时接黄色 `· N`，悬停 `Sandbox: <档案>`，有条数时加 `· N blocked`，拿满一页时写 `· N blocked in its latest records`。展开后最后一行横跨两栏一格 Sandbox（`agents_sandbox` 的淡底）：同样的胶囊（不带条数）后接 `· N blocked ›`／`<档案> · nothing blocked`／读不了时 `can't read what was blocked`，按下打开浮窗。胶囊的宽度算进名字那一行的余量。每 3 秒对每个套墙的 agent 跑一次 `fence denials --limit 5000`（左侧栏自己的后台线程，`fence::Watcher`；每 60 秒重新找一次 fence，后装的也能发现），`not_found` 当还没有数据；拿满 5000 条时数字写 `N+`，其中筛完是 0 时写 `0+`（更早的记录没读到，不能说 nothing blocked，返工 1）。远程机器不读。
  - 被拦记录浮窗（样稿 C1）：从卡片的 Sandbox 格弹出，宽 500，同 workspace 菜单一样的浮层（Esc、点外面关）。标题 `Blocked`、agent 名 · 档案、条数、关闭；`Network & writes`（默认，和卡片的数一致）／`All` 切换，每次打开回到默认；每行本地时间（时:分）、类型签（Network 蓝、Write 红、Read 黄、Other 淡，不认识的照原值）、目标（家目录写 `~`；`target` 为空时显示 `detail`）、`detail` 原文，每行悬停都显示完整的目标和 `detail` 原文（返工 1）；新的在上；空时 `Nothing blocked yet.`，拿满 5000 条而筛完为空时改说 `None among the latest 5000 records; older ones aren't read.`；`truncated` 时最后一行说 fence 已停止记录；开着时随每次读取刷新；底下一句 `Network blocks are all here. File blocks may be missing; the agent's terminal shows every one.`。C2（右侧栏标签）不做。
  - Settings › Sandbox（样稿 D）：Instructions 和 Diagnostics 之间的新页，只看。fence 版本状态（srt、node）、档案列表（名字、来源、说明、替换了内置的、读不了的原因）、本机补充文件路径和在不在；选档案、种类（`kinds` 里的）、目录（默认最近的项目，可换）后显示 `fence check` 的来源层、允许的域名、不能读、不能写、能写、能读（长的先显示 5 条，可展开）、跳过项、警告（原文）；`<运行时才有>` 显示成 `temp dir (made at start)`。页上写 `View only. Profiles are changed in fence, not here.`。`fence profiles` 的 `mcp`（查资料用的服务器，ranch R30）列在 `This Mac's additions` 下：名字、`built in`／`yours`、读不了的原因；`Built from` 下写选中的档案和种类查资料用哪家（`Web search: exa (built in)`，没接写 `Web search: none`）。老版本 fence 没有 `mcp` 字段时两行都不画（P5-160）。
  - 不做：改档案；启动后墙才失败（退出码 125）的提示；paddock ctl、看板等别处开 agent 的路子；远程显示 sandbox。
- **sandbox 的锁更明显：一个专用颜色、卡片上改成小胶囊（P5-145，改 P5-120 的卡片和 New Agent）**（用户 10-19 截图：“这个锁能不能明显一点？”；看过样稿 `docs/设计稿/P5-120-sandbox界面/Lock.dc.html`（F）：“选B，展开卡片和New Agent的锁都统一”；“都同意，一起换”）：
  - 主题加 `agents_sandbox`（每套主题一个，`[colors]` 可改），只用于“这个 agent 自己在墙里”：收起和展开卡片的胶囊、Sandbox 一格的淡底、Blocked 浮窗标题的锁、New Agent 底边选了档案的胶囊和档案菜单选中行的锁、Settings › Sandbox 档案列表选中的锁。和本主题的 `agents_accent`、`agents_yellow` 色相至少差 30°（测试守着）；Lagoon 的强调色本身是青绿，所以它的 `agents_sandbox` 用浅绿。主控卡片的 Delegates 标记（P5-141）仍用强调色，两者分得开。`See the rules` 链接、Settings 选中卡片的框和底仍用强调色。
  - 检查没过的红色、警告的黄点照旧。
- **主控卡片上勾选，它之后派出去的 agent 套 sandbox（P5-141；设定由 corral 保存，ranch R18 `corral child-sandbox`）**（用户 10-19：“我的想法是在paddock中默认委派出去的不是sandbox中跑的，但是我勾选了某项之后就变成sandbox了，但是ranch中默认是不再sandbox中跑的。但是可以通过paddock选中的状态改为sandbox跑。我想要的是这个效果”；选了随时可改；不改 `CLAUDE.md`、不让 corral 反向读 paddock；看过样稿 `docs/设计稿/P5-120-sandbox界面/Delegates.dc.html`（E）：“都同意”）：
  - 和 corral 只走公开命令：`corral ls`／`status` 每个 agent 的 `child_sandbox`（`{"profile":…}` 或 `null`），缺字段（老 corral）和 `null` 分开（`corral.rs` 的 `Agent::child_sandbox` 是两层 `Option`）；设定用 `corral child-sandbox NAME <档案>`，改回不套用 `corral child-sandbox NAME --clear`，都在 UI 线程外跑（`command.rs`，30 秒超时）。设定跟着主控这一次运行走，主控重启就没了，paddock 不另外记。
  - 只在 `role=controller` 的 agent、本机（远程的左侧栏没有 fence）、找得到 fence、corral 输出里有 `child_sandbox` 字段时出现；别的 agent、远程、老 corral、没装 fence 都和以前一样。
  - 展开的主控卡片在格子后面多一格横跨两栏的 `Delegates`：按钮上锁和设定，`Not sandboxed`（暗色开锁）或 `In sandbox · dev`（强调色锁，`· dev` 淡色），带下拉箭头。点开菜单（宽 360，同 workspace 菜单一样的浮层）：标题 `Agents <名字> starts`；`Not sandboxed`（说明 `As today.`）；再列 `fence profiles` 的档案，照 New Agent 的写法（名字、`built in`／`yours`、替换了内置的、说明原文、读不了的标出来），当前的打勾；每次真正打开菜单时先清掉上次读到的列表、在后台重读，读到之前一行 `Reading fence's profiles…`，读不了时红字照 fence 原话；关掉菜单时还在跑的读取停掉。菜单最高到窗口高度（上下各留 8），档案多或说明长时可滚动。菜单记着打开时主控的 instance：列表里这个名字换了实例（主控重开），菜单作废关掉；点选时这个名字列出的实例和菜单记的不一样，就不调 corral。底下一行：`From its next start on. Agents already running stay as they are; <名字> itself stays outside.` 选了和现在一样的只关菜单。
  - 保存中这一格写 `Saving…`、不能再点开菜单；corral 接受后立刻改这一张卡（不等下一轮 `corral ls`），再马上读一轮 `corral ls` 核对。corral 接受的值和时刻单独记着，和这次请求（保存中、被拒）分开：在它之前就开始的读取仍按它显示，免得卡片闪回旧值，接着再选一次时也照样（第二次保存中或被拒，都不丢掉上一次接受的值）；读到在它之后开始的读取，才完全以 corral 为准。成功只认退出码 0、`ok:true`，且回答里有 `instance` 和 `child_sandbox` 两个字段（`child_sandbox` 可以是 `null`，缺字段不算清除）；否则按 `corral's answer could not be read` 当作拒绝、设定不变。回答里的 instance 和请求时的不一样，丢掉保存状态，下一轮 `corral ls` 照实显示。corral 拒绝时（`sandbox_failed`、`sandbox_unavailable`、`restarted`、`not_found`、`usage`，或 corral 没跑起来）这一格变红：标签红，按钮淡红底、仍是原来的设定，下面红字原样写 corral 的错误码和说明；红字留到下一次真正发给 corral 的选择或主控重启（选了和现在一样的只关菜单，红字还在）。主控重启（instance 变了）后，保存中和拒绝的记录都丢掉，这一格跟着 `corral ls` 变回 `Not sandboxed`，不另外提示。
  - 收起的主控卡片：设了的在名字、强度后面一个小标记，箭头指向锁，强调色（默认主题的蓝），和 agent 自己套墙的暗色锁区分；悬停 `Agents it starts run in sandbox: dev`；它的宽度算进名字那一行的余量。没设的什么都不显示；展开时不画这个标记（Delegates 格已经写着）。
  - 仓库顶层 `.fence.toml` 放行 `${repo}/../paddock-worktrees/.target`（编译目录），主控按设定派出去的 agent 不用在 `corral start` 上带 `--env CARGO_TARGET_DIR` 也能写编译目录，派活规矩不改。代价：墙里的 agent 能写所有分支的编译子目录（只是编译产物，不含源码）。
  - 不做：New Agent、paddock ctl、看板等别处的设定；非 Controller 的 agent；远程；跨主控重启保留设定。
- **浮层、窗格放大、侧栏和焦点的过渡（P5-148a；`view/tween.rs`、`view/hold.rs`、`window_motion.rs`）**（用户 10-20：“1，2，3，4，5，7一块做吧”“同意，加上第8处”；样稿“Paddock 动效样稿”上选“1A，2A，3B”）。只加过渡，静止时的位置、大小、颜色、内容和按键都不变。
  - 浮层（1A）：命令面板、Inbox、侧栏菜单、新标签和分屏小面板、`+N` 菜单、New Agent、远程 New Agent、Kanban 任务弹框、终端查找栏出现时 120ms 淡入并从下方 4pt 浮到位，曲线 `cubic-bezier(.2,.7,.2,1)`；消失时 84ms 在原地淡出（不移动）。变暗的弹框只有面板上浮，变暗的底一起淡入淡出、不动。关掉时窗口把画它要的东西（面板的输入框、列表、弹框本身）留到淡完；同一个浮层淡出中又打开，从淡到的地方接着淡入。淡出中的浮层还能挡住点击（84ms 内）。
  - 窗格放大／还原（2A）：放大的窗格从它在分屏里的位置和大小长到占满标签页，其他窗格同时淡出；还原反过来。180ms，`cubic-bezier(.2,.8,.2,1)`；中途再按从当前位置往回走。只在同一个标签、窗格没增减时动，切标签、换机器、开关窗格都直接到位。
  - 左右侧栏（8，同 2A）：⌘B 时左侧栏宽度 180ms 滑过去，列表和窄条叠在一起交叉淡入淡出（收起时名字随之淡掉），标题栏左段和底色跟着滑；⌥⌘B 时右侧栏卡片连同它前面的缝隙滑出滑入，里面按展开时的宽度排、被卡片边裁掉，滑动中 Browser 网页先隐藏（同拖分隔条）、滑动中不显示拖动把手。
  - 焦点（3B）：同一标签里换有焦点的窗格时，亮边从旧窗格（或它正滑到的地方）滑到新窗格，位置和大小一起，200ms，同 2A 的曲线；滑动中各窗格都用普通边框，亮边叠在新窗格的普通边框上正好等于静止时的亮边。没焦点窗格的纱同时 200ms 交叉淡入淡出；新出现的窗格纱直接到位。
  - 终端不跟着改大小：放大还原、两边侧栏滑动的过程中，窗口让所有终端保持原来的行列（`TerminalView::hold_size`），PTY 不改；停下后的第一帧按新大小排一次，程序只收到一次改大小。过渡中多出来的地方露出终端底色，不够的地方被窗格边裁掉。
  - 系统“减弱动态效果”：浮层只淡入淡出不上浮；放大、侧栏、亮边直接到位；纱照样交叉淡。终端层读系统设置用 `reduce_motion.rs`（只查 macOS 的这个设置，不依赖侧栏等）。
  - 只在动的时候要帧：一切到位后不留定时器、不再要帧。
- **标签切换、侧栏卡片换位和状态涟漪（P5-154；`window_motion.rs`、`sidebar_motion.rs`）**（用户 10-20：“1，4，5一块做吧，先出样稿”；样稿“Paddock 动效样稿 2”上“都选 A”）。只加过渡，静止时不变。
  - 标签切换（1A）：切到同一台机器上另一个标签（点标签、⌘1…⌘9、⌘⇧[ / ⌘⇧]、命令面板、新开标签、在别的标签里显示 agent）时，新标签的内容 120ms 淡入，同时从切换方向那边 4pt 平移到位（按标签在标签条上的位置：往右切从右边来），曲线同浮层；旧内容直接消失，标签条、侧栏不动，终端不改大小。换机器、原来的标签被关掉时直接到位。
  - 卡片换位（4A）：卡片的先后变了（agent 出现、离开、状态变化重新排序、改排序方式、换工作区）时，留下的卡片 160ms 从旧位置滑到新位置，中途再变从当前画到的位置接着滑；新 agent 的卡片在它的位置上 140ms 淡入；离开的 agent 的卡片在原处 140ms 淡出（不能点），下面的卡片同时滑上来收拢。先后没变的位置变化（展开收起卡片、折叠分组、滚动、改宽度）直接到位；分组标题、工作区托盘不滑。侧栏打开（含从窄条展开、换回这台机器）和第一次读到 corral 时直接到位。
  - 状态涟漪（5A）：agent 的状态变成 Idle 或需要你（Waiting）的那一刻，卡片角标的点放一圈淡环：600ms 从点的大小扩到 3 倍、从 55% 不透明淡到 0，曲线同浮层，颜色用新状态的颜色，只放一次；中途状态又变就停。侧栏打开、第一次读到的状态不放。窄条、命令面板的状态点不放。（P5-243 改：没有角标的点，圈从图标放出，扩到 2.2 倍，见文末 P5-243。）
  - 系统“减弱动态效果”：标签内容和卡片只淡入淡出，不平移、不滑；不放涟漪。
  - 只在动的时候要帧。
- **终端进度与可见响铃（P5-148b）**（用户 10-20：“4选A加胶囊，5都要”）：终端层接 OSC 9;4 的无进度、百分比、不定进度、出错、暂停，以及 BEL；通过可读状态和 `SignalsChanged` 告诉宿主，不依赖窗口。退出或更换会话立即清掉。
  - 窗格头部底边 2px 强调色进度线：百分比平滑变化，不定进度为 28% 宽的一段、1.5 秒从左到右，出错用 `agents_red`，暂停停在所报位置；OSC 清除时先填满再淡掉。缺百分比或非法数值的百分比消息忽略，超过 100 钳到 100；出错／暂停省略百分比时保留前值，没有前值时用 100。
  - 胶囊另加小进度环，和已有状态记号、琥珀圈各占位置；多窗格依次优先显示出错、暂停、不定进度、百分比，同类取布局顺序第一项，活动进度优先于完成淡出。响铃另加琥珀小点。
  - BEL 不发声：窗格边缘淡琥珀光 450ms 淡完，头部小铃铛晃一下，胶囊小点与铃铛 2.5 秒淡完。只为正在显示的滑动或过渡请求下一帧，不新增定时器；静止百分比、暂停、出错、消失后都不请求帧。系统减弱动态效果下，不定进度是一条静止淡线（环也静止）、铃铛不晃。
  - 不设 `TERM_PROGRAM`，不做系统通知，不新增主题颜色或依赖。
- **终端选中后送给 agent（P5-148c；`view/toolbar.rs`、`send_to.rs`、`window_send.rs`）**（用户 10-20：“1，2，3，4，5，7一块做吧”“7选第二种”，三项都选第二种）。
  - **复制反馈（P5-152 返工 1）**：自动复制后工具条显示绿色 `✓ Copied`（沿用 `agents_green`），1.2 秒后恢复 `Copy`；手动点 `Copy` 后也显示 1.2 秒，再收起工具条。文字和颜色直接切换，不新增动画；提示到时不再请求帧、不留定时器。复制按钮固定宽度，工具条预留较长文字的空间，避免提示切换挤动 `Send to agent…`；定位规则、淡入效果不变。
  - **选中即复制（P5-152）**：Settings › General › Terminal 的 `Copy on select` 默认关，存为 `copy_on_select`，修改后立即对所有已开的终端生效。打开后，鼠标拖选、双击、三击（含程序要鼠标时按 ⇧ 选择）松开且选区不空就写系统剪贴板，内容同 ⌘C，工具条照常出现；程序点击、⌘ 点链接、单击取消选区不复制。终端层只通过 `Options` 和 setter 接收开关，不读配置或依赖 Settings。
  - 终端层：用鼠标选中（拖选、双击、三击，⇧ 在程序要了鼠标时照样选）松开后，在松开的地方旁边淡入小工具条 `Copy`、`Send to agent…`（同 1A 的 120ms 淡入上浮，减弱动态效果时只淡入）。往下拖放在选区最后一行下面，往上拖放在第一行上面，那边放不下换另一边，都放不下贴窗格底；选区整个滚出视野时不画。按下鼠标、打字、Esc、选区没了（输出冲掉）、窗格失去键盘时工具条走；按给程序那条路（程序要了鼠标）不出。工具条在时 Esc 只收起工具条和选区，不发给程序（免得打断 agent）。`Copy` 同 ⌘C；`Send to agent…` 发 `SendSelection`（选中的文字、窗格名、工具条在窗口里的位置），终端层不认识 corral、侧栏和 agent 列表。
  - 窗口：从工具条处挂出小面板（`Popup::Send`，同 1A 淡入淡出，点外面或 Esc 关）：`Send to` 列出这个窗格所在机器上没结束的 agent，窗格自己的 agent 排第一并标 `this pane`，其余照侧栏顺序；shell 窗格没有自己的。只有一个也列出来等确认。↑↓ 选、↩ 送；备注框 `Add a note (optional)`；预览要送的文字；`Cancel`、`Send`（送出中写 `Sending…`，不能再按）。
  - 送什么：`From <来源>:`，空行不加，接着代码块（选区原样，去掉每行行尾空白和末尾空行；选区里有连续反引号时围栏比最长的一段多一个，至少三个），有备注时空一行接备注（去掉首尾空白）。来源：shell 写 `shell · <目录，家目录写 ~>`，agent 写 `<名字> · <kind>`（不知道 kind 只写名字），别的照窗格名。
  - 经 `corral send` 在后台送（远程机器的走它自己的 corral，同 Inbox）。成功关面板，窗格底部提示 `Sent to <agent>`（强调色边）；被拒面板不关，文字、备注、选的 agent 都留着，下面按 Inbox 的说法写原因（改备注后原因消失）；面板已关时结果由窗格底部提示（失败红边）。
  - 不做：Browser、Changes 里的送出（P5-54）；跨机器挑 agent；新主题颜色、新依赖。
- **Changes 加历史提交（P5-159）**（用户 10-20 在看板新建：“Changes加一个git提交的历史tree的tab，要先设计”；主控给了甲、乙、丙，用户：“甲”“甲，颜色同意”“按照你的推荐”）：右侧栏 Changes 顶上那排切换加第三项 `History`（`Uncommitted｜Branch vs main｜History`），仍跟随焦点窗格的仓库。选 History 时不读工作区改动，读当前分支的提交历史；切回去照旧。
  - 读法：只用 git 的只读命令。`HEAD` 往下、`--topo-order`（`git log --graph` 的排法），含合并进来的分支，不读别的本地分支和远端分支，不跑网络。先读 200 条（多要一条判断还有没有），列表滚到底再要 200 条；每次把已读范围整段重算，页与页的线和顺序一致。标签显示时照 Changes 的 1.5 秒重读，新增提交出现在最上面，已选中的提交保持选中，滚动按顶部那条提交的 hash 还原（正在最顶上时改为停在新的最上面）。读法在 `app/src/history.rs`：线程、取消标记、只在标签显示时读，和 `changes.rs` 一样。
  - 提交图：自己按父提交排线，不解析 `git log --graph` 的文字。每个提交占一列；第一父提交留在原列，合并的其余父提交往右开新列（先占最左的空列），多条分支线同时开着时依次往右排；一条线结束在某个提交时斜着并回那个点。主线（列 0）用 `agents_blue`，分支线用 `agents_purple`，不新增颜色键。提交画成线上的小圆点，未选中的空心，选中的一行圆点更大、实心，整行 `agents_accent` 12% 的底。
  - 一行：上面一行提交说明，太长省略；说明里认得出任务编号时（去掉 `合并`、`收尾:`、`任务:` 这类前缀后开头的编号，按 `kanban.rs` 的 `task_id` 规则认，不另写一套），编号在前、小号等宽的胶囊，剩下的说明跟在后面。下面一行淡色：短 hash（等宽）· 作者 · 多久以前，合并提交多写 `· merge`。`收尾:` 开头的提交整行变淡。窄面板和拉宽都是同一种行。
  - 点一行：选中并读这次提交的 diff，窄面板在列表下面、拉宽在列表右边；用现有的 diff 画法（文件索引、每个文件的 diff、窄面板 unified、拉宽可 Split）。合并提交对比第一个父提交（也就是这件活合进来的全部改动），根提交对比空树；没有改动的提交（含收尾的空提交）写 `No changes in this commit.`。diff 上方一段：完整提交说明、短 hash、作者、时间、合并标记、几个文件和增删行数。窄面板的列表和 diff 之间、拉宽后的左右之间都有一条可拖的分隔，窄面板默认列表占上面四成左右，拖过的比例在本次运行里记着。
  - 悬停一行的右端：`Copy hash`（完整 hash 进剪贴板）；说明里的编号在 `docs/任务/` 里正好有一份文件时再加 `Open task`，用系统默认程序打开那份，和看板的 `Open task file` 一样。只看：不 checkout、reset、revert、cherry-pick、commit、fetch，不改工作区和暂存区，不写 `.git`。
  - 空状态：不在仓库里照 Changes 现有的空状态；仓库还没有提交时也是同一种写法（`No commits yet`）。读不到时给出 git 的原话和 `Retry`。
  - 实际做法：`diff::Scope` 加 `History`（随布局保存成 `"history"`），`changes.rs` 按它分流读取和画法；新文件 `history.rs` 负责 commit 列表、列和任务文件索引、提交 diff。提交列表用单独的 `ListState`，diff 继续用原来的 `list`，所以选提交只重建 diff 那一侧。测试：`history.rs` 的单测（认编号、收尾、合成提交的列分配）和 `app/tests/history.rs`（临时仓库里的顺序、`--no-ff` 分叉、两条同时开着的分支线、合并对第一父提交、空提交、第二批从第 201 条接上、任务文件唯一时认得出）。界面画法不写测试，留给用户装上实际看。
  - 不做：别的本地分支和远端分支、提交上的写操作、行上评论、Send to agent；不改 Uncommitted 和 Branch vs main 的现有样子；不加新依赖和新主题颜色键；不复制 Zed 的代码。
- **Settings › Dispatch：用连线图看和改派活分工表（P5-161；表归 ranch，R31 `ranch dispatch cell`／`table`，R35 `edit`／`reset`）**（用户 10-20 对 ranch/main：“想在paddock中settings有一个专门的面板可以使用那种连线的方式去展示这个关系，而且可以定制修改。修改后关联的表格也就修改了”；对 paddock/main 选了样子甲：“接受你的推荐。”，同意三条验收）：
  - 和 ranch 只走公开命令（`app/src/dispatch.rs`）：`ranch dispatch table` 读整张表，`ranch dispatch edit <格> … --if-version <版本>`／`reset <格> --if-version <版本>` 写，版本是读表时拿到的 `local.version`，原样保存不自己算；写成功用 ranch 回的整张表更新面板。都在 UI 线程外跑（15 秒超时），找 `ranch` 照 fence 走 PATH。不读写 `~/.ranch`。格子、家、它们的先后都来自数据（JSON 按写出的顺序读，不经过会排序的 map），界面不写死名字。
  - 页面（`settings_dispatch.rs`，Sandbox 后面一页）：顶上一句说明和本机文件路径、改过几格（没有文件写 `not created yet`），右上图例（实线 Goes to、虚线 Cross review、点线 Rework moves to）。左列格子：名字、`Changed`（`source` 是 `user`）、`No agent`（`agents` 为空）、右端模型 · 强度（都没有写 `default`）、第二行 ranch 的说明（太长省略）。中列是家（`table.agents` 加上格子里提到的），按引用它的格子的平均位置排（少交叉），没被用的放最后、字变淡；颜色 Claude、Codex 用主题的 `claude`、`codex`，其余按表里的顺序轮流取主题已有颜色。格子到家实线，选中的加粗、别的变淡；交叉审查、返工是从左边绕过去的虚线、点线带箭头。格子列的宽度随页宽变（190–320），编辑区至少 230 宽、占页宽三分之一，放不下时放到图下面。
  - 编辑区：交给哪几家（多选，新加的排在最后，`--agents` 按这个顺序）、模型（可手填，下拉列所选家的 `models` 和 `Each agent's default`）、强度（下拉：所选各家 `efforts` 都有的，加 `Each agent's default`；当前值不在其中时黄字提示 ranch 会拒）、Cross review、Rework moves to（下拉：None 和别的格子）、只读的启动命令（`choices[].command`，有没保存的改动时标 `as saved`）、Reset to default（`source` 是 `builtin` 时不可点）、Save（没改动时不可点）。点家时只读显示它的模板（`argv`、`labels`、来源）。
  - 草稿只记动过的字段：保存只带和当前表不同的字段，清空传 `""`。重读表（窗口回到前面、回到这一页）只在没有未保存改动、不在保存中时做，所以改到一半时表在别处变了，保存会被 `conflict` 拒；拒绝后点 Reload 重读，动过的字段保留、没动的显示新值。换选别的格子或家时丢掉草稿。
  - 出错：`conflict`（退出码 3）说表在别处改过、什么也没存，给 Reload，不自动覆盖、不重试；`format_not_preserved` 显示 ranch 的原话并说要手改文件；其余拒绝（`invalid_data`、`unknown_cell`、`io_error`、`usage` 等）显示错误码和原话、说什么也没存，草稿保留。读表失败整页显示 ranch 的报错和 Retry。表里没有 `local.version`（R35 之前的 ranch）整页只读，提示更新 ranch。
  - 不做：改家的启动命令模板、改格子说明、样子乙；什么活落进哪一格（corral-dispatch 技能的规则）。
- **Settings › Chat：只看聊天机器人 pony 的状态（P5-147；机器人本身归 ranch R38，`pony status` 约定见 ranch CONTRACT）**（用户 10-19 提需求，10-21 定主体移到 ranch、paddock 只留 Settings；看过样稿 `docs/设计稿/P5-147-聊天机器人状态/`：“选甲，开始做吧”；本件验收：“paddock 的 Settings 里能看到它连没连上、绑了哪些频道”）：
  - 和 pony 只走公开命令（`app/src/pony.rs`）：先找 PATH 上的 `pony`，没有再找 `~/.local/bin/pony`；`pony --version` 的 `contract` 是 `"1"` 才调 `pony status`，否则按“没装”。都在 UI 线程外跑（5 秒超时），离开这一页时还在跑的停掉、回答不采用。不读写 `~/.pony`，不调 `pony run`、`pony service` 等会改东西的子命令。`pony status` 退出码不是 0 或输出不是 JSON：显示它的 `error`、`message` 或 stderr 原话。没写的字段不管，不认识的取值照原名显示；卡片照 `chats` 列表画，界面只在给 `slack` 起显示名时写到它。
  - 读的时机：打开这一页时读，开着时每 3 秒重读（pony 只读本机文件、几毫秒返回），Settings 窗口回到前面时也读；重读时先留着上次的结果，不闪。
  - 页面（`settings_chat.rs`，Dispatch 后、Diagnostics 前，样稿甲）：顶上一颗胶囊 `pony <版本> running`（绿）／`not running`／`not set up`（灰），后接 `since <时:分>`（不是今天时带月日）· `pid N` · 后台服务装没装，右边 `View only. pony is set up in ~/.pony, not here.`；下面一句说明 pony 是什么、只有绑了频道的仓库会发到聊天里。`config: missing` 只写这台没配置、pony 只在配置了的那台跑。`config: invalid` 一块红字标题加 `config_message` 原文，在跑时说还在用旧配置；不认识的 `config` 值黄字照原名。没在跑：`Stopped at <时间>: <last_exit.message>`（红），`service: not_installed` 时提示 `pony service install --dry-run` 再去掉 `--dry-run`，`unsupported` 说这个系统没有后台服务。`chats` 为空说一句没配聊天软件。
  - 每家一张卡：标题（`slack` 写 `Slack`，别的照原名）、连接胶囊（Connected 绿、Connecting… 蓝、Can't connect 红、Off 和不认识的灰色照原名）、`failed` 时原因代码小标签和 `message` 原文、`for <多久>`（`failed` 加 `· retrying`）、右边 `Workspace … · Bot @…`（有才写）；`other_connections > 0` 黄色警告可能另一台也开着 pony。`Channels · N` 每行 `#name`（私有加锁，没查到名字显示 ID）→ 仓库、`@<机器人名> goes to <仓库>/main`（机器人名不知道时写 `pony`）；`problem` 黄字说明（`not_member` 要邀请机器人、`not_found`、`archived`），不认识的照原名黄色小标签。
  - 不做：在这里改 pony 配置、绑频道、装服务；样子乙；多台机器。
- **窗口不在前台时整窗去色（P5-162；已关，P5-259）**（用户 10-20：“当焦点不在paddock窗口的时候，要能识别出来现在paddock不是当前的焦点。”指一眼看得出来，不按焦点改行为；照用户贴的两张截图。返工 1：用户看了盖灰版说“灰的没有质感”，选“只去色，不盖灰”；又定“切到别的应用才去色”）：别的应用在前台时（paddock 不是当前应用），paddock 的所有窗口都不盖任何东西，而是把每种颜色本身去色（`app/src/unfocused.rs` 的 `fade`）：饱和度留四成、色相不变，明暗朝一个偏暗的中间值（50）收 38%（用户看过第一版说“有点浅”，主控调深；用户截图量出来约是收一半），所以深色背景略亮一点、文字明显暗下来，字仍清楚，灰仍是灰；颜色的不透明度不动，窗口的磨砂和透明照旧，系统对磨砂材质在窗口不活动时的处理也照旧。
  - 已关（P5-259，用户 12-30：“我打算把那个焦点离开paddock之后，整个paddock变灰的逻辑去掉（我觉得代码上只需要关闭那个判断就行了，不需要改动太大）。”）：启动时不再调用 `unfocused::watch`，没人说 paddock 离开了前台，就一直用原色。去色的代码和测试留着，这一行加回 `main.rs` 就又打开。终端光标变空心不受影响。下面写的是打开时的做法。
  - 做在取颜色的总入口：`Theme::faded()` 给出一份去过色的主题副本，它的 `fg`、`bg`、`frame`、`color` 和终端调色板 `terminal()` 都给去色后的颜色；`own_terminal()` 始终是设定的原色，程序查询颜色（OSC 10/11/4）时报的是这份，不随前台变。窗口记着 Settings 选定的主题，paddock 不是当前应用时换成去色副本、回到 paddock 时换回，走和 Settings 改主题同一条路通知侧栏、各台机器的窗格、Browser 和窗口上的面板（New Agent、远程开 agent、任务弹框）；Changes、Kanban、Cairn 每帧取窗口的主题。以后新加的界面只要从窗口拿主题取色就自动跟着变。
  - 终端格子按设定原色解析（程序自己的真彩色、改过的调色板都算），再整格去色，光标颜色同样去色。文字输入框（`TextInput`）在 paddock 不是当前应用时自己把颜色去色，除非给它的颜色本来就取自去色主题（`Colors::faded`），所以所有输入框都跟着变。宠物的像素画按同一个换算去色。
  - 没跟着变的：右侧栏 Browser 的网页（系统的 WKWebView，网页自己的颜色，保持原样）；agent 种类图标里的品牌图片（栅格化的图片）；GPUI 的白、黑半透明叠加（本来就是中性色）。
  - 判断的是应用，不是单个窗口：在 paddock 里弹出 Settings、New Agent 等自己的窗口时，主窗口不去色；Settings 在主窗口前面时 Settings 也不去色。GPUI 只给单个窗口是否最前，应用是否在前台从 AppKit 拿（`unfocused::watch`）：启动时读 `NSApplication.isActive`，之后听系统的 `NSApplicationDidBecomeActiveNotification`／`DidResignActiveNotification`，回调里只往通道发一个值，GPUI 的任务收到后更新全局状态 `unfocused::Front`，主窗口和 Settings 观察它换主题。主窗口和 Settings 窗口都这样；Settings 里主题预览和色块也按当前状态去色。New Agent、About 独立小窗没加。
  - 终端光标没有键盘时（窗口不在前台，或不是焦点窗格）不论什么形状都画空心方框，有键盘时照原形状实心。
- **干活中标签的跑马灯边（P5-163；`app/src/window_orbit.rs`）**（用户 10-21：“现在agent区域干活的agent的tab是这样渲染的……能否做的再酷炫一点。我单指干活的状态的渲染”；看过样稿 `docs/设计稿/P5-163-干活标签跑马灯/`，用户同意主控推荐的丙）：标题栏上 `Working` 的标签（选中的、没选中的都算）胶囊边换成一圈跑马灯——整圈是很淡的干活蓝，一段尾巴从淡到亮、最亮的头接近白，沿胶囊的边（两头半圆、中间直线）匀速一圈约 2.5 秒；所有干活的标签共用一个同步节拍，没选中的整体调到约六成；边比 `TAB_RING` 略粗，胶囊的高和宽不变。图标角上的点保持静止，别的状态（等人、出错、新回复、暂停、shell）的标签和别处的状态点照旧；有等人的黄圈时不跑。系统“减弱动态效果”开着时照现在的边色画、不动。动画按 30 帧/秒重画，和状态点的呼吸同一个限法。
- **选中的标签和它下面的窗格面板连成一块（P5-165，改 P5-48／P5-49 选中胶囊的画法；返工 1 又改 P5-48 的胶囊标签、P5-97 磨砂上的半透明胶囊、P5-163 没选中的干活标签也跑；`app/src/window_join.rs`、`app/src/tab_fit.rs`）**（用户 10-22 发来一张别的应用的截图：“评估一下，这个截图中的选中的tab和与之配对的agent/terminal能否做成截图那样的效果。先评估”；看过评估：“先出样稿吧？”；看过样稿 `docs/设计稿/P5-165-选中标签连窗格/`：“甲，右移，边沿新轮廓画，写任务书吧”）：
  - 形状：选中的标签不再是胶囊，顶边和原来胶囊的顶边一样高，往下一直长到它正下方那块窗格面板的顶边；顶两角圆角 10，两侧底部各一道往外弯的小圆角 8，接到面板顶边（都跟着界面大小缩放）。图标、名字、分屏数、`×` 的位置和大小不变，留在上面原来胶囊那段高度里。切换标签时形状直接跳过去，不加动画。
  - 颜色：底是终端底色、不透明，磨砂、全屏都一样；状态不再给底着色（状态靠图标角上的点和下面的边）。图标角上状态点的圈改成终端底色。名字照旧用选中时的字色。
  - 边：和它连着的面板同一条亮边，整圈连续——面板顶边在交界那段让开（从左边小圆角的底到右边小圆角的底），两道小圆角接上面板顶边；当前窗格那档更亮的也跟着，P5-148a 亮边从一个窗格滑到另一个窗格时，滑到标签下面的那段标签的边也跟着亮。有颜色圈的改成沿这条线画，不画底下的交界：干活中的跑马灯（P5-163）从左下小圆角的底端进来、过顶边、从右下端出去再从左下重新开始，节拍、颜色、粗细照 P5-163；等人、出错、有新回复等照原来的状态色和强度（`RING_TINTED`）；系统“减弱动态效果”开着时干活中的照 P5-163 不动的样子画。原来中性的强调色细边去掉，就是面板的亮边。
  - 连哪块（甲）：只连标签正下方那块面板，别的面板照旧独立、照旧压暗或不压暗；放大的窗格占满时连它，放大／还原的过程中连当时盖在标签下面、顶边在标题栏底边的那块。连着的面板整块变淡时（放大时别的窗格淡出、切到这个标签时内容淡入），标签的底和边跟着同样变淡。
  - 连不上就退回胶囊（主控定，用户批准任务时同意）：标签下面没有面板（例如落在右侧栏上方），或者它连同两侧小圆角跨在两块面板之间的缝上、碰到面板顶上的圆角，这一帧画成原来的选中胶囊（底色、细边、跑马灯照 P5-48／P5-49／P5-163）。标签区不为右侧栏另算宽度。
  - 整排右移：标签区的起点挪到让第一个标签左边的小圆角离面板左上角的圆角还留 4pt（面板左边 + 12 的圆角 + 小圆角 + 4），侧栏收成窄条时本来就够远，只多留一道小圆角的位置；标签区右边也留一道小圆角的位置，`+` 往回收同样的距离，位置不变。算标签宽度时可用宽度少掉左边这段。
  - 暂停的标签里面的内容照旧变淡，形状不变淡（连上和退回胶囊都一样）。
  - 没选中的标签、`+N`、`+`、右边按钮、宠物、分屏标签的叠卡、侧栏、面板的布局、缝宽和圆角都不变。（返工 1 改了没选中的标签、`+N` 和标签宽度，见下。）
  - 实现：标签和面板在哪要等排好版才知道，所以每一帧在排好版、开始画之前，按标签和这一帧画出的面板各自记下的位置算连不连、连哪块，再照这个画标签的底、面板的亮边和标签的边；面板的亮边因此改成画在面板上面（和原来同样的圆角矩形边，分三块不重叠地画，好在交界那段让开）。状态点的圈要在画之前定，用的是上一帧连没连，变了的那一帧之后马上重画一次。
  - 返工 1：等宽，没选中的标签去掉胶囊（用户 10-22 看过装上的版本：“我的感觉啊，这个当前tab的这个宽度有点窄，这种设计，窄了就不好看。第二：感觉傍边没有激活的胶囊tab好像视觉上有点和新的激活的tab之间有点违和。”主控画了甲、乙，样稿 `docs/设计稿/P5-165-选中标签连窗格/Revise.dc.html`，用户：“甲。”）：
    - 等宽（改 P5-48 以来按名字定宽）：所有标签一样宽，基础宽度 180（跟着界面大小缩放）。放不下时所有标签一起变窄；窄到下限 110 还放不下，多出来的进 `+N`，留下的照旧是选中的那个加从头数起放得下的几个，一起平分 `+N` 让出后的地方，选中的照旧一定在。名字照原来的截短规则：放得下就整个，放不下先只留区分它的那部分，再不行从中间截短（选中的也一样）。
    - 没选中的标签去掉胶囊（改 P5-48、P5-49、P5-97）：不画底、不画边，只有图标（角上的状态点照旧，点的圈用外框色）和名字，名字用没选中时的淡字色，不再带状态色。鼠标移上去出一块淡底（圆角 8，文字色 7%；全屏时叠在外框色上成实色），`×` 照旧悬停淡入。两个相邻的没选中标签之间一道短竖线（14 高、1 宽、文字色 12%），挨着选中标签的两侧不画，鼠标悬停的那个两侧也不画。全屏时一样。
    - 没选中的标签不再有按状态着色的底、颜色圈、琥珀等人圈和 P5-163 的跑马灯（改 P5-163 的“选中的、没选中的都算”），状态只靠图标角上的点；选中标签上的状态边照旧。
    - `+N` 也去掉胶囊，和没选中的标签一样平放、悬停和菜单开着时出淡底，字不再带琥珀色；里面有等人的照旧带琥珀点。
  - 返工 2：标签里面的排版照参考图（用户 10-22 看过返工 1 装上的版本：“整体效果我认可，但是你没发现，tab上字体大小和位置还有关闭icon的位置都不对吗？”“现在从左大右的icon，字，还有关闭icon，大小和位置都有问题”，“请参考这个里面的设计”；主控照参考图画了 `docs/设计稿/P5-165-选中标签连窗格/Detail.dc.html` 的「改后（照参考图）」，用户：“可以，交回去改吧”。数都是界面基础大小下的 pt，跟着界面大小缩放；改上面“图标、名字、分屏数、`×` 的位置和大小不变”）：
    - 上下：选中标签连着面板时，图标、名字、`×` 在它露出的那一块（标签顶边到面板顶边）里上下居中，偏上 1——标签的框和顶边不动，框里上方多留出往下挪的距离的两倍（标题栏 40 高时挪 2）。没选中标签的内容连同 28 高的悬停淡底、`+N`、`+` 都整体往下挪同样的距离，对齐到这条中线。选中标签退回胶囊时（按上一帧连没连）内容照旧在胶囊里居中，别的照旧挪。
    - 左右：标签左边距 10（到图标），图标到名字 6；`×` 点击区 16、叉本身 7.5 宽、线粗 1（比原来的 1.06 略细；主控定，参考图量到约 7.5，样稿 svg 画小了），固定在标签最右端，图形右边离标签右边 9；名字占中间，选中的长了在 `×` 前截短，没选中的照旧让 `×` 盖在名字末尾、悬停才出，位置也在最右端。
    - 大小：标签里的图标 13 → 16（分屏标签的叠卡按 16/18 整体缩小，圆角跟着缩），角上状态点 6 → 5.5，名字和前缀的字号 13 → 14（算宽度时按 14 量）；返工 2b 从 14、5、13 再放大（用户：“左边的图标和字太小了。”）；窗格标题、`+N` 菜单、命令面板等别处的图标和点不变。
    - 字：选中的名字中等粗细（原来半粗），用文字色（亮白，不再带状态色）；名字前面淡的前缀照旧常规粗细、灰色；没选中的照旧常规粗细、淡字色。算标签宽度时选中的也按中等粗细量。
    - 去掉返工 1 加的标签之间的短竖线。
    - 宽度规则（180／110／`+N`）和选中标签的轮廓形状不变。
  - P5-167（用户 10-23：“我还是想调整一下agent区域的激活tab的央视。我觉得再大一点，然后左边的图片和文件作为整体举重显示在激活的tab上你觉得如何？”；主控问清「大」指什么、只选中的居中还是都居中，用户：“都居中，然后图标和字再大点。先出设计图”；主控画了甲、乙两档，样稿 `docs/设计稿/P5-167-标签居中放大/`，用户：“甲，写任务书吧”）：标签里除 `×` 以外的内容（图标连同角上的状态点、名字和前缀、分屏数、暂停记号）当一整块，在标签全宽里左右居中，选中和没选中的都一样；上下照返工 2。
    - 数（界面基础大小下的 pt，跟着界面大小缩放）：图标 16 → 18（图标框仍比图标每边宽 1；分屏标签的叠卡按 18/18 跟着放大），角上状态点 5.5 → 6，名字和前缀的字号 14 → 15，图标到名字 6 → 7。
    - 左右各留出 `×` 那一块的位置再加一点（4 + 16 + 6 = 26），两边一样，所以块在正中又碰不到 `×`。名字放不下时在这段宽度里照原来的截短规则截短；算标签宽度、截短名字用的宽度和画出来的一致。
    - `×` 的大小、线粗、位置不变（图形右边离标签右边约 9）；选中的常显，没选中的悬停才淡入，也在最右端，不再盖在名字末尾。
    - 标签宽度规则（180／110／`+N`）、选中标签的轮廓和亮边、跑马灯、颜色和字的粗细、标题栏高度、`+N` 和 `+` 的样子都不变；窗格标题、`+N` 菜单、命令面板等别处的图标和字不变。
- **标签上的状态点从图标角上挪到名字后面，干活中时呼吸（P5-172，改 P5-76 分屏叠卡上的点、P5-167 的“图标连同角上的状态点”；`app/src/window.rs`）**（用户 10-23 发来选中标签截图，指着图标右下角的状态点：“我总觉得这个不好看。能否在想的精细一些，出设计稿。”；主控出了四种样稿 `docs/设计稿/P5-172-标签状态点/`，用户选甲：“我同意甲，就是这个分离出来的点动画该有的还是会有吧？”主控说明标签上的点现在本来就不动，提议干活中时像左侧栏那样呼吸、只改标签；用户实测确认现状后：“是这样，加呼吸，只改标签，派omp做。”）：标签里的图标完整，不再挖缺口；名字后面一颗 6pt 的实心点，和名字之间留 6pt，往下 2pt 对着小写字母的中线，颜色照原来的状态色（`dot()`，界面大小缩放）。名字被截短时点不跟着被截，始终看得见；分屏标签的叠卡上也不再画点，点放在名字后面，状态取最前面（活动）窗格；暂停标签的顺序是名字、点、暂停记号。空窗格照旧用一颗点代替图标，不再另加。干活中（`Working`）时点和左侧栏一样呼吸（外圈 1.6 秒一回地放大淡出），系统开着“减弱动态效果”时不动。标签宽度按新内容算（多出点、点和名字之间的空），标签内容照旧整块居中，跑马灯、选中标签和面板连成一块、× 的位置、标签其他部分都不变；窗格标题栏、列表、侧栏和命令面板里的点不动。
- **终端按命令分段（P5-149；`shell_marks.rs`、`segments.rs`、`view/blocks.rs`）**（用户 10-20 记草稿：“同意”，问起平时在 shell 窗格里用得多不多：“不多，先放着吧”；10-24：“按你的建议，出样稿吧”，选了主控的三条建议：标记由 paddock 自己注入、不改用户的文件，zsh、bash 都要；位置条刻度、⌘↑／⌘↓ 跳、失败红线、一下选中整段输出四样一起做；普通 Shell 和 Agent shell 都有，agent 窗格没有。看过样稿 `docs/设计稿/P5-149-终端按命令分段/`：“样稿可以，写成正式任务吧”）。
  - shell 发标记：用 OSC 133（`A` 提示符开始、`B` 命令开始、`C` 输出开始、`D;<退出码>` 命令结束）。普通 Shell 和 Agent shell 是 zsh、bash 时注入（做法见 P5-61 的补充）。P5-149a（10-24，p10k 在自己的 precmd 里重设提示符，冲掉原先夹在 `PS1` 上的 A／B；主控同意按 shell 分别实现）：zsh 的 precmd 用自带 `sched +0` 在全部 precmd 之后、提示符显示前直接发 A，不靠自己的 precmd 排最后，也不改 `PS1`；B 通过 `add-zle-hook-widget` 在 line-init 发出，保留别人的 ZLE 钩子。主题在提示符前加空行时，A 落在空行上也可接受。bash 仍在主题设完后向最终 `PS1` 补零宽 A／B，每轮把自己的提示符钩子追回 `PROMPT_COMMAND` 最后，兼容字符串和数组。C／D 沿用原做法：zsh 用 preexec／precmd；bash 输出起点在 4.4 起用 `PS0`，更老的 bash 有 bash-preexec 就挂它的钩子，没有且没人占 DEBUG trap 时自己挂。标记不占位置，提示符看起来不变；不改用户的任何文件。zsh 检查主题设完后的提示符，bash 剥掉自己带 `;paddock=1` 的提示符标记后检查；发现别家（iTerm、VS Code、开启集成的 p10k 等）的 OSC 133 就让开，不出两套，`PS0` 的自有标记也带 `;paddock=1` 以便移除。其他 shell 不注入，它们自己发的 OSC 133 照样认；agent 窗格不注入，终端也不记。
  - 终端层：照旁路解析 OSC 9;4 的办法接 OSC 133；宿主对 shell 窗格调 `Screen::keep_segments()` 才记，终端层不认识 shell、侧栏、corral、Settings。每条命令记下提示符、输出起点、输出终点和退出码，钉在从屏幕第一行数起的行号上：解析器的历史上限放宽到 10000 + 1024 行、每步之后裁回 10000，所以滚进历史的行一行不漏地数到。历史被裁掉、被清掉（ED 3）或终端重置，起点在里面的命令跟着丢；`clear`（ED 2，内容滚进历史）后照样对得上。改窗格大小时按逻辑行（折行算一行）重新找回位置。备用屏（vim、less）期间不记，期间改了大小回来时重新找。每条命令开始跑时记下提示符和命令行的文字指纹，之后对不上（被输出改写、找回失败）就丢掉，不画错地方。
  - 画（照样稿，颜色都从主题取）：P5-149b（10-24，用户：“有效果了，灰条宽度有点窄”）把 shell 窗格（普通 Shell 和 Agent shell）的左边留白从 6px 加宽到样稿的 18px（随界面大小缩放；上、右、下仍是 6px），少掉的宽度照常算进列数；agent 窗格等别的窗格不变。2px 红线和 4px 灰条都居中在这条留白里，能点的范围是整条左边留白，不再只有 6px。失败（退出码非 0）的命令左边一道 2px 红线（`danger`），从提示符行到输出最后一行；没给退出码的不算失败。鼠标在一条已结束、有输出的命令上：整段淡淡托起（前景色 6%），左边留白出现 4px 灰条（前景色 35%，鼠标在灰条上 70%），右上角提示 `Click the bar to select output`（同链接地址的浅底深字）；P5-149c（10-24）用户点的是这个提示，以为它是按钮，点了没反应；改成可以点的 `Select output`（鼠标成手形），点它和点灰条一样（用户选“让右上角的提示也能点”）；打字、按下别处、鼠标离开窗格就收起；程序要了鼠标时不出。点灰条只选这条命令的输出（不带命令那一行），照现有选区的样子，⌘C、选中即复制、选区工具条照现有规则。
  - 位置条（往回翻时出现的那根）上每条命令一道刻度（前景色 60%，失败的 `danger`），位置和滑块对得上：视野里的行，刻度都落在滑块里。
  - ⌘↑／⌘↓（`PreviousCommand`／`NextCommand`，只绑在终端窗格里，不进菜单）：跳到上一条／下一条命令，提示符贴着窗格顶（历史不够时停在能到的地方）。从上次跳到的命令算起（视野还在那次跳的位置时），否则从视野顶行算起，视野在最底下时 ⌘↑ 到最近一条。到头了不动，也不亮。跳到的命令的提示符和命令行亮一下（`focus` 22%，亮 100ms 后 400ms 淡完）；系统减弱动态效果时不淡，亮 500ms 后消失。位置条上它的刻度更长更粗，直到视野离开那次跳的位置。
  - 不做：⌘K（paddock 没有这个键；`clear`、Ctrl+L 照常对得上）、每条命令的耗时、⇧⌘A 选最后一条输出、菜单项、把终端拆出去（P5-146）。
- **侧栏一眼看出主控（P5-182；`crown.rs`、`card.rs`、`agents.rs`、`sidebar.rs`）**（用户 10-24：“还有一个draft task，左侧的sidebar中的agent是主控agent的时候，是不是可以一眼看出来，现在委派的agent一多，主控不好找。”主控提了皇冠记号、主控排在组顶、整行底色，建议前两种合用；用户：“按你的建议，出样稿吧”；看过样稿 `docs/设计稿/P5-182-侧栏一眼看出主控/`：“样稿可以，写成正式任务吧”）：
  - 怎么算主控只看 `role=controller` 标签（同收件箱 P5-87），不看名字是不是 `main`；本机和远程机器的侧栏一样处理。
  - 主控卡片的头像左上角一顶实心皇冠，颜色用主题的 `agents_accent`；图形和 New Agent 的 Controller 皇冠（P5-102）同一个，挪到 `crown.rs` 共用。皇冠下垫一圈卡片当时的底色，和右下状态点那圈同一个做法（选中、悬停、等你时跟着变）；两个点各占一个角，互不遮挡。收起和展开的卡片都有，展开的详情不加新格子。窄侧栏方块的左上角同样一顶，状态点照旧在右下，方块的悬停提示不改。大小跟着界面缩放（`UiFont`），深浅主题都看得清。（窄条皇冠由 P5-192 改为图标顶边正中的 10pt 小皇冠，展开卡片不变。）（P5-243 改：侧栏的行上皇冠画在名字后面，见文末 P5-243。）
  - 每个仓库组里主控固定排在最前，组里其余 agent 照旧按状态或按名字（`Sort Agents by Name`）排；组里有好几个主控时，它们之间也照当前的排法排。窄侧栏方块的顺序跟着变。不带 `role=controller` 标签的 agent 样子、顺序都不变。
- **左侧栏收成窄条时并进外框、重画窄条（P5-192；`sidebar.rs`、`window.rs`）**（用户 10-26 看过收起后的侧栏，同意主控指出的六处零碎和沉重，还觉得整块窄条与外框割裂；看过样稿 `docs/设计稿/P5-192-左侧栏收起窄条/` 后选甲：“选甲，照你的推荐写任务文件,然后派kimi做”）：
  - 只改窄条及其下的底色，展开侧栏照旧。收起时不再给 52pt 窄条单独铺侧栏色：标题栏、窄条和窄条与终端卡片间的缝统一用外框层，全屏是 `Under::Frame`，磨砂时是 `Under::Shade`。展开时侧栏列仍从顶到底用侧栏色；滑动中侧栏层在外框上随折叠交叉淡化，到两端不突变色块。皇冠和状态点等挂在图标外的描边只在不磨砂时用主题的外框色；磨砂时不画描边，圆点、皇冠直接画（返工 1，避免外框色比 `Under::Shade` 深而形成色环）。
  - 配了远程机器时，窄条顶上的名字缩写改成一条竖向浅槽，每台一个 28pt 宽的图标按钮，顺序不变：本机是笔记本，远程是机柜，均为本项目自己画的线条图标。显示着的那台用不透明的亮面、强调色图标和轻投影，其余用淡色图标。远程按钮右下角有状态点：在线绿、出错红、连接中淡色；有提醒时改取 P5-130 最急一种的颜色，不写记号和数字。机器名、状态和分项提醒仍在原悬停说明里，点击、右键菜单和出错重试不变。
  - agent 图标统一为 30pt、圆角 8pt 的半透明亮底座和淡边，不再是满色方块；种类标约 16pt，单色标仍用种类颜色。本机有原图时缩到约 18pt 放在底座中央，保留原图颜色，不再让原图铺满图标，也不再加外层底板。悬停仍淡亮，暂停仍整体变淡。
  - 主控皇冠约 10pt，位于图标顶边正中、一半压在图标上；去掉圆底，只在不磨砂时用外框色描边隔开。状态只在右下角画一个约 7pt 的实心圆点，同样只在不磨砂时用外框色描边，颜色沿用各状态；磨砂时两者都直接画。窄条不再画旋转半圈，展开卡片的状态记号、动画和皇冠不变。
  - 选中只在图标自身画 1.5pt 强调色边，底座换成不透明的亮面，没有第二圈底板或边。分隔线统一为 20pt 宽、1px、原短线颜色：顶部按钮与图标之间一条，不同 workspace 之间一条；同一 workspace 的不同仓库之间只留约 8pt 空隙。
  - 窄条宽度、内容先后、点击、悬停说明和右键菜单行为不变；展开侧栏、卡片、workspace 托盘、标签栏、看板、Settings 及两层透明度的含义不改。
- **左侧栏 workspace 精修：Idle 标星、按最近用过排、能过滤，⌘P 搜 workspace，整体画法（P5-201，改 P5-89／P5-91／P5-134／P5-164 的画法和 P5-134 的排序；成员、归属规则和谁算闲着不动）**（用户 11-24 发来四张左侧栏截图：“我现在的碰到的问题主要是idle的workspace一多，我就不好找我要打开的了，我觉得应该有搜索以及加一个星星那种功能。还有其他的你觉得精细调整要有的都可以设计。”看过一版样稿和五个问题：“都按照你的建议来，关于workspace的相关的ui能不能再做的漂亮一些？”看过二版样稿和三处改动（字母签自动配色、箭头挪到标题最右、收起的 Idle 用胶囊）：“三处都按你的来，写任务文件吧”。样稿在 `docs/设计稿/P5-201-workspace侧栏精修/`，功能照 `A-*`，画法照 `B-*`）：
  - 存盘：`workspaces.json` 每项多 `starred`（`false` 时不写）和 `used`（上次在用，Unix 秒，没有时不写）；旧文件照读，改名带着走，删掉一起去掉；改这两项也先重读文件。`used` 只在这些时候记：一个 workspace 从没 agent 变成有 agent 或反过来（以上一次为准；要等 Git 把每个 agent 的目录都读到才算，paddock 开着后第一次算到的不记，免得刚开时按名字前缀暂分的组被当成变化）；从 Idle 行、Idle 胶囊、过滤、⌘P 放上来；新建。远程视图不记。
  - 星标：Idle 行上悬停出的 ☆、`⋯` 菜单（Idle 行和 workspace 标题上同一个）`Rename` 上面的 `Star`／`Unstar`。星用中性色（`agents_dim`），不用黄、琥珀。
  - Idle 托盘：标星的在前按名字（不分大小写），其余按 `used` 从近到远（同一时刻按名字），没有 `used` 的最后按名字；有标星的时两段前各一个 `STARRED`／`RECENT` 小标签（9.5 加粗，GPUI 没有字距，字距没拉开）。标题：空心层叠图标、`Idle`、个数、个数后小箭头，右边放大镜（`Filter idle workspaces`）；点标题其余地方收起展开照旧。每行约 38 高：字母签 22、名字（12.5 半粗，标星的后面实心 ★），下一行仓库名用 ` · ` 连、放不下写到放得下为止再 ` · +N`（按界面字体量过，同卡片的做法；没有仓库写 `Empty`），右边 `card::short_time` 写上次在用多久。悬停整行变亮、字亮一档、名字后出 ☆，时间换成 `+`（`New Agent in <名字>`）和 `⋯`（两者占行尾同一个位置，至少按钮那么宽，悬停时字不挪；按悬停切换的是显隐（visibility），不是 display，返工 1）；菜单开着保持亮。收起时标星的画成会折行的胶囊（圆签 20 加名字，提示写仓库名，点了放上来），没标星的只剩标题。不限高。（P5-227 改：收起时标星的只写名字，没有胶囊和签，见文末 P5-227。）
  - 过滤：点放大镜，标题换成输入框（放大镜、占位 `Filter idle workspaces`、`<命中> of <总数>`、清除按钮 `Clear filter`，强调色边和一圈 3px 的淡强调色外光）；收着的托盘过滤时展开（`Panel::filtering`，不写进布局），结束后照原样。按空白分词，每个词要在名字或某个仓库名里（不分大小写），命中处强调色；第一条选中（强调色淡底、`↵` 小签），↑↓ 换选、↵ 放上来、⌘↵ 在里面 New Agent、Esc 或清除结束；都不中写 `No idle workspace matches “<字>”`；底部一行快捷键。字只在内存。行有键盘焦点时直接打字没做：行本来不接键盘焦点，只有放大镜一个入口。
  - ⌘P：打了字（不只是空白）时 `Agents` 后面多一组 `Workspaces`（带个数），名字或任一仓库名命中（同面板的分词匹配，不按行上的说明字匹配）；标题是名字（标星的后面小 ★），说明是仓库名 ` · ` 连起来再 ` · Idle` 或 ` · N agents`（没有仓库写 `Empty · …`）。↵：闲着的放上来（记 `used`），有 agent 且收着的展开；都把列表滚到它的托盘。没有 ⌘↵。
  - 字母签：名字按 `-`、`_`、`.`、空白拆开，取前两段首字大写，一段取一个字，中文照取。颜色从终端色取 7 个（蓝、品红、青、绿、红、亮蓝、亮品红，不用黄），按名字小写的 FNV-1a 选；签底是色调叠在侧栏底色上 20%（浅色 13%），字是色调，对比度不到 4.5 时往 `agents_text` 拉到够（`Theme::monogram`，各预设、各色都量过够）。用在 Idle 行、胶囊、展开的标题、放上来的空标题（淡一档）；收起的标题前照旧叠卡。不加主题键，改名后颜色可能变。（P5-227 改：展开的标题上签是 20，胶囊没有了，见文末 P5-227。）（P5-243 改：只剩 Idle 的行用，见文末 P5-243。）
  - 在用的托盘：展开的标题是签、名字（13.5 半粗）、★、空、悬停出的 `⋯`、`N agents`、最右朝下的箭头；收起的是叠卡、名字、★、空、`⋯`、状态细条、个数、最右朝右的箭头，一摞照旧。淡光：托盘里垫一层签色的斜向线性渐变（GPUI 没有径向渐变），左上 10%（浅色 8%）到 60% 处淡没；顶边里侧一条 1px 白色亮线（内阴影，深色 5%、浅色 35%）。收起的淡光和亮线画在最上面那张卡上。（P5-227 改：去掉淡光和亮线，右边只写数字，见文末 P5-227。）（P5-243 改：标题没有签，是一行小字，数字也悬停才出；和仓库同名的不出标题，见文末 P5-243。）
  - 仓库小标题（workspace 里外都改）：个数改成小签（10.5 半粗 `agents_dimmer`，文字色 7% 的底，圆角 5），后面一条 1px 细线连到状态细条；叠卡、小圈、按钮照旧。合成行收着写 `cairn · ranch  No agents`、细线、最右朝右箭头，0.8 透明悬停变亮；展开写 `No agents` 加个数小签、细线、最右朝下箭头，下面的仓库行照 P5-164。（P5-227 改：只剩没有主控或有几个主控的组画小标题，见文末 P5-227。）
  - 放上来的空 workspace：虚线框，底比在用的淡一档；标题是淡一档的签、名字、★、空、`Put back`（图标加字）和常显的 `⋯`，点 `Put back` 或标题其余地方放回。里面居中 `Nothing running here`、`Start an agent in one of its repositories.`，下面每个仓库一颗 `+ <仓库名>` 胶囊（同仓库行的 `+`）；没有仓库写 `Add a repository or start an agent.` 和一颗 `+ New Agent`。（P5-243 改：标题没有签，见文末 P5-243。）
  - 不变：谁算闲着、放上来、回到上面、收起记在布局里照 P5-134；成员和归属照 P5-105；`No agents yet` 和 Idle 托盘的摆法；窄条（不画 Idle、签和淡光）；上下移动只走 agent；远程视图。
  - 实际做法：`workspaces.rs` 的 `Workspace` 多 `starred`、`used`，`Workspaces` 多 `star`／`mark_used`，另有 `initials`、`tint`、`matches`、`hits`；`agents.rs` 的 `Panel` 多 `turned`（算哪些 workspace 有无 agent 变了，记着上一次的）、`mark_used`、`bring_up`（放上来并记 `used`）、`filtering`；`card.rs` 多 `Idler`、`idle`（排好的闲着的）、`holds`（仓库名截到放得下），`Line::IdleWorkspace` 带 `Idler`，`Tray` 多 `starred`；`search.rs` 多 `workspaces` 一组和 `Target::Workspace`；`theme.rs` 多 `monogram`；画法在 `sidebar_workspaces.rs`（`sign`、`glow`、`sheen`、`tray`、`pile`、`put_back`、`idle_shelf`、`idle_title`、`idle_row`、`idle_capsule`、`filter_bar`、`filter_keys`、`vacancies`、`raised_body`、`count_chip`、`rule`），`sidebar.rs` 的仓库小标题、列表的 `ScrollHandle`（⌘P 滚到托盘）和每次读到 corral 或 Git 后记 `used`。测试在 `app/tests/workspaces.rs`、`search.rs` 和 `theme.rs` 的单测。
  - 不做：手选颜色或图标、拖动排序、Idle 限高、命令面板的 ⌘↵ 和 “New Agent in …” 命令；不改卡片、分屏标签的叠卡、看板、收件箱、Activity、右侧栏、`paddock ctl`、View 菜单；不加主题键、依赖。
- **workspace 里没开 agent 的仓库画成虚线空位，整行能点（P5-202，改 P5-134／P5-164／P5-201 的这几行画法；哪些仓库算没开、什么时候合成一行、展开收起及其存盘都不动）**（用户 11-24 圈出有 agent 的 workspace 里合成的 `No agents 2`：“如果一个workspace中有多个repo，但是没有全部开。图中红框框住的No agents部分我觉得不好看。你看看能否重新设计一下，但是不要改动任何业务逻辑，也就是是说只是界面部分的调整”；看过 A（虚线空位）和 B（一排胶囊）：“按 A 来，整行能点，写任务文件吧”。样稿在 `docs/设计稿/P5-202-没开agent的仓库/`，采用 `N1`、`N2`、`N3`）：
  - 合成行展开：标题是 `No agents`（11.5 半粗 `agents_dimmer`）、个数（11，淡一档）、`⌄`，三样挨着靠左，箭头紧跟个数（同 Idle 托盘标题的写法）；不要计数小签和细线。点它收起，同原来。
  - 合成行收起：两个叠着的小虚线圆（16，后一个压在前一个上、带 `+`，一起对准卡片头像那一列的中线）、仓库名 ` · ` 连起来（过长省略号）、淡字 `no agents`、`›` 紧跟在后。仍是 0.8 透明、悬停变亮；点它展开，同原来。（P5-227 改：和行的头像、标题对齐，见文末 P5-227。）（P5-243 改：虚线圆换成一个 `+`，见文末 P5-243。）
  - 每个没开的仓库一行（合成行展开后下面的几行，和只有一个、夹在组之间的那行）：行高约 32，左边带 `+` 的虚线小圆（22，圆心对准卡片头像那一列），后面仓库名（11.5 半粗 `agents_dimmer`，过长省略号）；只有一个、夹在组之间时名字后面跟淡字 `no agents`，合成行下面的几行不写。悬停：整行强调色 7% 的淡底和 18% 的一圈细边，虚线圆和 `+` 变强调色、圆里垫 12% 的强调色，名字亮到 `agents_text`，行尾出强调色 `New Agent`（按透明度显隐，不切 display）。整行能点：点哪里都和原来点 `+` 一样，在这个仓库开 New Agent（同一个 `new_agent_in`）；原来行尾单独的 `+` 和它的悬停提示去掉。（P5-227 改：总在这个 workspace 最后，不写 `no agents`，没有细边，见文末 P5-227。）（P5-243 改：虚线圆换成一个 `+`，见文末 P5-243。）
  - 颜色都从主题取：虚线圆和 `+` 平时是 `agents_text` 的 28%，淡底、细边、圆里的底按强调色的透明度取，浅色主题照样；尺寸跟界面字号缩放。虚线圆是 SVG 遮罩（两个叠着的那种用 SVG 的 mask 把下面那个被盖住的一段去掉，不靠填底色盖）。
  - 不变：`card.rs` 出行的规则（`Line::Vacant`、`Line::Vacancies`）、`Folds` 和布局里的存盘、`workspaces.json`；托盘里一个都没有时的 `No agents` 加 `New Agent`（`Line::Empty`），放上来的空 workspace（`raised_body`）。
  - 实际做法：都在 `sidebar_workspaces.rs` 的 `vacancies`、`vacant`，加了 `SLOT_SVG`、`SLOTS_SVG` 和几个尺寸、透明度常量；没加主题键和依赖。
- **应用图标换成白底黑马镫（P5-203，取代 P5-58／P5-72 的彩色马头）**（用户 12-6 经 rein 主控转来：“把你的docker的icon设计的理念给paddock的主控，他现在dock的那匹马太难看了。”rein 的做法：不画马，画马身上的一件器物；白底黑形，不用颜色、渐变和光效；细节靠做工；小尺寸去掉细线；形占图标约六成。主控画了 A 一段围栏、B 五横栅门、C 马镫，用户：“按 C 来，你直接做吧”）：样稿 `docs/设计稿/P5-203-黑白器物图标/`。
  - 画法：macOS 图标网格的白色圆角方块（824/1024，圆角 185），一圈 12% 的淡灰边，免得在浅色桌面上看不出边；中间一只正立的黑马镫（`#111111`）：顶上穿皮带的环和白色长圆槽，两臂往下张开成钟形、往下渐粗，底下平踏板；踏板上一道白色细槽线、三颗白色方钉，和 rein 马蹄的槽线、钉孔是一路。不用颜色、渐变、投影、光效。
  - 32 及以下用简化版：只留剪影，去掉槽、槽线和钉，两臂和踏板略加粗。
  - 实现照旧：两份 SVG（`app/src/icon/paddock.svg`、`paddock-small.svg`），resvg 画成像素，`bundle.rs` 的 `AppIcon.icns` 和 About 跟着变；不改别处的图标，侧栏不加标志。
- **语音助手念主控的回复（P5-205a）**（用户 12-12：“所有的主控出来的结果，可以通过语音播放出来。”“自动念、念摘要”“暂时只在Mac上用，摘要用canter默认模型，提交任务吧。”）：
  - 总开关在 Settings › Voice（用户 12-12 改定），排在 Chat 和 Diagnostics 之间，命令面板也列这一页。沿用 `config.toml` 的 `read_replies_aloud`，默认关，保存立即生效。关着时不打开锁文件、不起语音任务。只有打开时 Agent 菜单和命令面板才有 Stop Speaking（⌥⌘S），立即停下，取消摘要、清队列，后来的新回复照常念。关掉也停，快捷键随之失效。
  - 只看收件箱那批 `role=controller`。沿用标未读时的新回复判定，正在看的主控也念，开关打开前就有的回复不补念。等这一段的正文读到，按到达顺序一条条念“<仓库> 主控：<摘要>”。进入收件箱的等待状态就念“<仓库> 主控在等你批准，要到屏幕上处理”，不把之前的回复再送摘要。各窗口共用一条队列，按机器、agent 全名、实例和这一段的开始时间去重，远程带机器名。
  - 摘要默认在专用空目录里跑 `canter exec --tag purpose=paddock-voice <固定提示词>`，用 canter 默认模型。原文只走 stdin，会交给 canter 当前的模型服务，canter 照常留会话、计用量。提示词要求一两句中文口语，跳过代码、路径、命令，保留编号、仓库名，问题和选项原样念，选项太多请看屏幕。`voice_summary_command` 可手写整条替代命令（按引号分参数，不经 shell），同样从 stdin 读、向 stdout 写。失败、没装或超过 30 秒只念“<仓库> 主控有新回复”。
  - 朗读用 macOS 本机的中文语音（`objc2-avf-audio` 的 `AVSpeechSynthesizer`），与摘要命令分开。这一件不接麦克风，不替用户批准或送话。
  - 每个主窗口是一个进程。共用配置的进程开着语音时，在配置旁用空文件 `voice.lock` 争用一把非阻塞文件锁，只有持锁者做摘要、朗读，退出后别的进程能接手。停止或关掉时更新文件修改时间通知持锁者，不在文件里记 agent 或回复。
- **语音助手听写小样（P5-205b 第一步）**：Settings › Voice 开着时，只有持锁的 paddock.app 申请麦克风和语音识别权限。用系统当前的输入设备，要求 macOS 在本机识别普通话，不能本机识别就停听并提示。停顿后用现有中文朗读原样复读一句。请求朗读时立即停听，系统报念完或按 ⌥⌘S 停止后再等一秒才开麦，避免外放余音被反复听写。开关关着时不录音、不识别。小样不保存录音或听写内容，不把听写送去摘要或交给 agent。
- **语音助手对主控说话（P5-205b，取代小样复读）**：
  - 沿用 Settings › Voice 和朗读锁。只在打开时由持锁进程听写并启动大主控，关掉停止录音、识别和送话，不停大主控。用系统当前输入，拔耳机不自动静音。Agent 菜单、⌥⌘M 和 Agents 铃铛旁的小耳朵切换静音，静音时不录音、不识别，照常念回复。配置旁的空文件 `voice.muted` 让各窗口和重启后保持静音，直到用户解除。耳朵跟随音量，减弱动效时只亮不动。
  - 本机普通话识别加仓库名提示和自动标点。用户 12-12「可以，按标点和停顿改断句。」文字不再变化，句末标点等 1 秒，逗号、顿号或口头词等 2.5 秒，其余等 3 秒。已有半句时等断完再念回复，从第一次出字起最多让朗读等 15 秒。保留被朗读打断的半句，恢复识别后接着拼。听写期间复用录音引擎，断句只换识别请求和任务。朗读时保留引擎，停止向识别器送声音，念完后再等一秒才恢复。恢复后合成器意外出声时丢弃可能混入外放声音的半句。静音或关 Voice 立即释放麦克风。
  - 大主控是本机带 `voice=hub` 标签的常驻 agent，按普通 agent 显示，不进收件箱。用户 12-12 定「改成 voice/hub 单独一组吧」，新启动的大主控在左侧栏单列到 `voice` 组（P5-209 改：Voice 开着、耳朵在时收进耳朵，见下面 P5-209）。每次打开语音连接都核对 `~/.config/paddock/voice/AGENTS.md`，内容不同就更新。已在跑的大主控下次重开才会读到新规矩。没有大主控才以 `voice/hub` 启动 `canter --yolo`，用默认模型。用户 12-12 定「可以，不插话，等它说完再送」。整句原文排队，等大主控空闲。只有上一轮的开始时间不早于打开 Voice 的时刻（`turn_started >= enabled_at`），才等 paddock 念完这段回复和余音结束。读不到正文最多等约 15 秒，已排队或正在念的回复要等念完。确认回复空白或取到正文前按了 ⌥⌘S 就不等。送出前复查实例和空闲状态，用 `corral send` 送出。若刚有人操作过，等约 30 秒再试，同一批只提示一次。正文已留在输入框时提醒用户会随下一句送出，不重发。大主控的非空回复原样念一次，不做摘要。
  - 用户 12-12 定「可以，加上问题念完前听到的标记」。送出时，若这句第一次出字早于最近一次念完大主控回复（含余音），就在原文前加「（问题念完前听到的）」。若这段空闲前有一轮，但本次 Voice 没念完它（包括超时、空白、按 ⌥⌘S 跳过或开 Voice 前已空闲），一律加同一标记。其余照原文送。大主控可以理解带标记的话，但不能当成确认，要转话就重新问。
  - 大主控直接回答情况，把要转的话按仓库合在一起确认，用户确认后由它自己发给各主控。只读和只转话靠会话规矩约束。语音转写文字会进入 canter 会话及其模型服务。paddock 不判断收件人、不代用户批准。
- **大主控收进耳朵（P5-209）**（用户 12-14：「现在voice的canter还开在左侧。但是其实这个我一般不会操作他。显示在左侧显的很多余，但是又偶尔我还想看一下他。」看过样稿 `docs/设计稿/P5-209-语音大主控收进耳朵/`：「可以，都按你的来，写任务文件吧」）：
  - 这台 Mac 的侧栏画着耳朵（Voice 开着）时，大主控（`voice=hub`）不进左侧栏列表和窄条，`voice` 组不画，Agents 数不算它，上下键碰不到它。标签栏、窗格标题、⌘P 照旧有它。另一台机器的列表不变。
  - 耳朵右下角一个状态点，颜色和呼吸同卡片的状态点：干活、等你、卡住、启动中、出错时画，空闲、暂停或没在跑时不画；减弱动效时不呼吸。外面一圈侧栏底色。P5-208 的启动中变暗呼吸照旧。
  - 当前窗格是大主控时，耳朵加一圈强调色细线。
  - 悬停说明在静音提示、`Voice: …` 后面加 `Hub: <状态> · <时长>`（写法同卡片，没有时长只写状态；没在跑写 `Hub: Not running`）和 `Right-click to show the hub`。
  - 右键耳朵弹出菜单（样式同机器胶囊的菜单，点外面或 Esc 收起）：`Show Voice Hub`（前面状态点、右边状态字，点了在单独的标签页打开它，已开着就切过去；没在跑时变淡、不能点），分隔线，`Mute Microphone`／`Unmute Microphone` 加 `⌥⌘M`。单击耳朵照旧切换静音。
  - Agent 菜单在 `Mute Microphone` 和 `Stop Speaking` 之间加 `Show Voice Hub`，只在 Voice 开着时有；这台 Mac 没有大主控时变灰。命令面板跟着菜单有这一条。
  - 两处 `Show Voice Hub` 都不占当前窗格（用户 12-14「可以，改成单独标签页打开」）：大主控已在哪个窗格开着就切过去，否则新开一个标签页。看完 ⌘W 关掉这个标签页就回到原来的样子，大主控照常运行。点卡片的规则不变。
  - Voice 关着时没有耳朵，大主控回到 `voice` 组，和以前一样。
- **本机语音引擎（P5-207a、P5-207b、P5-207c、P5-208；P5-207 调研定了模型，见 `docs/调研/P5-207-语音识别和播报改用本机模型.md`）**（用户 12-12：「我反倒觉得现在苹果自家的太难用了。不单单是识别还有播报。」12-13：「推理程序单独开仓库」）：
  - 推理程序是单独仓库 paddock-voice（只在本机，它自己的主控管），装在 `~/.local/bin/paddock-voice`。paddock 只照它的 `docs/协议.md` 调用：现在是 v2，也认 v1。不读它的内部文件和参考声音，不改那个仓库。
  - 开关只有 `config.toml` 里的 `voice_engine`（程序路径，可以写 `~`），不加界面。没写或为空时，语音照 P5-205a/b 走苹果的识别和播报。改了这个键要到下次打开 Voice 或重开 paddock 才生效。
  - 进程：只有持 `voice.lock` 的 paddock 进程在 Voice 打开时起识别、播报两个子进程，起进程走终端共用的启动锁。Voice 开着期间一直复用；关 Voice、失锁、退出或某一侧故障时关掉它的 stdin，最多等 3 秒，再按 PID 结束并回收。等 3 秒是因为克隆声要说完当前这段（P5-208）。Voice 关着时不探测、不起进程。音频只在内存和管道里走。
  - 帧格式：小端 12 字节头（类型、编号、长度），载荷最多 1 MiB。识别送 16 kHz 单声道 s16le，播报收 24 kHz 单声道 s16le。请求编号每个进程从 1 递增，过期编号的文字、音频块和终态都丢掉。两边都不排队：同一进程同时只有一个请求在途。
  - 计时：启动到 `READY` 两边都是 120 秒（识别第一次要在本机编译 Core ML 模型，约 46 秒；P5-208 播报也放到 120 秒）。请求到首块、块与块之间 3 秒，`CANCEL` 到终态 5 秒。判超时前先读完管道里已经到的帧，管道空了才算超时（P5-208）。
  - 两边各自退回苹果（P5-211 起，识别只在没录声纹时退回）：起不来、`READY` 前退出、格式错、超时、进程退出、收到 `busy`，都算这一侧故障，只停用坏的那一边。到下次打开 Voice 前不再重试。播报和没录声纹的识别在 `READY` 前或故障后用苹果的。单条 `FAILED` 只算这一条失败，进程留着。
  - 播报：先起克隆声（`--speaker clone --effects off`，经本人同意的家属声音，P5-208）。克隆声在 `READY` 前失败，改起 `--speaker serena --effects on` 再试一次；Serena 也起不来再退回苹果。`READY` 之后的失败直接退回苹果，不再换 Serena。长文按自然句界分成约 480 字节的段，等上一段 `DONE` 再发下一段。最后一块真正播完才算念完，之后照旧等余音。还没出声就失败，整条交给苹果念；出声后失败，就停掉、跳过这条。⌥⌘S 发 `CANCEL` 并清空播放队列。
  - 识别：按电平判有没有人声。人声停约 0.6 秒，就把整段（0.1–30 秒）送去识别；收到文字后照 P5-205b 的断句停顿规则；接着说就整段重发，旧结果作废；快到 30 秒时把前半段定下来，另起一段。早到标记按开口时刻算。本机识别只要麦克风权限。没录声纹时，失败后有完整录音就交给苹果本机识别一次，否则提示重说。
  - 声纹（P5-207b，录入、鉴定、门槛都在 paddock-voice 做）：`READY` 载荷说明声纹是否生效。生效时：
    - P5-211：只有持锁进程在收到识别端合法的 `READY` 时才更新配置旁的空文件 `voice.voiceprint`，有声纹就建，没声纹就删。更新失败不影响本次判断，下次 `READY` 再试。配了本机引擎时，本次 `READY` 前（含启动失败）看标记在不在，收到后以本次为准。首次录入或删掉后重录，标记可能还没跟上，第一次 `READY` 前仍可能走苹果。
    - 已录声纹时不交给苹果识别，也不申请苹果语音识别权限。照常按电平听开口。启动中开口的整段丢掉，念「声纹还没就绪，这段没送。」单条识别失败丢掉，念「没听清，请再说一遍。」识别进程起不来或中途停用，同一次打开 Voice 只念一次「本机识别停了，重开 Voice 再试。」，之后每段只闪灰 0.6 秒。
    - 收到 `REJECTED`（`no_speech`、`speaker_mismatch`），丢掉这段，不送、不念、不交苹果。
    - 只有语气词（嗯、啊、呃、哦、唔）的结果也丢掉。
    - 不到 1 秒的短话，只在播报结束、重新开麦后 10 秒内收。
    - 听到人声但没送时（不是本人、窗口外短话、只有语气词），耳朵整个变灰 0.6 秒；`no_speech` 不闪。
    - `invalid_voiceprint` 按已录声纹处理，不改标记。同一次运行只念一次「声纹文件读不了，请重新录声纹。」，不再念本机识别停了。

    没录声纹时，除版本号外和 v1 一样。
  - 开口和播报后（P5-207c，只在声纹生效时）：开口前最近 0.5 秒的声音补在这一段开头，但这段不算进开口时刻和有声时长。播报结束后 0.3 秒就重新开麦（其他情况仍是 1 秒）。
  - 日志：配了 `voice_engine` 才写 `~/Library/Logs/paddock/voice.log`（目录 0700、文件 0600），只记事件、原因、毫秒数和字数，不记识别文字和声音。超过 1 MB 改名为 `voice.log.1`，只留这一份旧的。
    - 故障（P5-213，用户 12-18：「两边一起记吧」）：识别、播报两侧都记。`SERENA`、`DOWN`、`EXIT` 带 `side=asr|tts`，播报的 `DOWN` 再带 `speaker=clone|serena`；`SPEAK_…` 只有播报才有，不带 `side`。
      - `SERENA reason=…`：克隆声 `READY` 前失败，改起 Serena。
      - `DOWN stage=starting|idle|request|cancelling reason=…`：这一侧不用了，退回苹果到下次开 Voice。空闲时进程退出也算；程序起不来是 `reason=spawn`。
      - `EXIT code=…|signal=…|killed`：上面两种之后，回收到的子进程怎么结束的；`killed` 是 paddock 等了 3 秒后结束的。
      - `SPEAK_FAILED reason=… then=apple|skip`：一条播报失败，还没出声交给苹果、出声了就跳过。paddock-voice 回的原因照抄，paddock 自己的播放器出错写 `player`。
      - `SPEAK_APPLE reason=starting|busy|down`：本该本机念的一条交给了苹果：还在启动、上一条还没取消完、这一侧已经不用了。
      - 正常关掉（关 Voice、退出、失锁）不记。
    - paddock-voice 的 stderr 原样存到同目录 `voice-engine.log`（0600），每行前加时间和 `asr`/`tts`，超过 1 MB 改名为 `voice-engine.log.1`。按协议它只写状态、耗时和错误类别，不含正文和声音。
  - 耳朵（P5-208）：只在这个窗口跑着本机语音时，识别或播报还没 `READY` 就变暗、慢慢呼吸（减弱动效时只变暗），悬停第二行写 `Voice starting…`。都就绪后第二行写在用哪个声音：`Voice: clone`、`Voice: Serena (clone didn't start)`、`Voice: Apple (local voice unavailable)`；识别退回苹果时再加 `Listening: Apple (local recognition unavailable)`。
- **总览页（P5-216）**（用户 12-26：「我总觉得还有一个总览页，这个总览页要漂亮实用，这个总览页以总览的方式可以一眼看出所有agent（包括主控和主控派出去的agent现在在做什么等等。。。目标就是一眼看出来整个ADE中的所有agent的状态。」方框版装上后：「能不能做的真个总览的页面再做的优雅，美观，实用。这个是每天都要看的。一定要优雅」。现在是四版，样稿 `docs/设计稿/P5-216-总览页/day.html`，用户：「喜欢」；左边一栏后来又改过，原因是「太散了，而且一眼看不出来谁是谁派遣的」；`overview.rs` 整理数据，`window_overview.rs` 绘制和进出）：
  - 只看和跳转：不回答提问、不批准命令、不派活、不停 agent。现在的状态来自侧栏已经读到的 `corral ls`／`status`；以前的状态来自 `corral history`（ranch R61），paddock 自己不存。只在总览页开着时，在后台读主工作区 `docs/任务/` 里这些 agent 的任务文件标题，任务编号有变化才再读。
  - 进出：⌘⇧O、标题栏胶囊里 Search 和右侧栏开关之间的图标、Window 菜单 `Overview`（命令面板跟着有）。它是一个占满窗口的弹层，标题栏、侧栏、窗格、右侧栏都盖住，和别的弹层一次只开一个。Browser 的网页是原生视图，盖不住，所以总览页和别的弹层一样登记自己盖住的范围（`browser::cover`），开着时网页藏起来，关掉再回来（P5-264）。再按 ⌘⇧O、Esc、⌘W 或点右上角 `Back to panes` 关掉，键盘回到打开前的地方；那地方没了就给活动窗格。开着时终端照常在后台跑，后台新建、关掉窗格（`paddock ctl`、agent 结束）都拿不走键盘；换标签、分屏、新开 shell 这类命令先关掉总览页再照做。
  - 打开 paddock 先看总览页（P5-262，用户 12-30：“我关掉paddock之后，就是那个窗口关闭按钮，然后再次打开paddock，就直接进入pane了。你觉得现在这种好还是关闭再打开之后默认是预览页好？”，看过规则表：“可以，⌘Q 重新启动也算进去”）：
    - 关窗后点程序坞图标或再打开一次 paddock，以及不带 `--attach`、`-- 程序` 的启动，都先进总览页；Esc 等照旧关掉，键盘回到原来的地方，刚启动的给活动窗格。
    - 关窗时有弹层开着就还是那个弹层。菜单栏面板的跳转、New Agent、⌘Q 的确认、在 Settings 里关掉图标让窗口回来的，都不进总览页；最小化、⌘H、切到别的应用再回来也不变。不看离开了多久，没有设置项。
    - 后面活动窗格的新回复一直算未读：总览页一打开就算盖住，不等画出来。
    - 刚启动、本机 `corral ls` 还没答过一次时，那句话和下面的小字空着，不写 `All quiet.`；读不出来照旧写。菜单栏面板不变。登录 shell 的 PATH 还没取到时先不读本机的历史，取到再读。
  - 标题栏胶囊总宽 270 不变：多出的一段 31 从 Search 里让（208 改 177），标签的地方不受影响。
  - 状态归成六种：等你、出错（这两种算 `need you`），很久没输出、在干活和启动中（算 `working`），有新回复、空闲（算 `idle`，暂停和状态不明也算空闲，文字照实写）。已退出的不列；语音大主控收在耳朵里时不列。总览页盖着窗格，这时活动窗格的 agent 来了新回复不算看过。
  - 最上面一句话：几个等你、几个在干活，数字用状态的颜色，十二以内写英文单词。只有出错的写 `… stopped with an error.`；都没有写 `All quiet.`；corral 读不出来又没有等你和在干活的，写 `Can’t read the agents.`。下面一行小字：有人在等时写最久的等了多久、几个闲着；没人等写 `No one is waiting for you.`；全闲着写一共几个、谁最后停下。
  - 谁派了谁（`overview::owner`）：`started_by` 的名字现在是主控就归它，不看 instance，不看仓库；否则归同一主仓库的主控，再退到同名组（P5-80）的主控；都没有就只写仓库名。主控自己总是一组的头。一个仓库有几个主控时各成一组，名字后面加主控的短名。
  - 等你的：一两个时各一张卡片，三个以上每个一行，没有就不画；最多占窗口高度的 42%，再多在里面滚动。等得久的在前。提问列题目和选项，批准列命令，都没有写 `Waiting for input`；卡片上题目最多 3 行，命令最多 3 行、多出来的写 `+38 lines`，全文去窗格里看，`Open pane` 总露在外面（用户 12-26 碰到长命令占了半页）；`truncated` 时标 `Incomplete`。远程机器上在等的也列，名字后面写机器。corral 读不出来时在这里多一项，不算进数字。
  - 每个 agent 一行：仓库按名字排，位置不因状态变；派出去的缩进排在主控下面，刚开的在上，分出来的线才不交叉。远程机器排在最后，写 `On <机器名>`。右端写状态和持续时间；闲着的把名字颜色和头像画柔一点。
    - 一组（主控和它派出去的、没有主控的仓库、一台远程机器）一块淡底色，横跨整行，圆角，不描边，用强调色。同组的行挨近，组和组之间留空。
    - 头像就是侧栏那一套（`sidebar::face`、`crown_disc`，两边共用，侧栏样子不变），按边长缩小：主控 30 点戴皇冠，其余 22 点。不画状态点，状态看右边。（P5-247 改：没在跑的变灰，见文末 P5-247。）
    - 主控的头像底下有一条线，圆角拐到它派出去的每一个的头像；没有主控的和远程机器没有。
    - 派出去的先写 agent 自己的名字（去掉仓库前缀），任务编号和标题跟在后面，用淡一些的字；找不到任务文件就不写标题。标题去掉反引号和末尾重复的编号（用户 12-26：“我看不到agent的名字”，两个 agent 做同一件活时分不清）。
    - 主控只写仓库名，不写会话标题：标题是会话刚开始时起的，之后不跟着变，会误导（用户 12-26 看到 ranch 那行还写着早做完的事，同意去掉）。
    - 说明只写它在做什么或最后说了什么，种类看头像；只有没有图标的种类在说明前写 `<种类> · `。
  - 疏密（`ROOMS` 三档）：主控那行在第一档有两行说明时才留两行的高度，用工具、等你、出错都只占一行，回复按字数估。放不下时先收紧行距，再把字缩回来，最后才滚动。样稿按 1440 × 880 画，窗口更大时整页一起放大，倍数取 `min(宽/1440, 高/880)`，在 1 到 1.15 之间（起初最大 1.4，用户 12-26 装上看过：“字有点大”，同意改成 1.15），再乘界面字号；窗口按钮那一行不放大。
  - 时间线：最近六小时，最右是现在，每个整点一条淡竖线。粗段是 `starting`、`working`、`exiting`，`blocked` 是琥珀色，`idle`、`unknown` 只有细线；停在段上显示起止时间。前后两段状态相同、中间停了不到 5 分钟的连成一段，起止时间按连起来的写；不跨两次运行，不和现在这一段相连，已经结束的任务同样。
    - 现在这一段以 `status` 为准：从 `state_started` 起（没有就用历史最后一段的 `start`），历史里比它晚的部分不画。出错和很久没输出的颜色只用在这一段，以前的不标。暂停的从 `paused_at` 起只有细线。
    - 派出去的从主控线上它启动的时刻分出来。六小时内已经结束、带 `task` 标签的分出再并回，下面标任务编号，同一主控下这个编号不止一个 agent（在跑的也算）时改标 agent 的名字，重叠的往下错开。它归谁和在跑的一样，只是不退到同名组：目录已经删掉、主控不在的不画。它的主仓库从目录里的 `.git` 读出，不另跑 Git。远程机器没有主控线，不画已经结束的。
    - 同名重开过的画在同一行上，没在跑的那段断开。
    - `corral history --since <24 小时前>`（P5-242 起要 24 小时，时间线只用最近六小时）：打开时读一次，开着时一分钟一次，有 agent 不见了（或换了 instance）马上补读，关着不读；在后台读。时间按返回的 `now` 对齐。旧版 corral 报 `usage`，这次打开期间不再问那台。读不到时只画启动到现在的细线和现在这一段。
  - 键盘和鼠标：上下键选一行（两头相接），回车打开窗格，⌘回车打开任务文件，没有就不动。鼠标停上去和键盘选中是同一个选中，一次只亮一行，露出 `Open pane`、`Task file`。
  - 主控在忙什么取 `title`，去掉开头的状态符号；空的、只是程序名或目录名（含 pi 默认的 `π - <目录>`）不显示。
  - `questions`、`command`、`started_by` 的形状不认识时当作没有，不让 agent 变成出错。
  - 动效（`overview_motion.rs`，用户 12-26 看过样稿 `day.html` 的 Motion New：“这个酷”；时长、缓动、亮度照样稿）：整页一个时钟、一套节拍，跟着屏幕的刷新走，只在开着时有（帧数见下）；系统“减弱动态效果”打开时都不动，直接是最后的样子。
    - 帧数（P5-206 返工 1，用户 12-26 看过 30 帧：“感觉是有点卡顿”，60 帧、闲着 30 帧：“可以”）：有动得快的就 60 帧，包括打开的动画、有 agent 在干活、状态刚变亮的那一下、晚到的历史淡入、光波除 `Listening`、`Muted`、`Starting` 停稳以外的时候；只剩慢慢呼吸和落光时 30 帧。每隔固定几次屏幕刷新画一次（120 Hz 隔成每 2 次、每 4 次，60 Hz 每次、每 2 次），所以间隔均匀；除不尽时取接近的整数，宁可多画一点。语音换了状态，30 帧时也按 60 帧的时刻画出来。动画和音量历史按时间算，和帧数无关。
    - 总览页完全盖住窗口后，下面的标题栏、左侧栏和窗格只占位置，不画：它们各自的小动画会让整个窗口多画几遍。关掉时同一帧就画回来；还没排过版的窗格照样先画一次，好让终端启动。右侧栏照画，它有几个列表的滚动位置不画就会丢。
    - （P5-252 改：干活的圆点换成小马，不再荡开圈，见文末 P5-252。）在干活的：一道带拖尾的光走到最右的圆点，圆点荡开一圈，歇一下再来，和这一段干了多久无关。派出去的从主控线上顺着分叉下来；没有分叉的走最近 380 点，线短就从线头开始，至少 24 点。左边从主控头像到它头像的线上也有一道，和右边的同时出发、同时走完。各行周期和起点错开。光近白。
    - 等你的、出错的卡片底色慢慢明暗，等你的圆点光晕呼吸。闲着的空心圆点很慢地呼吸；“现在”那条竖线上七秒落下一道光。
    - 打开时时间线从过去画到现在，圆点随后落下，字从上到下浮现，左边的头像和连线跟着字，只放一次。先等本机的历史，最多 0.25 秒；更晚到的历史淡入，不重放。
    - 状态变了：那一行亮一下，圆点荡开一圈新颜色；最上面那句话只有变的半句浮上来。第一次出现的 agent、一台机器第一次读到、历史读到、`unknown`、时间在走都不算变。
  - 语音光波（P5-206，用户 12-26：“语音的动画放到总览的最上面，也就是左上角那段字的右边”，看过样稿：“可以”。样稿 `docs/设计稿/P5-206-语音全屏波形/overview-voice.html`，原来想的桌面光团不做了。`voice_wave.rs` 定状态、音量历史和线条，`window_overview.rs` 绘制，信号从 `voice_ui::signals` 来）：
    - 只读语音的状态和音量，不改识别、送话、播报、静音和小耳朵；不接鼠标。Voice 关着，或语音由别的 paddock 进程在跑（没拿到 `voice.lock`）时什么都不画，总览页和没有它时一样。总览页关着时不画，也不记音量。
    - 位置：起点在那句话和下面小字两者的右端再往右 34 点，到状态那一列为止；那一列写一个词，和各行的状态左对齐。剩下不到 180 点只留词，词也放不下就都不画。跟着整页的倍数缩放，不挪动别的东西。
    - 状态，同时有几个取第一个：
      1. `Speaking`：扬声器真的在出声，大主控的话、别的主控的回复和提示语都算。橙到玫红，宽而慢。
      2. `Hearing you`：识别那边已经认定开口、这一段还没断完（本机识别是这一段有了开口时刻，苹果识别是出了第一个字），不另看音量。青色，细而快。
      3. `Thinking`：话交给了送话那边，到大主控的回复开始出声为止。紫色，几股线编在一起。大主控停下却没有要念的、在等批准、出错、暂停、没了，或这句话没送出去，就结束；很久没输出时不显示。送出后大主控一直没动静、回复正文一直读不到，都最多等 15 秒。
      4. `Muted`：灰色直线，不动。
      5. `Starting`：本机识别或播报还没 `READY`，平时那条线再暗一点。
      6. 刚念完，词还是 `Listening`：约 3 秒，亮一点、张开一点。
      7. `Listening`：很淡的线慢慢呼吸，偶尔有一点光走过。
    - 音量：麦克风用耳朵那个电平。克隆声和 Serena 按播放器放到哪儿取那一小段的音量，减去输出延迟，中间断过也对得上。苹果朗读拿不到音量，用样稿那种固定的起伏，开始和停下跟着真的朗读。每次重画时直接读。
    - 画法：只有描线、半透明填色和两色渐变；多于两个颜色的地方分段，相邻两段共用同一条边。状态之间颜色、幅度平滑过渡。颜色用样稿的。
    - 用总览页那一套节拍，不另开；动得快时 60 帧，安静时 30 帧。没有 agent 时也照样动；静音那条直线停稳后不重画。“减弱动态效果”打开时线不动，只跟着声音变亮暗，没有声音、状态没变时不重画。
- **总览页固定用深夜蓝，不跟主题变（P5-257，改 P5-216、P5-242、P5-256 的颜色）**（用户 12-30：“能不能这个总览页面就只使用一个背景色。这个背景色能够很好的和上面的动画配色。而不是这个总览页的背景色随着主题的变化而变化。”看过当时的 Memphis、墨绿、深夜蓝三版对比图：“用深夜蓝那版”）：
  - 整页一套颜色（`Theme::overview`）：Tide 的，只把 `agents_bg` 换成 `#0c1324`。选哪个主题、深色浅色、`[colors]` 写了什么都一样。
  - 整页一起固定，不只是底：文字、状态色、时间线、行的底和光、头像、等你的卡片、语音光波、额度和它的悬停小卡、那幅画。混着用，浅色主题的深字会落在深底上。以后往总览页加东西，颜色用 `overview_fg`，不用 `fg`。
  - 所以页上没有浅色的画法。和侧栏、菜单栏面板共用的函数照旧两种都有。
  - 侧栏还跟主题，同一种 agent 在两处颜色会略有不同：Memphis 的侧栏里 Claude 是红的，总览页是橙的。
- **没有 agent 时的那幅画，加上马群、天色、水塘和极光（P5-256）**（用户 12-29：“我觉得这个没有agents的总览页面的动画是不是可以再丰富一点再艺术一些？”看过样稿：“不要天空那个飞马”，其余“可以”。样稿 `docs/设计稿/P5-256-总览空页面更丰富/empty.html` 的“新样稿”，画法、颜色、快慢都照它；`overview_picture.rs` 画地面和水塘，`overview_picture/herd.rs` 管马，`overview_picture/sky.rs` 画天上的和萤火）：
  - 什么时候有、淡入淡出、白天和夜里的分界、打开的动画、星轨、流星、云、不接鼠标，都照下面的 P5-242。
  - 马是谁：最近 24 小时干过活的一次运行是一匹，和夜里的亮星用同一份数据、同一套规则，最多 7 匹，多了留干得最久的。颜色是那一种 agent 在总览页的颜色（P5-257），按 0.4 混进画的线条颜色。没有人干过活，或者历史读不到，留一匹，用线条的颜色。
  - 每匹马有自己的号和在围栏里的位置，它在哪只由时间和这两样决定，和一共几匹无关。所以历史晚到、多一匹少一匹时，来去的用 1.6 秒淡入淡出，别的马不动。画刚打开、马还没露出来时读到的，直接算一开始就有。
  - 白天马群一轮约 66 秒，打开后第 6.5 秒第一次出发：吃草、抬头、甩尾 → 从右边跳出围栏 → 近处从右跑到左 → 远山脊上从左跑到右 → 从右边跳回来站定。上一段没跑出页面，下一段不开始；特别宽扁的窗口里一轮因此会长一些。
  - 前后遮挡：地面、线、水和围栏按远近画，画到马那么远时画马，所以远处的被马挡住，近处的挡住马。山脊上的马到了太阳正前面是深色剪影。跑过的地方草跟着晃，蹄子带起草屑。
  - 马身上的刻线朝太阳的一边亮、越往上越粗，两端由轮廓算出来。肩高不到 30 点的马不刻线。
  - 天色早晚从紫、玫红到橙，中午是淡青；太阳四周有刻线的光芒，长短慢慢变；约半分钟飞过一队鸟；离光远的地面偏冷色。
  - 水塘白天夜里都有。它那一块地是平的，水面的线断断续续地闪，正对太阳（夜里是星轨的中心）的那一道最亮。
  - 夜里马都在围栏里站着打盹，不出去。极光在星轨后面，山在极光前面；草丛里有萤火，飘到底部那行字之前就灭了。
  - “减弱动态效果”打开时，白天的马都在围栏里，没有鸟，其他照 P5-242。
  - 快慢：用户 12-29：“没必要太在乎耗费”，不为省时间减样稿里的效果，60 帧跑顺就行。2050 × 1280（2 倍屏）一帧比不画多花：白天马群在近处跑时约 7.2 毫秒，夜里安静 10 小时约 8.3 毫秒（M4 Max，release）。
  - `shot` 的 `--quiet`、`--hour`、`--at` 照旧；`--at` 停住的那一刻，马、鸟和流星照走到那时的样子画。`--quiet 25` 是没有人干过活、只有一匹马的样子。
- **没有 agent 时，总览页画一幅会动的画（P5-242）**（用户 12-27 发来空的总览页截图：“在没有任何agent工作的情况下，这个太空荡了。能不能单独设计下这个空页面，要体现高级的艺术感这种。”看过样稿：“白天围场、夜里星轨，写任务文件吧”。样稿 `docs/设计稿/P5-242-总览空页面/empty.html` 的定稿，线条、快慢、打开的动画都照它；`overview_picture.rs` 算和画，`window_overview.rs` 定什么时候有、`overview.rs` 从历史里取星星）：
  - 什么时候有：本机和连着的机器都没有要列的 agent，“等你的”也是空的，而且本机的 `corral ls` 已经读成过一次、现在读得出来。收在小耳朵里的大主控不算。agent 都在、只是闲着时照旧是列表；读不出来、有图等着看时也照旧。
  - 开着时来了 agent，画用 0.5 秒淡出，平常的列表同时淡入；最后一个没了，画从打开的动画开始。关掉就没了，下次从头来。
  - 画铺满整页，在那句话、光波、`Back to panes` 和额度的下面，不接鼠标；左上角的字和底部那一行附近的线变淡。左下角的提示换成 `⇧⌘N New agent`、`⌘N New shell`，只是写出来，快捷键本来就有。
  - 本机时间 5:36 到 18:36 是围场：线刻的远山草地，中间一圈围栏开着一扇门，里面有马（P5-256）。太阳从左边山后升、右边山后落，早晚偏橙，草地的光跟着太阳；一直有风，云从太阳前面飘过。不取位置，不算真的日出日落。
  - 其余时间是星轨：同一片围场压低，上面的星星绕着一点慢慢转，各拖一条弧，偶尔一颗流星。开着时跨过这两个时刻，重放一次打开的动画。
    - 弧长是从最后一个 agent 停下干活到现在，每小时 15 度，最长 10 小时 150 度，刚停下是一小点。本机、远程都算，干得短的和 `role=test` 的也算，收在小耳朵里的大主控不算。24 小时里没人干过活就画到最长，历史读不到就是一小点。
    - 亮星是最近 24 小时干过活的 agent，一次运行一颗，颜色是那一种 agent 在总览页的颜色，有一道光沿着弧跑到星上。`working` 加起来不到 1 分钟的、`role=test` 的、收在小耳朵里的大主控不画；多于 12 颗留干得最久的。干得越久越亮越粗，4 小时封顶。
    - 位置由运行的 `instance` 算出来，每次打开从同一处开始，都在山上面、互相不叠、不压着字，之后跟着整片天转。背景的星星固定一套。
  - 数据还是那条 `corral history`，改成一次要 24 小时；多读到的只给这幅画用，时间线照旧只看最近六小时。paddock 不另存东西。历史晚到时，弧和亮星用 1.6 秒长出来，不重放打开的动画。
  - 颜色从总览页那一套取（P5-257），早晚的橙、夜里的淡蓝淡黄写死。大小跟着窗口算，不拉伸；地形和背景星按窗口大小算一次留着，变了再算。
  - 用总览页那一个时钟和那套节拍，有画时 60 帧。“减弱动态效果”打开时直接是画好的样子，没有流星和鸟，马都在围栏里，约 30 秒重画一次，只跟着时间变。
  - 画法：路径在 GPUI 里一批画一遍，同色同亮度的线合成一条，被近处山挡住的部分不画。一帧多久见 P5-256。
  - `shot` 用 `--quiet <小时>` 画空页面（历史是编的），`--hour` 指定钟点，`--at` 停在动画的第几秒。
- **图标换成 Lucide 加淡底（P5-219）**（用户 12-26：“你看一下我箭头指向的这个图标（不限于这三个），感觉很简陋啊”“有没有现成的非常好的图标库啊”；看过几家在 paddock 里的样子后：“可以，就用Lucide加淡底，新建P5-219吧”。样稿和总表在 `docs/设计稿/P5-219-图标换成Lucide/`）：
  - 从哪来：Lucide（`lucide-static` 1.96.0，ISC），只放用到的，在 `app/assets/icons/`，声明全文、来源和改动写在那里的 `README.md`、`LICENSE-lucide`。Cairn 和三条滑杆是照它的画法自己画的。同一个意思只有一份图形，都由 `footer_icon.rs` 的 `Icon` 取用；别处不再自己画图标，也不拿 `×`、`✓`、`±` 这类字当图标。前面各条里写的旧图形（Stop 的方块、本机和远程机器、Split 里的 `+` 等）以这里为准。
  - 画法：24 格里线宽 1.75，线头和转角都是圆的。封闭的部分填同一个颜色、17% 不透明；左右侧栏填那一列，窗格标题上的左右、上下分屏填新开的那一半；没有封闭部分的不填（标题栏的 Split 就是）。线和淡底永远同色，一起变。沙箱的锁例外：用自己的填色，开着的锁不填，好和锁上的区分。加了星的 workspace 是实心星。
  - 大小：标准 16 点（原来 14），小的按同样比例放大，右侧栏标签 14；按钮、标题栏和各行的高度不变。小于 14 点的，线保持 14 点时那么粗，和旁边一样重。
  - 动效：P5-26、P5-27、P5-33 的时长、幅度、缓动不变，移动的是 SVG 里的那几个部件（按元素顺序认）。分屏的中线不动，两半向外分开；左右侧栏的那一列淡底跟着线伸缩。
  - 不在这一套里的：agent 种类图标、头像、皇冠、宠物、应用图标、马镫，和表示状态的小记号（看板的圆环、转圈、状态点、空位的虚线圆）。选左右上下分屏的小方框是示意图，也不算。
  - 以后加图标：从同一版 Lucide 取，线宽改 1.75，封闭部分加淡底，放进 `app/assets/icons/` 并补 `README.md`，再在 `Icon` 里加一项；Lucide 没有的才照它的画法自己画。
- **出错停下的 agent 一直标红（P5-218，用户 12-26）**
  - 本机和远程都用现有的 `corral status`。空闲且有非空的 `failure`（ranch R63）或 `last_event` 是 `StopFailure` 才算出错停下。侧栏、标签、铃铛、收件箱和总览按红色 Error 提醒，做这件活的 agent 在看板上标 Needs you。看过仍提醒，暂停时显示 Paused，恢复后以当前状态为准。新输入、重新开工或关闭后解除。
  - 限额、权限、网络、服务端、请求错误分别写一句英文，原因不明写 `Stopped with an error`。收件箱横幅和总览的提醒再显示原文，截短的加 `…`。原文只给本机界面用，不进日志、诊断、语音或 ctl。
  - 出错停下仍能在收件箱按回车回复，发出即显示 Working。读不到状态或协议不兼容时照旧不能回。保留最后一句，出错停下本身不算新回复、不播报、不凭旧 DONE 送审。Loop 照空闲算，大主控仍能收语音。
- **菜单栏图标和面板（P5-217）**（用户 12-26：“paddock是否可以加一个menubar上显示的，点击paddock图标之后可以弹出面板，这个面板也是一个总览”，看过样稿：“样稿可以，按你的推荐来，提交吧”。样稿 `docs/设计稿/P5-217-菜单栏面板/menubar.html`。`menubar.rs` 定图标写什么、面板列什么、弹在哪；`menubar_item.rs` 管 AppKit 图标和面板窗口；`menubar_view.rs` 绘制；`window_menubar.rs` 给数据、跳转）：
  - 不回答、不批准、不派活。不发通知、不出声；完全退出 paddock 后图标跟着没有。
  - 关主窗口（P5-220，用户 12-26 同意）：菜单栏图标在时，先退出全屏、存一次布局，只收起主窗口，不问。退出全屏没成功就当没收起，仍能再次关窗。图标关了、测试运行没建或创建失败时照旧退出（P5-66）。Settings、About 不跟着收。收起期间窗格、弹层、shell、远程连接都留着，Voice 继续听和念，图标和面板照常更新。像没显示的机器一样（P5-90），活动窗格的新回复不算看过。
  - 点程序坞图标、再打开 paddock、从面板跳转或用 New Agent 等需要主窗口的程序命令，原窗口带着最新画面和原来的键盘焦点回来，再照常处理跳转或命令；前两种先显示总览页（P5-262）。收起时在 Settings 里关掉图标也马上回来。窗口回来后，程序坞和 Finder 的重开事件交还系统，最小化、Settings 或 About 开着时都照原来的规矩。`paddock ctl` 照常用，不唤起窗口。
  - ⌘Q 和菜单、面板的 `Quit paddock` 都退出。收起时有程序在 shell 里跑，先让窗口回来再问，Cancel 后留在外面；不用问就直接退出。程序坞的退出照旧。
  - 图标：马镫剪影，模板图，跟着菜单栏深浅变。旁边琥珀色的数字是等你和出错的个数，本机和远程都算，和总览页数的是同一批（`overview::needs_you`），超过九个写 `9+`，没有就只有图标。在干活、新回复不影响图标。读不到本机 corral 时变淡、不写数字，远程有人在等也不写。
  - 数据跟着侧栏的刷新走（`follow_sidebar`），不看主窗口画没画，不另加轮询，不读 `corral history`。面板没开时只算那个数字；开着时整理面板，任务标题和总览页一样，编号有变化才再读任务文件。
  - 面板从上到下：总览页那句话；等你的；新回复；在干活的；底下是闲着的个数、次要颜色的 `Quit paddock`（只可点，上下键选不到）和 `Open Overview`。全部由 `overview::Page` 整理，不另算。那句话下面的小字用 `Sentence::brief`，即总览页那行去掉面板上别处已有的（谁等了多久、几个闲着）。
    - 在干活的最多六行，等你的有三个以上（读不到 corral 的那一项也算）时最多三行，多出来的占最后一行，写 `N more in the Overview`。
    - 主控写仓库名和它在用什么工具，有新回复的把回复写在名字下面，不写会话标题；带任务的写编号和标题，同一编号有两个 agent 在跑时把编号换成 agent 的名字（总览页那句话和等你的卡片也这样）；都不是的写 `<名字> in <仓库>`。远程的写 `<名字> on <机器>`。
    - 读不到 corral 那一项不能点。
  - 面板窗口是 GPUI 的 `WindowKind::PopUp`（不激活应用的 `NSPanel`），能拿键盘，不让 paddock 到前台，paddock 隐藏时也显示。颜色用当前主题，不变淡。宽 364，随界面字号放大；高度跟着内容，顶边不动，放不下时中间的列表滚动。
  - 位置：图标正下方，离菜单栏 6 点，离屏幕左右至少 10 点。AppKit 只给图标一个位置，所以按在哪块屏幕的菜单栏上就在哪块弹出，图标位置不在那块时以鼠标为准。
  - 收起：再点图标、Esc、键盘去了别处、在别的程序里按下鼠标。按图标时面板可能先因失焦关掉，所以失焦后 0.4 秒内的点击只当收起。
  - 跳转：点一行或上下键选中后回车，面板收起，paddock 到前台（隐藏、最小化时也出来），和收件箱的 `Open pane` 走同一段代码；主窗口开着别的弹层时先关掉。`Open Overview` 打开总览页，已经开着就不动。
  - 开关：Settings › General › Interface 的 `Menu bar icon`，存为 `menu_bar_icon`，默认开，立即生效；关着时不建图标，也不算那个数字。设了 `PADDOCK_NO_ACTIVATE` 的测试运行一律不建。
- **看图验收（P5-221）**（用户 12-26：“这个很有用啊”，点过样稿：“可以，新建P5-221，写任务文件吧”。样稿 `docs/设计稿/P5-221-看图验收/look.html`。`look.rs` 管约定、读写、两句话和送话的规则；`look_view.rs` 是看图的窗口；`window_look.rs` 定时去看、送话、开窗）：
  - 界面的活，主控审完把改前、改后的图放好，用户在 paddock 里看，点“可以”或圈出来写一句，paddock 送给这个仓库的主控。paddock 不合并、不推送、不改任务文件。
  - 放在 `<git-common-dir>/paddock/look/<编号>/`：各 worktree 共用，git 不会提交。`look.json` 最后写，先写临时文件再改名：
    - `id`（和目录名一样）、`round`（从 1 起，改完再看就加一）、`title`、`line`（“等你的”里那句，第二轮起写 `Changed as you asked. Look again?`；没写时 paddock 补一句）、`pictures`（每张 `name`、`after`、可以没有的 `before`、说明 `what`）。
    - 图是 PNG，文件名只能是这个目录里的名字；带路径的、链接指到目录外的不读。一张图最大 30 MB，每边最多 8192 像素，总共最多 4000 万像素。
    - `look.json` 读不懂，图缺了、太大或打不开，这件活照样显示，窗口里写明哪里不对。`look.json` 读不懂时没有轮次，不能回答，请主控重写。
  - 用户答了，paddock 先写 `back-<轮次>-<图序号>.png`（画上圈和编号，图序号从 1 起，只有圈过的图才有），再写 `answer.json`：`round`、`answer`（`good`／`back`）、`at`（秒）、`notes`（每条 `picture` 图名、`ring` 圈的 `x`、`y`、`w`、`h` 占图宽高的比例、`text`；没圈直接写的那条前两样是 `null`）。`answer.json` 的 `round` 和 `look.json` 一样就是答过了。写之前再读一遍 `look.json`，和窗口里的不一样就不写，请用户重新打开：没看过的图不能算同意。
  - 每 3 秒在后台看一遍左侧栏里有 agent 的本机仓库（加上还有话没送到的），只读 `look.json` 和 `answer.json`，图在打开窗口时才读。远程机器不做。
  - 显示：总览页和菜单栏面板“等你的”里各一行，菜单栏的数字、那句话里的个数都算它，三处用同一份数据（`overview::page_with`）；看板上这件活标 Needs you，多一个 `Look`。不进收件箱和铃铛。
  - 窗口：左 Before 右 After，一样大；没有 `before` 时只有 After，画得更大。在 After 上拖一个圈，或点一下给默认大小的圈，写字的框跟着出来；不圈也能写。`Send back` 要写了字，`Looks good` 要什么都没圈没写。第二轮起上面一行 `You asked` 是上次的意见，圈过的地方画成打勾的圈。放大：点 Before，或点两张图右上的放大图标（After 上点一下是画圈，所以要图标）；放大后再点图还原，放大的 After 上照样能拖圈。
  - Esc、×、点外面关掉，仍算没看过；没送出的圈和字留在内存里，再打开还在，换了一轮或重开 paddock 就没有了。
  - 送话：用 Loop 的送法（`kanban_loop::deliver`，不加 `--force`），只送给这个仓库唯一的主控。
    - 送回：`<编号> 看过图，要改（第 <轮次> 轮）：1. <图名>：<写的字>；2. …。圈好的图在 <目录>。— paddock look`。编号和图上的一样；圈了没写字的写 `（只画了圈）`；没圈直接写的不带图名；一个圈都没有时不写“圈好的图在”那句。
    - 同意：`<编号> 看过图，可以：照你的规矩合并、收尾。— paddock look`。
    - 答完，窗口等到送到才关；一下就送到的，看着和点完就关一样。没能马上送到的（P5-249，用户 12-29 点了 `Looks good` 后：“我点击了looks good，但是明显你没收到消息”）：原来放按钮的地方换成 `Saved. Your controller gets it as soon as it's free.`，写过的字只能看，送到了自己关。先关掉也照样送，看板这件活的卡片写 `Answer waiting for the controller`，送到就没了。用户已经答完，所以不算“等你的”。
    - 主控正忙或用户正在它窗格里打字：30 秒后再送。没有主控、有好几个主控：在“等你的”里写明，有了唯一的主控就自己送，也可以点开 Retry。别的失败只等 Retry。
    - 还没送到的记在 `$XDG_STATE_HOME/paddock/look-sends.json`，重开后接着送。送到一半 paddock 退出了，说不准送没送到，不自己重送，写明后等 Retry。图又换了一轮、目录删了，就不再送。
  - 截图的办法（只给开发用）：`app/examples/shot.rs` 用 GPUI `test-support` 的 `HeadlessAppContext` 把窗口画成 PNG，不开窗口，数据全是编的，自带临时的主目录、仓库和假 `corral`。用法见 `shot --help`。给一个图目录（`--look`）时，等它被找到才画，等不到就报错。
    - 交图前用 `--do` 走一遍主要操作（P5-226）。先打开 `--layer`，再按顺序在当前最前面的窗口里模拟点击、双击、拖动、移动、滚动、按键、输入文字或等待，每步存图，最后一张也存到 `--out`。跑完列出交给假 `corral` 的非只读命令。碰到要打开外部程序等做不了的步骤，报出步骤和原因，之前的图留着。
    - 系统侧栏的毛玻璃画成不透明。窗口左上角的三个按钮、Dock、全屏、中文输入法的选字、网页、动画顺不顺、声音都试不到，留给用户体验。
- **额度（P5-224）**（用户 12-26 看过样稿 `docs/设计稿/P5-224-额度显示/quota.html` 后同意，点名加上 agy 和 canter 用的 DeepSeek。`quota.rs` 读两条命令、定显示什么；`window_quota.rs` 定什么时候读、画总览页那一行；`quota_view.rs` 是两处共用的颜色和悬停小卡；`menubar_view.rs` 画面板那一节）：
  - 只看：点了没有反应，上下键选不到；不提醒、不出声、不拦派活。菜单栏图标旁的数字不算额度。只查本机，只调用 `corral quota`（ranch R68）和 `canter balance --json`（canter P2-341，一定带 `--json`），不读登录凭证，不读各家的配置和会话文件。
  - 在哪里：总览页右下角，和按键提示同一行，一家一格；菜单栏面板最下面一节 `Limits`，一家一行，不跟着上面的列表滚动。顺序固定：Claude、Codex、agy、DeepSeek。
  - 显示哪个数：一家有好几个窗时显示用得最多的；一样多时显示先重置的，没给重置时间的排在后面。用完的按模型组算（没有组的整家算一组）：同一组有几个窗用完，写最晚重置的那个，因为都重置了才能用，有一个没给时间就不写；几组都用完，写最早能用的那组（用户 12-26 同意）。写整数，没到 100 的最多写 99。悬停列出这家全部的窗和多久以前读的，agy 的窗前面写模型组名。DeepSeek 悬停列充值的（`Topped up`）和赠送的（`Granted`，是零就不列）。
  - 几点重置：今天的写几点，以后的写星期几，悬停里写星期几加几点。没给 `resets_at` 就不写。
  - 颜色和字：平时绿灰色的细线；80% 起琥珀色；100% 红色，写 `Used up` 和 `back 15:40`，总览页那句话下面补 `Claude is used up until 15:40.`，没给时间就写 `Claude is used up.`。agy 只有一组用完时写明是哪一组：`agy Gemini` `Used up`，那句话下面写 `agy’s Gemini models are used up until 15:40.`；几组都用完才说整个 agy（用户 12-26 同意）。DeepSeek 写 `¥86.20 left`，低于 ¥20（美元 $3）琥珀色，`available` 为 false 红色写 `Used up`；有人民币就显示人民币，悬停列全。
  - 旧：读数超过 1 小时变淡，写 `3h ago`。快用完、用完的仍是琥珀色、红色；用完而且知道几点恢复的仍写几点恢复，因为用完以后没有新回复，数总会变旧，而重置前它不会变少。
  - 不知道写 `Not known yet`，不写 0：`no_data`、`failed`，或者窗都没有数。过了重置时间（没给重置时间的，过了一整个窗的长度）的数不再算数，和 corral 的规则一样，两次读数之间也照这个算。
  - 不显示那一格：`not_installed`；没有这条命令（找不到程序，旧版 corral 报 `usage`，canter 的输出不是 JSON）；canter 回 `notConfigured`、`serverTooOld`。一家都没有时整行、整节不出现。
  - 这次没读到、以前读到过：留着上次的数和时间，照上面变旧。没读到过的写 `Not known yet`，悬停写原因（canter 的 `message`）。
  - 什么时候读：两处共用一份读数，在后台读。平时 5 分钟一次；总览页或面板开着时 `corral quota` 1 分钟一次，打开时离上次超过 1 分钟就马上读；`canter balance --json` 任何时候都不比 5 分钟更密。间隔从上一次开始时算，电脑睡着的时间也算；上一次没回来不发下一次。时限：corral 15 秒，canter 25 秒。从桌面启动时先等登录 shell 的 PATH。
  - 总览页窗口窄、放不下时：先省掉几点重置，再收紧格子，还放不下就从最后一家起不画；不折行，不碰按键提示。
  - 面板的悬停小卡画在面板里、那一行上方，放不下时往下让：面板是单独一个窗口，画不到外面去，样稿里它在面板左边。
- **左侧栏重新设计：去掉卡片框，仓库名当标题，没开 agent 的仓库排最后（P5-227，改 P5-18／P5-32／P5-51／P5-89／P5-91／P5-128／P5-134／P5-164／P5-201／P5-202 的画法和出行）**（用户：“能否从ui以及ux上，把paddock的左侧sidebar重新设计一下。要更加优雅，美观。现在的功能我是认可的”，圈出夹在标题和 `ranch` 中间的 `cairn`：“箭头指向的我理解不应该在在这个workspace的最下面吗？”，看过三个方向：“选甲，都按你的建议来，写任务文件吧”。样稿 `docs/设计稿/P5-227-左侧栏重新设计/sidebar.html` 的甲。`agents.rs` 的 `rows` 定一组怎么出行；`card.rs` 出行；`sidebar.rs`、`sidebar_workspaces.rs` 画）：
  - 一组怎么出行：只有一个 agent（`Alone`），不画小标题，这一行就代表仓库；恰好一个主控、还有别人（`Led`），不画小标题，主控那一行代表仓库，其余缩进挂在下面；没有主控或不止一个主控（`Headed`），照旧画小标题，各行用自己的名字、不缩进。不属于任何仓库、名字也没有前缀的，照 `Headed`。先后照旧：组按名字，组里主控在前、等你的在前。
  - 代表仓库的一行：标题是仓库名（13.5 半粗），后面淡字 `<agent> · <强度>`。别的行：标题是自己的名字，后面只有强度。放不下先截淡字，再截标题。（P5-243 改：淡字鼠标停在行上才出现，见文末 P5-243。）
  - 收起：`Led` 收起后主控那一行还在，只收下面的；行尾写 `+N` 和收着的那些的状态细条，活动窗格的 agent 在里面时前面有强调色小圈。`Alone` 收不掉，布局里记着的收起对它不起作用，布局文件的格式没变。上下键只走看得见的行（`Panel::in_view`）。窄条照旧列出每一个，分组不变。
  - 行：没有边、投影和平时的底；悬停是文字色 6%，当前窗格的是强调色 17%（P5-246 改成一道光，见文末 P5-246），等你的是琥珀 11%。头像 30，挂在主控下面的 22。左边一条竖线从主控头像中线下来，每行一小段横线（文字色 16%）。（P5-243 改：没有头像、竖线和琥珀底，见文末 P5-243。）
  - 第二行只有一行：有预览写预览，不带分支；没有时写 `⎇ 分支` 和改动数；没有分支才写目录。完整目录和分支在行的悬停提示里，行里记号自己的提示照旧。等你时 `Reply` 在行的右边，不另占一行。
  - 时长的位置悬停时换成按钮：收起下面那些的箭头（`Led` 才有）、`⋯`（代表仓库的行才有，菜单就是原来小标题上移到别的 workspace 的那个）、展开详情的箭头。位置一直按较宽的一样留着，用透明度显隐，不切 display，别的字不动。菜单开着时按钮一直在。
  - 底：每个 workspace 一块，深色主题压 22% 的黑，浅色主题叠 50% 的白，没有边、淡光和亮线，圆角 14。浅色主题在磨砂上也用整色（GPUI 会把半透明层的不透明度加起来，见 P5-175）。连着的不在 workspace 里的仓库放进一块没有标题的底；Idle 也是这种底。画小标题的组后面紧跟一个不画小标题的仓库时，中间多留 8，免得看成同一组。
  - workspace 标题：签 20、名字、★，最右只写数字；`⋯` 和箭头悬停才出现，收着时箭头和细条一直在。收起仍是一摞，深色主题上底已经很暗，露出来的层改成往文字色提一点。（P5-243 改：没有签，数字也悬停才出，见文末 P5-243。）
  - 没开 agent 的仓库总在这个 workspace 最后：一个时只写名字；两个以上照旧合成一行。整行能点，悬停出 `New Agent`。
  - Idle 收起时，标星的是一排名字，点了照旧放上来；展开的行、过滤、放上来的空 workspace（虚线框）不变。
  - Activity：没有边和发光。底比 workspace 的再深一档（往黑 35%），浅色主题再亮一档（往白 80%），加一层很淡的中性投影（黑 7%），盖在列表上时看得出是上面的一层；透多少照 P5-70 不变。扫过的亮光、今天那圈的呼吸只改颜色和透明度。（P5-243 改：换成远山，没有底，见文末 P5-243。）
- **本机有 agent 在干活时防止自动睡眠（P5-228，用户 12-27 定）**：Settings › Agents 的 `Keep this Mac awake while agents work`（`keep_awake`）默认开，保存立即生效。沿用本机侧栏的 corral 读数，Working、Starting 和 Stalled 都算，暂停、等待等其余状态不算。最后一个停下立即放开，连续 5 分钟没读到本机列表也放开，读到后重新判断。看远程机器时仍只算本机。
  - 整个应用只持有一份 `NSProcessInfo` 的 `IdleSystemSleepDisabled` 活动，用电池、收起或最小化主窗口、切到别的应用时都照常生效。屏幕仍可关闭，合盖和手动睡眠不受影响。关掉开关或退出 paddock 就放开。
- **agent 窗格能切到聊天（P5-230；样子 P5-237，样稿 `docs/设计稿/P5-236-聊天界面美化/` 的 `refined.html` 和 `softer.html` 右边那版，两份不一致的以后一份为准）**：标题行右边 `Chat | Terminal`，shell 没有。第一次打开是终端，每个 agent 记住自己上次选的，存进布局文件（`chats`，旧文件没有就都是终端）。切换只换画面：终端一直连着，画面和滚动位置不变；看着聊天时键盘归聊天，打的字到不了终端。
  - **看会话**：只走 `corral transcript`，在后台读，一个 agent 同时只有一次。打开先读最后一段，滚到顶再往前读一页，画面不跳；干活时约每秒读一次新的，停下后再读一次；聊天没露出来时不读。往后读的 `after` 单独记，往前翻的那一页不动它。条目按 `id` 覆盖、按 corral 给的顺序显示（不按 `at` 排），`reset` 就清空重来。会话只在内存里，不写日志、不存盘。
  - agent 说的话按 Markdown 画，一段里的换行照原样留着，和终端里一样（`blocks_by_line`，收件箱、看板不变）；用户说的话照打的字画，去掉首尾的空行（粘进 Claude Code 的多行字，会话里前后会多几行），中间的空行和缩进留着。都能选能复制，复制出来和画的一样。
  - **样子**：像书页，不像终端。
    - 底比终端亮一档：深色主题往终端底上叠 7% 的文字色，浅色主题叠 90% 的白，连着的标签页跟着变，切回终端就是终端的底；测试遍历所有主题，看两块底分得开、各种字读得出来。不透明度和终端窗格一样，所以正文滚到标题行、输入框边上时，用底色到透明的渐变盖住就行。
    - 等宽字体只用在整段代码和点开后的命令、输出、改动；行内代码用正文字体，稍粗，带圆角的底。代码块用稍深的底、不描边，鼠标停上去有 `Copy`；表格只有横线，第一列靠左，后面全是数字的列靠右。
    - 用户的话是靠右的气泡，最宽是正文的八成；超过 8 行收成 5 行左右，底下渐隐，点 `Show all N lines` 展开、`Show less` 收回，复制总是全文。agent 的话没有头像、名字和框，每条的第一段亮一点。
    - 隔了 30 分钟以上，两轮之间居中写一次时间，跨天带日期。其余的时间和 `Copy`（复制这一轮最后的话）鼠标停在这一轮上才出现，位置一直留着，不推动别的。
    - 输入框空着时一行高，打字再长高；没有字时发送钮是灰的，干活时换成停止钮，有字时旁边另有发送钮。输入框下面一行，两边缩进到和输入框里的字对齐：左边是模型和强度，一直在；右边是目录和分支，鼠标移到输入框附近或框里有字时才出现，位置也一直留着。
    - 点开、收起和新来的一句有 180 毫秒的动效，正在跑的那步有一道流光，干活那一行的种类标记始终摆正、2.4 秒一次淡下去再亮起来（P5-240，原来是慢慢转圈，π 这类有正反的标记会转歪、转倒）；系统开了减弱动态效果就都不动。
  - **模型和强度（P5-241，样稿 `docs/设计稿/P5-241-聊天里的模型和强度/refined.html` 的「两端」）**：取 `corral transcript` 列表最外层的 `model`、`effort`（ranch R83），每次读到都换成新的；哪项没有（旧版 corral、还没回复过）就用那项的标签，再没有就不写。模型名去掉 `/` 前面的部分，`claude-opus-5-6` 写成 `Opus 5.6`，其余照原名。corral 给了模型没给强度、模型名又以强度结尾的（agy 的 `gemini-4-neon-high`），不写标签里的强度。窗格窄了先让出目录和分支，再截短模型名，强度写全。agent 卡片照旧看标签。
  - **宽度**：正文 720，输入框和卡片跟着它，两边各宽出一点。鼠标移到正文两侧出现细把手，拖动两边对称地变，双击还原；最窄 480，最宽到窗格两边各留 48。所有聊天用同一个，存进布局文件（`chat_width`，没拖过就没有），窗格放不下时照窗格来，设的值不丢。
  - **中文折行**（`chat_words.rs`）：逗号、句号、右括号这类标点不落行首，GPUI 的折行不管这个，所以聊天自己折一段话；GPUI 和收件箱、看板的画法不变。折行只在画的时候算，复制不会多出换行。
  - **一轮一行**：从用户的一句到下一句是一轮。中间的步骤，和后面还有步骤的短话（只有一段、不超过 120 字，没有列表和代码），按先后收进一行；长的留在外面，前后各收各的；最后说的话留在外面，打断、出错停下的也一样。那一行写 agent 种类的标记、用时、改了几个文件和加减行数、跑了几条命令，没改文件的写读了几个，都数不出来时写 `N steps`。
    - 数只看条目的 `action`（`run`、`edit`、`read`），不看 agent 和工具的名字；同一个文件改几次算一个，加减行数相加；`action` 是 `other`、没有 `target` 的不算命令。条目会按原来的 `id` 整条变掉，数跟着变。
    - 点开看每一步，写成话：`Read cli.rs`、`Edited progress.rs`、`Ran cargo test`，正在跑的写 `Running …`；动词按 `action` 和状态定，没有合适的写工具的名字，写成代码样子的（canter 的 `webSearch`）拆成普通的话（`Web search`）；文件只写文件名，失败的标红。再点看完整路径、改动或输出（`--item`，条目变了重新取）。
    - 干活时那一行写 `Working 1m 08s`，下面是刚说的那句和最近三步，越早越淡，更早的点那一行看。
    - 不到 1 秒或不知道多久的思考不列，也不算进步数；只有思考、没有工具的写 `Thought for 12s`（`seconds` 加起来，不知道或不到 1 秒只写 `Thought`），没有可点开的。
    - 查找、跳到收起来的话时，那一行自己打开。
  - 在底部时跟着新内容走，往上翻了就不动，出现 `Latest`。右边一排短横是用户说过的每一句，指上去或按 ⌘F 出列表，能搜能跳，开着时一页接一页往前读全。
  - **发话**：发不发得出去、怎么发，和收件箱共用一套判断（`inbox.rs` 和窗口的 `way_to`，P5-87、P5-199），两边不会同时给一个 agent 发。发出去先画成淡的，会话里读到同样的字就换成正式的，不出现两遍；没收下就把字放回输入框，写明原因。没发出去的字各记各的，只在内存里。
  - 和收件箱两处不同：corral 说有人刚在终端打字（`human_active`）时，字留在框里倒计时，到时自动再发，能取消，不用 `--force`；corral 没说还要等多久，按 `last_human_input` 加 30 秒算，看不出就等 30 秒。切到终端就不再自动发，免得和用户正在打的字混在一起。终端输入框里没发的字一起送出去时（`merged_with_draft`），在那句下面写明。
  - `/`、`!` 开头的不发，写明去终端里打。干活时输入框右边是停止钮，点它或在输入框按 Esc 送一次 `corral keys <名字> esc`；几秒内再按不重复送，因为连按两次 Esc 在 Claude Code 里是另一个功能。输入法正在选字时，↩ 和 Esc 归输入法。
  - agent 在提问或等批准时，内容照收件箱显示（P5-222），只能看，卡片占输入框的位置，给 `Answer in Terminal`；没发的字留着，答完还在。读不了会话的 agent 只有一页说明和 `Open Terminal`。远程机器断开时已读到的留着，写明断开了，连上接着读。
- **左侧栏再精修：有事才有颜色，提交画成底部的远山（P5-243，改 P5-32／P5-34／P5-70／P5-91／P5-128／P5-154／P5-182／P5-201／P5-202／P5-227 的画法）**（用户 12-28 发来左侧栏截图：“这块能否做的再优雅一些，再精致一些，这是我每天都要看到的。发挥你的想象力”，看过样稿：“按推荐版定稿，写任务文件吧”。样稿 `docs/设计稿/P5-243-左侧栏再精修/sidebar.html` 的推荐版）。只改展开时的画法；分组和先后、存盘格式、状态怎么判、提交怎么数、窄条都不变。
  - 图标：只画这一家的单色剪影，不用本机原图（P5-244 改：有原图就画原图，见下一条），没有方底和状态点；没有剪影的写首字母。干活、等你、出错、卡住、启动中（`card::lively`）时图标、第二行、时间用状态色，其余不上色。干活的图标慢慢明暗；（P5-250 改：不再明暗，见文末 P5-250。）刚停下或刚要你时的圈从图标放出，扩到 2.2 倍。
  - 亮度三档（`card::Shade`）：空闲不到 5 分钟最亮，不到 1 小时稍淡（标题 0.89），再久最淡（0.78）；有事的、未读的、当前窗格里的总是最亮。样稿最淡是 0.72，几个浅色主题上不够清楚，按测试提到 0.78：稍淡的对比度不低于 4.5，最淡的不低于现有的淡字线 3.5。
  - 第一行：名字、皇冠（11，八成）、★（同名 workspace 才有）、原有的记号；`main · high` 鼠标停上去才出现，位置一直留着，按透明度显隐。没有主控下面的竖线，等你的没有琥珀底。
  - workspace 标题是一行 11.5 的小字：名字、★；数字、`⋯`、箭头鼠标停在这一块上才出现，菜单开着时一直在。Idle 的标题同样是小字，字母签只剩 Idle 的行用。改名时输入框占满标题的位置（原来被压成一小条）。
  - 同名只写一遍（`card::Tray::one`）：只有一个仓库、和 workspace 同名（不分大小写）时不画标题，★ 画在行上；那一行的 `⋯` 先是原有的几项，一条线，再是 workspace 菜单的各项和 `Fold`，`Remove workspace` 仍在最后、要点两次。收起照旧是有名字的一摞，改名时标题临时出现。
  - 收起的一摞和仓库小标题：前面是并排的小图标，最多三个，颜色和亮度同行上。没开 agent 的仓库前面是一个 `+`，和图标对齐。
  - 远山（`activity_view.rs`）：三道山脊，每个点是前后若干天的加权平均（近的 4 天、中间 8、远的 16），越远越平越淡；左边最早、右边今天，今天是一个亮点。不管提交怎么分布，三层的线都在字的下面、隔开几点，悬停时四行全出来也一样：远的两层各有最高限度（`MOST`），太均匀、会超过的整层按比例降下来，曲线的弯也不越过它（返工 1）。没有框和底，左右顶边、到底，画在底栏按钮后面。天数仍按原来格子的算法由侧栏宽度定。
  - 高的：大号总数，下面 `commits in 24 weeks · 11-day streak`；矮的一行 `6 today · 11-day streak`。没有连续天数省略后半句，没有提交写 `No activity yet`，山是平的。
  - 高矮（`goes_low`）：列表放不下高的时变矮，多出 24 点以上才变回高的，过渡 200ms，边界上不来回跳；点那行字收矮、再点展开，用原来存的折叠状态，自己收矮的不自动变高。列表到字上面为止，在里面滚动。
  - 鼠标在山上：那一天一条淡竖线；高的把字换成那天的提交数、日期、按仓库分和收尾件数，矮的弹出原来的小卡片；移开还原。底栏按钮那一角不算。
  - 动效：第一次显示时山从平的长起来、数字数上去；今天那圈的呼吸条件照旧；没有扫过的光。减弱动态效果时都不动。形状只在数据、宽度、主题变了时重算。没加主题颜色键和依赖。
- **左侧栏用真图标，有事时外面加一圈（P5-244，改 P5-243 的图标和细条）**（用户 12-28 装上 P5-243 后：“你的图标没用真正的啊。”看过原色、有事加一圈、平时灰三种，对“按 B 做，并把那两处一起修掉吗”答“好的”）：
  - agent 行和收起时的小图标：本机 `~/.config/paddock/icons/` 有原图的画原图，自带底的切圆角（边长的 26%）。有事（`card::lively`）时是原色；没在跑的去掉颜色、压到 70%，空闲超过 1 小时的压到 42%（P5-245 改，用户：“没在跑的agent和正在跑的agent之间的对比没有上一版强烈”，看过两种后选“没在跑的变灰那版”；原来一直是原色，只有久了的减到一半）。没有原图的照 P5-243 画剪影或首字母。
  - 原图不能染色，有事时外面加一圈状态色（隔 1.5、宽 1.5）；干活时圈慢慢明暗，图标不动，减弱动态效果时都不动。（P5-250 改：干活时没有圈，见文末 P5-250。）剪影和首字母自己带状态色，不加圈。收起时原图之间的间隔 7，剪影之间照旧 3。
  - 状态细条（仓库小标题、收起的一摞、收起的主控行）：空闲的是文字色 30% 的淡灰，别的照旧。
  - `⋯` 的菜单开着时不出它的提示。
  - `shot --icons <目录>` 用那个目录里的原图画；原图和用它画的截图不进仓库。
- **左侧栏里一眼看出我在哪个 agent 里（P5-246，改 P5-227 的选中底色）**（用户 12-28：“如果再加一条能够在侧面蓝展示我现在在哪个agent中。这个你能再设计一下吗？”看过一道光、描一圈边、浮起来三种：“按一道光那版做吧，但是把竖线去掉，竖线AI味道太重”。光的画法已改，见文末 P5-248）：
  - 活动窗格的 agent 那一行是一道光：整行强调色从左 18% 淡到右 5%；图标后面再叠一层 38%，到文字开始的地方收完。没有竖线、没有描边。原来整行均匀 17%。
  - 光集中在图标后面，是为了字和状态色照样看得清：整行再亮，有的主题里字的对比就不够（Latte 到 19% 就不够）。
  - 只说“我在这里”；图标的灰、原色和圈照旧说它在不在跑。
- **总览页也是有事才有颜色，并标出我在哪个 agent（P5-247，改 P5-216 的头像和空闲圆圈）**（用户 12-28：“那么总览页是不是也要做相应的修改和设计？总览页关于这块我觉得如果照搬现在sidebar的做法你觉得不好看的话，可以重新设计”。看过照搬侧栏、光只照名字这一段、写一句 You’re here 三种，对“没在跑的变灰、光只照名字这一段”答“可以，两处一起做，空白标题也修掉”。光的画法已改，见下面 P5-258）：
  - 空闲和有新回复的头像去掉颜色、压到 70%，没有原图的剪影和首字母用次要文字色；在跑、等你、出错的是原色。头像外面不加圈：右边的圆点和文字已经说了状态。时间线上空闲的圆圈从绿色改成次要文字色（`State::color`）。
  - 活动窗格的 agent 那一行有一道光（画法见 P5-258），不铺到时间线上。远程机器上的也标；活动窗格是 shell 时没有。悬停和上下键选中的整行淡底照旧，可以和光叠在一起。
  - 名字里没有仓库前缀的 agent，上面不留空白标题。
- **“我在哪个 agent”那道光从上往下淡（P5-248，改 P5-246、P5-247 的光）**（用户 12-29 贴了侧栏截图：“整体的效果我认，但是这个渐变我觉得有点丑啊。你能否只针对这个重新设计一下”。看过平的一层、从图标散开、从上往下、一整道匀着淡四种：“用从上往下淡出那版，总览页一起改”）：
  - 原来是从左往右两层渐变，亮的那层在文字开始处突然收完，像一道边；卡片展开后拉成一整根绿柱子。
  - 侧栏：整行一层均匀的强调色 9%，上面一道光从顶边往下淡，由两层直的渐变叠成（各 10%，分别在 48、96 点处淡完），越往下淡得越慢。光的高度固定，卡片展开后只照亮名字那一段，详情在均匀的底色上。
  - 浅色主题里光只有 55%：再亮，名字那一行的字对比就不够。
  - 总览页原来也是这道光，往右再淡一次；已改成从头像散开，见下一条 P5-258。
- **总览页“我在哪个 agent”的光从头像后面散开（P5-258，改 P5-247、P5-248 总览页的光；侧栏不变）**（用户 12-30 贴了总览页截图：“我总觉的这个总览页的当前所在agent的这个渐变色有点粗糙”。看过从头像散开、整块从左往右亮、平的一层三种：“用从头像散开那版”）：
  - 原来的光是行里的一块：比那一组的底矮，左边贴着、上下各空一条，圆角对不上；最亮处正好是一条硬的顶边，底边没淡完就断。
  - 现在是以头像为心的一个扁椭圆，中心是强调色的 24%，往四周淡到零，自己没有边（`overview_glow.rs`）。往左右够到 360 点（派出去的 280 点），往上下够到行高的 1.4 倍，所以行距收紧时跟着小。
  - 画在那一组的底上、所有字和线的下面，被组的边和圆角裁住；会有很淡的一点漫到同组的上下行。皇冠底下的小圆按它中间那一点的光算颜色。
  - GPUI 的渐变只有一个方向、带颗粒，所以这团光是自己逐点算的一张图：每个尺寸和颜色算一次留着，最多留 6 张。颜色只有 256 级，直接取整会看出一圈一圈的台阶，所以按固定的点阵有的进、有的舍。图四周留一圈和圆角一样宽的空，光碰得到圆角时一定按圆角裁。
- **干活的 agent，时间前面跳四个马蹄点（P5-250，改 P5-243、P5-244 干活时的图标和圈）**（用户 12-29：“现在干活的状态是agent logo发一圈淡光，但是我总是看不清楚。但是我又不希望扩大淡光之类的（感觉很粗糙）”，看过五种会动的样稿：“我怎么觉得丁好一些？”，再看点放哪里：“时间前吧”）（P5-251 改：四个点换成一匹小马，见下一条；图标不加圈照旧）：
  - 原来的圈每 2.4 秒暗到 35%，扫一眼常赶上它淡的时候，形状又和等你的圈一样。现在干活的图标只留原色，不加圈；圈只留给等你、出错、卡住、启动中这些。没有原图的剪影和首字母还是状态色，不再明暗。
  - 只改左侧栏展开时的行：时间前面四个 4 点大的圆点，隔 3，离时间 8，用干活的蓝色。拍子 0.96 秒一回，四下落在 0、0.2、0.27、0.47 处，然后腾空；落地时往下 2.5、满色，腾空时最淡也有一半。所有行同一个拍子，每秒画 20 次。
  - 时间留两位数的宽，`4m` 和 `12m` 前面的点对得齐。点和时间占同一个位置，鼠标停上去时一起让给按钮；名字放不下先截名字。
  - 收起时并排的小图标干活的也没有圈，看颜色和右边的状态细条。减弱动态效果时四个点停着，满色。
- **干活的 agent，时间前面一匹小马在跑（P5-251，改 P5-250 的四个点）**（用户 12-29 重开看过 P5-250：“我的意思是如果可能的话。能不能做的可爱一些。哈哈”，看过小马、logo 长腿、果冻点、蹄印四种会动的样稿：“换成小马吧，开工”）：
  - 画法（`gallop.rs`）：一匹圆身子、圆头的小马，朝右，18 高、22.5 宽，全用圆头的粗线拼成，没有图片。用干活的蓝色；鬃毛、尾巴和远处的两条腿 55%。眼睛是侧栏底色的一个小点。
  - 跑：0.56 秒一步，四条腿一收一放，往前收时小腿折起来；身子跟着轻轻一跃、一俯一仰，尾巴甩。所有小马同一个步子，每秒画 20 次。
  - 停：不管是干完、等你、暂停还是出错，小马站定 0.72 秒，再用 0.48 秒淡出（`sidebar_motion.rs` 的 `pulled_up`）；中途又干活就接着跑。侧栏刚打开、第一次读到时没有这一下。
  - 离时间 7，时间照旧留两位数的宽，小马竖着对得齐。和时间占同一个位置，鼠标停上去时一起让给按钮。
  - 减弱动态效果时小马站着不跑，停下时直接没有。
- **总览页上干活的 agent，线的尽头是一匹小马（P5-252，改 P5-216 干活的点、光圈和荡开的圈）**（用户 12-29：“你觉得预览页也加上小马如何？哈哈”、“先出设计图”；看过跑在“现在”上、踩着线跑、带尘土三种会动的样稿：“用跑在“现在”上那版，带上从起点跑过来，开工”）：
  - 小马就是左侧栏那一匹（`gallop.rs` 的 `paint`），22 高，身子中间在线上，干活的蓝色，步子一样。主控和 agent 一样大。蓝点、外面的光、光到了荡开的圈都没有了；沿线流来的光留着，到小马身后为止。
  - 这一行的细线和粗条停在尾巴后 2。刚开工十来分钟内，蓝色粗条会被小马盖住，干了多久看右边的字；鼠标停上去的说明照旧到“现在”。
  - “现在”的竖线在小马那里断开（线上 13.5、线下 12）；上下两匹之间剩不到 12 的碎段不画。
  - 打开时：原来那道从左往右的揭幕画到谁那条线的起点，谁的小马就从那里出发，1 秒跑到“现在”，越跑越慢，线跟在后面画出来。
  - 停：站定 0.72 秒，再用 0.48 秒淡出，和左侧栏同一份长短（`gallop::PULL_UP`）；原来的点或空心圈同时淡入，线补到“现在”。打开总览页之前就停了的没有这一下。
  - 减弱动态效果时小马站在“现在”上，不跑过来，停下时直接换。
- **看板可以管不进 git 的私人任务（P5-253）**（用户 12-29：“看一下 global-mesh那边如果加了kanban任务的话，会不会对协作有冲突？”“但是，现在我想有kanban这么一个东西帮我控制每一项任务”“不选on this mac的时候，是不是和现在的行为一致？”；看过样稿、改过名字后：“可以，写任务草稿 P5-253 吧”；样稿 `docs/设计稿/P5-253-看板私人任务/`）：
  - 按仓库选一次：`Private` 或 `Shared in Git`。`Shared in Git` 就是 P5-29 以来的样子，一处不变。没有任务文件、草稿，也没选过的仓库，看板中间问 `Who are these tasks for?`，没选之前没有 `New task`；已经有任务文件或草稿的不问。
  - 换：仓库菜单最下面一段 `Tasks in <仓库名>`。有任务文件或草稿的不能换成 `Private`，还有没做完的私人任务时不能换成 `Shared in Git`，那行发灰、下面写原因。换了，这个仓库的 Loop 清空。
  - 私人任务由那个仓库的主控自己做，照那边的规矩，不派人、不审查。四栏：Queued、In progress、To review、Done，没有 Merged，也没有草稿、Drop task、Queue task、Move to draft。（P5-254 改：Queued 加 Drop task。）仓库名旁边写 `Private`，代替 `main`。
  - Queued 卡片鼠标停上去有 `Start`、`Add to loop`；要等别的活时两个都变淡。`Start` 只送这一件，不打开 Loop，送到了才进 In progress；没送到，卡上写 `Send failed: <原因>`。
  - In progress 卡片鼠标停上去有 `Done`、`Back to Queued`。后者只动看板，不给主控送话；是 Loop 送出的，等于 Loop 的 Skip。
  - 主控回复的最后一行正好是 `DONE <编号>`，进 To review；别的编号、只写 `DONE` 都不算，进去之后不会再退回来。进 Done 只有一条路：用户点 `Done`。（P5-254 改：主控也可以用命令报进度，用户认可后可以标 Done。）
  - 回复里有一行 `Plan: <路径>`，卡上写 `Plan <名字>`，点了用系统打开；文件没了只写名字。
  - Loop 和现在一样，两处不同：等的是用户点 `Done`，不是收尾提交；停在 To review 不算卡住，写 `Waiting for you to mark it done`。（P5-254 改：主控代用户标 Done 也继续。）
  - 送给主控的话直接带任务内容，不写文件路径：任务文件在 paddock 自己的文件夹里，主控不必去读。（P5-254 改：再告诉主控怎么用命令报做完。）
  - 存在哪：`kanban-loops.json` 旁边。`kanban-private.json` 记每个仓库选了什么、每件走到哪一步；`kanban-private/<仓库的绝对路径>/<编号>.md` 一件一份，格式和 `docs/任务/` 的一样。那个仓库里一个字不写，也不跑会改东西的 git 命令。
  - 做法：单独一层（`kanban_private.rs`），自己拼出一份 `Board` 交给现有的看板和 Loop 用；从 git 认进度的代码没动。
- **主控在本机读写私人任务（P5-254）**（用户 12-29：“这个私人任务除了不提交，应该是和现在的kanban功能对齐的”“我一般很少用loop，所以我觉得agent点没问题”“任务编号，我觉得也要自动做好，不管是agent建立还是我点击new task来建立”）：
  - `paddock ctl task` 走正在运行的 paddock 和现有的请求编号去重。用调用者的本机身份核对所在仓库，worktree 归主工作区，不能指定别的仓库。没有选择时请用户先选，Shared in Git 指回 `docs/任务/`，都不写。
  - `list` 看卡片、优先级、依赖、等用户的原因和 Loop，`show` 再看正文。`new` 直接排进 Queued，`edit` 只改 Queued，两者都能从文件或标准输入读正文。弹框和命令共用编号，第一件取仓库名各词首字母（一个词取前两字母，取不到用 T），后续接着最大编号排，保留补零。弹框焦点在标题上，编号可改。文件开头写明谁建的：命令建的写核对过的 agent 名字（`global-mesh/main 新建。`），shell 里没有名字的写 `用命令新建。`，弹框建的照旧（P5-255）。
  - `start` 只标 In progress。`ask` 写 `待用户：`，卡上显示 Needs you 和原因，`ask --clear` 或用户点 Clear 清掉。`review [--plan 路径]` 进 To review，照旧也认回复里的 `Plan:` 和 `DONE 编号`。用户在对话中明确认可后主控才能运行 `done`，和点 Done 一样推进 Loop。
  - `paddock install-skills` 另装 `paddock-tasks`，教主控先查重、按对话写清内容、按用户认可报进度。只有用户能点 Start 送话、管 Loop、删除或 Drop。Queued 上保留 Delete task，Drop task 记原因、进 Done 标 Dropped。都不提交。
- **Memphis 深色主题精调配色（P5-260，改 P5-194 深色版的取色）**（用户 12-30：“我现在主要是用dark的memphis主题，我希望你能精调一下这个主题的配色。注意是精调。”“还有字的颜色等配色你都要考虑。”看过现在、紫底收一点、底再淡一档三版对比图：选“甲”，紫底收一点）：
  - 只换颜色值，色相都不换，各块底色之间的明暗差不变。底色的紫收掉将近三成：终端 #1e1c34、左侧栏 #252340、选中卡片 #39365a。
  - 四档字：正文暖白 #f4eee5，往下 #cbc8dc、#aaa7c0、#8b88a4。越弱的字不再越紫，相邻两档的差距差不多，最弱的在终端底色上 4.8:1（原来 3.9）。
  - 彩色：薄荷绿 #8dddb5 加深，原来像白字；淡紫 #c8aefb 加深，代码关键字原来和代码正文几乎同色；珊瑚红 #f87271、黄 #f5c758 收一点；强调蓝 #84a3f7、粉 #f99fbd 提亮一点。
  - 最弱的字落在选中行的底上仍只有 2.7:1（原来 2.3）：再亮就和上一档分不开。
  - 三条由测试管住（`memphis_words_read_and_stand_apart`）：最弱的字够清楚、四档字拉得开、关键字和代码分得开。
- **swarm 圆桌（P5-265，样稿 `docs/设计稿/P5-265-swarm页面/swarm.html` 的乙2）**（用户 12-31：“我不想命令行跑，因为我没法把控每一个agent的进度，而且我想实时的看留言板的讨论。”看过样稿：“可以，就定圆桌标签页，写 P5-265 任务文件吧”）：
  - 讨论由 ranch 跑，paddock 只是看它的窗口：关掉标签页、关掉 paddock 讨论照跑，再打开接着看。没有带 `swarm` 标签的 agent、也没开着圆桌时，一次 `ranch` 都不跑（六处除外，都不轮询：打开 Git 任务的弹框时问一次能不能选 Swarm，见 P5-274；用户打开往期列表时读一次 `ls`，见 P5-270；看板露在眼前或切换仓库时读一次 `ls`，见 P5-266；打开开场窗口时问谁能参加，见 P5-275；主控交建议时问同一件事，见 P5-277；看分法时第一次点开换人的菜单也问这件事，见 P5-285），画面、存盘、起的命令都和以前一样。只在本机；正看别的机器时照 `New Shell` 的办法。
  - 入口：左下角菜单、菜单栏 Agent 菜单和 ⌘P 的 `New Swarm…`。开场窗口写题目、排谁参加（先是 claude、codex、agy 各一个，见 P5-275）、选目录（先填当前窗格的）；次数和时间见 P5-267。题目写进临时文件用 `--file` 传，用完就删：直接写在命令行上，`-` 开头的会被 ranch 当成选项。开不起来时 ranch 的原因写在窗口里，填好的都在。
  - 圆桌是窗格里显示的第四种内容（`Shown::Swarm(场号)`），不算空窗格：点 agent、新开 shell、新开 agent 都不占它。同一场只有一张桌子，再点左侧栏那行就回到它。
  - 存盘：标签页里写成空窗格，另有一个可选字段 `swarms` 记哪个标签页的哪个窗格是哪一场，没有时不写。旧版读新文件时那里是空窗格，别的标签页都在；这个字段读不懂或对不上空窗格时，只当没有圆桌。
  - 桌子：组长坐最上面，别人按 `members` 的顺序均匀排开。桌沿一圈是总时间，名字外一圈是还剩几条（追问时都按那一轮算，见 P5-271），谁叫了谁是沿桌沿的一道弧。座位分三档：6 个以内全写，13 个以内写名字、正在想的写用时、出了事的写状态，再多只剩图标和要紧的名字。“想了多久、手上在做什么”来自 `corral status`。
  - 窄于 800 时一次只显示圆桌或留言板，标题行给切换；只看留言板时，卡住的那家在输入框上面有一条，带打开它的按钮。
  - 点名字：在圆桌右边分出一格打开它的窗口，再点别人就换掉这一格；已在别处开着的，照点左侧栏卡片的规矩跳过去。
  - 不认识的阶段、角色、状态、结束原因都照原文显示。后台程序没了、已解散、ranch 没有 swarm 命令、ranch 没有这一场，各有一句话写明；后两种不自己重试，给 `Try again`。ranch 先开 agent、全开好了才写这一场的记录：从没读到过、它的 agent 里又有一分钟内刚开的时，“没有这一场”当成还没写好，照平常的间隔接着问（P5-281 加了一分钟这个限度，免得记录真没了还一直问），圆桌写 `Reading the swarm…`；先问过、agent 后来才出现的，也重新问。从开场窗口开成以后马上重新读一次（P5-280）。
  - 读取：`ranch swarm ls` 10 秒一次；`show --after` 每场同时只有一个，桌子露着时 1 秒一次，只露出左侧栏那行时 3 秒，窗口看不见时 10 秒，连着读不到时 30 秒，已解散的读完就停。
  - 左侧栏：没解散的每场一行，在最上面，它的 agent 收进这一行，从不出卡片（用户 01-01：“swarm开出来的agent只能出现在左侧swarm条目中，不应该出现在主控下面”，P5-281）：按 agent 的 `swarm` 标签归，不等 ranch。还没读到时题目写 `Swarm <场号>`，下面写 `Starting…`；读不到时用红字写原因。这两种时候点图标直接打开那个 agent，点那一行照旧是圆桌。已解散的没有那一行，corral 名单里还剩的 agent 也不出卡片。左侧栏收窄时每场一格。标题上的 agent 总数照旧把它们算在内。总览页、菜单栏面板不变。收件箱的提醒见 P5-269。
  - `paddock ctl inspect` 里这样的窗格 `kind` 是 `swarm`，多一个 `swarm` 字段写场号。
- **swarm 往期（P5-270，样稿 `docs/设计稿/P5-270-swarm往期和谈完以后/swarm.html` 的甲）**：开过的每一场都找得回来，解散了的照样能看结论和留言。
  - 入口：左下角菜单、菜单栏 Agent 菜单和 ⌘P 的 `Past Swarms…`；左侧栏有 Swarm 那一组时，标题右边有个小时钟，也是它。只在本机，正看别的机器时照 `New Swarm…` 的办法。
  - 列表像 ⌘P 那样弹在变暗的窗口上（`past_swarms_view.rs`）。每次打开读一次 `ranch swarm ls`，不轮询。按 ranch 给的顺序，新的在前，按本机的日子分开。
  - 每行：✓ 有结论、– 没有；题目第一行；几点、谈了几分钟（追问过的改写追问了几次，见 P5-271）、目录；谁参加（组长每场都有，不画）；怎么结束的。没解散的写 `Still open`，还在谈的写 `Going on`；不认识的结束原因照原文。`ls` 不给讨论用时，分钟数按开始到结束的钟点算。
  - 打字找的是题目全文和显示出来的目录（`~/…`），不找主目录的名字，不然搜用户名每场都算。输入法没定字时按上一次定下的字找，上下键、回车、Esc 都留给输入法。
  - 点一场就打开圆桌，已开着就跳过去。解散了的只能看，和把结论送给 agent（P5-268）：座位变灰、点不开，没有插话框、`Stop`、`Close swarm`；读完就停，不重新开任何 agent。左侧栏照旧只列没解散的。
  - 一场都没有时给 `New swarm`；读不到时写 ranch 的原因，ranch 没有 swarm 命令也写明。
- **swarm 谈完以后（P5-268，样稿同 P5-270 那份的第三排）**：结论能直接交给 agent，也能就地解散。
  - 圆桌下面固定一条，谈完才有，看圆桌、留言板还是结论都在：左边写现在怎样，右边是 `Close swarm` 和 `Send to…`。右上角只剩讨论中的 `Stop`，留言板底下谈完后不再有话（P5-271 起，有结论、没解散时是追问的输入框）。窄得放不下时按钮折到第二行。
  - `Send to…`（`swarm_send_view.rs`）从那一条往上弹，不变暗。列本机在跑的 agent，这一场自己的不列，正在干活的标 `working`。默认选中这一场目录所在仓库的主控，worktree 里开的场按 Git 自己的文件找到主仓库；没有主控、或有好几个时不预选。选的人没了就写明，不换成别人。
  - 送出去的依次是 `From swarm <场号> in <目录>, “<题目>”:`（目录 P5-273：结论里的文件是相对路径；不知道目录时不写）、整篇结论原文、一行怎么查完整讨论（`To read the whole discussion, run: ranch swarm show <场号>`，P5-272：留言不送，结论里却常写“见 #7”）、用户的话；没写话时末尾是 `Just read it for now. I’ll tell you what to do next.`。只有初稿时按钮是 `Send draft to…`，开头写明是没谈完的初稿；都没有时没有这个按钮。用公开的 `corral send`，整段作为一个参数传，不经 shell。终端选中文字的 `Send to…`（P5-148c）没有动：它总是预选第一个，这里不能。
  - 没送成时写原因，选的人和写的话留到送成为止，关掉面板再打开也在（paddock 退出就没了）。送到后那一条写送给谁、几点，还能再送给别人；解散以后照样能送。只是送到：不改任务文件，不派活，不解散。几家一起写的场也用这一条和这个面板，写的话不同，见 P5-286。
  - 解散都要再确认一次，写明关掉几个 agent、留下什么。左侧栏谈完的那一行，鼠标移上去时间换成 `×`，在那一行里确认，不打开圆桌。没全关掉时，圆桌和那一行都写是哪几个，能再点。解散后圆桌还开着，写 `Closed. You can find it again in Past Swarms.`；从往期打开的写 `You can still read everything here.`。
- **swarm 谁参加由用户排名单（P5-275，样稿 `docs/设计稿/P5-275-swarm名单/swarm.html` 的甲）**：种类、模型、强度、几个都由用户定，同一种可以有好几行。
  - 一行一种配法，组长单独一行，只选模型和强度，固定是 Claude Code。`Add agents` 选种类，加在最后。能用哪几种、各有哪些强度、最少最多几个，都以 `ranch swarm kinds` 为准，paddock 不写死；到了上限不能再加，个数不对不能开，都写明。
  - 名单没动过，起的命令和以前一字不差（`--with claude,codex,agy`）；每种一个、都用默认，也还用 `--with`。其余写进只有自己能读的临时文件用 `--roster` 传，没选的项不写。
  - 模型：claude、codex 用 New Agent 那份列表；`model_list` 是真的问 `ranch swarm models <种类>`，在后台问，问不到写原因；别的没有列表。名字都能自己打，paddock 不查对错。
  - 强度：按 `kinds` 给的选，模型自己的更窄就只给它的；换了模型、原来的强度不能用时回到默认。`max`、`ultra`、`persistent` 一律不给选；没得选的写 `–`。
  - 默认是什么写出来，如 `Default (opus)`，来源见 §3 的表；只是显示，不传。
  - ranch 旧（`kinds` 退出码 2）时只有原来四种、每种一个、2 到 4 个，并写一行请更新 ranch；`kinds` 因为别的原因失败时也这样，写真正的原因。
  - 窗口宽 680，行多了变高，放不下时中间滚动，`Start swarm` 一直看得见。菜单和看板卡片开的是同一个窗口；名单和目录、次数一样，题目还在就留着。名单是独立的数据（`swarm_roster.rs`），以后可以从外面填（P5-277）。
  - 开场后名字照 ranch 的：`claude`、`claude-2`；`@claude-2` 不当成 `@claude`。鼠标停在圆桌的座位上，提示里有它的模型和强度，没选过写 `Default model and effort`；自己选过模型的出错停下时，提示看看模型名。
- **主控先配好 swarm，用户点 Start 才开（P5-277，样稿 `docs/设计稿/P5-277-主控先配好/swarm.html` 的甲）**（用户 2027-01-01：“agent的数量以及agent的种类以及第二条的model和effort，主控是否可以先决定，然后有一个默认的（主控经过思考后的结果）”）：加在开场窗口上的一层，没有建议时窗口、菜单、铃铛和看板都和以前一样。
  - 交：`paddock ctl swarm suggest --file <文件或 ->`，JSON 里 `topic`、`why` 必填，`cwd`、`task`、`members`、`leader`、`turns`、`minutes` 可以不写；`members`、`leader` 和 `--roster` 同一种写法。返回编号 `suggestion`。它只存一份建议，不起 agent，不弹窗，不动焦点和标签页，所以用户正在操作时也照收，不返回 `busy`。
  - 只收 corral 名单里 `role=controller`、名字和实例都对得上的。写错当场拒绝，什么都不存：缺题目或理由、不认识的字段、目录不在、次数时长或人数超出范围、`kinds` 里没有的种类、开场窗口不放的强度。模型名不查。问不到 `kinds` 时照收，打开窗口时再照那时知道的显示。查名单要跑 `ranch`，在后台做，先回 `checking`，命令自己等到有结果再印出来。
  - 查：`paddock ctl swarm suggestion <编号>`，`state` 是 `waiting`、`started`（带 `swarm`）、`declined`、`replaced`。
  - 存在 `$XDG_STATE_HOME/paddock/swarm-suggestions.json`，写法同 `look-sends.json`。没决定的都留着，有结果的只留最近 50 份；文件坏了当作没有。记着是哪个主控（名字、实例）提的，开场后也在。存不下时不收。
  - 同一个主控给同一个仓库的同一件任务再配一次，换掉还没决定的那份。没写任务编号的各算各的。
  - 铃铛：没看过的在 `Needs you`，算数；打开看过的挪到 `Read`，不算数；开了或点了 `Not needed` 才拿掉。点那一行直接打开填好的窗口，上下键选到时右边先看个大概。
  - 窗口：最上面一条写谁建议的、多久以前、为什么，下面照 P5-275，都能改，多一个 `Not needed`。× 只是先不决定，改过的还在（paddock 退出就没了）。每份建议各有各的内容，不碰用户自己的 `New Swarm…`。开不起来时建议还算没决定，能再点。
  - 正开着或改过时主控又换了一份，不动里面的内容，只在上面问 `Use the new one`。用户不换、照自己的开，算新的那份开了，主控查得到场号。
  - 看板卡片：主控给这件任务配过（还没决定）时，蜂巢的提示多一句 `<主控> set one up`，点开就是那份。用户在这张卡片上自己改过的留着，照样问换不换。
  - 谈完以后 `Send to…` 先选中提建议的主控，它不在了照 P5-268 的办法选；照旧由用户点了才送。
- **swarm 谈完了在铃铛里提醒（P5-269）**：用圆桌已经读到的本机状态，和看板 Loop 一样在收件箱各占一行，铃铛也数。解散了就不再提醒。
  - 谈完还没看的场次进 `New replies`，写题目第一行和 `Conclusion ready`，没有结论就写 `No conclusion`、原因和有没有初稿；追问的写法见 P5-271。用户叫停的不提醒。点这一行关掉收件箱，切回 This Mac，打开或跳到那场的结论或初稿，都没有就看圆桌。
  - 点过，或窗口在前台、那一场的圆桌正显示着，就算看过。只在左侧栏看到不算。看过的场号记在本机数据目录的 `swarm-read.json`，第一轮只存场号，追问的那几轮存 `场号#第几轮`，没看过的重开后还提醒。
  - 还在谈时，成员是 `needs_you` 且 corral 说还在启动，在 `Needs you` 写哪场、哪家和查看信任框的提示，点开到那场圆桌。暂停、有人正在输入、状态读不到时不加。启动好了或谈完就撤掉，不存盘。确认框和出错的照旧只列 agent 自己。
- **swarm 谈完接着问（P5-271，样稿 `docs/设计稿/P5-271-swarm追问/swarm.html` 的甲）**：有了结论、没解散时，同一批 agent 能再谈一轮。次数和时长由 ranch 定（每家 2 条、10 分钟），paddock 不能改。
  - 入口就是留言板那个输入框，写着 `Ask a follow-up…`，送出去跑 `ranch swarm ask <场号> "<问题>"`。只有空白不送。没收下时原因写在框上面，写的话还在。窄窗格里只有切到留言板、看得见这个框时才能打字，免得没看见就又开一轮。
  - 追问中回到圆桌。中间多写 `Follow-up`，步骤没有 First round，时间、还剩几条、弧线都只算这一轮；留言板在这一轮第一条上面画一条线。追问不止一次时叫 `Follow-up 1`、`Follow-up 2`。
  - 结论页：还没有新初稿时给上一份，写明是追问之前的；有了新初稿就给新的。不止一份时上面有几个小块来回翻，追问的那份写着问了什么，别的 agent 问的写它的名字。新的结论或初稿出来，仍留在用户翻到的那份；这一轮开始或结束时回到最新的。
  - 谈成了给新结论。没谈成（叫停、超时、出错）写 `No result.`、原因和上一份结论还算数，不写 `Finished.`，可以再问；这一轮没写完的初稿不再给看。ranch 这时顶层的 `end_reason` 仍是 `done`，要看 `rounds` 里这一轮的。
  - `Send to…` 送的总是最后一份定稿的结论，面板先前开过也会换成新的；以前送过，追问后照样能再送。
  - 铃铛每一轮结束提醒一次，没谈成的写 `Follow-up has no result` 和原因，自己叫停的不提醒。
  - 看板卡片没谈成的写 `No result`，只有跟着的场知道；只从 `ranch swarm ls` 读到的分不出来，写 `Conclusion ready`。
  - ranch 旧、`show` 里没有 `round` 时没有追问的框，别的照旧。
- **swarm 超过 10 个人时分组（P5-279，样稿 `docs/设计稿/P5-279-swarm分组/swarm.html` 的甲，ranch R97）**：11 到 30 个人由 ranch 分成几组各谈各的，再由各组组长开会写一个总结论。10 个人以内画面和命令都不变，只有开场窗口写的上限变大。
  - 开场窗口：上限是 `ranch swarm kinds` 的 `grouped_max`，没有就照旧用 `max`；主控交的建议也按它收。超过 `max` 个时多一块，写分几组、每组有谁、一共开几个，全由 `ranch swarm plan` 给，paddock 不算；名单停下 0.2 秒才问，问到之前上一份变淡。问不到时写明原因，照样能开。
  - 有没有分组只看 `show` 有没有 `groups`。圆桌页标题栏多一排标签：`All`、各组、`Leads`（组长会，开始前点不了），点前的圆点是它现在怎样。四组以内写 `Group 1`，再多或放不下写数字。
  - `All`：每组一张小圆桌，中间写谈到哪一步，桌沿是时间，在想的蓝圈、等用户的黄圈、没开起来的红圈、还没开的空心；桌下一行话。组长会在最下面，开始前是虚线，座位写组号。点桌子进那一组，点座位开那个 agent 的窗口（名字用 `show` 给的 `agent`），还没开的点不了。三组以内桌子大些，再多小些；放不下时先缩到九成，再放不下就上下滚。
  - `All` 的右边：组长会开始前是每组最新一句，点了进那一组；开始后是组长会的留言板，各组结论只给第一节的前 120 个字，`Read all of it` 去那一组看全。板上和总结论里的 `g1 #3` 点了跳到那一组的那一条；留言里的 `@g1` 写成 `@Group 1`，总结论原文不改。
  - 某一组、组长会就是现在的圆桌和留言板，是同一个页面组件换了数据，各有各的输入框和滚动位置。
  - 插话：`All` 说给整场（ranch 分给还在谈的各组，开会后给组长会），某一组里只给那组，输入框写着给谁。停：`All` 的 `Stop` 停整场，某一组里的 `Stop Group 2` 只停那组；组长会没有单独的停。解散只在 `All`，写明关几个（corral 列出的这一场的 agent 数）。追问见下一条 P5-279b；ranch 没有 R97b 时分了组的场没有追问框。
  - 结束：总结论照 P5-268 的那一页，缺哪组由 ranch 写在最前面，paddock 照原样给。总组长在开会前没了时，没有 R97b 的 ranch 看不出是谁没了，只写没谈成、各组的结论还能看。只有一组谈成时没有组长会，步骤里也不写。没谈成又一句话没说的组，桌子中间写为什么。
  - 左侧栏、往期、看板卡片、铃铛都是整场一份。左侧栏那一行下面是各组和 `Leads` 的小方块，不画每个人；有人等用户时写 `codex in Group 2 needs you`。往期里每种图标只画一个，多写 `3 groups`。刚开场还没读到时，按 agent 的 `group` 标签归到各组。
  - 读取：整场照旧一秒一次。各组的板只在圆桌露出来时读，而且只读整场说有新东西的那几组；正打开看的那一组一秒一次。一组读不到只在那一组写明，别的照常。
- **分组的 swarm 里回答总组长、追问整场（P5-279b，同一份样稿，ranch R97b）**：加在 P5-279 上的一层。10 个人以内画面和命令都不变；整场的 `show` 没有 `questions`（ranch 没有 R97b）时，没有回答框也没有追问框。
  - 总组长问用户（`questions` 里 `to` 为空、还在等）：`All` 和 `Leads` 右边的留言框上面多一张黄卡片，写着问题、还等多久、一个回答框；大字是 `The head lead has a question for you.`，左侧栏、标签页的点、看板卡片都变黄。窄窗格里先露出留言板。答了或过时自己消失。
  - 铃响一次：看到卡片或从铃打开就算看过，记号是 `<场号>?<第几问>`，和各轮结论的记号一起存在 `swarm-read.json`，旧版读到只是多几条。正看着某一组的页时不算看过，照样响。从铃打开直接落在回答框里。
  - 问主控（`to` 有名字）：写明在等谁，不黄、不响；同一个框用户也能答。
  - 没赶上（`expired`）：卡片写明没等、接着谈了，框还在，能补答，到总组长改定（`revising`）为止；追问时上次没答的又能答。几问同时没答时都列出来，正在等的在最上面，最高占页面一半，里面可滚。
  - 回答框和留言框分开：`All` 和 `Leads` 共用同一个回答框，换页、切走再回来键盘都回到答到一半的那一格，点了留言框才去留言。答完后键盘停在页面上，不落进留言框，点一下页面才回去。ranch 不收时原因写在卡片里，字还在；已经收不了而框里还有字时，卡片留着，写明没送出，点 `Clear` 才收起。
  - 某一组被叫回去再谈（`waiting_for` 是组号）：组长会那张桌子中间写 `Waiting for Group 2`，那一组的小圆桌重新亮起来，页面照追问（P5-271）的样子。板上总组长的问题标 `from the leads’ meeting`，不画成本组组长。没谈出新的就写原来的结论仍算数，不标红；这只有那一组自己的板上看得出来。
  - 追问整场：有总结论、没解散、开过组长会时，`All` 的留言板下面是 `Ask a follow-up…`，旧结论、翻页、铃都照 P5-271。某一组和组长会的页里没有。是谁追问的看组长会的板，整场的 `show` 里没有留言。
  - 总组长在组长会之前：座位按 `show` 的 `head` 画，出错红圈、等用户黄圈，悬停写原因，点了开它的窗口；等用户时和别的 agent 一样算 `needs you`。平常仍是虚线的空座。
  - 由主控的建议（P5-277）开、人数超过一桌时，`start` 带 `--advisor <那个主控的名字>`。用户自己开的不带。
- **swarm 每家几条、讨论多久能改（P5-267，样稿 `docs/设计稿/P5-267-swarm每家几条和多久/swarm.html` 的甲）**（用户 12-31：“这个能做成设置项吗？”；看过样稿：“用一行两个数那种，开工吧”）：
  - 平时用的数在 Settings › Agents 的 `Swarm`：`Turns each`（`swarm_turns`，1 到 12，默认 4）、`Discussion`（`swarm_minutes`，5 到 60 分钟，默认 20，一次加减 5），保存立即生效。范围是 paddock 定的，ranch 自己没有上限；手写的配置超出范围算写错。
  - 开场窗口先填这两个数，改了只管这一场，不写回设置。每次起 `ranch swarm start` 都带 `--turns`、`--minutes`。窗口里有题目时关掉再开，改过的数还在；没改过的跟着设置走。
  - 到了时间是组长开始收尾，最多再要 12 分钟（ranch 定的）。正在谈的那一场不能改。
- **看板卡片上开 swarm（P5-266，样稿 `docs/设计稿/P5-266-看板卡片开swarm/swarm.html` 的甲）**（用户 12-31：“如果入口在你设计的地方是不是意味着和kanban脱离了？”；看过样稿：“用标题下面一行那种，开工吧”）：加在看板和圆桌上的一层，菜单里的入口和没谈过的卡片照旧。只是显示：不改任务文件、不派活、不动栏位、不算进看板的 `needs you`、不影响 Loop。
  - 入口：Queued（含草稿）、In progress、To review 的卡片，按钮里多一个蜂巢 `Discuss in swarm`；没有编号的没有。正在谈时它是 `Open swarm`，直接去圆桌。
  - 开场窗口标题旁写任务编号，题目、目录先填好，都能改。和菜单打开的那份各记各的；同一张卡片再打开还是上次的样子，换一张就重新填。目录在这个仓库里（子目录、worktree 都算）才带 `--task <编号>`，改到外面编号就消失。ranch 太旧不认 `--task` 时在窗口里写明。
  - 卡片标题下面一行：蜂巢、说到哪、多久（在谈的从这一轮开始算，结束的从结束算），侧栏、宽看板、Loop 方框里都一样；宽看板的列窄，放不下时时间折到下一行。几场里只写最新开始的。点它到圆桌，有结论的停在结论。
  - 按 `ranch swarm ls` 的 `cwd` 属于哪个仓库加 `task` 对上，同名编号不串。目录已经不在的场（例如 worktree 清掉了）认不出仓库，不写在卡片上，往期里照样有。
  - 读取：跟着的场用圆桌已经读到的；其余只在看板露出来、切换仓库时各读一次 `ls`，最后一场不再跟着时看板正露着也补读一次。读不到时卡片上只是没有这一行。看板没露出来又没有 swarm 时一次都不跑。
  - 圆桌标题栏在场号前写任务编号，点它回 This Mac 的看板，切到那个仓库，展开收起的组，滚到那张卡片；卡片不在了就只亮出看板。
- **任务里选用 swarm 来写（P5-274，P5-274c 改）**：加在任务弹框和看板上的一层，开场还是主控照派活技能做。P5-274 原来在弹框里填拆法（样稿 `docs/设计稿/P5-274-任务里的swarm/swarm.html` 的甲），用户 2027-01-02 试过：“这个界面我觉得有点乱。不好理解”；“是不是把这个swarm限制的太死了”。新做法用户同意：“我觉得这个做法是对的。不然所谓的蜂群也就失去意义了。因为之前限制的太死了”。任务里只写要不要用；怎么分由组长到场看代码再定，在圆桌上给用户看（P5-274b）；人数和时间用 ranch 的默认，也在圆桌上调。没选 Swarm 的任务，写出来的文件和卡片跟以前一样；弹框只多一个选项、宽从 640 变 720（四个选项 640 放不下）。私人任务没有 Done by，不变。
  - 弹框：选 `Swarm` 只写一行 `执行：swarm`，正文一字不动，选项下面写 `The lead splits the work and asks you before anyone writes.`。没有 Swarm 标签，存之前不问 ranch。
  - 能不能选：打开弹框时问一次 ranch，`kinds` 里有 `build`（R98）才能选；没有、或者一时问不到，就灰掉，悬停写原因。R92 的 `build_max` 不认。已经写了 `执行：swarm` 的任务灰着也照样显示选着 `Swarm`，改别的再存不会丢，换成别的没存之前也能点回来。
  - 看板：没开工的卡片标题下多一行 `Swarm`，点它打开弹框；开工以后没有这一行，圆桌的入口还是 P5-266 那一行。Loop 照旧只送「开始做」。
  - 老任务里的「拆法」一节当普通正文：在 Write 里照原样显示，不读、不查、不改、不删；没有这一节也不算格式问题。
- **在圆桌上看几家一起写到哪了（P5-274b）**：`mode` 是 `build` 的场，圆桌左边换成一件活一行（样稿 `docs/设计稿/P5-274b-圆桌上看分工/swarm.html` 的甲，用户 2027-01-02 定）。用户要的是“我没法把控每一个agent的进度，而且我想实时的看留言板的讨论”。规矩都在 ranch，paddock 只显示、只在用户点了之后替他跑命令；讨论场的画面和命令不变。
  - 看分法：每行写做什么、谁写、等哪件，点开是细节和大概会动的文件；底部黄框写为什么这样分，能调人数和时间，`Start` 同意，`Split it another way…` 写一句话重拆。在框里改了上限再点 `Start`，先跑 `limit` 再跑 `approve`。人数调到不够这版分法用时，按钮变成 `Split it again`，只跑 `limit`（ranch 会作废这版、让组长重拆）。
  - 点的都是眼前那一版：命令带着看到的编号，ranch 说编号过期就重新读，显示新的，写明刚才没有生效，不替用户再点。
  - 写的时候：上面是收了几件、人数和时间（点它随时调上限），再是一排人，下面一行一件活；后加的写 `added later`，放弃的划掉、不算在总数里。点人去他的窗格；点开一行能单独停写它的人，停之前再问一次。写的人停下来等别人放开文件或回话时（ranch R98b），行上写 `Waiting for codex`，不黄不红，没有小马和用时，也不算在写；一边等一边写别的照旧写 `Writing`。组长要超上限时黄框写要加到多少、为什么；不答应就送「先不加」。
  - 颜色：等用户（`ask`、`needs_you`）是黄的；出错停下的（`stuck`）和没人做的写原因，是红的，不是黄的。组长问主控的用 P5-279b 的答题框，不黄、不响，用户也能答。
  - 结束后右边是 `Report`：结果在哪个分支、收了几件、没收的留在哪个分支、主仓库里多出来的改动（写明可能是用户自己改的）、组长的结论。关场和往下送在圆桌下面那一条（P5-286）。没有追问框。关场后写出哪些目录和分支没删；这份只在这次运行里有，ranch 只在 `close` 时说一次。
  - 侧栏、看板卡片、往期列表写等你看分法、写到几件、收了几件或为什么停了。等用户时卡片写 `Needs you`，不像在写。
  - 铃铛只响三种，各一次：有 `ask`（按场号加编号）、有 agent 在等用户、整场结束；用户自己在这里点停的不响。写的人出错不响，组长会处理。
- **圆桌上看得出几家在同时写、谁跟谁说了什么（P5-283）**：开工以后的圆桌换成时间线（样稿 `docs/设计稿/P5-283-圆桌看得出并行和交流/swarm.html` 的甲，用户看图选的；围着桌子坐的乙不做）。只对 `mode` 是 `build`、已经开工、ranch 记了时间（R99 的 `parts[].runs`）的场；看分法、点 `Start` 和讨论场不变。数据在 `swarm_time.rs`，画面在 `swarm_time_draw.rs`。
  - 时间线取代 P5-274b 的那一排人：一人一条，组长在最上面，从第一件开工算起，横轴一档一档地放长。每段 `runs` 一块：在写是蓝的，交了等组长看是灰的，收下是绿的，退回或离开的是空心的；正在等别人放开文件的是蓝框，只说现在，不往回补。组长那条画他在看哪件（交活到收下或退回），最后再画一段通盘检查。点名字、等用户变黄照旧。走了的人写过或说过话就留着他那条；用户、主控说过话，各多一条。
  - 一条留言一条箭头，从说的人指向他 `@` 的人，颜色是说的人；没 `@` 人的只画一个点，ranch 自己记的话不画。最近六条以外的淡掉。点箭头和点留言互相亮起，点空白处或按 Esc 取消；拖选文字、点链接不算点留言。
  - 一件活一行，和色块互相选中。用时是各段写的时间加起来，等组长看的不算；有问题的仍在下面写一行原因，退回几次放进展开的内容里。
  - 留言板抬头写谁对谁说，超过四行先收起；组长收下、退回、没合上的，在留言之间插一行小字（ranch 不记这三样；别的它自己记了，不重复）；同意分法那条收成一行 `You started the plan`。
  - 写完了，进度旁写 `24 min of writing, finished in 16`；有一件不知道时间就不写总数，照旧写 `Took 16 min`。有时间线时不画进度条。
  - 没有时间的场（R99 以前的，或 ranch 旧）整页照 P5-274b 显示，不编时间。刚点 `Start` 还没人开工的不算旧场。
- **圆桌留言换个样子，去掉左边那条线（P5-284）**：用户 2027-01-02：“我不喜欢这种设计”，“这种测边线看起来就是AI的风格”。样稿 `docs/设计稿/P5-284-圆桌留言换个样子/board.html` 的甲「头像在左」，用户看图选的；乙、丙不做。只对画时间线的场（P5-283）；讨论场、看分法、没有时间的旧场不变。
  - 留言左边一个大图标，抬头和正文在它右边对齐，平时没有底色，也没有侧边线。图标用现有的（装了自己的图片就用图片）；`You`、主控这类没有图标的，画一个圆，里面写首字母。组长收下、退回和 ranch 自己记的小字，与正文左边对齐。
  - 抬头里说的人和听的人之间是一支和时间线上同形的小箭头（圆圈、线、实心头），颜色是说的人；听的人只写名字，淡一档，名单长了就在自己那一栏里换行，不挤时间。没 `@` 人的不画箭头。选中时整块淡淡染上说话人的颜色。
  - 组长的颜色从强调色换成主题的 `agents_purple`（与底色太近时照旧挪到看得清）：他的图标、箭头、`Lead checking` 的色块和图例、留言选中的底色都跟着变。「正在写」、链接、现在线不变。和 omp 的颜色接近，用户知道，不处理。
  - `@用户` 也算说给谁听：时间线上箭头指到 `You`，抬头写 `Lead → You`，正文里和别的名字一样标出来。用户还没说过话，只要有人 `@` 过，就有 `You` 那条线。
- **看分法时，直接点名字换掉写的人（P5-285）**：用户 2027-01-02 看塔防那一场的分法时问：“现在换成split anther way，不能换agent？”；看了只能按人换的第一版样稿说：“按照你的建议的话，岂不是有可能一换就是一套”。样稿 `docs/设计稿/P5-285-看分法时直接换agent/pick.html`，用户：“可以”。只在看分法、还没点 `Start` 时有；讨论场和开工以后的画面不变。选了什么、拼什么话在 `swarm_pick.rs`，画面在 `swarm_pick_draw.rs`。
  - 上面一排 `Writers`，一人一个，写着手上是哪几件，点开选一家，几件一起换；行里点名字只换这一件，盖过整个人的。整个人换了，也能让其中一件留给原来的人，框里写 `Part 3: still claude`。选回原来那家等于没改。点行的其他地方照旧展开。
  - 只挑哪一家。换过的划掉旧名、写新名，不写模型：用哪个由组长定。整个人换的，新名字照 ranch 的叫法避开场上已有的（`codex-2`）；没换的人名字不动。
  - 能选的几家来自 `ranch swarm kinds`，第一次点开时问一次，不轮询；问不到就在菜单里写原因，下次点开再问，`Start` 照样能点。
  - 选完不送。黄框改成一条条列出改动，可以补一句话，有 `Undo` 和 `Send changes`，没有 `Start`。送出去是一句中文，走 `reject`，和 `Split it another way…` 同一条路；只换一件的，写明交给场上已有的同一家还是新开一个由组长定。没送成，选的和补的话都还在。
  - 选择只对眼前这一版分法：组长重报了，或者这次请求已经有了结果，就作废，补的那句也清掉。
- **几家一起写完以后，看得出下文，也能自己送一次（P5-286）**：塔防那一场写完时，用户：“等一下，这个塔防写完就是写完了。主控得不到任何通知之类的？”“我的意思是，kanban任务使用swarm做完之后，不想头脑风暴那样有一个send之类的？”。ranch 本来就会通知开场的主控，只是页面上看不出来。样稿 `docs/设计稿/P5-286-写完以后看得出下文/done.html` 的甲（放在下面）。只改 `mode` 是 `build` 的场结束以后；头脑风暴和写到一半的圆桌不变。
  - 圆桌下面和头脑风暴一样有一条（P5-268）：左边一行下文，右边 `Close swarm` 和 `Send to…`。报告上面不再有 `Close swarm`，也不再写“还要照常审查、合并”。
  - 下文读 `show` 的 `notice` 和 `opened_by`（ranch R101），话在 `swarm_build.rs` 的 `goes_on`：通知到了写谁接着审、几点通知的；还在等、没确认收到、不在了、没通知到、没有 agent 可通知，各有一句；没有 `notice` 或不认识的值，只写谁开的场，不猜。有没收的份时带一句几份没收，并改说“接手”，不说“审”。用户自己送过，就写送给谁、几点。关了场，后面加 `The swarm is closed.`。
  - `Send to…` 默认选开场的 agent，不要求它是主控；它不在了、或是用户开的场，照 P5-268 的办法选。送的话：`From swarm <场号>, task <编号>, on branch <分支>:`、报告全文（没有就写 `The lead wrote no report.`）、怎么查完整记录、用户的话。没写话时，开场的 agent 和这一场所在仓库的主控收到 `Please review it as usual.`，不管 `notice` 是什么；别人照旧是 `Just read it for now. …`（用户看图后定）。谁是仓库的主控在后台查，没查到以前照当时知道的送，面板上写的和送出去的总是同一句。不在了、没通知到、没有 agent 可通知时按钮才醒目。paddock 不自动重送。
  - 读取：还在等通知时照平常的间隔接着读，有了结果就不再读。之后在别处被解散，靠本来就在读的 `ranch swarm ls` 看出来，再读一次。
