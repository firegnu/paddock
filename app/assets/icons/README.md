# Icons

Every line icon in paddock's interface (DESIGN §13 P5-219). They are compiled into the program and
drawn from these files by `src/footer_icon.rs`, whose `Icon` names each one. Agent kinds' icons are
in `../kinds/`.

All but three are from Lucide, `lucide-static` 1.96.0 (`https://lucide.dev`,
`https://unpkg.com/lucide-static@1.96.0/icons/<name>.svg`), downloaded 2026-12-26 (`brain` and `corner-down-left` 2026-12-27, `history` 2026-12-31) under Lucide's
file names. ISC, with the icons that come from Feather under MIT; the full notice of both is in
`LICENSE-lucide`. Only the icons in use are here.

| Files | What paddock changed |
| --- | --- |
| `activity`, `archive-restore`, `arrow-down`, `arrow-up-down`, `arrow-up`, `audio-lines`, `ban`, `brain`, `check`, `chevron-down`, `chevron-left`, `chevron-right`, `chevron-up`, `chevrons-up-down`, `code`, `corner-down-left`, `corner-down-right`, `ear-off`, `ear`, `ellipsis`, `external-link`, `file-pen`, `fold-vertical`, `git-branch`, `git-fork`, `history`, `laptop`, `link`, `list-end`, `list-tree`, `lock-open`, `maximize-2`, `minimize-2`, `minus`, `pencil`, `plus`, `refresh-cw`, `rotate-cw`, `settings`, `square-split-horizontal`, `star`, `trash-2`, `undo-2`, `unfold-vertical`, `x` | The lines are 1.75 of the 24-unit grid instead of 2. |
| `bell`, `bot`, `circle-plus`, `columns-2`, `copy`, `file-diff`, `file-text`, `folder`, `globe`, `layers-plus`, `layers`, `lock`, `message-circle`, `monitor`, `palette`, `panel-left`, `panel-right`, `panel-top`, `pause`, `pin`, `play`, `rows-2`, `search`, `server`, `square-equal`, `square-kanban`, `square-minus`, `square-terminal`, `square`, `triangle-alert` | The same, and a tint added: the closed part, a sidebar's column or a split's new half filled with the icon's own colour at 17%. |
| `columns-2-left`, `rows-2-top` | Lucide's `columns-2` and `rows-2`, changed as above, the other half tinted. |
| `star-on` | Lucide's `star`, 1.75 lines, filled in whole: a starred workspace. |
| `cairn`, `hive`, `sliders` | Drawn for paddock in Lucide's manner; part of paddock. |

The order of the elements in a file matters where the icon moves under the pointer (`shifted` in
`footer_icon.rs`).

To add one: take it from the same Lucide version, set `stroke-width` to 1.75, give its closed part
`fill="currentColor" fill-opacity=".17"`, keep the licence comment on its first line, add it to the
table here and to `Icon`.
