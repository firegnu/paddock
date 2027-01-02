# 交接

本文件只记照着执行的事实：本机装的是哪一版、怎么重新打包和退回，机器和环境的长期事实，还没派的草稿，已知没修的问题。只在这些变了时更新。

- 会话经过、进度、待定的事、约定和经验由 cairn 记（接续摘要、项目的账、经验），开局自动注入；这里不重复。现在有没有进行中的活、worktree、测试 agent，去现场查（`git worktree list`、`corral ls`）。
- 设计和理由在 `docs/DESIGN.md`，每件活的经过在 `docs/任务/` 和「合并」「收尾」提交里。
- 2026-10-23 之前的版本（进度流水、「下一步」、「用户用到时顺带看」）在 git 历史里：`git log -p -- HANDOFF.md`。

## 本机安装

- 现装：`~/Applications/paddock.app` 是 P5-274b 的版本（01-02 15:23 打包，代码同合并提交 `d167767`）：任务弹框只留一个 Swarm 选项，几家一起写的场在圆桌上看分法、点同意、调上限、看进度（要 ranch 是 R98，`0c5e7e6` 已装；旧版 ranch 下 Swarm 是灰的，别的照旧）。要退回上一版时先解散几家一起写的场，再照下面的办法从 `4f8edb3` 打包（它配新版 ranch 时 Swarm 是灰的；头脑风暴照旧）。其余同 P5-274。要退回上一版时照下面的办法从 `71a2278` 打包（写了 `执行：swarm` 的任务，旧版标格式问题，文件不受影响）。其余同 P5-279b：分组的 swarm 里能回答总组长的问题、追问整场（要 ranch 是 R97b，`49da0c0` 起；旧版没有答案框和追问框，别的照旧）。要退回上一版时照下面的办法从 `ec1938e` 打包（`swarm-read.json` 里多出的 `场号?几` 无害）。其余同 P5-279：swarm 超过 10 个人时自动分组，看得到各组、组长会和总结论（要 ranch 是 R97，`1ee5e2c` 起；旧版照旧最多 10 个）。要退回上一版时先解散分了组的场，再照下面的办法从 `243b4ed` 打包。其余同 P5-277：主控能用 `paddock ctl swarm suggest` 先配好一场 swarm，用户点 Start 才开（技能要在终端里跑一次 `paddock install-skills` 才更新）。要退回上一版时照下面的办法从 `f540e91` 打包。其余同 P5-275：swarm 开场名单能定种类、模型、强度、几个（要 ranch 是 R95，`8fd9b89` 起；旧版只有原来四家、每种一个）。其余同 P5-281：swarm 的 agent 一出现就只在左侧栏的 Swarm 组里。要退回上一版时照下面的办法从 `e603391` 打包。其余同 P5-280：swarm 刚开场时左侧栏归组、圆桌直接出来。要退回上一版时照下面的办法从 `c78e184` 打包。其余同 P5-271：swarm 谈完以后在留言板下面接着问（要 ranch 是 R91，`0b13d69` 起；旧版没有追问的框，别的照旧）。要退回上一版时照下面的办法从 `e872df3` 打包（`swarm-read.json` 里多出的 `场号#几` 无害）。其余同 P5-266：看板卡片上开 swarm（要 ranch 是 R94，`251a19d` 起）。要退回上一版时照下面的办法从 `7702be5` 打包。其余同 P5-267：swarm 每家几条、讨论多久能改（设置里改过的话，配置多出 `swarm_turns`、`swarm_minutes`）。要退回上一版时先从配置去掉这两行，再照下面的办法从 `e29ce82` 打包。其余同 P5-269：swarm 谈完了在铃铛里提醒（看过的场号记在 `~/.local/state/paddock/swarm-read.json`，旧版不读）。要退回上一版时照下面的办法从 `919a7f8` 打包。其余同 P5-273：swarm 送结论时开头写明目录。要退回上一版时照下面的办法从 `2cd163a` 打包。其余同 P5-272：swarm 送结论时多一行怎么查完整讨论。要退回上一版时照下面的办法从 `5b82fbb` 打包。其余同 P5-268：swarm 谈完后圆桌下面固定一条，能把结论送给 agent、能解散，左侧栏那一行也能解散。要退回上一版时照下面的办法从 `b6d8f23` 打包。其余同 P5-270：swarm 翻看往期，左下角菜单 `Past Swarms…`。要退回上一版时照下面的办法从 `f371f9c` 打包。其余同 P5-265：swarm 圆桌页面，左下角菜单 `New Swarm…` 开场（要 ranch 是 R86，`ff8d3c5` 起；旧版退回后圆桌那格是空窗格，别的标签页都在）。要退回上一版时照下面的办法从 `5b39e9d` 打包。其余同 P5-264：总览页开着时，Browser 的网页藏起来。要退回上一版时照下面的办法从 `1191e8d` 打包。其余同 P5-262：再打开 paddock 先进总览页。要退回上一版时照下面的办法从 `b664d88` 打包。其余同 P5-260：Memphis 深色主题精调配色（P5-260），切到别的应用时不再变灰（P5-259）。要退回上一版时照下面的办法从 `afbe8cb` 打包。其余同 P5-258：总览页“我在哪个 agent”那道光从头像散开。要退回上一版时照下面的办法从 `43d71c9` 打包。其余同 P5-257：总览页固定用深夜蓝，不跟主题变。要退回上一版时照下面的办法从 `ec332e3` 打包。其余同 P5-256：没有 agent 时的那幅画，加上马群、天色、水塘和极光。要退回上一版时照下面的办法从 `84507c3` 打包。其余同 P5-255：私人任务的文件开头，按实际写是谁建的。要退回上一版时照下面的办法从 `bf8b136` 打包。其余同 P5-254：主控能用 `paddock ctl task` 看、建、改私人任务和标进度，编号自动；技能多一份 `paddock-tasks`，也由 `paddock install-skills` 装。要退回上一版时照下面的办法从 `f315629` 打包。其余同 P5-253：看板可以管不进 git 的私人任务（选了哪种、任务和进度在 `~/.local/state/paddock/kanban-private.json` 和 `kanban-private/`，旧版不读）。要退回上一版时照下面的办法从 `4aa7002` 打包。其余同 P5-252：总览页上干活的 agent，线的尽头是一匹小马，打开时从自己的起点跑过来。要退回上一版时照下面的办法从 `8731729` 打包。其余同 P5-251：左侧栏里干活的 agent，时间前面一匹小马在跑，停下时站定再淡出。要退回上一版时照下面的办法从 `7191da8` 打包。其余同 P5-250：时间前面跳四个马蹄点，图标不加圈。要退回上一版时照下面的办法从 `e04ae72` 打包。其余同 P5-249：看图答完，主控在忙时窗口说一声已记下，送到才关。要退回上一版时照下面的办法从 `37a4de1` 打包。其余同 P5-248：“我在哪个 agent”那道光从上往下淡。要退回上一版时照下面的办法从 `1260cd4` 打包。其余同 P5-247：总览页也是有事才有颜色，并标出我在哪个 agent。要退回上一版时照下面的办法从 `26ea919` 打包。其余同 P5-246：左侧栏里，我所在的 agent 那一行有一道光。要退回上一版时照下面的办法从 `3bad3af` 打包。其余同 P5-245：左侧栏里没在跑的 agent，真图标变灰。要退回上一版时照下面的办法从 `1361952` 打包。其余同 P5-244：左侧栏画本机的真图标，有事时外面加一圈。要退回上一版时照下面的办法从 `a991d71` 打包。其余同 P5-243：左侧栏再精修，平时只有深浅、有事才有颜色，Activity 的格子换成底部的远山。要退回上一版时照下面的办法从 `80ad98c` 打包。其余同 P5-241：聊天里输入框下面一直写着当前的模型和强度（要 corral 是 ranch R83，`5676dd5` 起；旧版的显示开 agent 时贴的标签）。要退回上一版时照下面的办法从 `20fca70` 打包。其余同 P5-242：一个 agent 都没有时，总览页白天画围场、夜里画星轨。要退回上一版时照下面的办法从 `64ead8a` 打包。其余同 P5-232：canter 也能聊天（要 corral 是 ranch R80，`1d07baa` 起，canter 是 P2-343，`998b8eb` 起；之前就开着的 canter 要重开；5090、gcp 上的 canter 还是旧版），代码样子的步骤名写成普通的话。要退回上一版时照下面的办法从 `f68cbe4` 打包。其余同 P5-240：聊天里干活时图标不再转，改成轻轻明暗；agy 也能聊天（P5-235，paddock 没改代码，要 corral 是 ranch R78、R79，`e7d423f` 起）。要退回上一版时照下面的办法从 `62fb3b2` 打包。其余同 P5-234：omp 也能聊天（要 corral 是 ranch R76、R77，`030ee83` 起），只改成一部分的文件写出行数，同一个文件只算一个。要退回上一版时照下面的办法从 `e334289` 打包。其余同 P5-239：corral 说没法确认收到的话（ranch R75 起给 pi 送 `!`、`/` 命令），收件箱写明白，不当成在干活。其余同 P5-233：pi 也能聊天（要 corral 是 ranch R74，`2f03ee7` 起），聊天右边那列的列表能点着跳；pi 干活时输入框写明不能插话，要 corral 给出 `supports.steer`（ranch R75，`d0320b7` 起，已装），没有就照旧。其余同 P5-231：聊天界面改成书页的样子、宽度能拖（P5-237），Codex 也能聊天（P5-231，要 corral 是 ranch R73，`803c139` 起）。要退回上一版时照下面的办法从 `e6b0ddf` 打包。其余同 P5-230：agent 窗格能切到聊天（要 corral 有 `transcript`，ranch R71，`ca1c45c` 起；没有就显示还不支持，终端照旧；5090 上的 corral 还没装这一版）。要退回没有聊天的版本时照下面的办法从 `3e27592` 打包。其余同 P5-227：左侧栏重新设计，去掉卡片框，仓库名当标题，没开 agent 的仓库排最后。要退回旧的左侧栏时照下面的办法从 `e96c65b` 打包（P5-228，有防睡眠）。其余同 P5-228：本机有 agent 在干活时不让 Mac 自动睡眠（Settings › Agents 的开关，默认开；`pmset -g assertions` 里看 `paddock: local agents are working`）。要退回上一版时照下面的办法从 `4ea1531` 打包（12-26 21:47 那版）。其余同上一版，即 P5-224 加上“主控不写会话标题、额度用完时说得更准”（没有这两处的是 `53b5ba1`，没有额度显示的是 `d9c2aad`，总览页只写编号的是 `941bcae`，收件箱看不到 agent 在问什么的是 `ca2d8aa`，没有看图验收的是 `32b86b2`，长命令不截的是 `caf18fa`，字大一些、最多 1.4 倍的是 `6f30dee`）：总览页右下角和菜单栏面板显示各家额度（要 corral 有 `quota`（ranch R68，`394d74b` 起）、canter 有 `balance --json`（P2-341），没有就不显示那一格；ranch 部署前就开着的 Claude 不报数，要重开）；收件箱里直接看到 agent 在问什么；界面的活做完在 paddock 里看图验收；总览页有语音光波；点红色按钮只收起窗口，⌘Q 才退出（Settings › General › Interface 关掉 `Menu bar icon` 时红色按钮照旧是退出）。照下面的办法从 main 打包可以退回：只有语音光波、没有 P5-220 的是 `59efded`，P5-217（菜单栏图标和面板）是 `627a6e7`，P5-218（出错停下的标红）是 `aa63aa4`，P5-219（图标换成 Lucide）是 `9e4f5bb`，P5-216 是 `b1b7ec7`。其余同 P5-216：⌘⇧O 打开总览页，时间线要 corral 有 `history`（ranch R61，`02d2060` 起），旧版 corral 只画启动到现在的细线。要退回 P5-214 时照下面的办法从 main 的 `70564f3` 打包。其余同 P5-214：New Agent 开 Claude、Codex 主控时可在 `Continue from` 选接着这个目录以前的哪个会话，默认 `New session` 照旧；Claude 默认约 30 天清掉会话记录，cairn 列表里更早的接不上，面板会提示。要退回 P5-213 时照下面的办法从 main 的 `95f9f8c` 打包。其余同 P5-213：识别、播报两侧的故障原因记进 `voice.log`（`DOWN`、`SERENA`、`EXIT`、`SPEAK_FAILED`、`SPEAK_APPLE`），paddock-voice 的 stderr 存到同目录 `voice-engine.log`；退回苹果的规则没变。要退回 P5-211 时照下面的办法从 `4273f21` 打包。其余同 P5-211：录了声纹以后，本机识别启动中、单条出错、起不来或停用都不交给苹果，丢段提示；靠配置旁的空文件 `~/.config/paddock/voice.voiceprint` 记上次 READY 有没有声纹（12-16 主控手建过一次，删掉无害，下次 READY 自动建删）。要退回 P5-210 时照下面的办法从 main 的 `996f344` 打包。其余同 P5-210：New Agent 按仓库记下上次从它开的种类、模型和强度（`~/.local/state/paddock/last-agents.json`），底边上方显示 `Last here: …`，种类菜单里那一项带 `Last`；默认值不变。还有 P5-209：Voice 开着时大主控不进左侧栏，耳朵上画它的状态点，右键耳朵或 Agent 菜单 `Show Voice Hub` 在单独标签页打开它。还有 P5-208：播报先起克隆声（`--speaker clone --effects off`），READY 前失败退回 Serena，再失败退回苹果；启动超时两边 120 秒、先读完已收到的帧再判超时；回收语音进程最多等 3 秒；侧栏麦克风按钮显示语音启动中和用的哪个声音。克隆声要 paddock-voice 2.1.0 及以上（入口 12-14 已切到 2.1.0，2.0.0 留着可退回，找 paddock-voice/main），入口是 2.0.0 时会退回 Serena。本机 Apple Development 证书签名。要退回 P5-209 时照下面的办法从 `cf07450` 打包（没有 Last here，`last-agents.json` 留着无害）；要退回 P5-208 时从它的合并提交 `6633da9` 打包（大主控照旧单列 `voice` 组）。
- 重新打包安装：在 `app/` 下 `cargo build --release`，再 `cargo run --release --example bundle -- --install`（编译目录 `.target/main`）。默认选本机 Apple Development 身份，可用 `PADDOCK_SIGN_IDENTITY` 指定；退回 ad-hoc 时会提示屏幕录制授权会失效。release 很快结束时，核对产物时间晚于合并再装。
- 退回：不留旧版。在临时 worktree 检出要退回的提交，照上面打包安装（编译目录用这个 worktree 自己的子目录）。旧版读不了新配置：P5-90 之前不认 `[[machines]]`，P5-120 之前不认预设里的 `sandbox` 字段，P5-205a 之前不认 `read_replies_aloud`、`voice_summary_command`，P5-267 之前不认 `swarm_turns`、`swarm_minutes`，退回前先从 `~/.config/paddock/config.toml` 去掉。
- paddock ctl：`~/.local/bin/paddock` 链到 app 里的程序，重新打包不用重建。技能正文改了要重跑 `paddock install-skills`（装在 `~/.claude/skills/paddock`、`~/.agents/skills/paddock`、`~/.gemini/config/skills/paddock`），开着的 agent 重开才看到。
- 语音（P5-205a）：本机配置 12-14 是 `read_replies_aloud = true`（Settings › Voice 开着）和 `voice_engine = "~/.local/bin/paddock-voice"`（P5-207a，开 Voice 时走本机语音；删掉这行就回到苹果）。本机语音的事件日志在 `~/Library/Logs/paddock/voice.log`（P5-207c，不含文字和声音；P5-213 起含两侧故障原因），paddock-voice 的 stderr 在同目录 `voice-engine.log`（P5-213，各超 1 MB 轮换成 `.1`）。每条摘要跑一次 `canter exec`，在 canter 里留一个会话（标签 `purpose=paddock-voice`，canter 30 天自动清），`canter stats` 里会看到。几个 paddock 窗口进程靠 `~/.config/paddock/voice.lock` 只让一个出声。
- 语音输入（P5-205b）：本机中文识别要先在系统设置 Keyboard › Dictation 打开听写（语言含 Chinese (Mandarin – China mainland)），没开会念“请在系统设置的键盘里打开听写”。语音大主控是 corral agent `voice/hub`（`--label voice=hub`，`canter --yolo`，工作目录 `~/.config/paddock/voice/`，规矩 `AGENTS.md` 由 paddock 从 `app/assets/voice/AGENTS.md` 写入，大主控要重开才读到新规矩）；paddock 只开它、从不停它。给 canter 送话要 corral c21fb1f（ranch R59）或更新，更早的每句都误报 `not_delivered`，paddock 会念「无法确认大主控收到这句话」。静音状态是 `~/.config/paddock/voice.muted` 文件（有就是静音，跨窗口、跨重启）。
- 本机语音模型的调研资料（P5-207；paddock 实际用的是 paddock-voice 装好的模型，见下一条）：`~/Developer/personal_projs/paddock-worktrees/.voice-lab/`，约 21 GiB，不进仓库。里面有 speech-swift v0.0.30、sherpa-onnx v2.0.4 的发行包，选定的 Qwen3-ASR 0.6B 8bit、Qwen3-TTS 0.6B CustomVoice BF16（Serena），落选模型，试听和实测结果。用法、版本和离线加载的坑见 `docs/调研/P5-207-语音识别和播报改用本机模型.md`。用户说暂时不删；落选模型以后可以清。
- 本机推理程序 paddock-voice（P5-207a 起调用它，做法见 DESIGN「本机语音引擎」）：`~/.local/bin/paddock-voice` 12-16 由用户切到 2.2.0（V11，声纹改用 WeSpeaker，人声不足 1 秒回 `speaker_mismatch`；协议仍是 v2，带声纹，声纹已录；播报用克隆声）。2.1.0、2.0.0、1.0.4、1.0.3 都留着可退回，例如 `ln -sfn ~/.local/share/paddock-voice/2.1.0/paddock-voice ~/.local/bin/paddock-voice`，切完关掉再打开 Voice。入口是 2.0.0 时播报会退回 Serena。P5-207b 之前的 paddock 只认 v1，退回那种 paddock 前要先切回 1.0.4。切版本、退回旧版照 `~/Developer/personal_projs/paddock-voice` 仓库的说明，或 `corral send` 请 paddock-voice/main 切，那边由它自己的主控管；模型约 3.3 GB 在 `~/.local/share/paddock-voice/models/`。paddock 只照它的 `docs/协议.md`（v2，也认 v1）调用。
- 本机配置 `~/.config/paddock/config.toml`：写着 `frame_opacity = 2`（默认已是 0，Settings 点 `Reset to 0%` 才跟默认）；有一台 `[[machines]]`（见下面 5090）。
- paddock 从程序坞打开时用 `$SHELL -l -c` 取 PATH，不读 `~/.zshrc`：只加在 `.zshrc` 里的 PATH，paddock 和它起的 corral 都看不到。kimi 的 `~/.kimi-code/bin` 11-03 已从 `~/.zshrc` 挪到 `~/.zprofile` 末尾（P5-196，两份备份 `*.bak-20261103-171855`）；kimi 升级若又往 `.zshrc` 加这一行，删掉即可。
- 种类真图标在 `~/.config/paddock/icons/`（来源见同目录 `SOURCES.txt`），不进仓库；没有时退回仓库里的单色剪影。其中 `canter.svg` 是 rein Dock 图标的白底黑马蹄（P5-204，rein/main 为用户画的）；之前的绿底小马在废纸篓 `canter-pony-P5-198.svg`。
- canter 自带 Seatbelt 沙箱，corral 不报。canter P2-198（`0df5703`）起，`canter --yolo` 和 `canter exec --yolo` 打开的会话不套这个沙箱，不管 `~/.canter/config.json` 怎么写；不带 `--yolo` 仍按配置（默认开）。paddock New Agent 的 canter 预设就是 `canter --yolo`，派活也用 `--yolo` 起，就能写 worktree 外的编译目录、开 PTY。要装上新版 canter 并重启 canter 服务端才生效；旧版下 `--yolo` 不关沙箱，派出的活只能写自己的 worktree、开不了 PTY（P5-198 时编译目录放进 worktree，终端测试由主控在墙外补跑）。详见 canter `docs/DESIGN.md`「沙箱（P2-123）」allowAll 那条。

