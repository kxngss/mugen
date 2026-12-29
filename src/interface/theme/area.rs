//! The colours of the settings window: the paper and ink of every area, and what is mixed from
//! them.

use super::{Theme, contrast, is_light, lch, shift};
use rune::{Color, oklch};

/// Paper and ink of each area, in the order of `Tab::ALL`.
pub const PAPERS: [[u32; 2]; 14] = [
    [0x1b3a5c, 0xffd98a],
    [0x513608, 0xffcb57],
    [0x122f63, 0x8dbbff],
    [0x0d3d43, 0x6cd6d0],
    [0x3a4012, 0xd9e27c],
    [0x561f1b, 0xff9c88],
    [0x173c2b, 0x86d9a4],
    [0x552a0b, 0xffa75a],
    [0x2c2a5c, 0xb3b4ff],
    [0x4a1d3f, 0xf5a3d8],
    [0x3f2358, 0xd9b0ff],
    [0x1e2125, 0xd3e6f7],
    [0x3a342b, 0xf2e3bd],
    [0x17384a, 0x9bdcf5],
];
/// The paper of every panel where they are all alike, until the user picks another: the colour of
/// the toolbar, the pages bar and the layers panel over a light page.
pub const ALIKE: u32 = 0x17181a;
/// Under what is found in several areas, or changed in them.
pub const PLAIN: [u32; 2] = [0x292b2f, 0xf0e9d8];
/// The windows that write files and bring them in, which are pages of the same kind.
pub const EXPORT: [u32; 2] = [0x35265f, 0xc8b2ff];
pub const IMPORT: [u32; 2] = [0x4f1f42, 0xffa9dc];
/// The one with the people at the board.
pub const TOGETHER: [u32; 2] = [0x123f45, 0x8fe3d2];

/// One for each section of the features, in their order, on dark and on light paper.
const SECTION_DARK: [u32; 8] = [
    0xff8a80, 0xf5bd4f, 0x8fd66b, 0x4fd8d0, 0x78adff, 0xbd9cf5, 0xff9e57, 0xff8fcf,
];
const SECTION_LIGHT: [u32; 8] = [
    0xc62f2f, 0x96600a, 0x37801f, 0x0b7a75, 0x2563c9, 0x7a45c4, 0xb4530f, 0xb52a7c,
];

/// The colours an area gives the window. `theme` has the usual names for them, and its accent
/// is the area's ink. Only the paper and what the accent marks have a hue: words, lines and
/// controls are greys on every paper.
#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub theme: Theme,
    /// The window itself.
    pub paper: Color,
    /// Words and marks on the accent, and small labels that lie over a picture.
    pub deep: Color,
}

impl std::ops::Deref for Area {
    type Target = Theme;

    fn deref(&self) -> &Theme {
        &self.theme
    }
}

impl Area {
    pub fn new([paper, ink]: [Color; 2]) -> Self {
        let bright = is_light(paper);
        let paper = clear(paper);
        if bright {
            return Self::bright(paper, ink);
        }
        let lit = |share| shift(paper, Color::WHITE, share);
        let shaded = |share| shift(paper, Color::BLACK, share);
        // Words get lighter until they can be read at the lightest place.
        let word = |color: Color| {
            let lighter = (0..=10).map(|i| shift(color, Color::WHITE, i as f32 / 10.0));
            let mut lighter = lighter.skip_while(|color| contrast(*color, lit(0.06)) < 4.5);
            lighter.next().unwrap_or(Color::WHITE)
        };
        let ink = word(ink);
        let quiet = word(Color::srgb(0xb2b4b9));
        let base = Theme::default();
        Self {
            paper,
            deep: shaded(0.16),
            theme: Theme {
                canvas: shift(paper, ink, 0.06),
                surface: shaded(0.29),
                surface_top: shaded(0.22),
                surface_low: shaded(0.36),
                raised: lit(0.06),
                tray: shaded(0.12),
                titlebar: shaded(0.45),
                selected: lit(0.20),
                selected_hover: lit(0.26),
                selected_press: lit(0.14),
                readout: word(Color::srgb(0xdcdde0)),
                icon: quiet,
                quiet,
                danger: word(base.danger),
                focus: Color::WHITE,
                warning: word(base.warning),
                accent: ink,
                shade: Color::srgb(0x0c0c0c),
                ..base
            },
        }
    }

