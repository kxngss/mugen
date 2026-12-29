//! A page's paper: its size, colours and printed model.

use crate::interface::theme::{Theme, starter};
use rune::Color;
use std::ops::RangeInclusive;

/// The world distance the camera's starting place is measured in.
pub const SPACING: f64 = 24.0;
const MM: f64 = 25.4;

/// Allowed sides of a sheet, and measures of the model, in page pixels.
pub const SIDE: RangeInclusive<f64> = 100.0..=20_000.0;
pub const CELL: RangeInclusive<f64> = 4.0..=800.0;
/// Allowed line weight of the model, in points at 100%.
pub const WEIGHT: RangeInclusive<f64> = 0.5..=4.0;
/// Resolutions offered, and what each suits.
pub const DPIS: [(u32, &str); 5] = [
    (72, "Classic screen"),
    (96, "Screen"),
    (150, "Draft print"),
    (300, "Print"),
    (600, "Fine print"),
];

/// What lengths are shown and typed in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Unit {
    Px,
    #[default]
    Mm,
    In,
}

impl Unit {
    pub const ALL: [Self; 3] = [Self::Px, Self::Mm, Self::In];

    pub fn name(self) -> &'static str {
        ["px", "mm", "in"][self as usize]
    }

    /// Pixels in one of this unit.
    pub fn pixels(self, dpi: u32) -> f64 {
        match self {
            Self::Px => 1.0,
            Self::Mm => f64::from(dpi) / MM,
            Self::In => f64::from(dpi),
        }
    }

    /// `px` in this unit, as short as it can be without lying.
    pub fn show(self, px: f64, dpi: u32) -> String {
        let places = [0, 2, 2][self as usize];
        let text = format!("{:.places$}", px / self.pixels(dpi));
        if text.contains('.') {
            text.trim_end_matches('0').trim_end_matches('.').to_owned()
        } else {
            text
        }
    }

    /// Reads a length. One typed with its own unit, such as `21cm` or `8.5 in`, wins over `self`.
    pub fn read(self, typed: &str, dpi: u32) -> Option<f64> {
        let typed = typed.trim().to_ascii_lowercase().replace(',', ".");
        let split = typed
            .find(|c: char| !(c.is_ascii_digit() || c == '.'))
            .unwrap_or(typed.len());
        let (number, unit) = typed.split_at(split);
        let per = match unit.trim() {
            "" => self.pixels(dpi),
            "px" => 1.0,
            "mm" => Self::Mm.pixels(dpi),
            "cm" => 10.0 * Self::Mm.pixels(dpi),
            "in" | "\"" | "inch" => Self::In.pixels(dpi),
            _ => return None,
        };
        number.parse::<f64>().ok().map(|n| n * per)
    }
}

/// A sheet size by name.
pub struct Format {
    pub name: &'static str,
    pub group: &'static str,
    /// Upright width and height, in `unit`.
    pub size: [f64; 2],
    pub unit: Unit,
}

const fn format(group: &'static str, name: &'static str, size: [f64; 2], unit: Unit) -> Format {
    Format {
        name,
        group,
        size,
        unit,
    }
}

pub const FORMATS: [Format; 12] = [
    format("ISO", "A2", [420.0, 594.0], Unit::Mm),
    format("ISO", "A3", [297.0, 420.0], Unit::Mm),
    format("ISO", "A4", [210.0, 297.0], Unit::Mm),
    format("ISO", "A5", [148.0, 210.0], Unit::Mm),
    format("ISO", "A6", [105.0, 148.0], Unit::Mm),
    format("US", "Letter", [8.5, 11.0], Unit::In),
    format("US", "Legal", [8.5, 14.0], Unit::In),
    format("US", "Tabloid", [11.0, 17.0], Unit::In),
    format("Screen", "Square", [1080.0, 1080.0], Unit::Px),
    format("Screen", "Full HD", [1080.0, 1920.0], Unit::Px),
    format("Screen", "4:3", [1200.0, 1600.0], Unit::Px),
    format("Screen", "4K", [2160.0, 3840.0], Unit::Px),
];
/// The format of a page that has just stopped being infinite.
const FIRST: usize = 2;

impl Format {
    /// Its upright size in page pixels.
    pub fn pixels(&self, dpi: u32) -> [f64; 2] {
        self.size.map(|v| v * self.unit.pixels(dpi))
    }
}

/// What is printed on the paper.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Model {
    None,
    Dots,
    Lines,
    #[default]
    Grid,
    /// A grid with every fifth line stronger.
    Graph,
    Cross,
    Isometric,
    /// Hexagons, for organic chemistry.
    Hexagons,
    /// The Cairo tiling: equal-sided pentagons that leave no gaps, as regular ones would.
    Pentagons,
    Notebook,
    Cornell,
    Handwriting,
    Music,
    Calligraphy,
    Polar,
}