## 依赖的外部命令

- `corral`、`ranch`、`fence`、`pony` 由 ranch 部署，现装哪一版、怎么退回看 ranch 的 `HANDOFF.md`（或 `corral --version`）。paddock 只调它们的公开命令；部署由用户在普通终端里跑。
- cairn：本仓库已 `adopt`。Claude Code（`~/.claude/settings.json`）和 Codex（`~/.codex/hooks.json`；直接启动的 Codex 要到 `/hooks` 里信任）都装了 hook。paddock 调的是 cairn DESIGN §7.1 的公开命令：`status --json`、`show [<ID>] --json`、`list --json`、`adopt`。0.7.0 的数据库是版本 5，0.6.x 读不了，退回要换回备份。退出：`cairn unadopt`；卸掉：`cairn uninstall --agent claude|codex`。

## 5090（用户的 Linux 实测机，主机名、地址不进仓库）

- 本机配置里的 `[[machines]]` 名字是 `5090`，ssh 别名在本机配置里。
- 远端 corral 是 `$HOME/.local/bin/corral`（ranch 部署）；非交互 ssh 的 PATH 里没有，要用绝对路径。在远端开 pi 要经远端 `zsh -l` 跑 `corral start`（pi 在 nvm 下）。
- 那台机器上只用 pi、omp，不跑 Claude Code、Codex，pi、omp 也不委派活（暂时的，放开以用户明说为准）。

