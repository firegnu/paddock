---
name: paddock-tasks
description: 本机仓库的私人看板。用户提到看板、Kanban、任务、记下来、排上、做哪一件或指定任务编号时，用它查询、记录或更新进度。Shared in Git 的仓库按仓库自己的规矩做。
---
<!-- paddock-skill: 1; 由 paddock install-skills 写入 -->

## 先看当前仓库

在自己的仓库或它的 worktree 里运行 `paddock ctl task list`。看返回的 JSON，先查有没有相同的任务。读详情用 `paddock ctl task show GM-3`，看正文、优先级、依赖、等用户的原因和 Loop。只问进度或做哪一件时，先回答用户。

- 返回 `shared_in_git` 就停用这份技能，照该仓库的约定读写 `docs/任务/`。如果已知是 Shared in Git，直接按该仓库的规矩做。
- 返回 `choose_tasks`，请用户先在看板选 Private 或 Shared in Git。认不出调用者、目录不符或 paddock 没开，说明原因，别猜仓库、换身份或另开实例。只在本机用，不读写 paddock 内部文件。
- 写操作要核对 `ok` 和返回的编号。遇到 `uncertain`，用 `paddock ctl request 请求编号 --instance 实例编号` 查结果。重试要用原参数和同一个 `--request-id`，避免重复建任务。

## 把对话写成私人任务

用户想记下或排上、查过没有重复时，用简短标题新建。正文保留用户原话，交代背景、对象、现状、已定范围、要做的和怎么算做完。写到没参加这段对话的人也能接手。把没定的事单独写明，不自行补验收条件。例如

```sh
paddock ctl task new --title '导出查询结果' --priority high --file - <<'TASK'
## 用户原话
“我要把当前筛选的订单导出 CSV。”
## 要做的
订单页已有日期和状态筛选。导出时使用当前的筛选条件。
## 怎么算做完
导出的 CSV 只含符合这些条件的订单。
TASK
```

- 也能用 `--file 路径` 读长正文。单条 JSON 最多 64 KiB。编号自动给，新任务直接进 Queued。优先级是 high、medium（默认）、low，等另一件用 `--waits-for GM-2`。
- 只改 Queued。先 show，再用 `paddock ctl task edit GM-3 --title '新标题' --waits-for none` 等修改指定字段。换正文要传完整正文，`none` 清除依赖。

## 报进度

- 用户在对话里说“做 GM-3”，先看全文和依赖。还在 Queued 就用 `paddock ctl task start GM-3` 标 In progress。已从看板收到任务就直接按仓库规矩自己做，不派人。
- 需要用户决定时，运行 `paddock ctl task ask GM-3 '请确认导出哪些列'`，并在对话里问用户。答复后用 `paddock ctl task ask GM-3 --clear` 清掉。
- **自己做完只到 To review**。运行 `paddock ctl task review GM-3 --plan plans/export.md`，没有计划文件就省去 `--plan`。也可在回复末尾写一行 `Plan: plans/export.md`（可省），最后一行单独写 `DONE GM-3`。
- **只有用户在对话中明确认可这件成果（如“可以”“收尾吧”）后**，才运行 `paddock ctl task done GM-3`。Loop 开着时会继续下一件。
- 只有用户能点 Start 给主控送话、开关和调整 Loop、Drop、删除任务。命令里的 start 只标进度。
