# 任务：聊天界面接 canter

2026-12-27，paddock/main 写，用户当天看过（“草稿没问题，提交吧”）。交给谁、几档到开工时定。
类型：功能变更
依据：用户 12-27：“接下来是接gpt，agy，pi，omp还有canter？”“那就新建几个任务吧。咱们一个个接”。读会话由 ranch 做，本件只做 paddock 这边：用真会话跑通，把看出来的问题改好。
依赖：P5-235
提示：围绕已确认的使用目标完成变更，优先沿用现有机制。

要等 ranch 把 canter 接进 `corral transcript` 并装好（需求：`docs/需求/ranch-聊天界面接其余五家.md`）。

## 先读
- `docs/任务/P5-230-聊天界面.md`，`docs/DESIGN.md` §13 的 P5-230。
- ranch `docs/CONTRACT.md` 的「corral transcript（R71）」和 ranch 接这一家的任务文件。

## 要做的
- canter 的窗格点 `Chat` 能用，和 Claude Code 的一样：看整段会话、往前翻、查找、发话、`Stop`。
- 不按 agent 名字写分支；显示名、图标用现有的那一套。
- 干活时能插话。canter 干活时插话可能排到下一轮（`queued_for_next_turn`），聊天里要看得出来。
- 工具调用、输出、思考不在 canter 公开的约定里：ranch 列出缺的字段后，写成需求给用户转 canter，补上后再接，不读约定外的字段。需求在 `docs/需求/canter-聊天界面要的会话记录.md`（12-27 转给 canter/main）。

## 开工前问用户
- canter 已经能通过 `corral answer` 回答提问和批准。要不要另开一件，让 canter 先在聊天里直接点。

## 怎么算做完
- 自己开一个 `paddock/test-…` 的 canter，用真会话走一遍：多行的话、命令和改文件、`Stop`、往前翻到头，发出去的话不出现两遍。用完关掉。
- 真会话里看出来的问题改好，各加一条测试；没有要改的代码就不改。
- 有代码改动的，跑全套测试、clippy、fmt；画面有变的，放图请用户看。
- 用户用过，说可以，再接下一家。

## 不要做
- 不在聊天里回答提问、点批准，照旧去终端。
- 真会话的内容不进仓库、测试和完成记录。