## 仓库

- `origin` = `github.com/firegnu/paddock`（public）。推送前跑 gitleaks，截图、主机名、私人数据不进提交。
- 仓库顶层 `.fence.toml` 放行 `paddock-worktrees/.target`，套墙的 agent 不用再带 `CARGO_TARGET_DIR`。
- 分支 `p5-131b-kept`（agy 落选的 P5-131b）按用户 10-17 定留着，不删。

## 主控操作要记得

- 自己做的小活：建 worktree 后 `cp -cR ../paddock-worktrees/.target/main ../paddock-worktrees/.target/<分支>`（APFS 克隆）给它一份编译目录，收尾一并删掉。
- `corral start --unique` 会给名字加 `-1`，后续用返回的名字。新 worktree 第一次开 Codex 会卡在“是否信任这个目录”，要用户去点。
- `send --after` 的第一个参数是收件人（`corral send "$CORRAL_NAME" … --after <对方>`），没有撤销提醒的命令。提醒可能在合并之后才到：`corral status` 的 `state_started` 没变就是旧提醒。
- 派出去的 agent 停在提问对话框（`blocked`、`last_tool` 是 AskUserQuestion）：`corral read` 看问题，`corral keys <名字> "text:…"` 再 `corral keys <名字> enter` 把回答送进去（`esc` 关掉对话框后 `send` 仍会被退回 7），之后重新挂提醒。
- 关 agent 前确认它 idle、`attached` 为 0（paddock 窗口里显示着的会是 1）。
- 起测试窗口用临时 HOME 和假 corral；临时 HOME 不隔离 corral，要单独设 `CORRAL_HOME`，放 `/tmp` 下的短目录（socket 路径有长度上限）。

