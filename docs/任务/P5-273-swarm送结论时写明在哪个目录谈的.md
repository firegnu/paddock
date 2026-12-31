# 任务：swarm 送结论时写明在哪个目录谈的

2026-12-31，paddock/main 写，用户当天说直接做。
类型：功能变更
依据：用户 12-31 真送了一场后问“对于一个任务而言够不够”；主控查出缺目录，用户：“你直接把这个做了了吧。也就几分钟。”
执行：主控
（理由：只在开头多拼几个字，派出去比自己做还费事。）
需要 ranch：否

## 为什么
结论里的文件都是相对路径，送给别的仓库的主控时，看不出说的是哪个仓库。

## 在哪里干活
- worktree：`/Users/firegnu/Developer/personal_projs/paddock-worktrees/p5-273-swarm-directory-line`，分支 `p5-273-swarm-directory-line`（已从 main 建好）。

## 要做的
- 开头改成 `From swarm <场号> in <目录>, “<题目>”:`，主目录写成 `~`；没有目录时照旧。初稿也一样。面板预览跟着变。

## 怎么算做完
- 先改测试看它红，再改代码；`cargo test --all-targets`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check` 都过。
- 看一张 `Send to…` 的图。
- `docs/DESIGN.md` §13 P5-268 那条跟着改。

## 不做
- 送出的话里别的都不动。
