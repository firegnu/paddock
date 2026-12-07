# 任务：canter 的图标换成 rein 的马蹄

2026-12-07，paddock/main 自己做。
路由：轻档自做，不问路由（主控判断：只换一张剪影、本机换一张彩色图标、改几处说明，改动点能一条条列出来）
类型：样式／文案调整
依据：用户 12-07 要求把 canter 的图标换成马蹄，具体样子问 rein/main；rein/main 的回答见「查到的」。本轮只换图标，品牌色不动。
执行：主控

## 用户原话
- 12-07：「有一个事情，paddock中canter的图标。你换成马蹄的那个。具体的，你可以问rein的主控」（附截图：收件箱里 rein/dev-p3-103-1（canter）的头像是绿底卡通小马）

## 查到的
- rein/main 的回答：
  - 马蹄是 rein Mac 版 Dock 图标用的那只：`rein/Rein/macOS/MacIcon.icon/Assets/horseshoe.svg`。单色 `#111111`，叠了一道白色槽线和 8 个白色方钉孔（白色是盖上去的图形，不是镂空）；SVG 本身透明，`viewBox 0 0 100 100`，前倾 14°；Dock 上的白底来自同目录 `icon.json` 的 `fill: solid white`。用户当时定的是「不要颜色就是白底+黑色马蹄」。
  - 出处：rein/main 12-06 照用户要求手写的路径，没用别处素材，没有第三方许可；rein 仓库是私有的 `firegnu/rein`。
  - 单色剪影没有 SVG 文件；rein 侧栏顶上的 `HorseshoeMark`（`rein/Rein/macOS/SidebarLayout.swift` 第 225 行起，无障碍标签就是 `canter`）是同一只马蹄去掉槽线，钉孔用 even-odd 真镂空，放大 1.12 倍。
- 现在 paddock 里：仓库剪影 `app/assets/kinds/canter.svg` 是小马头（P5-198）；用户本机彩色图标 `~/.config/paddock/icons/canter.svg` 是较深绿底小马头。P5-195 刚接入时剪影本来是一只马蹄铁，P5-198 才换成小马。

## 在哪里干活
- worktree：`../paddock-worktrees/p5-204-canter-horseshoe`，分支 `p5-204-canter-horseshoe`（已从 main 建好）。

## 要做的
1. 仓库剪影 `app/assets/kinds/canter.svg` 换成 `HorseshoeMark` 那只马蹄：同样的路径、钉孔、前倾 14°、放大 1.12 倍，`fill-rule="evenodd"` 让钉孔镂空，没有槽线。
2. 本机彩色图标 `~/.config/paddock/icons/canter.svg` 换成 rein Dock 图标的样子：满格白底，`horseshoe.svg` 原样（黑马蹄、白槽线、白钉孔）。不进仓库，`SOURCES.txt` 那一行改成来源 rein。
3. `app/assets/kinds/README.md` 的 canter 一行和那段说明、`docs/DESIGN.md` P5-195 的图标一条改成马蹄，写明出处是 rein/main 为用户画的。
4. 品牌色（各主题的 `canter` 绿色）不动。

## 不做
- 不改 rein 仓库。
- 不改图标的加载规则和别家的图标。

## 怎么算做完
- 用户在 paddock 里看到 canter 的图标是马蹄。
- `kind_icon` 的测试照旧通过；合并前照项目规矩跑全套检查。

## 用户确认
- 12-07 主控给出上面的做法，并问马蹄进公开的 paddock 仓库行不行（rein 是私有仓库）；用户：「可以」。

## 完成记录
- 做了什么：仓库剪影 `app/assets/kinds/canter.svg` 换成 rein `HorseshoeMark` 那只马蹄：马蹄路径照 rein 的 `horseshoe.svg`，钉孔按 `HorseshoeMark` 的尺寸（5.2×3.6，圆角 0.6）和各自角度算出坐标并进同一条路径，`fill-rule="evenodd"` 镂空，整体前倾 14°、放大 1.12 倍，没有槽线；钉孔坐标用 awk 从 rein 的八组位置和角度算出，不手抄。用户本机 `~/.config/paddock/icons/canter.svg` 换成满格白底加 rein `horseshoe.svg` 原样（含白槽线、白钉孔，0.64 倍），`SOURCES.txt` 那一行改成来源 rein；原来的绿底小马移到废纸篓 `canter-pony-P5-198.svg`。README 的 canter 一行和那段说明、DESIGN P5-195 的图标一条改成马蹄，写明出处和之前的经过。品牌色没动。
- 验证了什么：两张都用 `rsvg-convert` 渲染成 256 px 看过（剪影钉孔镂空、没出画布；彩色版和 rein Dock 图标一致）。`cargo test --all-targets` 1123 个通过，`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、`git diff --check` 通过。界面上的样子留给用户重开 paddock 看。
- 拿主意的地方：剪影按 rein 侧栏标志的放大 1.12 倍，不按 Dock 图标的 0.64 倍，小尺寸下更显眼，和别家剪影大小相近。
- 没做的事：没有截图验看。本机有彩色版，这台机器上看不到仓库的剪影。

## 用户验收
- 12-07 主控开了一个空闲的 `paddock/test-canter` 给用户看图标（带 `--yolo` 被主控这边的自动权限检查拦下，改用默认设置开）；用户重开 paddock 后：「重开了，图标变了，可以，合并吧」。看完 `corral stop` 了它。
