# paddock 需求：corral transcript 接其余五家

2026-12-27，paddock/main 写，给 ranch/main。

## 来源
聊天界面（P5-230）装好后，用户当天在聊天里用过，“看起来很cool啊”，接着问：“接下来是接gpt，agy，pi，omp还有canter？”主控建议按难易排、一家一家来，用户：“那就新建几个任务吧。咱们一个个接”。

## 要什么
`corral transcript` 和 `supports.transcript` 接这五家，一家一件，顺序：

1. Codex
2. pi
3. omp
4. agy
5. canter（用户 12-27 改到最后：“要不最后再接canter？”，它要先补公开约定）

- 沿用 R71 的命令、字段和退出码，不为某一家加字段。对不上的写在 ranch 的文档里；真要改公开格式，先告诉 paddock。
- 一家一个适配器，公用部分不写某一家的名字（用户 12-27 的原话见 R71）。
- 接一家、装好、paddock 用真会话跑过、用户用过，再接下一家。用户随时可能停。
- `answer` 不在这几件里。

## 我看到的（只看了记录的结构，没查 ranch 的代码，以你查的为准）
- Codex：`item_completed` 里各种条目都有，R71 时你们已经对过。
- canter：公开约定（canter `docs/DESIGN.md`「会话记录的公开读取约定（P2-281）」）只保证用户和模型的消息，工具、输出、思考都不在内。要显示这些，得 canter 先扩约定。接到它时请列出缺哪些字段，paddock 写成需求交用户转给 canter，不要直接读约定外的字段。
- pi、omp：都是 `~/.pi/agent/sessions`、`~/.omp/agent/sessions` 下的 JSON 行，外形很像。
- agy：对话目录里有 `transcript.jsonl` 和 `transcript_full.jsonl`，你们的钩子已经在读。

## 现在请做的
先只写第一件 Codex 的任务文件给用户看，看过再派。后面四件等前一件用过再写。
