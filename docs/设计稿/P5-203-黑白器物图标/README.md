# P5-203 黑白器物图标样稿

用户 12-6 经 rein 主控转来：“把你的docker的icon设计的理念给paddock的主控，他现在dock的那匹马太难看了。”看过三版：“按 C 来，你直接做吧”（见 `docs/DESIGN.md` §13 P5-203）。原稿在 claude.ai 私有画布「paddock Dock 图标：黑白器物三选一」，这里是同一份源文件（`.dc.html`，引用的 `support.js` 不在这里）。

- `Main.dc.html`：rein 马蹄作参照，A 一段围栏、B 五横栅门、C 马镫，放进程序坞的样子，128、64、32、16 的缩小图。实现照 C 做，SVG 在 `app/src/icon/paddock.svg`、`paddock-small.svg`（32 及以下的简化版是实现时加的，样稿里没有）。