/// What the numbers of a model stand for: the first and second measure, if it has them.
type Measures = [Option<&'static str>; 2];

impl Model {
    pub const ALL: [Self; 15] = [
        Self::None,
        Self::Dots,
        Self::Lines,
        Self::Grid,
        Self::Graph,
        Self::Cross,
        Self::Isometric,
        Self::Hexagons,
        Self::Pentagons,
        Self::Polar,
        Self::Notebook,
        Self::Cornell,
        Self::Handwriting,
        Self::Calligraphy,
        Self::Music,
    ];

    pub fn name(self) -> &'static str {
        crate::interface::i18n::label(self.id())
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::None => "Blank",
            Self::Dots => "Dots",
            Self::Lines => "Lines",
            Self::Grid => "Grid",
            Self::Graph => "Graph",
            Self::Cross => "Crosses",
            Self::Isometric => "Isometric",
            Self::Hexagons => "Hexagons",
            Self::Pentagons => "Pentagons",
            Self::Notebook => "Notebook",
            Self::Cornell => "Cornell notes",
            Self::Handwriting => "Handwriting",
            Self::Music => "Music",
            Self::Calligraphy => "Calligraphy",
            Self::Polar => "Polar",
        }
    }

    /// Names of the measures the model has.
    pub fn measures(self) -> Measures {
        match self {
            Self::None => [None, None],
            Self::Dots | Self::Grid | Self::Cross => {
                [Some(tr!("export.width")), Some(tr!("export.height"))]
            }
            Self::Graph => [Some(tr!("paper.square")), None],
            Self::Isometric | Self::Hexagons | Self::Pentagons => [Some(tr!("paper.side")), None],
            Self::Polar => [Some(tr!("paper.ring")), None],
            Self::Lines | Self::Notebook | Self::Cornell | Self::Handwriting => {
                [None, Some(tr!("export.height"))]
            }
            Self::Music => [Some(tr!("paper.staves")), Some(tr!("paper.lines"))],
            Self::Calligraphy => [Some(tr!("paper.slant")), Some(tr!("export.height"))],
        }
    }

    /// Measures that show what the model is in a small picture, in points.
    pub fn swatch(self) -> [f64; 2] {
        match self {
            Self::None | Self::Dots | Self::Lines | Self::Grid | Self::Polar => [9.0, 9.0],
            Self::Graph => [4.0, 4.0],
            Self::Cross => [15.0, 15.0],
            Self::Isometric => [12.0, 12.0],
            Self::Hexagons => [8.0, 8.0],
            Self::Pentagons => [14.0, 14.0],
            Self::Notebook | Self::Cornell => [8.0, 8.0],
            Self::Handwriting => [9.0, 9.0],
            Self::Calligraphy => [9.0, 12.0],
            Self::Music => [10.0, 5.0],
        }
    }

    /// The measures it is usually printed with, in page pixels.
    pub fn usual(self, dpi: u32) -> [f64; 2] {
        let [w, h] = match self {
            // A quarter inch, 24 pixels on a 96 DPI page.
            Self::None | Self::Dots => [6.35, 6.35],
            Self::Lines | Self::Notebook | Self::Cornell => [7.1, 7.1],
            Self::Grid | Self::Isometric | Self::Hexagons => [5.0, 5.0],
            Self::Pentagons => [6.0, 6.0],
            Self::Graph => [2.0, 2.0],
            Self::Cross | Self::Polar => [10.0, 10.0],
            Self::Handwriting => [5.0, 5.0],
            Self::Music => [12.0, 2.0],
            Self::Calligraphy => [10.0, 8.0],
        };
        [w, h].map(|v| v * Unit::Mm.pixels(dpi))
    }
}

/// One page's settings. A colour of `None` follows the theme.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paper {
    /// No edges: `size`, `dpi` and the border wait until this is off.
    pub infinite: bool,
    /// Width and height in page pixels.
    pub size: [f64; 2],
    /// Pixels per inch, which ties page pixels to millimetres and inches.
    pub dpi: u32,
    /// Where the middle of the sheet lies on the board.
    pub center: [f64; 2],
    pub color: Option<u32>,
    pub border: Option<u32>,
    pub model: Model,
    pub model_color: Option<u32>,
    /// The model's measures in page pixels. See [`Model::measures`].
    pub cell: [f64; 2],
    /// Line weight of the model in points at 100%.
    pub weight: f64,
}

