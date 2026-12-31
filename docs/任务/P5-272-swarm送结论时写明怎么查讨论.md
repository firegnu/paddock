# 任务：swarm 送结论时写明怎么查完整讨论

2026-12-31，paddock/main 写，用户当天同意现在就做。
类型：功能变更
依据：用户 12-31 问“发送的话，如果我社么都不写的话，是不是主控也能拿到中间讨论的细节和结论？”；看过建议（多带一行查讨论的命令，现在就做）：“我也是这个意思。”
执行：主控
（理由：只多拼一行字，派出去比自己做还费事。）
需要 ranch：否

## 为什么
`Send to…` 只送题目和结论，不送留言。开头有场号，但没写怎么查；结论里又常写“见 #7”，别的仓库的主控看不懂。

## 在哪里干活
- worktree：`/Users/firegnu/Developer/personal_projs/paddock-worktrees/p5-272-swarm-discussion-line`，分支 `p5-272-swarm-discussion-line`（已从 main 建好）。

## 要做的
- 送出的话在结论（或初稿）后面、用户的话前面，多一行 `To read the whole discussion, run: ranch swarm show <场号>`。
- 面板上的 `What goes` 预览也有这一行。

## 怎么算做完
- 先改测试看它红，再改代码；`cargo test --all-targets`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check` 都过。
- 看一张 `Send to…` 的图。
- `docs/DESIGN.md` §13 P5-268 那条跟着改。

## 不做
- 不把留言一起送过去：一场二十来条，会占掉对方不少上下文。
