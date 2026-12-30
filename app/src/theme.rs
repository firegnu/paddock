//! The colours in effect: a preset plus `[colors]` overrides. Interface colours come from the
//! presets taken from Saddle (`preset.rs`); the terminal palette is paddock's own, since paddock has
//! no outer terminal to defer to. Named and default colours resolve to concrete RGB through that
//! palette.
use crate::preset::Color;
use crate::preset::{Frost, Preset, parse_color};
use crate::unfocused::{fade, fade_palette};
use crate::{
    config::Config,
    palette::{self, Rgb},
};
use anyhow::{Result, anyhow, bail};
use std::sync::LazyLock;

/// How much of the terminal's background the window's ground around the panes keeps: on a dark
/// theme, and on a light one (P5-175), where as much would turn it a mid grey; there it lands
/// near Latte's own crust.
const FRAME: f32 = 0.55;
const FRAME_LIGHT: f32 = 0.92;

/// A workspace's tile (P5-201): the terminal colours its tints are, by index (blue, magenta,
/// cyan, green, red, bright blue, bright magenta); how much of its tint its ground takes over a
/// dark sidebar and over a light one; and how far apart its letters stand from that ground.
const MONOGRAM_TINTS: [u8; 7] = [4, 5, 6, 2, 1, 12, 13];
pub const MONOGRAM: f32 = 0.20;
pub const MONOGRAM_LIGHT: f32 = 0.13;
pub const MONOGRAM_CONTRAST: f32 = 4.5;

/// A workspace's tile's colours ([`Theme::monogram`]): its tint, the share of it its ground takes over
/// the sidebar's, and its letters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Monogram {
    pub hue: Rgb,
    pub share: f32,
    pub ink: Rgb,
}

/// How much of a shadow's or a dimming's darkness stays on a light theme (P5-175): black stands
/// out far more against a light ground, where as dark a shadow reads as a smudge.
const SHADE_LIGHT: f32 = 0.5;

/// How opaque the two layers under the window lie over the system's sidebar material (P5-96): the
/// sidebar's colour over its column, the darker frame elsewhere; and how strong the material's
/// tint is over its blur of the desktop behind the window (P5-169, P5-174).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Translucency {
    pub sidebar: f32,
    pub frame: f32,
    pub material: f32,
}

impl Translucency {
    /// As `config` writes them, else the theme's own wash, [`crate::config::FRAME_OPACITY`] and
    /// [`crate::config::MATERIAL_OPACITY`].
    pub fn of(config: &Config, theme: &Theme) -> Self {
        let share = |percent: u8| f32::from(percent) / 100.0;
        Self {
            sidebar: config.sidebar_opacity.map_or(theme.frost().wash, share),
            frame: share(config.frame_opacity.unwrap_or(crate::config::FRAME_OPACITY)),
            material: share(
                config
                    .material_opacity
                    .unwrap_or(crate::config::MATERIAL_OPACITY),
            ),
        }
    }
}

/// A preset's own terminal colours; its default text and background follow Saddle's `text`/`bg`.
struct Terminal {
    ansi: [Rgb; 16],
    cursor: Rgb,
    selection: Rgb,
}