impl Default for Paper {
    /// A dark grey board with a grid.
    fn default() -> Self {
        Self {
            infinite: true,
            size: FORMATS[FIRST].pixels(96),
            dpi: 96,
            center: [0.0; 2],
            color: Some(starter::DARK_BOARD),
            border: None,
            model: Model::default(),
            model_color: None,
            cell: Model::default().usual(96),
            weight: 1.0,
        }
    }
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (0..2).all(|i| (a[i] - b[i]).abs() < 0.5)
}

impl Paper {
    /// Which of `FORMATS` the sheet is, either way up.
    pub fn format(&self) -> Option<usize> {
        let [w, h] = self.size;
        FORMATS.iter().position(|f| {
            let size = f.pixels(self.dpi);
            near(size, [w, h]) || near(size, [h, w])
        })
    }

    pub fn landscape(&self) -> bool {
        self.size[0] > self.size[1]
    }

    /// Takes a format, keeping the sheet the way up it is.
    pub fn set_format(&mut self, index: usize) {
        let [w, h] = FORMATS[index].pixels(self.dpi);
        self.size = if self.landscape() { [h, w] } else { [w, h] };
    }

    /// Changes the resolution. Printed formats and lengths kept in `unit` stay as long as they
    /// are; what is counted in pixels stays as many.
    pub fn set_dpi(&mut self, dpi: u32, unit: Unit) {
        let grow = f64::from(dpi) / f64::from(self.dpi);
        let printed = self
            .format()
            .map_or(unit != Unit::Px, |i| FORMATS[i].unit != Unit::Px);
        if printed {
            self.size = self.size.map(|v| clamp(v * grow, &SIDE));
        }
        if unit != Unit::Px {
            self.cell = self.cell.map(|v| clamp(v * grow, &CELL));
        }
        self.dpi = dpi;
    }

    /// The finite sheet on the board as `[left, top, right, bottom]`.
    pub fn sheet(&self) -> Option<[f64; 4]> {
        let [w, h] = self.size;
        let [x, y] = self.center;
        (!self.infinite).then(|| [x - w / 2.0, y - h / 2.0, x + w / 2.0, y + h / 2.0])
    }

    /// Whether two pages are set up alike, wherever their sheets lie.
    pub fn same(&self, other: &Self) -> bool {
        Self {
            center: other.center,
            ..*self
        } == *other
    }

    pub fn fill(&self, theme: &Theme) -> Color {
        self.color.map_or(theme.canvas, Color::srgb)
    }

    /// Whether dark marks read better than light ones on this paper.
    pub fn light(&self, theme: &Theme) -> bool {
        self.fill(theme).luminance() > 0.2
    }

    pub fn ink(&self, theme: &Theme) -> Color {
        if self.light(theme) {
            theme.ink_dark
        } else {
            theme.ink
        }
    }

    /// The model's colour: the picked one, or a tone of the paper that stays behind the ink.
    pub fn rule(&self, theme: &Theme) -> Color {
        self.tone(theme, 0.09, 0.4)
    }

    /// The colour of the model's guides, such as a notebook's margin.
    pub fn accent(&self, theme: &Theme) -> Color {
        if self.model == Model::Notebook && self.model_color.is_none() {
            return self.fill(theme).mix(theme.margin, 0.55);
        }
        self.tone(theme, 0.2, 0.65)
    }

    /// The picked model colour, or the paper moved towards its ink. Light paper needs more.
    fn tone(&self, theme: &Theme, dark: f32, light: f32) -> Color {
        let amount = if self.light(theme) { light } else { dark };
        self.model_color.map_or_else(
            || self.fill(theme).mix(self.ink(theme), amount),
            Color::srgb,
        )
    }

    /// The border's colour.
    pub fn edge(&self, theme: &Theme) -> Color {
        self.border.map_or(theme.edge, Color::srgb)
    }

    /// One line on what the page is, for headers and menus.
    pub fn summary(&self, unit: Unit) -> String {
        let model = self.model.name();
        if self.infinite {
            return tr!("paper.infinite_model", model = model);
        }
        let size = self.size.map(|v| unit.show(v, self.dpi));
        let size = format!("{} × {} {}", size[0], size[1], unit.name());
        match self.format() {
            Some(i) => format!("{} · {size} · {model}", crate::interface::i18n::label(FORMATS[i].name)),
            None => format!("{size} · {model}"),
        }
    }

    /// Everything but the sheet's place, as numbers to save.
    pub fn save(&self) -> Vec<f64> {
        let color = |c: Option<u32>| c.map_or(-1.0, f64::from);
        vec![
            f64::from(u8::from(self.infinite)),
            self.size[0],
            self.size[1],
            f64::from(self.dpi),
            color(self.color),
            color(self.border),
            Model::ALL
                .iter()
                .position(|&m| m == self.model)
                .unwrap_or(0) as f64,
            color(self.model_color),
            self.cell[0],
            self.cell[1],
            self.weight,
        ]
    }

