# paddock 需求：canter 把会话里的步骤写进公开读取约定

2026-12-27，paddock/main 写，用户当天同意转给 canter/main。
依据：ranch/main 12-27 对着 `corral transcript` 的统一格式列的清单（canter `84125ca` 的约定和类型定义，加本机 233 份 `events.jsonl` 的结构统计，没看内容）。

## 要的结果

paddock 的聊天界面能像看 Claude Code、Codex、pi、omp、agy 那样看 canter：说过的话，加上每一步读了什么、改了什么、跑了什么、成没成、用了多久，点开能看改动和输出。读会话由 corral 做，paddock 只调用 corral。

现在的公开约定（canter `docs/DESIGN.md`「会话记录的公开读取约定（P2-281）」）只保证用户消息和模型消息。要的内容 canter 差不多都已经在记，**缺的主要是承诺；目前看到要改程序的只有第一节第 1 条**。怎么做、字段叫什么由 canter 定，下面的名字是现在记录里的。

## 一、没有就接不了

1. **会话文件在哪**。约定只说钩子的 `transcript_path` 指向它，corral 接 canter 不用钩子，读的是 `--session-file` 写的文件，里面只有 `sessionId`、`cwd`、`stateDir`。两个办法选一个：在那个文件里加会话文件的路径（建议），或承诺 `<stateDir>/sessions/<sessionId>/events.jsonl`。
2. **工具的开始和完成**：`item.started`、`item.completed` 用同一个 `item.id`，完成行带全部字段。请写明 id 在会话内唯一、不变；同一 id 可能有两行开始（本机 27 次，都是自动批准的命令），以后一行为准；一轮结束时不留没完成的工具。
3. **是哪种工具、对什么做**：
   - `commandExecution`：`command`、`cwd`
   - `fileRead`：`path`、`startLine`
   - `fileChange`：`changes[].path`
   - `webSearch`：`query`；`webFetch`：`url`
   - `mcpToolCall`：`server`、`tool`、`arguments`
   - `collabAgentToolCall`：`tool`、`prompt`、`agents`
   - `plan`、`userInput`、`backgroundCommandAction`、`mcpToolSearch`、`astGrep`、`planProposal`：只要类型名和 `status`
4. **状态**：`inProgress`、`completed`、`failed`、`declined`、`blocked`、`interrupted` 各是什么意思，不认识的值怎么处理。
5. **用时**：用开始、完成两行的 `timestamp` 相减，不用加字段。`durationMs` 请写明等批准的时间算不算在内。
6. **输出**：`commandExecution` 的 `aggregatedOutput`、`exitCode`；`fileRead.content`；`webFetch.result`；`mcpToolCall.result`；`webSearch` 的 `results`、`error`。
7. **改文件**：`fileChange.changes[]` 的 `path`、`kind`（`add`、`delete`、`update`，`update` 带 `movePath`）、`diff`（统一格式，行数由 corral 数）。请写明 `failed`、`declined` 时 `changes` 是想改的还是真改到的，`apply_patch` 只改成一部分时怎么记。
8. **一轮怎么结束**：`turn.completed` 的 `turn.status`（`completed`、`interrupted`、`failed`）和 `turn.error.message`。现在的约定只盖住写到一半被打断的情况。

`seq` 递增、文件只追加、回退和撤回已经在约定里，够用。

## 二、有了更好，建议一起带上 1 到 4

1. 思考：`reasoning` 的开始和完成两行，不要正文，只显示想了几秒。
2. 压缩：`contextCompaction`，以及失败怎么认。
3. 后台命令：原来那条先记成完成，之后 `backgroundCommand.updated` 用 `command.itemId` 指回它，带 `running`、`exitCode`、`completedAt`。没有它，后台命令会一开始就显示成功。
4. 用户的 `!` 命令：`commandExecution` 的 `source: "userShell"`。没有它，会显示成 agent 跑的。
5. 用户发的图片：`userMessage.content` 里的 `localImage`，只用来数有几张。
6. 审查轮：`turn.started` 的 `turn.review`。没有它，整段审查材料会显示成用户说的话。
7. 子 agent 做完的消息：`backgroundEvent` 的 `text`、`agent`。

不用做：模型调用时的工具原名、`modelRetry`、`/` 命令的记录；`item.delta` 由 corral 跳过。

## 三、请 canter 写明的

- 插话（一轮里第二句用户消息）在哪一行出现，会不会重复。本机记录里没有例子。
- 压缩、整轮失败在记录里的样子。同样没有例子，只看了类型定义。
- 这些承诺对老会话算不算数，还是只对新版写的会话有效。

## 约束

- 沿用 P2-281 的规矩：对外公开、只加不改，读取者跳过不认识的。
- 请给承诺的部分加上测试，免得以后改坏。
- 不改用户现在用 canter 的方式。

## 不在这次里

在聊天里直接回答提问、点批准：corral 已经能做（`interaction.request`、`corral answer`），paddock 另立一件。

## 接着怎么走

canter 评估、写任务文件给用户看 → 做好装上 → ranch 接 `corral transcript` → paddock 用真的 canter 走一遍（P5-232）。
