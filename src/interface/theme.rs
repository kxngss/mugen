//! The colours of the interface: those of the board and its controls, made to fit the background,
//! and mixes of two themes.

use rune::{Color, oklch};

/// The colours are listed once, so a mix of two themes cannot forget one.
macro_rules! theme {
    ($($(#[$doc:meta])* pub $name:ident: Color,)* ; $($(#[$note:meta])* pub $fixed:ident: u32,)*) => {
        #[derive(Clone, Debug, PartialEq)]
        pub struct Theme {
            $($(#[$doc])* pub $name: Color,)*
            $($(#[$note])* pub $fixed: u32,)*
        }

        impl Theme {
            /// `t` of the way to another theme.
            pub fn mix(&self, to: &Self, t: f32) -> Self {
                Self {
                    $($name: self.$name.mix(to.$name, t),)*
                    $($fixed: to.$fixed,)*
                }
            }

            /// The largest step any colour still has to go.
            pub fn distance(&self, to: &Self) -> f32 {
                let far = |a: Color, b: Color| {
                    (a.r - b.r).abs().max((a.g - b.g).abs()).max((a.b - b.b).abs())
                };
                [$(far(self.$name, to.$name)),*].into_iter().fold(0.0, f32::max)
            }
        }
    };
}

theme! {
    pub canvas: Color,
    pub ink: Color,
    /// Ink on light paper.
    pub ink_dark: Color,
    /// A notebook's margin line.
    pub margin: Color,
    /// Around a finite page, and its default border.
    pub desk: Color,
    pub edge: Color,
    pub surface: Color,
    /// A surface where light falls on it, and at its foot.
    pub surface_top: Color,
    pub surface_low: Color,
    /// Menus over a surface.
    pub raised: Color,
    /// The tray of a tool's settings, over the bar.
    pub tray: Color,
    pub titlebar: Color,
    /// The same wash over light paper.
    pub titlebar_light: Color,
    pub selected: Color,
    pub selected_hover: Color,
    pub selected_press: Color,
    pub on_selected: Color,
    pub icon: Color,
    pub readout: Color,
    /// Captions and units.
    pub quiet: Color,
    pub danger: Color,
    /// Something that needs a look, but is not wrong.
    pub warning: Color,
    /// Danger on light paper.
    pub danger_dark: Color,
    pub focus: Color,
    /// Selections and marks over the page.
    pub accent: Color,
    /// Lines that show what a dragged object lines up with.
    pub guide: Color,
    pub highlight: Color,
    pub shadow: Color,
    /// Shadows of what floats over the board.
    pub shade: Color,
    /// The liquid. `reflection_cool` and `reflection_warm` are its cyan and pink.
    pub cobalt: Color,
    pub violet: Color,
    pub reflection_cool: Color,
    pub reflection_warm: Color,
    /// The light under the picked tool.
    pub glow: Color,
    pub rim_light: Color,
    pub rim_cool: Color,
    pub rim_base: Color,
    ;
    /// Marks of a model in the gallery, and of the picked one.
    pub swatch: u32,
    pub swatch_on: u32,
    /// Paper under the picked model.
    pub swatch_paper: u32,
}

/// Page colours offered besides the default.
pub const PAPERS: [(&str, u32); 7] = [
    ("Board", starter::BOARD),
    ("Slate", 0x1a1c22),
    ("Dark board", starter::DARK_BOARD),
    ("Navy", 0x10202e),
    ("White", 0xffffff),
    ("Cream", 0xf5efe0),
    ("Mist", 0xe8eef4),
];
/// Model and border colours offered besides the default.
pub const RULES: [(&str, u32); 5] = [
    ("Silver", 0xa9adb8),
    ("Blue", 0x5b8def),
    ("Red", 0xe0605a),
    ("Green", 0x4fae7a),
    ("Lavender", 0xbeb6ee),
];

/// Colours offered for ink, text and shapes besides the page's own.
pub const INKS: [(&str, u32); 9] = [
    ("Black", 0x15161a),
    ("White", 0xf7f7fa),
    ("Grey", 0x8b8f9a),
    ("Red", 0xc94f4a),
    ("Orange", 0xd08443),
    ("Yellow", 0xe3c25a),
    ("Green", 0x3f9468),
    ("Blue", 0x4a78cf),
    ("Violet", starter::ACCENT),
];

/// Colours offered for a highlight behind words. They are painted half transparent.
pub const HIGHLIGHTS: [(&str, u32); 7] = [
    ("Yellow", 0xf2cf4a),
    ("Peach", 0xeda56a),
    ("Pink", 0xe58bb0),
    ("Lavender", 0xb09df0),
    ("Blue", 0x7badea),
    ("Green", 0x74c494),
    ("Grey", 0x9a9ca6),
];

/// What moves in a step of a solution, on light and dark pages: three for what goes elsewhere, and
/// the last for what cancels.
pub const STEP_LIGHT: [u32; 4] = [0xd1495b, 0x1f7a8c, 0x7a4fc0, 0xa86a00];
pub const STEP_DARK: [u32; 4] = [0xff8a96, 0x5cc8dc, 0xbd9cf5, 0xf0b54a];

/// Colours of the series in a chart on light and dark pages, in the order they are given out.
/// The order keeps neighbours apart for colour-blind eyes too, so none is moved or left out.
pub const CHART_LIGHT: [u32; 8] = [
    0x5b46b8, 0xa06a0c, 0x00829c, 0xc0523f, 0x8a5bc9, 0x24845a, 0x3a6fc4, 0xb8457f,
];
pub const CHART_DARK: [u32; 8] = [
    0x8b78e0, 0xb98a2c, 0x1fa3b5, 0xd06a55, 0xa878d8, 0x3f9f70, 0x5a8fe0, 0xd0608f,
];

/// The little picture that stands in for a photo in the settings: the sky above and below, the
/// sun, and the hills.
pub const LANDSCAPE: [u32; 5] = [0x4a5fa8, 0xd9a6b8, 0xf0d9a0, 0x5c5288, 0x2d2a52];

/// What the tools in the bar are made of, from the lit side to the dark one.
pub mod prop {
    pub const BARREL: [u32; 3] = [0xb9bbbf, 0x96989d, 0x717378];
    pub const WOOD: [u32; 2] = [0xcdb594, 0xab9372];
    pub const RUBBER: [u32; 2] = [0xdedbd5, 0xbcb8b1];
    pub const SLEEVE: [u32; 2] = [0x6b6e74, 0x52555a];
    pub const STRIPE: [u32; 2] = [0xa9abb0, 0x85878c];
    /// Nibs, ferrules and cans, and the grips and collars between them.
    pub const METAL: [u32; 3] = [0xd4d6da, 0xa9acb2, 0x7d8086];
    pub const GRIP: [u32; 2] = [0x55585e, 0x3f4247];
    /// The cut edge of a card.
    pub const EDGE: u32 = 0x8b8d92;
}

/// Pointers of Mugen' own. The user picks these, and they lie over the page and the controls alike.
pub mod pointer {
    /// Light, body and deep colour, and the line around, which keeps it clear of any page.
    pub const FINISHES: [(&str, [u32; 4]); 18] = [
        ("Ink", [0x4a4c54, 0x1f2025, 0x0b0b0d, 0xffffff]),
        ("Paper", [0xffffff, 0xf4f4f6, 0xc9ccd3, 0x1b1c20]),
        ("Graphite", [0xa3a6ad, 0x686b73, 0x3a3c42, 0xffffff]),
        ("Silver", [0xffffff, 0xc3c7ce, 0x7d828c, 0x26282d]),
        ("Gold", [0xfff0b8, 0xe2b040, 0x94620f, 0x35220a]),
        ("Copper", [0xffd9bd, 0xcf7d50, 0x7a3a20, 0x30150a]),
        ("Honey", [0xffec94, 0xf9b92e, 0xd0720a, 0x3a2405]),
        ("Ember", [0xffd65c, 0xf5702a, 0xb01c22, 0xffffff]),
        ("Coral", [0xffc0ae, 0xf4705a, 0xb8322f, 0xffffff]),
        ("Rose", [0xffd3e2, 0xf0709f, 0xa82a62, 0xffffff]),
        ("Plum", [0xe3c4f8, 0x9159c8, 0x47207c, 0xffffff]),
        ("Cobalt", [0xa9c4ff, 0x3f6dea, 0x1a2b94, 0xffffff]),
        ("Sky", [0xd2f1ff, 0x55b8ee, 0x1c69b2, 0xffffff]),
        ("Jade", [0xb4f5d8, 0x33b98e, 0x0b6554, 0xffffff]),
        ("Moss", [0xdcefa6, 0x7fae48, 0x3d6427, 0xffffff]),
        ("Aurora", [0xb6ffd2, 0x35c4c6, 0x3350c6, 0xffffff]),
        ("Sunset", [0xffd983, 0xf2647c, 0x5638ac, 0xffffff]),
        ("Crystal", [0x9df3f5, 0x8d8ff2, 0xf08ac6, 0xffffff]),
    ];
    /// What parts of them are made of, whatever the finish: wood, metal, rubber, leaves, fire, and
    /// graphite.
    pub const MATERIALS: [(&str, u32); 9] = [
        ("w", 0xe3bd8c),
        ("W", 0xa87848),
        ("m", 0xd9dce1),
        ("r", 0xf3b5b0),
        ("R", 0xd48a86),
        ("k", 0x2b2d33),
        ("l", 0x5fae4e),
        ("f", 0xf26a2a),
        ("Y", 0xffd45a),
    ];
}

/// Paper and model colours of the presets Mugen comes with.
pub mod starter {
    /// Behind text that is given a fill, and the far end of a shape's gradient.
    pub const NOTE: u32 = 0xf2d98a;
    pub const FADE: u32 = 0x43237d;
    /// Outlines and handles of a selection, and the highlighter's ink.
    pub const ACCENT: u32 = 0x6a55b8;
    pub const MARKER: u32 = 0xffe066;
    /// The outline of what the eraser takes away.
    pub const ERASER: u32 = 0xe5484d;
    pub const BOARD: u32 = 0xd6d6d6;
    /// The board every new page starts as.
    pub const DARK_BOARD: u32 = 0x535353;
    pub const BLUEPRINT: [u32; 2] = [0x123266, 0x5f8fd6];
    pub const CHALKBOARD: [u32; 2] = [0x1d342c, 0x46675a];
    pub const LAB: [u32; 2] = [0xf6f3e7, 0x9fc0b0];
    pub const CHEMISTRY: [u32; 2] = [0xffffff, 0xb4c0d0];
    pub const ESSAY: [u32; 2] = [0xffffff, 0xb4c0d0];
    pub const LECTURE: [u32; 2] = [0xfaf6ea, 0xb9b3a0];
    pub const MUSIC: [u32; 2] = [0xf8f4e8, 0x6f6a5c];
    pub const ISOMETRIC: [u32; 2] = [0x16181f, 0x3f4a66];
    pub const SLIDE: [u32; 2] = [0x101014, 0x5a5e69];
}

/// The people at a shared board, on light paper and on dark. Whoever shares it has the first.
pub const PEOPLE: [[u32; 8]; 2] = [
    [
        0x2a62d8, 0xb8620a, 0x1f8a3b, 0xc92a86, 0x00839a, 0x7d3fc8, 0xd03a2f, 0x7a7a00,
    ],
    [
        0x7aa8ff, 0xffa14a, 0x6fd97f, 0xff85c2, 0x4fd3e6, 0xb98cff, 0xff7a6b, 0xe6d84a,
    ],
];

/// The settings window: every area is a page with its own paper and its own ink. These belong to it
/// and to the preview in it, and to nothing else.
pub mod area;

/// `share` of the way from one colour to another, as the eye sees it.
fn shift(from: Color, to: Color, share: f32) -> Color {
    let (a, b) = (from.to_oklab(), to.to_oklab());
    Color::from_oklab(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * share))
}

/// Graphite: surfaces and controls without a hue, so the only colour among them is the user's own.
/// The colours of the liquid stay with the title bar and marks on the page.
impl Default for Theme {
    fn default() -> Self {
        Self {
            canvas: Color::srgb(0x0b0b0c),
            ink: Color::srgb(0xf7f7fa),
            ink_dark: Color::srgb(0x15161a),
            margin: Color::srgb(0xe0605a),
            desk: Color::srgb(0x100e18),
            edge: Color::srgb(0x5a5e69),
            surface: Color::srgb(area::ALIKE),
            surface_top: Color::srgb(0x1e1f22),
            surface_low: Color::srgb(0x131416),
            raised: Color::srgb(0x1e1f22),
            tray: Color::srgb(0x25272a),
            titlebar: Color::srgb(0x0c0920),
            titlebar_light: Color::srgb(0x857cae),
            selected: Color::srgb(0x3d3f44),
            selected_hover: Color::srgb(0x484a50),
            selected_press: Color::srgb(0x34363a),
            on_selected: Color::srgb(0xf5f5f6),
            icon: Color::srgb(0xa9abb0),
            readout: Color::srgb(0xdcdde0),
            quiet: Color::srgb(0x8f9298),
            danger: Color::srgb(0xe8799a),
            danger_dark: Color::srgb(0x6e0a2e),
            warning: Color::srgb(0xc9a86a),
            focus: Color::srgb(0x45e6fa),
            accent: Color::srgb(starter::ACCENT),
            guide: Color::srgb(0xc2477a),
            swatch: 0x5c5b66,
            swatch_on: 0xe2e1ea,
            swatch_paper: 0x2a2932,
            highlight: Color::WHITE,
            shadow: Color::BLACK,
            shade: Color::srgb(0x08090a),
            cobalt: Color::srgb(0x22348f),
            violet: Color::srgb(0x43237d),
            reflection_cool: Color::srgb(0x1c7287),
            reflection_warm: Color::srgb(0x8f3560),
            glow: Color::srgb(0x34409a),
            rim_light: Color::srgb(0xb4b6bb),
            rim_cool: Color::srgb(0x7c7e84),
            rim_base: Color::srgb(0x56585d),
        }
    }
}

impl Theme {
    /// The scheme for a page of this colour. Light pages have the near-black one. On a dark page
    /// everything is made from the page itself: surfaces are a step away from it, in its own hue.
    /// Around a finite page the desk is what the controls lie on.
    pub fn on(paper: Color, infinite: bool) -> Self {
        let base = Self::default();
        let light = |color: Color| color.luminance() > 0.2;
        let desk = if light(paper) {
            base.desk
        } else {
            let [_, c, h] = lch(paper);
            oklch(0.17, c.min(0.03), h)
        };
        let back = if infinite { paper } else { desk };
        if light(back) {
            return base;
        }
        let [l, c, h] = lch(back);
        // A grey has no hue to go by, and stays one.
        let c = if c < 0.006 { 0.0 } else { c.min(0.05) };
        // Lighter than a dark page. A page of a middle tone has more room under it.
        let s = if l < 0.36 {
            (l + 0.055).max(0.215)
        } else {
            l * 0.5
        };
        let tone = |step: f32, share: f32| oklch(s + step, c * share, h);
        // Words keep their distance from the lightest surface.
        let word = |l: f32, share: f32| oklch(l.max(s + 0.43), (c * share).min(0.02), h);
        Self {
            desk,
            surface: tone(0.0, 0.8),
            surface_top: tone(0.016, 0.8),
            surface_low: tone(-0.010, 0.8),
            raised: tone(0.028, 0.8),
            tray: tone(0.040, 0.8),
            titlebar: tone(-0.02, 0.8),
            selected: tone(0.135, 0.7),
            selected_hover: tone(0.165, 0.7),
            selected_press: tone(0.110, 0.7),
            on_selected: oklch(0.98, 0.004, h),
            icon: word(0.80, 0.5),
            readout: word(0.92, 0.3),
            quiet: word(0.72, 0.5),
            accent: oklch(0.74, 0.11, 290.0),
            guide: oklch(0.72, 0.15, 0.0),
            shade: oklch(l * 0.35, c * 0.6, h),
            cobalt: oklch(0.45, 0.06, h),
            violet: oklch(0.38, 0.06, h),
            reflection_cool: oklch(0.52, 0.06, h),
            reflection_warm: oklch(0.42, 0.05, h),
            glow: oklch(s + 0.20, (c * 1.6).min(0.07), h),
            rim_light: oklch(0.86, c * 0.4, h),
            rim_cool: oklch(0.62, c, h),
            rim_base: oklch(0.52, c * 0.8, h),
            ..base
        }
    }
}

/// Lightness, chroma and hue in degrees, as `oklch` takes them.
fn lch(color: Color) -> [f32; 3] {
    let Color { r, g, b, .. } = color;
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    let a = 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s;
    let b = 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s;
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        a.hypot(b),
        b.atan2(a).to_degrees().rem_euclid(360.0),
    ]
}

/// Whether black shows better on a colour than white.
pub fn is_light(color: Color) -> bool {
    contrast(Color::BLACK, color) > contrast(Color::WHITE, color)
}

/// How well one colour shows on another, from 1 to 21.
pub fn contrast(a: Color, b: Color) -> f32 {
    let (a, b) = (a.luminance() + 0.05, b.luminance() + 0.05);
    a.max(b) / a.min(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oklch_goes_there_and_back() {
        for rgb in [0x123266, 0x1d342c, 0xc94f4a] {
            let color = Color::srgb(rgb);
            let [l, c, h] = lch(color);
            let back = oklch(l, c, h);
            let far = [color.r - back.r, color.g - back.g, color.b - back.b];
            assert!(far.iter().all(|d| d.abs() < 2e-3), "{rgb:06x} {far:?}");
        }
    }

    #[test]
    fn every_area_of_the_settings_can_be_read() {
        let others = [area::PLAIN, area::EXPORT, area::IMPORT, area::TOGETHER];
        for pair in area::PAPERS.into_iter().chain(others) {
            let t = area::Area::new(pair.map(Color::srgb));
            for back in [t.paper, t.deep, t.surface_top, t.raised] {
                for word in [t.ink, t.quiet, t.readout, t.accent, t.warning, t.danger] {
                    let got = contrast(word, back);
                    assert!(got >= 4.5, "{pair:x?}: {got}");
                }
            }
        }
    }

    #[test]
    fn lines_have_no_hue_on_any_paper() {
        let own = [area::EXPORT, area::IMPORT, area::TOGETHER];
        let alike = [area::ALIKE, 0xf5efe0].map(|paper| [paper, area::PLAIN[1]]);
        for pair in area::PAPERS.into_iter().chain(own).chain(alike) {
            let t = area::Area::new(pair.map(Color::srgb));
            for line in [t.line(), t.edge(), t.track()] {
                assert!(line.r == line.g && line.g == line.b, "{pair:x?}: {line:?}");
            }
        }
    }

    #[test]
    fn any_colour_makes_a_window_that_can_be_read() {
        let steps = [0x00, 0x33, 0x66, 0x80, 0x99, 0xcc, 0xff];
        let all = steps
            .iter()
            .flat_map(|r| steps.iter().map(move |g| r << 16 | g << 8));
        for rgb in all.flat_map(|rg| steps.iter().map(move |b| rg | b)) {
            let paper = Color::srgb(rgb);
            let t = area::Area::new([paper, area::ink(paper)]);
            for back in [t.paper, t.deep, t.surface_top, t.raised] {
                for word in [t.ink, t.quiet, t.readout, t.accent] {
                    let got = contrast(word, back);
                    assert!(got >= 4.5, "{rgb:06x}: {got}");
                }
            }
            let main = contrast(t.deep, t.accent);
            assert!(main >= 4.5, "{rgb:06x} on a button: {main}");
        }
    }

    #[test]
    fn every_dark_page_gets_a_scheme_that_can_be_read() {
        let greys = (0..=0x7b).step_by(9).map(|v| v << 16 | v << 8 | v);
        let hues = [
            0x0b0b0c, 0x1a1c22, 0x10202e, 0x123266, 0x1d342c, 0x16181f, 0x101014, 0x5a1010,
            0x0000ff, 0x6a55b8, 0x3f5a20, 0x7a4a00,
        ];
        for rgb in greys.chain(hues) {
            let page = Color::srgb(rgb);
            if page.luminance() > 0.2 {
                continue;
            }
            for infinite in [true, false] {
                let t = Theme::on(page, infinite);
                let back = if infinite { page } else { t.desk };
                let on = |a, b, least: f32, what: &str| {
                    let got = contrast(a, b);
                    assert!(got >= least, "{rgb:06x} {infinite} {what}: {got}");
                };
                on(t.surface, back, 1.10, "surface on the page");
                on(t.tray, t.surface, 1.08, "tray on the bar");
                for surface in [t.surface_top, t.raised, t.tray] {
                    on(t.ink, surface, 7.0, "words");
                    on(t.icon, surface, 4.5, "icons");
                    on(t.quiet, surface, 4.5, "captions");
                }
                on(t.on_selected, t.selected, 4.5, "the picked tool");
                on(t.selected, t.surface, 1.3, "its pill");
                on(t.accent, back, 1.9, "a selection");
            }
        }
        assert_eq!(
            Theme::on(Color::srgb(starter::BOARD), true),
            Theme::default()
        );
    }
}