    /// Reads what [`Paper::save`] wrote. `None` if the numbers are not a paper.
    pub fn load(saved: &[f64]) -> Option<Self> {
        let &[
            infinite,
            w,
            h,
            dpi,
            color,
            border,
            model,
            model_color,
            a,
            b,
            weight,
        ] = saved
        else {
            return None;
        };
        if !saved.iter().all(|v| v.is_finite()) || !(1.0..=2400.0).contains(&dpi) || model < 0.0 {
            return None;
        }
        let picked = |v: f64| (0.0..=16_777_215.0).contains(&v).then_some(v as u32);
        Some(Self {
            infinite: infinite != 0.0,
            size: [w, h].map(|v| clamp(v, &SIDE)),
            dpi: dpi as u32,
            center: [0.0; 2],
            color: picked(color),
            border: picked(border),
            model: *Model::ALL.get(model as usize)?,
            model_color: picked(model_color),
            cell: [a, b].map(|v| clamp(v, &CELL)),
            weight: clamp(weight, &WEIGHT),
        })
    }
}

pub fn clamp(v: f64, range: &RangeInclusive<f64>) -> f64 {
    v.clamp(*range.start(), *range.end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_convert_and_a_typed_unit_wins() {
        assert_eq!(Unit::Mm.show(FORMATS[2].pixels(96)[0], 96), "210");
        assert_eq!(Unit::In.show(816.0, 96), "8.5");
        assert_eq!(Unit::Px.show(793.7, 96), "794");
        assert_eq!(Unit::Mm.read("25.4", 96), Some(96.0));
        assert_eq!(Unit::Px.read(" 2,54 cm ", 96).map(f64::round), Some(96.0));
        assert_eq!(Unit::Mm.read("8.5in", 100), Some(850.0));
        for wrong in ["", "mm", "ten", "5 miles", "1.2.3"] {
            assert_eq!(Unit::Mm.read(wrong, 96), None, "{wrong}");
        }
    }

    #[test]
    fn resolution_keeps_printed_lengths_and_counted_pixels() {
        let mut paper = Paper::default();
        assert_eq!(paper.format(), Some(2));
        let mm = |v: f64, dpi| Unit::Mm.show(v, dpi);
        paper.set_dpi(300, Unit::Mm);
        assert_eq!(
            (paper.format(), mm(paper.size[0], 300)),
            (Some(2), "210".into())
        );
        assert_eq!(mm(paper.cell[0], 300), "5");
        // A custom size counted in pixels stays put, and so does a screen format.
        paper.size = [1000.0, 500.0];
        paper.set_dpi(72, Unit::Px);
        assert_eq!(paper.size, [1000.0, 500.0]);
        paper.size = [1920.0, 1080.0];
        paper.set_dpi(150, Unit::Mm);
        assert_eq!(paper.size, [1920.0, 1080.0]);
    }

    #[test]
    fn a_format_is_known_either_way_up_and_keeps_it() {
        let mut paper = Paper::default();
        paper.size.swap(0, 1);
        assert_eq!(paper.format(), Some(2));
        paper.set_format(5);
        assert_eq!(paper.size, [1056.0, 816.0]);
        assert_eq!(paper.format(), Some(5));
    }

    #[test]
    fn a_saved_paper_reads_back_and_rubbish_does_not() {
        let paper = Paper {
            infinite: false,
            color: Some(0xf5efe0),
            model: Model::Pentagons,
            weight: 2.0,
            ..Paper::default()
        };
        assert_eq!(Paper::load(&paper.save()), Some(paper));
        let mut wild = paper.save();
        wild[1] = 1e12;
        assert_eq!(Paper::load(&wild).unwrap().size[0], *SIDE.end());
        wild[6] = 99.0;
        assert_eq!(Paper::load(&wild), None);
        assert_eq!(Paper::load(&[1.0, 2.0]), None);
        assert_eq!(Paper::load(&[f64::NAN; 11]), None);
    }

    #[test]
    fn a_new_page_is_a_grid_on_dark_grey() {
        let paper = Paper::default();
        assert_eq!((paper.model, paper.color), (Model::Grid, Some(0x535353)));
        assert!(paper.infinite && !paper.light(&Theme::default()));
    }

    #[test]
    fn marks_contrast_with_the_paper() {
        let theme = Theme::default();
        let mut paper = Paper {
            color: None,
            ..Paper::default()
        };
        assert_eq!(paper.ink(&theme), theme.ink);
        assert!(paper.rule(&theme).luminance() > paper.fill(&theme).luminance());
        paper.color = Some(0xffffff);
        assert_eq!(paper.ink(&theme), theme.ink_dark);
        assert!(paper.rule(&theme).luminance() < paper.fill(&theme).luminance());
    }
}
