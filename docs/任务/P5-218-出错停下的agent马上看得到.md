# 任务：agent 因 API 出错停下时，马上看得到

2026-12-26，paddock/main 记。P5-216 已做完；等 ranch 的 R63 部署好再开工。
依据：用户 12-26：“还有一个需求是现在如果某一个agent出现api error之类的错误的时候能够实时知道吗？”；主控说明现状和分两步的建议后：“可以，新建P5-218，需求也发给ranch主控”。
依赖：P5-216

## 现状（主控查过）
- 出错停下的 agent 现在显示成 Idle，和正常做完一样。
- corral 对 Claude Code、Kimi、agy、canter 有标记：`status` 的 `last_event` 是 `StopFailure`，`state` 仍是 `idle`。paddock 没读 `last_event`。
- amp 也报 `StopFailure`（ranch 主控 12-26 更正，原来这里写的“没看到有标记”不对）。
- pi、omp 出错报 `Stop`，分不出来。Codex 出错后**一直显示 `working`**（ranch 主控实测；原来这里写的“也报 `Stop`”不对），在 paddock 里会一直是在干活。R63 部署后这三家都改报 `StopFailure`。
- 现在哪一家都没有原因，R63 部署后才有。
- paddock 的 `Status::Error` 现在只表示 corral 读不到那个 agent 或版本不兼容（`agents.rs` 的 `status`、`attention.rs` 的 `problem`）。

## 要做的

### 第 1 步：只用现有字段
1. `state` 是 `idle`、`last_event` 是 `StopFailure` 时，算出错停下：侧栏、收件箱、总览页都显示红色 Error，算进“需要你”。说明写 `Stopped with an error`，不编原因。
2. 一直标红、算进“需要你”，到用户给它发话（收到新输入、又开始干活）或关掉它为止；看过一次不算处理。
3. **收件箱里仍能回复它**：现在 `inbox.rs` 的 `composer` 对 Error 一律写 `Can't reply while it is in error`，那是给 corral 读不到的情况用的。出错停下的可以照空闲的一样回一句让它继续，两种要分开。
4. 出错那一轮有回复内容的，照旧能看到。

### 第 2 步：显示原因（接 ranch 的 R63）

12-26 ranch 主控通知：用户已同意，R63 已派出，还没部署。以部署后 ranch 的 `docs/CONTRACT.md` 为准，下面是任务书里的约定。

- `corral status` 多一个 `failure`：最近一轮出错停下时是 `{"category","message","truncated","at"}`，其他情况是 `null`；下一次新输入后清成 `null`。
- `category`：`limit`（限额、限速、欠费）、`auth`（登录、权限）、`network`、`server`、`request`（请求被拒，如太长、模型不存在）、`unknown`。
- `message`：报错第一行，最多 200 字，可能是 `null`。像密钥的部分已去掉，但不保证一个不漏：**只在本机界面上显示**，不念出来、不写日志、不送给别的 agent、不放进提交和截图。
- 界面上把 `category` 写成一句短的英文，有 `message` 时再给原文；`unknown`、没有原因或旧版 corral 没有这个字段时，仍写 `Stopped with an error`，不猜。
- Codex 的出错要有人查 `status` 才认得出。paddock 每次刷新都对每个 agent 查一次（`corral.rs` 的 `json(&["status", …])`），不用改查法。

等 R63 部署好，两步一起做（用户 12-26：“218依赖的ranch还没改完呢”）。

### 不在这件里
- 正在自动重试的单独标出：ranch 记了草稿 R64，还没做。能给第几次和多久后再试的只有 Claude Code、omp、canter；pi 只能给第几次；Codex、amp、agy 给不了；Kimi 没查清。

## 次序
- 在 P5-216 之后、P5-217 之前：菜单栏的数字要靠这个才准。

## 用户已定
- 12-26（主控问：一直标红到发话或关掉，还是看过一次就不再算）：“一直标红，提交吧，P5-217排在后面”。

## 还没写的
- 「在哪里干活」「怎么算做完」「不要做」：等 P5-216 做完，照那时的代码补好再派。
