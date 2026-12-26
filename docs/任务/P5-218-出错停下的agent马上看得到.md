# 任务：agent 因 API 出错停下时，马上看得到

2026-12-26，paddock/main 记。等 P5-216 做完再开工。
依据：用户 12-26：“还有一个需求是现在如果某一个agent出现api error之类的错误的时候能够实时知道吗？”；主控说明现状和分两步的建议后：“可以，新建P5-218，需求也发给ranch主控”。
依赖：P5-216

## 现状（主控查过）
- 出错停下的 agent 现在显示成 Idle，和正常做完一样。
- corral 对 Claude Code、Kimi、agy、canter 有标记：`status` 的 `last_event` 是 `StopFailure`，`state` 仍是 `idle`。paddock 没读 `last_event`。
- Codex、pi、omp 出错也报 `Stop`，分不出来；amp 没看到有标记。哪一家都没有原因。
- paddock 的 `Status::Error` 现在只表示 corral 读不到那个 agent 或版本不兼容（`agents.rs` 的 `status`、`attention.rs` 的 `problem`）。

## 要做的（第 1 步，只用现有字段）
1. `state` 是 `idle`、`last_event` 是 `StopFailure` 时，算出错停下：侧栏、收件箱、总览页都显示红色 Error，算进“需要你”。说明写 `Stopped with an error`，不编原因。
2. 一直标红、算进“需要你”，到用户给它发话（收到新输入、又开始干活）或关掉它为止；看过一次不算处理。
3. **收件箱里仍能回复它**：现在 `inbox.rs` 的 `composer` 对 Error 一律写 `Can't reply while it is in error`，那是给 corral 读不到的情况用的。出错停下的可以照空闲的一样回一句让它继续，两种要分开。
4. 出错那一轮有回复内容的，照旧能看到。

## 第 2 步（等 ranch）
- 12-26 已把需求发给 ranch 主控：出错原因；Codex、pi、omp、amp 也能认出；自动重试单独标出。字段定了再接，可以另开一件活。

## 次序
- 在 P5-216 之后、P5-217 之前：菜单栏的数字要靠这个才准。

## 用户已定
- 12-26（主控问：一直标红到发话或关掉，还是看过一次就不再算）：“一直标红，提交吧，P5-217排在后面”。

## 还没写的
- 「在哪里干活」「怎么算做完」「不要做」：等 P5-216 做完，照那时的代码补好再派。