    /// The same on light paper, where words are dark and light falls the other way.
    fn bright(paper: Color, ink: Color) -> Self {
        let lit = |share| shift(paper, Color::WHITE, share);
        let shaded = |share| shift(paper, Color::BLACK, share);
        let deep = shaded(0.06);
        let base = Theme::default();
        // Words get darker until they can be read at the darkest place.
        let word = |color: Color| {
            let darker = (0..=10).map(|i| shift(color, Color::BLACK, i as f32 / 10.0));
            let mut darker = darker.skip_while(|color| contrast(*color, deep) < 4.5);
            darker.next().unwrap_or(Color::BLACK)
        };
        let ink = word(ink);
        let quiet = word(Color::srgb(0x55575d));
        Self {
            paper,
            deep,
            theme: Theme {
                canvas: shift(paper, ink, 0.06),
                ink: word(base.ink_dark),
                surface: shaded(0.05),
                surface_top: shaded(0.03),
                surface_low: shaded(0.06),
                raised: lit(0.5),
                tray: shaded(0.05),
                titlebar: shaded(0.12),
                selected: shaded(0.16),
                selected_hover: shaded(0.20),
                selected_press: shaded(0.12),
                on_selected: base.ink_dark,
                readout: word(Color::srgb(0x2e3035)),
                icon: quiet,
                quiet,
                danger: word(base.danger_dark),
                focus: Color::BLACK,
                warning: word(base.warning),
                accent: ink,
                highlight: Color::BLACK,
                shade: Color::srgb(0x0c0c0c),
                ..base
            },
        }
    }

    /// Whether its paper is light.
    pub fn is_bright(&self) -> bool {
        self.highlight == Color::BLACK
    }

    /// The colour of the section of the features at `at`, readable on this paper.
    pub fn section(&self, at: usize) -> Color {
        let bright = self.is_bright();
        let (colors, to) = if bright {
            (SECTION_LIGHT, Color::BLACK)
        } else {
            (SECTION_DARK, Color::WHITE)
        };
        let ground = if bright {
            self.deep
        } else {
            shift(self.paper, Color::WHITE, 0.06)
        };
        let color = Color::srgb(colors[at % colors.len()]);
        (0..=10)
            .map(|i| shift(color, to, i as f32 / 10.0))
            .find(|color| contrast(*color, ground) >= 4.5)
            .unwrap_or(to)
    }

    /// The thin line around and between things.
    pub fn line(&self) -> Color {
        self.highlight.alpha(0.10)
    }

    /// The same around a control that is open or under the pointer.
    pub fn edge(&self) -> Color {
        self.highlight.alpha(0.26)
    }

    /// Under settings and people that belong together.
    pub fn card(&self) -> Color {
        self.highlight.alpha(0.04)
    }

    /// The part of a progress bar that is not filled.
    pub fn track(&self) -> Color {
        self.highlight.alpha(0.16)
    }

    /// A button beside the main one: at rest, under the pointer and pressed.
    pub fn control(&self) -> [Color; 3] {
        [0.08, 0.13, 0.18].map(|share| self.highlight.alpha(share))
    }

    /// The button a window is for, the same way.
    pub fn main(&self) -> [Color; 3] {
        [
            self.accent,
            self.accent.mix(self.highlight, 0.35),
            self.accent.mix(self.deep, 0.15),
        ]
    }

    /// Under what is picked, and the same under the pointer.
    pub fn picked(&self) -> [Color; 2] {
        // Under dark words it must not get too dark.
        let most = if self.is_bright() { 0.6 } else { 1.0 };
        [0.18, 0.24].map(|share| self.accent.alpha(share * most))
    }

    /// Under words that say what went wrong.
    pub fn alarm(&self) -> Color {
        self.danger.alpha(0.16)
    }

    /// The foot of the paper on its way to its quiet words, for folders and blank sheets.
    pub fn tint(&self, share: f32) -> Color {
        // Marks on it are dark where the paper is light.
        let share = if self.is_bright() { share * 0.4 } else { share };
        shift(self.deep, self.quiet, share)
    }

    /// Something pressed into the paper.
    pub fn sunk(&self, share: f32) -> Color {
        // Light paper shows a shadow much sooner.
        let share = if self.is_bright() {
            share * 0.35
        } else {
            share
        };
        self.shadow.alpha(share)
    }
}

/// Paper that words can be read on. Only a middle tone moves, and only as far as it has to.
fn clear(paper: Color) -> Color {
    let bright = is_light(paper);
    let to = if bright { Color::WHITE } else { Color::BLACK };
    (0..=20)
        .map(|i| shift(paper, to, i as f32 / 100.0))
        .find(|paper| {
            let light = paper.luminance();
            if bright { light > 0.22 } else { light < 0.135 }
        })
        .unwrap_or(paper)
}

/// An ink for paper of any colour, in its hue.
pub fn ink(paper: Color) -> Color {
    let [_, c, h] = lch(paper);
    let (plain, l) = if is_light(paper) {
        (Color::srgb(0x3a342b), 0.36)
    } else {
        (Color::srgb(PLAIN[1]), 0.86)
    };
    // A grey has no hue to go by.
    shift(plain, oklch(l, (c * 1.4).min(0.12), h), (c / 0.05).min(1.0))
}

/// Light and dark ground for trying a pointer on.
pub const TRY: [u32; 2] = [0xdedede, 0x1c1c1c];
/// The lines on it.
pub const RULE: u32 = 0x808080;