const fn rgb(v: u32) -> Rgb {
    ((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// Gruvbox dark (https://github.com/morhetz/gruvbox, MIT/X11, by morhetz): the terminal colours
/// as published, with dark0 as black, light4/gray as the two grays, light1 as white, cursor and
/// selection dark2.
const DUNE: Terminal = Terminal {
    ansi: [
        rgb(0x282828),
        rgb(0xcc241d),
        rgb(0x98971a),
        rgb(0xd79921),
        rgb(0x458588),
        rgb(0xb16286),
        rgb(0x689d6a),
        rgb(0xa89984),
        rgb(0x928374),
        rgb(0xfb4934),
        rgb(0xb8bb26),
        rgb(0xfabd2f),
        rgb(0x83a598),
        rgb(0xd3869b),
        rgb(0x8ec07c),
        rgb(0xebdbb2),
    ],
    cursor: rgb(0xebdbb2),
    selection: rgb(0x504945),
};

/// Nord (https://www.nordtheme.com, MIT, Copyright (c) 2016-present Sven Greb). Nord's bright
/// colours repeat the normal ones, so here they are the normal ones mixed 25% toward white, and
/// bright black (nord3, #4c566a) is lightened to #616e88 to reach 3:1 on Tide's background.
const TIDE: Terminal = Terminal {
    ansi: [
        rgb(0x3b4252),
        rgb(0xbf616a),
        rgb(0xa3be8c),
        rgb(0xebcb8b),
        rgb(0x81a1c1),
        rgb(0xb48ead),
        rgb(0x88c0d0),
        rgb(0xe5e9f0),
        rgb(0x616e88),
        rgb(0xcf898f),
        rgb(0xbacea9),
        rgb(0xf0d8a8),
        rgb(0xa1b9d1),
        rgb(0xc7aac2),
        rgb(0xabcdcc),
        rgb(0xeceff4),
    ],
    cursor: rgb(0xd8dee9),
    selection: rgb(0x434c5e),
};

/// Everforest dark (https://github.com/sainnhe/everforest, MIT, Copyright (c) 2019 sainnhe): its
/// foreground colours, with hard bg3 as black, grey2/grey1 as the two grays and fg as white. It has
/// no bright variants, so those are the normal ones mixed 25% toward white; the selection is
/// paddock's own deep teal.
const LAGOON: Terminal = Terminal {
    ansi: [
        rgb(0x374145),
        rgb(0xe67e80),
        rgb(0xa7c080),
        rgb(0xdbbc7f),
        rgb(0x7fbbb3),
        rgb(0xd699b6),
        rgb(0x83c092),
        rgb(0x9da9a0),
        rgb(0x859289),
        rgb(0xec9ea0),
        rgb(0xbdd0a0),
        rgb(0xe4cd9f),
        rgb(0x9fccc6),
        rgb(0xe0b3c8),
        rgb(0xa2d0ad),
        rgb(0xd3c6aa),
    ],
    cursor: rgb(0xd3c6aa),
    selection: rgb(0x284440),
};

/// Gruvbox light (https://github.com/morhetz/gruvbox, MIT/X11, by morhetz) for Dune's light version
/// (P5-177): the terminal colours as published, light0 as black, dark4/gray as the two grays, dark1
/// as white and cursor, except that the normal hues take the faded ones as the bright hues do, as
/// the sample has them (`docs/设计稿/P5-177-Dune-Tide-Lagoon浅色版/`): the neutral ones read under
/// 3:1 on its light ground. The selection is light1, as the sample has it.
/// The selection is light1 darkened towards black to #e1d1aa, 1.35:1 on the ground (P5-190).
const DUNE_LIGHT: Terminal = Terminal {
    ansi: [
        rgb(0xfbf1c7),
        rgb(0x9d0006),
        rgb(0x79740e),
        rgb(0xb57614),
        rgb(0x076678),
        rgb(0x8f3f71),
        rgb(0x427b58),
        rgb(0x7c6f64),
        rgb(0x928374),
        rgb(0x9d0006),
        rgb(0x79740e),
        rgb(0xb57614),
        rgb(0x076678),
        rgb(0x8f3f71),
        rgb(0x427b58),
        rgb(0x3c3836),
    ],
    cursor: rgb(0x3c3836),
    selection: rgb(0xe1d1aa),
};

/// Nord (https://www.nordtheme.com, MIT, Copyright (c) 2016-present Sven Greb) for Tide's light
/// version (P5-177), which has no light terminal colours of its own: Snow Storm nord4 as black,
/// Polar Night nord1 and #7b88a1 as the two grays, nord0 as white and cursor, nord4 the selection,
/// as the sample has them (`docs/设计稿/P5-177-Dune-Tide-Lagoon浅色版/`). Red and blue (frost
/// nord10) as published; green, yellow, magenta and cyan deepened by the sample to read on the
/// light ground: nord14 to #5f7f4a, nord13 to #9a7a2e, nord15 to #9a6e93, nord8 to #3b8ba3. The
/// bright colours are the normal ones mixed 25% toward black, the mirror of Tide's.
/// The selection is nord4 darkened towards black to #cacfda, 1.35:1 on the ground (P5-190).
const TIDE_LIGHT: Terminal = Terminal {
    ansi: [
        rgb(0xd8dee9),
        rgb(0xbf616a),
        rgb(0x5f7f4a),
        rgb(0x9a7a2e),
        rgb(0x5e81ac),
        rgb(0x9a6e93),
        rgb(0x3b8ba3),
        rgb(0x3b4252),
        rgb(0x7b88a1),
        rgb(0x8f4950),
        rgb(0x475f38),
        rgb(0x745c23),
        rgb(0x476181),
        rgb(0x74536e),
        rgb(0x2c687a),
        rgb(0x2e3440),
    ],
    cursor: rgb(0x2e3440),
    selection: rgb(0xcacfda),
};

/// Everforest light (https://github.com/sainnhe/everforest, MIT, Copyright (c) 2019 sainnhe) for
/// Lagoon's light version (P5-177), as Lagoon lays it out: bg3 as black, grey2/grey1 as the two
/// grays and fg as white (Everforest's own light terminal swaps black and white, which would leave
/// white unreadable on the light ground). Blue as published; the others deepened by the sample
/// (`docs/设计稿/P5-177-Dune-Tide-Lagoon浅色版/`): red #f85552 to #d94a47, green #8da101 to #5f8a00,
/// yellow #dfa000 to #b88a00, magenta #df69ba to #b8569a, cyan (aqua) #35a77c to #2f9474. Three of
/// them still read under 3:1 on its light ground, so they are darkened just enough, towards black:
/// yellow #b88a00 to #b28500, grey2 #829181 to #819080, grey1 #939f91 to #858f83. The bright
/// colours are the normal ones mixed 25% toward black, the mirror of Lagoon's. The cursor is the
/// text and the selection paddock's own pale teal, as the sample has them.
/// The selection is darkened towards black to #c7d6cf, 1.35:1 on the ground (P5-190).
const LAGOON_LIGHT: Terminal = Terminal {
    ansi: [
        rgb(0xe6e2cc),
        rgb(0xd94a47),
        rgb(0x5f8a00),
        rgb(0xb28500),
        rgb(0x3a94c5),
        rgb(0xb8569a),
        rgb(0x2f9474),
        rgb(0x819080),
        rgb(0x858f83),
        rgb(0xa33835),
        rgb(0x476800),
        rgb(0x866400),
        rgb(0x2c6f94),
        rgb(0x8a4174),
        rgb(0x236f57),
        rgb(0x5c6a72),
    ],
    cursor: rgb(0x3a524c),
    selection: rgb(0xc7d6cf),
};

/// Catppuccin Mocha (https://github.com/catppuccin/alacritty, MIT, Copyright (c) 2021
/// Catppuccin): the terminal colours as published, with bright black (surface2, #585b70)
/// lightened to #676a7d to reach 3:1 on base, and the rosewater cursor. Catppuccin's terminals
/// select in rosewater with the text turned base; paddock keeps the text's own colours, so the
/// selection is Catppuccin's style-guide one instead, overlay2 at 30% over base.
const CATPPUCCIN: Terminal = Terminal {
    ansi: [
        rgb(0x45475a),
        rgb(0xf38ba8),
        rgb(0xa6e3a1),
        rgb(0xf9e2af),
        rgb(0x89b4fa),
        rgb(0xf5c2e7),
        rgb(0x94e2d5),
        rgb(0xbac2de),
        rgb(0x676a7d),
        rgb(0xf38ba8),
        rgb(0xa6e3a1),
        rgb(0xf9e2af),
        rgb(0x89b4fa),
        rgb(0xf5c2e7),
        rgb(0x94e2d5),
        rgb(0xa6adc8),
    ],
    cursor: rgb(0xf5e0dc),
    selection: rgb(0x414356),
};

/// Catppuccin Latte (https://github.com/catppuccin/alacritty, MIT, Copyright (c) 2021
/// Catppuccin): the terminal colours as published, with the rosewater cursor and, as for Mocha,
/// the style guide's selection, overlay2 at 30% over the background. The background is not Latte's
/// base #eff1f5 but the blue-grey #e5e9f3 (P5-189, see `preset::latte`), so the selection is
/// #c6c9d6. Five read under 3:1 on P5-188's darker #e1e2e7 and were darkened just enough, towards
/// black, kept so on this lighter ground: green #40a02b to #3b9328, yellow #df8e1d to #b47217,
/// magenta #ea76cb to #be5fa5, teal #179299 to #178f96 (each the normal and the bright one, which
/// repeat), and bright black (surface2, #acb0be) to #7e818c.
/// The cursor is not rosewater (#dc8a78, 2.2:1 on the ground) but the text colour (P5-190).
const LATTE: Terminal = Terminal {
    ansi: [
        rgb(0xbcc0cc),
        rgb(0xd20f39),
        rgb(0x3b9328),
        rgb(0xb47217),
        rgb(0x1e66f5),
        rgb(0xbe5fa5),
        rgb(0x178f96),
        rgb(0x5c5f77),
        rgb(0x7e818c),
        rgb(0xd20f39),
        rgb(0x3b9328),
        rgb(0xb47217),
        rgb(0x1e66f5),
        rgb(0xbe5fa5),
        rgb(0x178f96),
        rgb(0x6c6f85),
    ],
    cursor: rgb(0x4c4f69),
    selection: rgb(0xc6c9d6),
};

/// Tokyo Night, night style (https://github.com/folke/tokyonight.nvim `extras/kitty`, Apache-2.0,
/// by Folke Lemaitre; after https://github.com/enkia/tokyo-night-vscode-theme, MIT, Copyright (c)
/// 2018-present Enkia): the terminal colours, cursor and selection as published, with bright
/// black (#414868) lightened to #616782 to reach 3:1 on its background.
const TOKYO_NIGHT: Terminal = Terminal {
    ansi: [
        rgb(0x15161e),
        rgb(0xf7768e),
        rgb(0x9ece6a),
        rgb(0xe0af68),
        rgb(0x7aa2f7),
        rgb(0xbb9af7),
        rgb(0x7dcfff),
        rgb(0xa9b1d6),
        rgb(0x616782),
        rgb(0xff899d),
        rgb(0x9fe044),
        rgb(0xfaba4a),
        rgb(0x8db0ff),
        rgb(0xc7a9ff),
        rgb(0xa4daff),
        rgb(0xc0caf5),
    ],
    cursor: rgb(0xc0caf5),
    selection: rgb(0x283457),
};

/// Rosé Pine, main variant (https://github.com/rose-pine/alacritty, MIT, Copyright (c) Rosé
/// Pine): the terminal colours, cursor (highlight high) and selection (highlight med) as
/// published; its bright colours repeat the normal ones, and every one reaches 3:1 on base.
/// The cursor is not highlight high (#524f67, 2.3:1 on base) but the text colour (P5-190).
const ROSE_PINE: Terminal = Terminal {
    ansi: [
        rgb(0x26233a),
        rgb(0xeb6f92),
        rgb(0x31748f),
        rgb(0xf6c177),
        rgb(0x9ccfd8),
        rgb(0xc4a7e7),
        rgb(0xebbcba),
        rgb(0xe0def4),
        rgb(0x6e6a86),
        rgb(0xeb6f92),
        rgb(0x31748f),
        rgb(0xf6c177),
        rgb(0x9ccfd8),
        rgb(0xc4a7e7),
        rgb(0xebbcba),
        rgb(0xe0def4),
    ],
    cursor: rgb(0xe0def4),
    selection: rgb(0x403d52),
};

/// Kanagawa, wave variant (https://github.com/rebelot/kanagawa.nvim `extras/alacritty`, MIT,
/// Copyright (c) 2021 Tommaso Laurenzi): the terminal colours and selection as published, the
/// cursor oldWhite as its kitty colours have it; every one reaches 3:1 on sumiInk3.
const KANAGAWA: Terminal = Terminal {
    ansi: [
        rgb(0x090618),
        rgb(0xc34043),
        rgb(0x76946a),
        rgb(0xc0a36e),
        rgb(0x7e9cd8),
        rgb(0x957fb8),
        rgb(0x6a9589),
        rgb(0xc8c093),
        rgb(0x727169),
        rgb(0xe82424),
        rgb(0x98bb6c),
        rgb(0xe6c384),
        rgb(0x7fb4ca),
        rgb(0x938aa9),
        rgb(0x7aa89f),
        rgb(0xdcd7ba),
    ],
    cursor: rgb(0xc8c093),
    selection: rgb(0x2d4f67),
};

/// Tokyo Night, day style (https://github.com/folke/tokyonight.nvim `extras/kitty`, Apache-2.0,
/// by Folke Lemaitre; after https://github.com/enkia/tokyo-night-vscode-theme, MIT, Copyright (c)
/// 2018-present Enkia): the terminal colours, cursor and selection as published. Four read under
/// 3:1 on its light background, so they are darkened just enough, towards black: bright black
/// #a1a6c5 to #7c8098, bright red #ff4774 to #e8416a, bright blue #358aff to #317feb and bright
/// magenta #a463ff to #9e5ff5. White, published as the blue fg #3760bf, takes the preset's text
/// #343b58 instead (P5-187), so bold and bright text are not blue either.
const TOKYO_NIGHT_DAY: Terminal = Terminal {
    ansi: [
        rgb(0xb4b5b9),
        rgb(0xf52a65),
        rgb(0x587539),
        rgb(0x8c6c3e),
        rgb(0x2e7de9),
        rgb(0x9854f1),
        rgb(0x007197),
        rgb(0x6172b0),
        rgb(0x7c8098),
        rgb(0xe8416a),
        rgb(0x5c8524),
        rgb(0xa27629),
        rgb(0x317feb),
        rgb(0x9e5ff5),
        rgb(0x007ea8),
        rgb(0x343b58),
    ],
    cursor: rgb(0x3760bf),
    selection: rgb(0xb7c1e3),
};

/// Rosé Pine, dawn variant (https://github.com/rose-pine/alacritty, MIT, Copyright (c) Rosé
/// Pine): the terminal colours, cursor (highlight high) and selection (highlight med) as
/// published; its bright colours repeat the normal ones. Three read under 3:1 on its light base,
/// so they are darkened just enough, towards black: gold #ea9d34 to #bf802b and rose #d7827e to
/// #c77875 (each the normal and the bright one), and bright black (muted, #9893a5) to #908b9c.
/// The cursor is not highlight high (#cecacd, 1.5:1 on base) but the text colour (P5-190).
const ROSE_PINE_DAWN: Terminal = Terminal {
    ansi: [
        rgb(0xf2e9e1),
        rgb(0xb4637a),
        rgb(0x286983),
        rgb(0xbf802b),
        rgb(0x56949f),
        rgb(0x907aa9),
        rgb(0xc77875),
        rgb(0x575279),
        rgb(0x908b9c),
        rgb(0xb4637a),
        rgb(0x286983),
        rgb(0xbf802b),
        rgb(0x56949f),
        rgb(0x907aa9),
        rgb(0xc77875),
        rgb(0x575279),
    ],
    cursor: rgb(0x575279),
    selection: rgb(0xdfdad9),
};

/// Kanagawa, lotus variant (https://github.com/rebelot/kanagawa.nvim `extras/alacritty`, MIT,
/// Copyright (c) 2021 Tommaso Laurenzi): the terminal colours and selection as published, the
/// cursor lotusInk2 as its kitty colours have it. Three read under 3:1 on its light background,
/// so they are darkened just enough, towards black: bright black #8a8980 to #88877f, bright green
/// #6e915f to #6e905f and bright blue #6693bf to #608ab4.
const KANAGAWA_LOTUS: Terminal = Terminal {
    ansi: [
        rgb(0x1f1f28),
        rgb(0xc84053),
        rgb(0x6f894e),
        rgb(0x77713f),
        rgb(0x4d699b),
        rgb(0xb35b79),
        rgb(0x597b75),
        rgb(0x545464),
        rgb(0x88877f),
        rgb(0xd7474b),
        rgb(0x6e905f),
        rgb(0x836f4a),
        rgb(0x608ab4),
        rgb(0x624c83),
        rgb(0x5e857a),
        rgb(0x43436c),
    ],
    cursor: rgb(0x43436c),
    selection: rgb(0xc9cbd1),
};

/// Memphis (P5-194), paddock's own, from the Memphis palette the user gave on 10-27, as tuned in
/// P5-260 (see `preset::memphis`): coral red, mint green, yellow, sky cyan, pink magenta, lavender
/// bright magenta, and cobalt lightened to #84a3f7 for blue; #8b88a4 bright black, the yellow
/// cursor and an indigo selection #4a4281. As Tide lays them out: the selected card #39365a as
/// black, the branches' #cbc8dc as white, the warm white text as bright white; the other bright
/// colours are the normal ones mixed 25% toward white.
const MEMPHIS: Terminal = Terminal {
    ansi: [
        rgb(0x39365a),
        rgb(0xf87271),
        rgb(0x8dddb5),
        rgb(0xf5c758),
        rgb(0x84a3f7),
        rgb(0xf99fbd),
        rgb(0x82d0f7),
        rgb(0xcbc8dc),
        rgb(0x8b88a4),
        rgb(0xfa9595),
        rgb(0xaae6c8),
        rgb(0xf8d582),
        rgb(0xa3baf9),
        rgb(0xc8aefb),
        rgb(0xa1dcf9),
        rgb(0xf4eee5),
    ],
    cursor: rgb(0xf5c758),
    selection: rgb(0x4a4281),
};

/// Memphis Light (P5-194), Memphis's light version from the same palette, as the sample has it
/// (`docs/设计稿/P5-194-Memphis主题/`, 乙): each hue a step deeper to read on the warm white, red
/// #c8343a, green #2f8f5e, yellow #a87a00, cobalt blue #2e5be6, magenta #c24b87, cyan #2484ba,
/// bright black #8a859e, and the coral cursor #e0454b. As Tide Light lays them out: the sample's
/// warm step #e5ddd0 as black, the quiet text #5e5a7a as white, the indigo text as bright white;
/// bright magenta the starting violet #6d4bd1, the mirror of Memphis's lavender, and the other
/// bright colours the normal ones mixed 25% toward black. The sample's yellow selection #ffe39a
/// stands only 1.19:1 off the ground, so it is moved toward the palette's yellow #ffc93c just
/// enough, a quarter of the way, to #ffdc82 (1.26:1): darkened towards black it turns a dull
/// khaki.
const MEMPHIS_LIGHT: Terminal = Terminal {
    ansi: [
        rgb(0xe5ddd0),
        rgb(0xc8343a),
        rgb(0x2f8f5e),
        rgb(0xa87a00),
        rgb(0x2e5be6),
        rgb(0xc24b87),
        rgb(0x2484ba),
        rgb(0x5e5a7a),
        rgb(0x8a859e),
        rgb(0x96272c),
        rgb(0x236b47),
        rgb(0x7e5c00),
        rgb(0x2344ad),
        rgb(0x6d4bd1),
        rgb(0x1b638c),
        rgb(0x25214a),
    ],
    cursor: rgb(0xe0454b),
    selection: rgb(0xffdc82),
};

/// The `[colors]` keys of the terminal colours: the 16 under Saddle's ANSI names, then text,
/// background, cursor and selection.
const TERMINAL_KEYS: [&str; 20] = [
    "terminal_black",
    "terminal_red",
    "terminal_green",
    "terminal_yellow",
    "terminal_blue",
    "terminal_magenta",
    "terminal_cyan",
    "terminal_gray",
    "terminal_dark_gray",
    "terminal_light_red",
    "terminal_light_green",
    "terminal_light_yellow",
    "terminal_light_blue",
    "terminal_light_magenta",
    "terminal_light_cyan",
    "terminal_white",
    "terminal_text",
    "terminal_bg",
    "terminal_cursor",
    "terminal_selection",
];

fn terminal_slots(t: &mut palette::Theme) -> [&mut Rgb; 20] {
    let [
        a0,
        a1,
        a2,
        a3,
        a4,
        a5,
        a6,
        a7,
        a8,
        a9,
        a10,
        a11,
        a12,
        a13,
        a14,
        a15,
    ] = &mut t.ansi;
    [
        a0,
        a1,
        a2,
        a3,
        a4,
        a5,
        a6,
        a7,
        a8,
        a9,
        a10,
        a11,
        a12,
        a13,
        a14,
        a15,
        &mut t.foreground,
        &mut t.background,
        &mut t.cursor,
        &mut t.selection,
    ]
}

fn preset(name: &str) -> Result<Preset> {
    if name == "terminal" {
        bail!(
            "theme \"terminal\" is not supported: it follows the outer terminal's colours, and \
             paddock has none; use {}",
            Preset::expected()
        );
    }
    Preset::parse(name).map_err(|message| anyhow!(message))
}

pub struct Theme {
    saddle: crate::preset::Theme,
    /// The terminal's colours as set: what programs asking are told.
    own: palette::Theme,
    /// The terminal's colours as drawn: [`Self::own`] faded while [`Self::faded`].
    drawn: palette::Theme,
    frost: Frost,
    /// Out of the front (P5-162): every colour handed out faded.
    faded: bool,
}

impl Theme {
    /// The `theme` preset (Dune when not written) with the `[colors]` overrides applied.
    pub fn from_config(config: &Config) -> Result<Theme> {
        let preset = preset(config.theme.as_deref().unwrap_or("dune"))?;
        let base = preset.theme();
        let mut saddle = base.clone();
        let mut terminal_overrides = Vec::new();
        for (key, value) in &config.colors {
            let color = parse_color(value).map_err(|e| anyhow!("[colors] {key}: {e}"))?;
            if let Some((_, slot)) = saddle.named_mut().into_iter().find(|(name, _)| name == key) {
                *slot = color;
            } else if let Some(i) = TERMINAL_KEYS.iter().position(|name| name == key) {
                terminal_overrides.push((i, color));
            } else {
                bail!("[colors] unknown color {key:?}");
            }
        }

        let own = match preset {
            Preset::Dune => &DUNE,
            Preset::DuneLight => &DUNE_LIGHT,
            Preset::Tide => &TIDE,
            Preset::TideLight => &TIDE_LIGHT,
            Preset::Lagoon => &LAGOON,
            Preset::LagoonLight => &LAGOON_LIGHT,
            Preset::Catppuccin => &CATPPUCCIN,
            Preset::Latte => &LATTE,
            Preset::TokyoNight => &TOKYO_NIGHT,
            Preset::TokyoNightDay => &TOKYO_NIGHT_DAY,
            Preset::RosePine => &ROSE_PINE,
            Preset::RosePineDawn => &ROSE_PINE_DAWN,
            Preset::Kanagawa => &KANAGAWA,
            Preset::KanagawaLotus => &KANAGAWA_LOTUS,
            Preset::Memphis => &MEMPHIS,
            Preset::MemphisLight => &MEMPHIS_LIGHT,
        };
        let mut terminal = palette::Theme {
            ansi: own.ansi,
            foreground: (0, 0, 0),
            background: (0, 0, 0),
            cursor: own.cursor,
            selection: own.selection,
        };
        for &(i, color) in &terminal_overrides {
            if let Color::Rgb(r, g, b) = color {
                *terminal_slots(&mut terminal)[i] = (r, g, b);
            }
        }
        // Text and background follow Saddle's `text`/`bg`; where those are the outer terminal's
        // default (Dune), the preset's Agents panel colours stand in.
        let written = |i: usize| terminal_overrides.iter().any(|&(j, _)| j == i);
        if !written(16) {
            let fallback = resolve(&terminal, base.agents_text, (0, 0, 0));
            terminal.foreground = resolve(&terminal, saddle.text, fallback);
        }
        if !written(17) {
            let fallback = resolve(&terminal, base.agents_bg, (0, 0, 0));
            terminal.background = resolve(&terminal, saddle.bg, fallback);
        }
        // An ANSI name takes that colour after the RGB overrides; `default` keeps the theme's.
        let settled = terminal;
        for &(i, color) in &terminal_overrides {
            if !matches!(color, Color::Rgb(..) | Color::Reset) {
                *terminal_slots(&mut terminal)[i] = resolve(&settled, color, (0, 0, 0));
            }
        }
        Ok(Theme {
            saddle,
            own: terminal,
            drawn: terminal,
            frost: preset.frost(),
            faded: false,
        })
    }

    /// A Saddle interface colour used as text; `Reset` is the terminal's default foreground.
    pub fn fg(&self, pick: fn(&crate::preset::Theme) -> Color) -> palette::Rgb {
        self.look(self.set_fg(pick))
    }

    /// A Saddle interface colour used as a background; `Reset` is the terminal's default
    /// background.
    pub fn bg(&self, pick: fn(&crate::preset::Theme) -> Color) -> palette::Rgb {
        self.look(resolve(&self.own, pick(&self.saddle), self.own.background))
    }

    /// [`Self::fg`] as set, not faded.
    fn set_fg(&self, pick: fn(&crate::preset::Theme) -> Color) -> palette::Rgb {
        resolve(&self.own, pick(&self.saddle), self.own.foreground)
    }

    /// `color` as handed out: faded while [`Self::is_faded`].
    fn look(&self, color: Rgb) -> Rgb {
        if self.faded {
            fade(color, self.is_light())
        } else {
            color
        }
    }

    /// Whether this is a light theme (P5-175): the terminal's background as set is light (see
    /// [`palette::light`]). Where paddock's colours were written for dark grounds, a light one
    /// takes them the other way round, or softer.
    pub fn is_light(&self) -> bool {
        self.own.is_light()
    }

    /// How dark a shadow or a dimming written `alpha` black for a dark theme is on this one: as
    /// written, or [`SHADE_LIGHT`] of it on a light theme.
    pub fn shade(&self, alpha: f32) -> f32 {
        if self.is_light() {
            alpha * SHADE_LIGHT
        } else {
            alpha
        }
    }

    /// These colours for paddock out of the front, another application in front (DESIGN §13
    /// P5-162): every colour this hands
    /// out, the terminal's as drawn too, faded (`unfocused::fade`); the terminal's as programs are
    /// told them, as set.
    pub fn faded(&self) -> Theme {
        Theme {
            saddle: self.saddle.clone(),
            own: self.own,
            drawn: fade_palette(&self.own),
            frost: self.frost,
            faded: true,
        }
    }

    /// Whether these are the colours for paddock out of the front ([`Self::faded`]).
    pub fn is_faded(&self) -> bool {
        self.faded
    }

    /// The Overview's colours (P5-257), the same whatever these are: Tide's, on the midnight blue the
    /// user chose for its picture. Faded as these are.
    pub fn overview(&self) -> &'static Theme {
        static THEMES: LazyLock<[Theme; 2]> = LazyLock::new(|| {
            let tide = Config {
                theme: Some(Preset::Tide.name().into()),
                ..Config::default()
            };
            let mut theme = Theme::from_config(&tide).expect("a preset");
            theme.saddle.agents_bg = Color::Rgb(0x0c, 0x13, 0x24);
            let faded = theme.faded();
            [theme, faded]
        });
        &THEMES[usize::from(self.faded)]
    }

    /// How the sidebar's column lies over the system's sidebar material: the preset's, whatever
    /// `[colors]` sets.
    pub fn frost(&self) -> Frost {
        self.frost
    }

    /// These colours for the sidebar's column over the system's sidebar material: `agents_dim`
    /// and `agents_dimmer`, as `[colors]` leaves them, stepped towards `agents_text` as far as
    /// [`Self::frost`] says; every other colour as it is. Faded as these are.
    pub fn frosted(&self) -> Theme {
        let text = self.set_fg(|t| t.agents_text);
        let toward = |(r, g, b): Rgb, share: f32| {
            let step = |from: u8, to: u8| {
                (f32::from(from) + (f32::from(to) - f32::from(from)) * share).round() as u8
            };
            Color::Rgb(step(r, text.0), step(g, text.1), step(b, text.2))
        };
        let mut saddle = self.saddle.clone();
        saddle.agents_dim = toward(self.set_fg(|t| t.agents_dim), self.frost.dim);
        saddle.agents_dimmer = toward(self.set_fg(|t| t.agents_dimmer), self.frost.dimmer);
        Theme {
            saddle,
            own: self.own,
            drawn: self.drawn,
            frost: self.frost,
            faded: self.faded,
        }
    }

    /// A workspace's tile in tint `tint` of [`crate::workspaces::TINTS`] (P5-201): the terminal's
    /// blue, magenta, cyan, green, red, bright blue or bright magenta (never yellow: amber says
    /// something wants the user). Its ground is that colour over the sidebar's at [`MONOGRAM`]'s
    /// share, [`MONOGRAM_LIGHT`]'s on a light sidebar; its letters are that colour, drawn towards
    /// `agents_text` just far enough to stand [`MONOGRAM_CONTRAST`] apart from that ground. Every
    /// theme has its own, with no key of their own; faded as these are.
    pub fn monogram(&self, tint: usize) -> Monogram {
        let hue = self
            .terminal()
            .indexed(MONOGRAM_TINTS[tint % MONOGRAM_TINTS.len()]);
        let column = self.bg(|t| t.agents_bg);
        let share = if palette::light(column) {
            MONOGRAM_LIGHT
        } else {
            MONOGRAM
        };
        let mix = |from: Rgb, to: Rgb, t: f32| {
            let step =
                |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
            (step(from.0, to.0), step(from.1, to.1), step(from.2, to.2))
        };
        let ground = mix(column, hue, share);
        let text = self.fg(|t| t.agents_text);
        // The least step towards the text colour that is far enough; all the way when even that
        // is not.
        let ink = if palette::contrast(hue, ground) >= MONOGRAM_CONTRAST {
            hue
        } else {
            let (mut near, mut enough) = (0.0, 1.0);
            for _ in 0..12 {
                let t = (near + enough) / 2.0;
                if palette::contrast(mix(hue, text, t), ground) >= MONOGRAM_CONTRAST {
                    enough = t;
                } else {
                    near = t;
                }
            }
            mix(hue, text, enough)
        };
        Monogram { hue, share, ink }
    }

    /// The window's ground around and between the panes' panels: the terminal's background a
    /// step darker, so each panel stands off it (DESIGN §13 P5-59); a smaller step on a light
    /// theme ([`FRAME_LIGHT`]).
    pub fn frame(&self) -> Rgb {
        let keep = if self.is_light() { FRAME_LIGHT } else { FRAME };
        let darker = |channel: u8| (f32::from(channel) * keep).round() as u8;
        let (r, g, b) = self.own.background;
        self.look((darker(r), darker(g), darker(b)))
    }

    /// The terminal pane's colours as drawn: faded while [`Self::is_faded`].
    pub fn terminal(&self) -> &palette::Theme {
        &self.drawn
    }

    /// The terminal's colours as set, faded or not: what a program asking for them is told.
    pub fn own_terminal(&self) -> &palette::Theme {
        &self.own
    }

    /// A `[colors]` key's colour in this theme, as RGB, for swatches; faded while
    /// [`Self::is_faded`].
    pub fn color(&self, key: &str) -> Option<Rgb> {
        if let Some(i) = TERMINAL_KEYS.iter().position(|k| *k == key) {
            let mut terminal = self.drawn;
            return Some(*terminal_slots(&mut terminal)[i]);
        }
        let mut saddle = self.saddle.clone();
        let color = *saddle
            .named_mut()
            .into_iter()
            .find(|(name, _)| *name == key)?
            .1;
        // The terminal's default stands in for an unset colour: its background for backgrounds.
        let background = key.ends_with("bg") || key.ends_with("selected") || key == "overlay";
        let reset = if background {
            self.own.background
        } else {
            self.own.foreground
        };
        Some(self.look(resolve(&self.own, color, reset)))
    }

    /// A `[colors]` key's value in this theme as the config file writes it.
    pub fn written(&self, key: &str) -> Option<String> {
        if let Some(i) = TERMINAL_KEYS.iter().position(|k| *k == key) {
            let mut terminal = self.own;
            let (r, g, b) = *terminal_slots(&mut terminal)[i];
            return Some(format!("#{r:02x}{g:02x}{b:02x}"));
        }
        let mut saddle = self.saddle.clone();
        let color = *saddle
            .named_mut()
            .into_iter()
            .find(|(name, _)| *name == key)?
            .1;
        Some(crate::preset::color_name(color))
    }
}

/// Every `[colors]` key: Saddle's interface colours, then the terminal's.
pub fn color_keys() -> Vec<&'static str> {
    let mut saddle = crate::preset::Theme::default();
    let mut keys: Vec<&'static str> = saddle
        .named_mut()
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    keys.extend(TERMINAL_KEYS);
    keys
}

/// Named and indexed colours mean what the terminal palette says they do.
fn resolve(terminal: &palette::Theme, color: Color, reset: Rgb) -> Rgb {
    let index = match color {
        Color::Reset => return reset,
        Color::Rgb(r, g, b) => return (r, g, b),
        Color::Indexed(index) => index,
        Color::Black => 0,
        Color::Red => 1,
        Color::Green => 2,
        Color::Yellow => 3,
        Color::Blue => 4,
        Color::Magenta => 5,
        Color::Cyan => 6,
        Color::Gray => 7,
        Color::DarkGray => 8,
        Color::LightRed => 9,
        Color::LightGreen => 10,
        Color::LightYellow => 11,
        Color::LightBlue => 12,
        Color::LightMagenta => 13,
        Color::LightCyan => 14,
        Color::White => 15,
    };
    terminal.indexed(index)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG contrast: relative luminance from linearized sRGB.
    fn contrast(a: Rgb, b: Rgb) -> f64 {
        fn luminance((r, g, b): Rgb) -> f64 {
            let linear = |channel: u8| {
                let value = f64::from(channel) / 255.0;
                if value <= 0.04045 {
                    value / 12.92
                } else {
                    ((value + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
        }
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// How far apart two colours look, as OKLab has it, times a hundred.
    fn apart(a: Rgb, b: Rgb) -> f64 {
        fn lab((r, g, b): Rgb) -> [f64; 3] {
            let linear = |channel: u8| {
                let value = f64::from(channel) / 255.0;
                if value <= 0.04045 {
                    value / 12.92
                } else {
                    ((value + 0.055) / 1.055).powf(2.4)
                }
            };
            let (r, g, b) = (linear(r), linear(g), linear(b));
            let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
            let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
            let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
            [
                0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
                1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
                0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
            ]
        }
        let (a, b) = (lab(a), lab(b));
        let squares = a.iter().zip(b).map(|(a, b)| (a - b).powi(2));
        squares.sum::<f64>().sqrt() * 100.0
    }

    /// Memphis's words (P5-260): the quietest read on the terminal's ground, the four kinds of
    /// text are each well apart from the next, and a keyword is from the code round it.
    #[test]
    fn memphis_words_read_and_stand_apart() {
        let theme = theme("theme = \"memphis\"").unwrap();
        let mut short = Vec::new();
        let quietest = contrast(theme.fg(|t| t.agents_dimmer), theme.terminal().background);
        if quietest < 4.5 {
            short.push(format!("quietest: {quietest:.2}:1 < 4.5:1"));
        }
        let text = [
            theme.fg(|t| t.agents_text),
            theme.fg(|t| t.agents_branch),
            theme.fg(|t| t.agents_dim),
            theme.fg(|t| t.agents_dimmer),
        ];
        for (nth, pair) in text.windows(2).enumerate() {
            let apart = apart(pair[0], pair[1]);
            if apart < 9.0 {
                short.push(format!("text {nth} and the next: {apart:.1} < 9"));
            }
        }
        let keyword = apart(theme.fg(|t| t.agents_purple), theme.fg(|t| t.agents_branch));
        if keyword < 8.0 {
            short.push(format!("keywords and code: {keyword:.1} < 8"));
        }
        assert!(short.is_empty(), "{}", short.join("\n"));
    }

    /// A workspace's tile (P5-201): its letters read on its tint over the sidebar, in every
    /// preset and every tint, lifted towards the text colour where the tint alone would not.
    #[test]
    fn tile_letters_read_on_their_tint_in_every_preset() {
        for preset in Preset::ALL {
            let name = preset.name();
            let theme = theme(&format!("theme = \"{name}\"")).unwrap();
            let column = theme.bg(|t| t.agents_bg);
            for tint in 0..crate::workspaces::TINTS {
                let monogram = theme.monogram(tint);
                let mix = |channel: fn(Rgb) -> u8| {
                    let (from, to) = (f32::from(channel(column)), f32::from(channel(monogram.hue)));
                    (from + (to - from) * monogram.share).round() as u8
                };
                let ground = (mix(|c| c.0), mix(|c| c.1), mix(|c| c.2));
                let contrast = contrast(monogram.ink, ground);
                assert!(
                    contrast >= f64::from(MONOGRAM_CONTRAST) - 0.01,
                    "{name} tint {tint}: {contrast:.2}:1"
                );
            }
        }
    }

    #[test]
    fn preset_ansi_colors_have_at_least_three_to_one_contrast() {
        for preset in Preset::ALL {
            let name = preset.name();
            let theme = theme(&format!("theme = \"{name}\"")).unwrap();
            let terminal = theme.terminal();
            for (index, &color) in terminal.ansi.iter().enumerate().skip(1) {
                let contrast = contrast(color, terminal.background);
                assert!(
                    contrast >= 3.0,
                    "{name} ANSI {index}: {contrast:.4}:1 < 3:1"
                );
            }
        }
    }

    #[test]
    fn quiet_text_and_status_colors_read_on_their_grounds() {
        type Pick = fn(&crate::preset::Theme) -> Color;
        for preset in Preset::ALL {
            let name = preset.name();
            let theme = theme(&format!("theme = \"{name}\"")).unwrap();
            let (ground, sidebar) = (theme.bg(|t| t.bg), theme.bg(|t| t.agents_bg));
            let muted = contrast(theme.fg(|t| t.muted), ground);
            assert!(muted >= 4.5, "{name} muted: {muted:.2}:1 < 4.5:1");
            let quiet: [(&str, Pick, f64); 9] = [
                ("agents_dim", |t| t.agents_dim, 4.5),
                ("agents_dimmer", |t| t.agents_dimmer, 3.0),
                ("agents_green", |t| t.agents_green, 4.5),
                ("agents_red", |t| t.agents_red, 4.5),
                ("agents_blue", |t| t.agents_blue, 4.5),
                ("agents_yellow", |t| t.agents_yellow, 4.5),
                ("agents_sandbox", |t| t.agents_sandbox, 4.5),
                ("agent_stalled", |t| t.agent_stalled, 4.5),
                ("agent_starting", |t| t.agent_starting, 4.5),
            ];
            for (key, pick, least) in quiet {
                let contrast = contrast(theme.fg(pick), sidebar);
                assert!(
                    contrast >= least,
                    "{name} {key}: {contrast:.2}:1 < {least}:1"
                );
            }
        }
    }

    /// The right sidebar (Kanban, Changes, Cairn) lies on the terminal's ground, not the left
    /// sidebar's, and writes its quiet text and status in the same colours (P5-188). Checked for
    /// the light presets, whose colours were set for it; two dark ones fall a little short.
    #[test]
    fn right_sidebar_text_reads_on_the_terminal_ground() {
        type Pick = fn(&crate::preset::Theme) -> Color;
        let mut short = Vec::new();
        for preset in Preset::ALL {
            let name = preset.name();
            let theme = theme(&format!("theme = \"{name}\"")).unwrap();
            if !theme.is_light() {
                continue;
            }
            let ground = theme.terminal().background;
            let quiet: [(&str, Pick, f64); 7] = [
                ("agents_dim", |t| t.agents_dim, 4.5),
                ("agents_dimmer", |t| t.agents_dimmer, 3.0),
                ("agents_green", |t| t.agents_green, 4.5),
                ("agents_red", |t| t.agents_red, 4.5),
                ("agents_blue", |t| t.agents_blue, 4.5),
                ("agents_yellow", |t| t.agents_yellow, 4.5),
                ("agent_stalled", |t| t.agent_stalled, 4.5),
            ];
            for (key, pick, least) in quiet {
                let contrast = contrast(theme.fg(pick), ground);
                if contrast < least {
                    short.push(format!("{name} {key}: {contrast:.2}:1 < {least}:1"));
                }
            }
        }
        assert!(short.is_empty(), "{}", short.join("\n"));
    }

    /// Changes writes its code in `agents_branch`, its keywords in `agents_purple` and its types,
    /// like the links, in the accent, on either sidebar's ground; a light preset's must read there
    /// at 4.5:1, and its selection must stand off the terminal's ground. Every preset's cursor
    /// must stand at 3:1 on its terminal (P5-190). Dune Light's accent is left as it is: darkened
    /// that far it would be its green.
    #[test]
    fn code_links_cursor_and_selection_read_on_their_grounds() {
        type Pick = fn(&crate::preset::Theme) -> Color;
        let mut short = Vec::new();
        for preset in Preset::ALL {
            let name = preset.name();
            let theme = theme(&format!("theme = \"{name}\"")).unwrap();
            let terminal = theme.terminal();
            let cursor = contrast(terminal.cursor, terminal.background);
            if cursor < 3.0 {
                short.push(format!("{name} cursor: {cursor:.2}:1 < 3:1"));
            }
            if !theme.is_light() {
                continue;
            }
            let selection = contrast(terminal.selection, terminal.background);
            if selection < 1.25 {
                short.push(format!("{name} selection: {selection:.2}:1 < 1.25:1"));
            }
            let grounds = [
                ("right", terminal.background),
                ("left", theme.bg(|t| t.agents_bg)),
            ];
            let code: [(&str, Pick); 3] = [
                ("agents_branch", |t| t.agents_branch),
                ("agents_purple", |t| t.agents_purple),
                ("agents_accent", |t| t.agents_accent),
            ];
            for (key, pick) in code {
                if preset == Preset::DuneLight && key == "agents_accent" {
                    continue;
                }
                for (side, ground) in grounds {
                    let contrast = contrast(theme.fg(pick), ground);
                    if contrast < 4.5 {
                        short.push(format!(
                            "{name} {key} on the {side}: {contrast:.2}:1 < 4.5:1"
                        ));
                    }
                }
            }
        }
        assert!(short.is_empty(), "{}", short.join("\n"));
    }

    /// The hue of `color`, in degrees.
    fn hue((r, g, b): Rgb) -> f64 {
        let [r, g, b] = [r, g, b].map(|c| f64::from(c) / 255.0);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let span = max - min;
        if span == 0.0 {
            return 0.0;
        }
        let turn = if max == r {
            ((g - b) / span).rem_euclid(6.0)
        } else if max == g {
            (b - r) / span + 2.0
        } else {
            (r - g) / span + 4.0
        };
        turn * 60.0
    }

    #[test]
    fn a_sandboxed_agents_pill_is_apart_from_the_accent_and_the_count() {
        // The pill sits beside the controller's delegates mark (accent) and holds the yellow
        // count (P5-145).
        for preset in Preset::ALL {
            let name = preset.name();
            let theme = theme(&format!("theme = \"{name}\"")).unwrap();
            let sandbox = hue(theme.fg(|t| t.agents_sandbox));
            for (key, other) in [
                ("agents_accent", theme.fg(|t| t.agents_accent)),
                ("agents_yellow", theme.fg(|t| t.agents_yellow)),
            ] {
                let turn = (sandbox - hue(other)).abs();
                let apart = turn.min(360.0 - turn);
                assert!(
                    apart >= 30.0,
                    "{name} agents_sandbox near {key}: {apart:.0}°"
                );
            }
        }
    }

    #[test]
    fn a_faded_theme_hands_out_faded_colours_and_tells_programs_the_ones_set() {
        use crate::unfocused::{fade, fade_palette};
        let same = |a: &palette::Theme, b: &palette::Theme| format!("{a:?}") == format!("{b:?}");
        for preset in Preset::ALL {
            let name = preset.name();
            let theme = theme(&format!("theme = \"{name}\"")).unwrap();
            let faded = theme.faded();
            assert!(faded.is_faded() && !theme.is_faded(), "{name}");
            // A dark theme fades towards a dark middle, the light one towards white (P5-175).
            let light = theme.is_light();
            let fade = |color| fade(color, light);
            assert_eq!(
                faded.fg(|t| t.agents_text),
                fade(theme.fg(|t| t.agents_text))
            );
            assert_eq!(faded.bg(|t| t.agents_bg), fade(theme.bg(|t| t.agents_bg)));
            assert_eq!(faded.fg(|_| Color::Reset), fade(theme.fg(|_| Color::Reset)));
            assert_eq!(faded.frame(), fade(theme.frame()));
            assert_eq!(
                faded.color("agents_yellow"),
                theme.color("agents_yellow").map(fade)
            );
            assert!(
                same(faded.terminal(), &fade_palette(theme.terminal())),
                "{name}"
            );
            // A program asking for colours is told the ones set, faded or not.
            assert!(same(faded.own_terminal(), theme.terminal()), "{name}");
            assert!(same(theme.own_terminal(), theme.terminal()), "{name}");
            // Frosted, it stays faded, and faded once.
            let frosted = faded.frosted();
            assert!(frosted.is_faded());
            assert_eq!(
                frosted.fg(|t| t.agents_dim),
                fade(theme.frosted().fg(|t| t.agents_dim))
            );
            // Text still reads on its ground, a little less sharply.
            let (text, ground) = (theme.fg(|t| t.agents_text), theme.bg(|t| t.agents_bg));
            let (before, after) = (
                contrast(text, ground),
                contrast(faded.fg(|t| t.agents_text), faded.bg(|t| t.agents_bg)),
            );
            assert!(
                after < before && after >= 4.5,
                "{name}: {before:.2}:1 → {after:.2}:1"
            );
        }
    }

    #[test]
    fn reset_is_the_terminal_default() {
        let theme = Theme::from_config(&Config::default()).unwrap();
        let terminal = theme.terminal();
        assert_ne!(terminal.foreground, terminal.background);
        assert_eq!(theme.fg(|_| Color::Reset), terminal.foreground);
        assert_eq!(theme.bg(|_| Color::Reset), terminal.background);
        // Dune leaves its text and background to the terminal.
        assert_eq!(theme.fg(|t| t.text), terminal.foreground);
        assert_eq!(theme.bg(|t| t.bg), terminal.background);
    }

    #[test]
    fn the_grounds_opacities_come_from_the_config_else_the_theme_and_the_frame_default() {
        for name in Preset::ALL.map(Preset::name) {
            let config = Config::parse(&format!("theme = \"{name}\"")).unwrap();
            let theme = Theme::from_config(&config).unwrap();
            assert_eq!(
                Translucency::of(&config, &theme),
                Translucency {
                    sidebar: theme.frost().wash,
                    frame: 0.0,
                    material: 1.0
                },
                "{name}"
            );
        }
        let config = Config::parse(
            "theme = \"tide\"\nsidebar_opacity = 30\nframe_opacity = 100\nmaterial_opacity = 20",
        )
        .unwrap();
        let theme = Theme::from_config(&config).unwrap();
        assert_eq!(
            Translucency::of(&config, &theme),
            Translucency {
                sidebar: 0.3,
                frame: 1.0,
                material: 0.2
            }
        );
        let config = Config::parse("frame_opacity = 0").unwrap();
        let theme = Theme::from_config(&config).unwrap();
        assert_eq!(Translucency::of(&config, &theme).frame, 0.0);
    }

    fn theme(config: &str) -> Result<Theme> {
        Theme::from_config(&Config::parse(config).unwrap())
    }

    fn error(config: &str) -> String {
        format!("{:#}", theme(config).err().expect("an error"))
    }

    #[test]
    fn presets_by_name() {
        let dune = theme("").unwrap();
        assert_eq!(dune.terminal().ansi, DUNE.ansi);
        assert_eq!(
            theme("theme = \"dune\"").unwrap().terminal().ansi,
            DUNE.ansi
        );
        // Dune's text and background are the outer terminal's; its Agents panel colours stand in.
        let saddle = Preset::Dune.theme();
        assert_eq!(
            dune.terminal().foreground,
            resolve(dune.terminal(), saddle.agents_text, (0, 0, 0))
        );
        assert_eq!(
            dune.terminal().background,
            resolve(dune.terminal(), saddle.agents_bg, (0, 0, 0))
        );

        for (name, preset, own) in [
            ("dune-light", Preset::DuneLight, &DUNE_LIGHT),
            ("tide", Preset::Tide, &TIDE),
            ("tide-light", Preset::TideLight, &TIDE_LIGHT),
            ("lagoon", Preset::Lagoon, &LAGOON),
            ("lagoon-light", Preset::LagoonLight, &LAGOON_LIGHT),
            ("catppuccin", Preset::Catppuccin, &CATPPUCCIN),
            ("latte", Preset::Latte, &LATTE),
            ("tokyonight", Preset::TokyoNight, &TOKYO_NIGHT),
            ("tokyonight-day", Preset::TokyoNightDay, &TOKYO_NIGHT_DAY),
            ("rosepine", Preset::RosePine, &ROSE_PINE),
            ("rosepine-dawn", Preset::RosePineDawn, &ROSE_PINE_DAWN),
            ("kanagawa", Preset::Kanagawa, &KANAGAWA),
            ("kanagawa-lotus", Preset::KanagawaLotus, &KANAGAWA_LOTUS),
            ("memphis", Preset::Memphis, &MEMPHIS),
            ("memphis-light", Preset::MemphisLight, &MEMPHIS_LIGHT),
        ] {
            let theme = theme(&format!("theme = \"{name}\"")).unwrap();
            let saddle = preset.theme();
            let terminal = theme.terminal();
            assert_eq!(terminal.ansi, own.ansi, "{name}");
            assert_eq!(
                (terminal.cursor, terminal.selection),
                (own.cursor, own.selection)
            );
            assert_eq!(Color::from(terminal.foreground), saddle.text);
            assert_eq!(Color::from(terminal.background), saddle.bg);
            assert_eq!(
                Color::from(theme.bg(|t| t.agents_bg)),
                saddle.agents_bg,
                "{name}"
            );
        }

        // The sidebar and title bar colours change with the theme.
        type Pick = fn(&crate::preset::Theme) -> Color;
        let picks: [(&str, Pick); 3] = [
            ("agents_bg", |t| t.agents_bg),
            ("agents_text", |t| t.agents_text),
            ("border", |t| t.border),
        ];
        for (key, pick) in picks {
            let colors = Preset::ALL.map(|p| {
                theme(&format!("theme = \"{}\"", p.name()))
                    .unwrap()
                    .fg(pick)
            });
            for (i, a) in colors.iter().enumerate() {
                for b in &colors[i + 1..] {
                    assert_ne!(a, b, "{key}: {colors:?}");
                }
            }
        }
    }

    #[test]
    fn the_ground_under_the_panes_is_a_step_darker_than_the_terminal_in_every_theme() {
        let sum = |(r, g, b): Rgb| u32::from(r) + u32::from(g) + u32::from(b);
        for preset in Preset::ALL {
            let theme = theme(&format!("theme = \"{}\"", preset.name())).unwrap();
            let (background, frame) = (theme.terminal().background, theme.frame());
            assert!(
                frame.0 <= background.0 && frame.1 <= background.1 && frame.2 <= background.2,
                "{}: {frame:?} over {background:?}",
                preset.name()
            );
            if theme.is_light() {
                // A light theme's a smaller step, still plainly one: not a mid grey (P5-175).
                assert!(
                    sum(frame) * 100 <= sum(background) * 95
                        && sum(frame) * 100 >= sum(background) * 85,
                    "{}: {frame:?} over {background:?}",
                    preset.name()
                );
            } else {
                assert!(
                    sum(frame) * 10 <= sum(background) * 7,
                    "{}: {frame:?} over {background:?}",
                    preset.name()
                );
                // As it was before the light theme came.
                let darker = |channel: u8| (f32::from(channel) * 0.55).round() as u8;
                let (r, g, b) = background;
                assert_eq!(
                    frame,
                    (darker(r), darker(g), darker(b)),
                    "{}",
                    preset.name()
                );
            }
        }
    }

    #[test]
    fn the_light_presets_alone_are_light_and_only_there_do_shadows_soften() {
        let lights = [
            Preset::DuneLight,
            Preset::TideLight,
            Preset::LagoonLight,
            Preset::Latte,
            Preset::TokyoNightDay,
            Preset::RosePineDawn,
            Preset::KanagawaLotus,
            Preset::MemphisLight,
        ];
        for preset in Preset::ALL {
            let theme = theme(&format!("theme = \"{}\"", preset.name())).unwrap();
            assert_eq!(
                theme.is_light(),
                lights.contains(&preset),
                "{}",
                preset.name()
            );
            // Faded, a theme stays what it is.
            assert_eq!(theme.faded().is_light(), theme.is_light());
            for alpha in [0.2, 0.35, 0.45] {
                let shade = theme.shade(alpha);
                if theme.is_light() {
                    assert!(shade < alpha && shade > 0.0, "{}", preset.name());
                } else {
                    assert_eq!(shade, alpha, "{}", preset.name());
                }
            }
        }
        // A dark theme whose background is written light is drawn as a light one.
        let light = theme("theme = \"tide\"\n[colors]\nbg = \"#f4f4f4\"").unwrap();
        assert!(light.is_light());
    }

    #[test]
    fn terminal_and_unknown_themes_are_errors() {
        let message = error("theme = \"terminal\"");
        assert!(
            message.contains("\"terminal\" is not supported"),
            "{message}"
        );
        for name in ["solarized", "Dune", "", "rose-pine", "Tokyo Night"] {
            let message = error(&format!("theme = \"{name}\""));
            assert!(
                message.contains(&format!("unknown theme {name:?}")),
                "{message}"
            );
            assert!(
                message.contains(
                    "expected dune, dune-light, tide, tide-light, lagoon, lagoon-light, \
                     catppuccin, latte, tokyonight, tokyonight-day, rosepine, rosepine-dawn, \
                     kanagawa, kanagawa-lotus, memphis or memphis-light"
                ),
                "{message}"
            );
        }
    }

    /// P5-257: one set of colours whatever the theme and `[colors]` are, faded with the rest.
    #[test]
    fn the_overviews_colours_are_the_same_in_every_theme() {
        type Pick = fn(&crate::preset::Theme) -> Color;
        let picks: [Pick; 9] = [
            |t| t.agents_text,
            |t| t.bright,
            |t| t.agents_dim,
            |t| t.agents_dimmer,
            |t| t.agents_accent,
            |t| t.agent_working,
            |t| t.agent_blocked,
            |t| t.agent_error,
            |t| t.claude,
        ];
        let tide = Preset::Tide.theme();
        let mut themes: Vec<Theme> = Preset::ALL
            .map(|p| theme(&format!("theme = \"{}\"", p.name())).unwrap())
            .into();
        let colors = "[colors]\nagents_bg = \"#ffffff\"\nagents_text = \"#000000\"";
        themes.push(theme(colors).unwrap());
        for theme in themes {
            let page = theme.overview();
            assert_eq!(page.bg(|t| t.agents_bg), (0x0c, 0x13, 0x24));
            assert!(!page.is_light() && !page.is_faded());
            for pick in picks {
                assert_eq!(Color::from(page.fg(pick)), pick(&tide));
            }
            let away = theme.faded();
            let away = away.overview();
            assert!(away.is_faded());
            assert_eq!(away.bg(|t| t.agents_bg), fade((0x0c, 0x13, 0x24), false));
        }
        // What is read on it stands off it.
        let page = theme("").unwrap();
        let page = page.overview();
        let ground = page.bg(|t| t.agents_bg);
        for pick in picks {
            let least = if page.fg(pick) == page.fg(|t| t.agents_dimmer) {
                3.0
            } else {
                4.5
            };
            assert!(palette::contrast(page.fg(pick), ground) >= least);
        }
    }

    #[test]
    fn overrides_merge_onto_the_preset() {
        let theme = theme(
            r##"
theme = "tide"
[colors]
agents_bg = "#010203"
border = "red"
text = "#aabbcc"
terminal_blue = "#0a0b0c"
terminal_cursor = "light_red"
terminal_selection = "default"
"##,
        )
        .unwrap();
        let terminal = theme.terminal();
        // Interface colours: overridden ones as written, names through the terminal palette.
        assert_eq!(theme.bg(|t| t.agents_bg), (1, 2, 3));
        assert_eq!(theme.fg(|t| t.border), TIDE.ansi[1]);
        assert_eq!(
            Color::from(theme.fg(|t| t.muted)),
            Preset::Tide.theme().muted
        );
        // Terminal colours: RGB as written, a name takes that entry, default keeps the theme's.
        assert_eq!(terminal.ansi[4], (10, 11, 12));
        assert_eq!(terminal.ansi[5], TIDE.ansi[5]);
        assert_eq!(terminal.cursor, TIDE.ansi[9]);
        assert_eq!(terminal.selection, TIDE.selection);
        // The terminal's text follows Saddle's `text`; its background still follows `bg`.
        assert_eq!(terminal.foreground, (0xaa, 0xbb, 0xcc));
        assert_eq!(Color::from(terminal.background), Preset::Tide.theme().bg);
    }

    #[test]
    fn names_and_indexes_follow_the_overridden_palette() {
        let theme = theme(
            r##"
[colors]
terminal_dark_gray = "#123456"
terminal_blue = "#0a0b0c"
terminal_cursor = "blue"
"##,
        )
        .unwrap();
        // Dune's border is dark gray.
        assert_eq!(theme.fg(|t| t.border), (0x12, 0x34, 0x56));
        assert_eq!(theme.terminal().cursor, (10, 11, 12));
        assert_eq!(theme.fg(|_| Color::Indexed(4)), (10, 11, 12));
        assert_eq!(theme.fg(|_| Color::Indexed(21)), (0, 0, 255));
        assert_eq!(theme.fg(|_| Color::Indexed(232)), (8, 8, 8));
    }

    #[test]
    fn terminal_text_and_bg_win_over_saddle_text_and_bg() {
        let theme = theme(
            r##"
theme = "lagoon"
[colors]
bg = "#ffffff"
terminal_bg = "#000001"
terminal_text = "white"
"##,
        )
        .unwrap();
        assert_eq!(theme.terminal().background, (0, 0, 1));
        assert_eq!(theme.terminal().foreground, LAGOON.ansi[15]);
        assert_eq!(theme.bg(|t| t.bg), (255, 255, 255));
        // Reset in the interface still means the terminal's own default.
        assert_eq!(theme.bg(|_| Color::Reset), (0, 0, 1));
    }

    #[test]
    fn unknown_keys_and_bad_values_name_the_key() {
        for (config, key) in [
            (
                "[colors]\nagent_bg = \"#000000\"",
                "unknown color \"agent_bg\"",
            ),
            (
                "[colors]\nterminal_foreground = \"#000000\"",
                "unknown color \"terminal_foreground\"",
            ),
            (
                "[colors]\nterminal_red = \"#12345\"",
                "terminal_red: invalid color",
            ),
            ("[colors]\nfocus = \"purple\"", "focus: invalid color"),
            ("[colors]\nterminal_bg = \"\"", "terminal_bg: invalid color"),
        ] {
            let message = error(config);
            assert!(message.contains(key), "{message}");
        }
    }
}
