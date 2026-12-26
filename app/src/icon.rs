//! The app icon: a black stirrup on a white rounded square in the macOS icon grid, no colour, after
//! rein's horseshoe. Drawn from the P5-203 design (`docs/设计稿/P5-203-黑白器物图标/Main.dc.html`,
//! option C), kept as SVG in `icon/` and rendered with resvg. `examples/bundle.rs` writes it into
//! `paddock.app`; the About window shows it too.
use resvg::{tiny_skia, usvg};

/// The whole icon, in a 1024-unit square.
const FULL: &str = include_str!("icon/paddock.svg");
/// The stirrup's silhouette alone, a little heavier: the leather slot, the groove and the nails on
/// the tread are under a pixel at this size and only smudge.
const SIMPLE: &str = include_str!("icon/paddock-small.svg");
/// That silhouette without the square, for the menu bar (P5-217).
const MENU_BAR: &str = include_str!("icon/paddock-menubar.svg");
/// At this size and below the simpler drawing is used.
const SMALL: u32 = 32;

/// An RGBA image `size` pixels square: transparent outside the rounded square, which takes
/// 824/1024 of the width like Apple's app icon grid.
pub fn icon(size: u32) -> Vec<u8> {
    render(if size <= SMALL { SIMPLE } else { FULL }, size)
}

/// The stirrup alone, `size` pixels square, black on nothing: the shape of the menu bar's icon.
pub fn menu_bar(size: u32) -> Vec<u8> {
    render(MENU_BAR, size)
}

fn render(svg: &str, size: u32) -> Vec<u8> {
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default())
        .expect("the icon's SVG is part of the source");
    let mut pixmap = tiny_skia::Pixmap::new(size, size).expect("an icon is at least a pixel");
    let scale = size as f32 / tree.size().width();
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    pixmap
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(rgba: &[u8], size: u32, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * size + x) * 4) as usize;
        rgba[at..at + 4].try_into().unwrap()
    }

    /// A point in the design's 1024 square, in pixels of a `size` icon.
    fn at(size: u32, x: u32, y: u32) -> (u32, u32) {
        (x * size / 1024, y * size / 1024)
    }

    fn is_white([r, g, b, a]: [u8; 4]) -> bool {
        a == 255 && r > 0xf0 && g > 0xf0 && b > 0xf0
    }

    fn is_black([r, g, b, a]: [u8; 4]) -> bool {
        a == 255 && r < 0x30 && g < 0x30 && b < 0x30
    }

    #[test]
    fn a_black_stirrup_sits_on_a_white_rounded_square() {
        let size = 1024;
        let rgba = icon(size);
        assert_eq!(rgba.len(), (size * size * 4) as usize);
        let px = |x, y| pixel(&rgba, size, x, y);
        // Outside the square and in its rounded corner: transparent.
        assert_eq!(px(10, 10)[3], 0);
        assert_eq!(px(110, 110)[3], 0);
        // The ground is plain white: at the top, inside the stirrup and beside it.
        for (x, y) in [(512, 140), (512, 520), (180, 512), (512, 860)] {
            assert!(is_white(px(x, y)), "ground at {x},{y}: {:?}", px(x, y));
        }
        // The iron is black: the loop at the top, both arms, the tread.
        for (x, y) in [(512, 265), (310, 650), (714, 650), (512, 750)] {
            assert!(is_black(px(x, y)), "iron at {x},{y}: {:?}", px(x, y));
        }
        // The slot for the leather and a nail on the tread are cut through to white.
        assert!(is_white(px(512, 299)), "slot {:?}", px(512, 299));
        assert!(is_white(px(512, 724)), "nail {:?}", px(512, 724));
        // No colour anywhere.
        assert!(
            rgba.chunks(4).all(|p| p[0] == p[1] && p[1] == p[2]),
            "a pixel with colour"
        );
    }

    #[test]
    fn small_icons_use_the_simpler_drawing() {
        for size in [16, 32] {
            assert!(icon(size) == render(SIMPLE, size), "{size}");
            assert!(icon(size) != render(FULL, size), "{size}");
        }
        assert!(icon(64) == render(FULL, 64));
        // The simpler tread has no nails: it stays solid black at 32.
        let (x, y) = at(32, 512, 724);
        assert!(is_black(pixel(&icon(32), 32, x, y)), "tread at 32");
    }

    #[test]
    fn the_menu_bars_icon_is_the_stirrup_alone() {
        for size in [16, 32] {
            let rgba = menu_bar(size);
            let alpha = |x: u32, y: u32| pixel(&rgba, size, x * size / 16, y * size / 16)[3];
            // Nothing round it nor inside it; the tread and both arms are there.
            for (x, y) in [(0, 0), (15, 0), (8, 7)] {
                assert_eq!(alpha(x, y), 0, "{size}: {x},{y}");
            }
            for (x, y) in [(8, 14), (2, 11), (13, 11)] {
                assert_eq!(alpha(x, y), 255, "{size}: {x},{y}");
            }
            assert!(rgba.chunks(4).all(|p| p[..3] == [0, 0, 0]));
        }
    }

    #[test]
    fn every_icon_size_has_the_stirrup() {
        for size in [16, 32, 64, 128, 256, 512, 1024] {
            let rgba = icon(size);
            let opaque = rgba.chunks(4).filter(|p| p[3] == 255).count();
            assert!(opaque > (size * size / 3) as usize, "{size}: {opaque}");
            let dark = rgba
                .chunks(4)
                .filter(|p| p[3] == 255 && p[..3].iter().map(|&c| c as u32).sum::<u32>() < 0x90)
                .count();
            assert!(dark > (size * size / 16) as usize, "{size}: {dark} dark");
        }
    }
}
