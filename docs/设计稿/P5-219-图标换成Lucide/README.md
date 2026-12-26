# P5-219 图标换成 Lucide 加淡底

用户 12-26 看过几家图标库在 paddock 里的样子后定：“可以，就用Lucide加淡底，新建P5-219吧”。

`icons.html`：上面是现在和换完以后的对比，可以切大小和深浅主题；鼠标停在新图标上能看悬停动效；下面是全部图标。里面的文字是编的。

- 图标来自 Lucide（`lucide-static` 1.96.0，ISC，声明全文在 `icons.html` 开头的注释里）。比较过的另外几家：Phosphor（MIT，角偏硬，2024-03 以后没更新）、Fluent（MIT，偏细）、Tabler（MIT，和 Lucide 很像）。
- 线宽是 24 格里的 1.75（Lucide 原来是 2），线头和转角都是圆的。
- 封闭的部分填同一个颜色、17% 不透明；没有封闭部分的不填。左右侧栏填那一列，分屏填新开的那一半。
- Cairn 和三条滑杆是照 Lucide 的画法自己画的：Lucide 没有石堆；它的滑杆是竖线，圆钮才接得上现在的滑动动效。
- 总览页用 `list-tree`，和页面左边的连线对应。

| paddock 里的名字 | Lucide |
| --- | --- |
| NewWorkspace | `layers-plus` |
| Pause | `pause` |
| Resume | `play` |
| Bell | `bell` |
| LeftSidebar | `panel-left` |
| RightSidebar | `panel-right` |
| Split | `square-split-horizontal` |
| Search | `search` |
| Overview | `list-tree` |
| Plus | `plus` |
| Close | `x` |
| Panes, split right | `columns-2` |
| split down | `rows-2` |
| Zoom | `maximize-2` |
| Restore | `minimize-2` |
| Changes | `file-diff` |
| Browser | `globe` |
| Kanban | `square-kanban` |
| Cairn | 自己画 |
| NewAgent | `circle-plus` |
| NewShell | `square-terminal` |
| Actions, Settings | 自己画 |
| Gear | `settings` |
| Copy | `copy` |
| Copied, Check | `check` |
| StopAgent, Stop | `square` |
| Down | `chevron-down` |
| Up | `chevron-up` |
| Forward, Command | `chevron-right` |
| Back | `chevron-left` |
| Folder | `folder` |
| Document | `file-text` |
| Reload | `rotate-cw` |
| External | `external-link` |
| Sort | `arrow-up-down` |
| Fold | `square-minus` |
| Warning | `triangle-alert` |
| Ear | `ear` |
| Ear, muted | `ear-off` |
| Palette | `palette` |
| Agent | `bot` |
| Machine | `monitor` |
| Lock | `lock` |
| Dispatch | `git-fork` |
| Chat | `message-circle` |
| Voice | `audio-lines` |
| Pulse | `activity` |
| LOOP_ARROWS | `refresh-cw` |
| PENCIL | `pencil` |
| BRACKETS | `code` |
| QUEUE | `list-end` |
| MOVE_TO_DRAFT | `file-pen` |
| BIN | `trash-2` |
| STRUCK | `ban` |
| LINK | `link` |
| PIN | `pin` |
| TURN_BACK | `undo-2` |
| INTO | `corner-down-right` |
| STAR | `star` |
| PUT_BACK | `archive-restore` |
| LAYERS | `layers` |
| DOTS | `ellipsis` |
| THIS_MAC | `laptop` |
| OTHER_MACHINE | `server` |