## 还没派的草稿（主仓库工作区里未提交，看板显示 DRAFT，提交时按路径 `git add`）

- `docs/任务/P5-54-选中内容送给agent.md`（优先：低）：Browser 选中元素、Changes 选中 diff 写上要怎么改后送给 agent；主控提议拆成 P5-54a Changes、P5-54b Browser，用户还没表态。
- `docs/任务/P5-115-用corral和cairn的仓库规矩统一.md`：范围、做法、验收都没定。
- `docs/任务/P5-146-把终端拆出去做自己的终端.md`（优先：低）：长期想法。
- `docs/任务/P5-149-终端按命令分段.md`（优先：低）：不排期。
- `docs/任务/P5-261-尝试引入swarm.md`：swarm 的总草稿，分几步做；圆桌页面（P5-265）已落地。

## 已知没修的（不主动追，碰到再看）

- 语音（12-16 晚，paddock-voice 2.2.0 加 P5-211 分支版）：声纹误拒多（22:29 起有人声的 23 段只放行 4 段，2.1.0 时 13 段放行 6 段；很多短段真正说话不到 1 秒）；克隆声播报进程两次自己消失，paddock 改用苹果念到下次开 Voice，原因不明（当时 `voice.log` 不记播报出错原因、子进程 stderr 被丢掉；内存充足、没有崩溃报告。12-18 装的 P5-213 版起两样都记，再出现时先看 `voice.log` 的 `DOWN`/`EXIT` 和 `voice-engine.log`）。长段被切开后，后半段被拒会连前半段已识别的文字一起清掉（P5-207b 起就这样）。用户说有时间再收拾。12-18 用户说声纹在嘈杂、多人叠加说话时基本不起作用（家里、办公室、咖啡厅都有），已交给 paddock-voice/main 调研「过滤器」（目标说话人提取），方案由它直接给用户；P5-212 打断等这件。
- 强制退出 paddock、点 Dock 上多出来的 paddock／`exec` 图标，会把从 paddock 里开的 agent 一起结束（P5-52，同一个 coalition）；⌘Q 没事。从程序坞菜单“退出”或注销时不问运行中的 shell（GPUI 拦不住）。暂停 agent 时 Claude Code 的 `caffeinate` 断言仍在，Mac 不会睡。
- 收件箱回复以 `-` 开头的送不出去（P5-87，要 ranch 把 `corral send … --` 写进公开约定）；agent 输入框里有没提交的字时，回复会接在后面一起提交。
- 远程（P5-90）：断网、断线、重连没测过（不做断网测试）；退出时正在跑的远程查询可能多留最多 15 秒；只读条靠 `attached` 总数判断，多个客户端时可能过早消失。
- Settings：编辑时直接关窗口，改动不提示就丢；编辑框不自动滚到光标处（P5-119）。Dispatch 换选别的格子时没保存的改动直接丢（P5-161）。
- 主题对比度（P5-188 查出）：深色的 Catppuccin Mocha 右侧栏 `agents_dim` 对终端底 4.44:1、Tokyo Night `agents_dimmer` 2.88:1，新测试只查浅色主题；浅色主题的强调色、代码关键字、光标、选区 P5-190 已修；Dune Light 的强调色仍约 4.0–4.4:1（压深会等于它的绿色）。P5-190 没做的：浅色主题黄色偏棕、Changes 字符串和数字色太近、agent 种类单色图标在浅色卡片上偏淡、Tokyo Night Day 类型名和函数名几乎同色。
- 标签（P5-165）：终端信号的琥珀内光在标签和面板交界处没让开；从右边那块放大的几帧里标签会短暂画回胶囊。
- 终端：进度条和响铃让输出多过一遍 VTE 解析（P5-148b）；浮层淡出约 84 ms 内仍接点击；同步输出超时、连字、按窗格字号、终端图片和着色器用户 10-20 定不做（P5-143）。
- 动效：卡片滑动时分组标题和托盘直接跳（P5-154）；Loop 里 Now 的转圈不跟“减弱动态效果”（P5-158，用户：“先这样”）。
- GPUI 中文“最多几行”截断会估窄：Cairn 摘要已改（P5-137a），看板标题、收件箱可能也有。
- P5-131a：格子图存失败不重试；菜单两句提示只显示前一句；存失败后再选已在列表里的仓库不重试保存。
- 测试：`control::transport_tests::directory_swap_between_last_check_and_bind_is_rejected` 全套并行跑时偶发失败（P5-170 碰到一次），单跑和重跑都过。
- 测试：`shell_marks` 的 `bash_theme_resetting_ps1_after_paddock_keeps_command_marks` 偶发失败（P5-228 审查碰到一次）：Homebrew bash 自己打印一行 `child setpgid (…): Operation not permitted`，混进比对的画面；单独重跑 6 遍都过。
- 零碎：`cairn_view.rs` 的 `styled` 和 `kanban_view.rs` 里那份重复；右侧栏最窄 426 嫌宽（P5-55）；Cairn 记录点开不自动滚到它、行没有悬停底色（P5-79）；名字签在查找条开着时可能盖住它、窄窗格里右端被裁（P5-77）；任务弹框正文写到框底不滚、开着换主题不变色（P5-60b）；New Agent 弹出框不能用键盘上下选（P5-37）；看板切仓库的菜单没有滚动、Kept 里暂时不在的目录会被去掉、列表存不进去不提示（P5-85）；Drop task 的原因输入框全看板只有一个（P5-86）；同名仓库上级目录缩短后可能一样（P5-105）；`paddock ctl open --prompt … -- amp` 会被 corral 拒（P5-98）；卡片悬停不做渐变（P5-51）；DESIGN §13 的 P5-20 条重复了一遍。
