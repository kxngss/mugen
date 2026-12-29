//! What can be chosen for an export, which of it matters to a format, and the presets.

use crate::app::features;
use crate::file::{Stored, stored};
use crate::formats::pdf::{Packing, Settings};
use crate::formats::print_layout::{Back, Numbers, Press, Sheet, Size, Turn};
use crate::formats::{Kind, Options};
use crate::object::Object;
use crate::pages::paper::FORMATS;
use crate::tools::field::choices;
use rune::prefs::Prefs;
use rune::rune_json::{Value, parse_owned, to_vec};
use std::ops::RangeInclusive;

/// Points in a millimetre.
pub const MM: f64 = 72.0 / 25.4;
/// Points in a pixel of a page that has 96 to the inch, which is what lengths are typed in.
pub const PIXEL: f64 = 0.75;
/// Allowed sides of a sheet, in points. A PDF has no larger ones.
pub const SIDE: RangeInclusive<f64> = 36.0..=14_400.0;
pub const MARGIN: RangeInclusive<f64> = 0.0..=720.0;
pub const SCALE: RangeInclusive<f64> = 5.0..=800.0;
pub const DPI: RangeInclusive<f64> = 36.0..=1200.0;
pub const QUALITY: RangeInclusive<f64> = 10.0..=100.0;
/// In millimetres.
pub const BLEED: RangeInclusive<f64> = 0.0..=20.0;

const LAST: &str = "export";
const SAVED: &str = "export-presets";
const NAME_LIMIT: usize = 48;

choices!(
    /// What kind of file is written.
    Format {
        Pdf = "PDF", Mugen = "Mugen", Excalidraw = "Excalidraw", Tldraw = "tldraw", Png = "PNG",
        Markdown = "Markdown", Svg = "SVG", PowerPoint = "PowerPoint"
    }
);

impl Format {
    /// Those that can be written.
    pub const WRITTEN: [Self; 6] = [
        Self::Pdf,
        Self::Mugen,
        Self::Excalidraw,
        Self::Tldraw,
        Self::Png,
        Self::Svg,
    ];

    /// Those that can also be read. A picture has no pages or objects to bring back.
    pub fn read() -> impl Iterator<Item = Self> {
        let all = Self::ALL.iter().copied();
        all.filter(|format| !format.is_picture())
    }

    /// Whether each page becomes a picture of its own.
    pub fn is_picture(self) -> bool {
        matches!(self, Self::Png | Self::Svg)
    }

    /// The other program's, if it is not our own or a picture.
    pub fn kind(self) -> Option<Kind> {
        match self {
            Self::Pdf => Some(Kind::Pdf),
            Self::Mugen | Self::Png | Self::Svg => None,
            Self::Excalidraw => Some(Kind::Excalidraw),
            Self::Tldraw => Some(Kind::Tldraw),
            Self::Markdown => Some(Kind::Markdown),
            Self::PowerPoint => Some(Kind::PowerPoint),
        }
    }

    pub fn ending(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Svg => "svg",
            _ => self.kind().map_or("mugen", Kind::ending),
        }
    }
}

choices!(
    /// Which pages go along.
    Which { All = "All", Current = "Current", Range = "Range" }
);

choices!(
    /// How pages are spread over files.
    Files { One = "One file", Each = "One per page" }
);

choices!(Scaling { Fit = "Fit", Fill = "Fill", Set = "Set scale" });

choices!(
    /// What an endless page goes on.
    Endless { One = "One sheet", Several = "Several sheets" }
);

#[derive(Clone, Debug, PartialEq)]
pub struct Choices {
    pub format: Format,
    pub which: Which,
    /// Such as 1-3, 5.
    pub range: String,
    pub files: Files,
    /// The page's own size, one of `FORMATS` from 1 on, or after those one that is typed in.
    pub sheet: usize,
    /// Points, as are the margins: left, top, right, bottom.
    pub custom: [f64; 2],
    pub turn: Turn,
    pub scaling: Scaling,
    /// In percent.
    pub scale: f64,
    pub margins: [f64; 4],
    pub endless: Endless,
    pub back: Back,
    /// Whether the paper goes along to another program.
    pub paper: bool,
    pub pattern: bool,
    /// In the order of `object::Kind`.
    pub kinds: [bool; 7],
    pub dpi: f64,
    pub packing: Packing,
    pub quality: f64,
    /// Whether what another program has no effects for becomes a picture.
    pub effects: bool,
    pub outlines: bool,
    pub grey: bool,
    /// In millimetres.
    pub bleed: f64,
    pub crop: bool,
    pub numbers: Numbers,
    pub total: bool,
    pub contents: bool,
    /// Whether the file also holds what only Mugen understands.
    pub keep: bool,
    pub title: String,
    pub author: String,
    pub subject: String,
    pub keywords: String,
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            format: Format::Pdf,
            which: Which::All,
            range: String::new(),
            files: Files::One,
            sheet: 0,
            custom: [210.0 * MM, 297.0 * MM],
            turn: Turn::Auto,
            scaling: Scaling::Fit,
            scale: 100.0,
            margins: [0.0; 4],
            endless: Endless::One,
            back: Back::Page,
            paper: true,
            pattern: true,
            kinds: [true; 7],
            dpi: 300.0,
            packing: Packing::Auto,
            quality: 85.0,
            effects: false,
            outlines: false,
            grey: false,
            bleed: 0.0,
            crop: false,
            numbers: Numbers::None,
            total: false,
            contents: true,
            keep: true,
            title: String::new(),
            author: String::new(),
            subject: String::new(),
            keywords: String::new(),
        }
    }
}

stored!(Choices {
    format, which, range, files, sheet, custom, turn, scaling, scale, margins, endless, back, paper,
    pattern, kinds, dpi, packing, quality, effects, outlines, grey, bleed, crop, numbers, total,
    contents, keep, title, author, subject, keywords,
} or Self::default(), |it| it.tidy());

pub fn within(v: f64, range: &RangeInclusive<f64>) -> f64 {
    let (low, high) = (*range.start(), *range.end());
    if v.is_finite() {
        v.clamp(low, high)
    } else {
        low
    }
}

impl Choices {
    /// Brings numbers from the disk back to where they make sense.
    fn tidy(&mut self) {
        self.sheet = self.sheet.min(FORMATS.len() + 1);
        self.custom = self.custom.map(|v| within(v, &SIDE));
        self.margins = self.margins.map(|v| within(v, &MARGIN));
        self.scale = within(self.scale, &SCALE);
        self.dpi = within(self.dpi, &DPI);
        self.quality = within(self.quality, &QUALITY);
        self.bleed = within(self.bleed, &BLEED);
    }

    pub fn own_size(&self) -> bool {
        self.sheet > FORMATS.len()
    }

    pub fn takes(&self, object: &Object) -> bool {
        self.kinds[object.kind().place()]
    }

    /// The name of the sheets' size, if they do not go by the pages.
    pub fn sheet_name(&self) -> Option<&'static str> {
        match self.sheet {
            0 => None,
            i => Some(
                FORMATS
                    .get(i - 1)
                    .map_or(tr!("settings.custom_size"), |f| crate::interface::i18n::label(f.name)),
            ),
        }
    }

    /// The choices with those that are hidden as they usually are.
    fn heeded(&self) -> Self {
        let usual = Self::default();
        let mut it = self.clone();
        if !features::places::has("export-bleed") {
            it.bleed = usual.bleed;
        }
        if !features::places::has("export-crop") {
            it.crop = usual.crop;
        }
        if !features::places::has("export-numbers") {
            (it.numbers, it.total) = (usual.numbers, usual.total);
        }
        if !features::places::has("export-contents") {
            it.contents = usual.contents;
        }
        it
    }

    /// How pages go on sheets. Only a PDF has a say in that, and a picture in what shows.
    pub fn press(&self) -> Press {
        let it = self.heeded();
        match self.format {
            Format::Pdf => {}
            Format::Png | Format::Svg => {
                return Press {
                    back: if self.paper { Back::Page } else { Back::None },
                    pattern: self.pattern,
                    kinds: self.kinds,
                    ..Press::default()
                };
            }
            _ => return Press::default(),
        }
        let sheet = match self.sheet {
            0 => Sheet::AsPage,
            i => Sheet::Of(match FORMATS.get(i - 1) {
                Some(format) => format.pixels(96).map(|v| v * PIXEL),
                None => self.custom,
            }),
        };
        Press {
            sheet,
            turn: self.turn,
            size: match self.scaling {
                Scaling::Fit => Size::Fit,
                Scaling::Fill => Size::Fill,
                Scaling::Set => Size::Scale(self.scale / 100.0),
            },
            margins: self.margins,
            tiles: self.endless == Endless::Several,
            back: self.back,
            pattern: self.pattern,
            kinds: self.kinds,
            grey: self.grey,
            bleed: it.bleed * MM,
            crop: it.crop,
            numbers: it.numbers,
            total: it.total,
        }
    }

    /// `name` is what the document is called if nobody gave it a title.
    pub fn settings(&self, name: &str) -> Settings {
        let title = self.title.trim();
        Settings {
            dpi: self.dpi,
            packing: self.packing,
            quality: self.quality.round() as u8,
            outlines: self.outlines,
            contents: self.heeded().contents,
            title: if title.is_empty() { name } else { title }.to_owned(),
            author: self.author.trim().to_owned(),
            subject: self.subject.trim().to_owned(),
            keywords: self.keywords.trim().to_owned(),
        }
    }

    pub fn options(&self) -> Options {
        Options {
            keep: self.keep,
            paper: self.paper,
        }
    }

    /// Without what belongs to one board.
    pub fn general(&self) -> Self {
        let which = match self.which {
            Which::Range => Which::All,
            which => which,
        };
        Self {
            which,
            range: String::new(),
            title: String::new(),
            subject: String::new(),
            keywords: String::new(),
            ..self.clone()
        }
    }

    /// Only what its format and its other choices leave a use for, to tell whether two would
    /// write the same.
    fn told(&self) -> Self {
        let usual = Self::default();
        let mut it = self.general();
        it.which = Which::All;
        it.author.clear();
        let pdf = it.format == Format::Pdf;
        if !pdf {
            it = Self {
                format: it.format,
                files: it.files,
                kinds: it.kinds,
                paper: it.paper,
                effects: it.effects,
                dpi: it.dpi,
                keep: it.keep,
                pattern: it.pattern || !it.format.is_picture(),
                outlines: it.outlines && it.format == Format::Svg,
                ..usual.clone()
            };
        }
        if it.format.is_picture() {
            (it.files, it.effects, it.keep) = (usual.files, usual.effects, usual.keep);
        }
        if it.format == Format::Mugen {
            (it.paper, it.effects, it.dpi, it.keep) =
                (usual.paper, usual.effects, usual.dpi, usual.keep);
        }
        if pdf {
            (it.paper, it.effects) = (usual.paper, usual.effects);
        }
        if it.sheet == 0 {
            (it.turn, it.endless) = (usual.turn, usual.endless);
        }
        if !it.own_size() {
            it.custom = usual.custom;
        }
        if it.scaling != Scaling::Set {
            it.scale = usual.scale;
        }
        if it.packing == Packing::Exact {
            it.quality = usual.quality;
        }
        if it.numbers == Numbers::None {
            it.total = usual.total;
        }
        it
    }
}

/// The pages meant by something like `1-3, 5`, in the board's order, or `None` if it makes no
/// sense for `count` pages.
pub fn pages(typed: &str, count: usize) -> Option<Vec<bool>> {
    let mut picked = vec![false; count];
    let number = |part: &str| {
        let n: usize = part.trim().parse().ok()?;
        (1..=count).contains(&n).then_some(n)
    };
    for part in typed
        .split([',', ';'])
        .filter(|part| !part.trim().is_empty())
    {
        let (from, to) = match part.split_once(['-', '\u{2013}']) {
            // `3-` goes on to the end.
            Some((from, to)) if to.trim().is_empty() => (number(from)?, count),
            Some((from, to)) => (number(from)?, number(to)?),
            None => (number(part)?, number(part)?),
        };
        picked[from.min(to) - 1..from.max(to)].fill(true);
    }
    picked.contains(&true).then_some(picked)
}

/// The shortest way to write down which pages are picked.
pub fn spell(picked: &[bool]) -> String {
    let mut parts = Vec::new();
    let mut i = 0;
    while i < picked.len() {
        let long = picked[i..].iter().take_while(|on| **on).count();
        match long {
            0 => {}
            1 => parts.push((i + 1).to_string()),
            2 => parts.push(format!("{}, {}", i + 1, i + 2)),
            _ => parts.push(format!("{}-{}", i + 1, i + long)),
        }
        i += long.max(1);
    }
    parts.join(", ")
}

/// Choices with a name.
#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub name: String,
    pub about: String,
    pub choices: Choices,
}

/// Those Mugen comes with.
pub fn starters() -> Vec<Preset> {
    let format = |name: &str| {
        FORMATS
            .iter()
            .position(|f| f.name == name)
            .map_or(0, |i| i + 1)
    };
    let usual = Choices::default;
    let all = [
        (
            tr!("export.choices.standard"),
            tr!("export.choices.as_the_pages_are_300_dpi"),
            usual(),
        ),
        (
            tr!("export.choices.small_file"),
            tr!("export.choices.to_send_and_read_on_a_screen"),
            Choices {
                dpi: 120.0,
                packing: Packing::Jpeg,
                quality: 70.0,
                keep: false,
                ..usual()
            },
        ),
        (
            tr!("export.choices.office_printer"),
            tr!("export.choices.a4_with_margins_and_page_numbers"),
            Choices {
                sheet: format("A4"),
                margins: [10.0 * MM; 4],
                numbers: Numbers::Middle,
                total: true,
                ..usual()
            },
        ),
        (
            tr!("export.choices.print_shop"),
            tr!("export.choices.bleed_crop_marks_outlined_text_600_dpi"),
            Choices {
                bleed: 3.0,
                crop: true,
                back: Back::Sheet,
                dpi: 600.0,
                packing: Packing::Exact,
                outlines: true,
                keep: false,
                ..usual()
            },
        ),
        (
            tr!("export.choices.poster_in_parts"),
            tr!("export.choices.endless_pages_at_full_size_over_a4"),
            Choices {
                sheet: format("A4"),
                margins: [10.0 * MM; 4],
                endless: Endless::Several,
                numbers: Numbers::Right,
                keep: false,
                ..usual()
            },
        ),
        (
            tr!("export.choices.greyscale_handout"),
            tr!("export.choices.a4_without_the_page_s_colour_in"),
            Choices {
                sheet: format("A4"),
                margins: [12.0 * MM; 4],
                back: Back::None,
                pattern: false,
                grey: true,
                numbers: Numbers::Middle,
                keep: false,
                ..usual()
            },
        ),
        (
            tr!("file.mugen_board"),
            tr!("export.choices.all_there_is_to_go_on_with"),
            Choices {
                format: Format::Mugen,
                ..usual()
            },
        ),
        (
            tr!("export.choices.for_excalidraw"),
            tr!("export.choices.objects_that_can_be_edited_there"),
            Choices {
                format: Format::Excalidraw,
                ..usual()
            },
        ),
        (
            tr!("export.choices.for_tldraw"),
            tr!("export.choices.objects_that_can_be_edited_there"),
            Choices {
                format: Format::Tldraw,
                ..usual()
            },
        ),
        (
            tr!("export.choices.pictures"),
            tr!("export.choices.every_page_as_a_png_300_dpi"),
            Choices {
                format: Format::Png,
                ..usual()
            },
        ),
    ];
    all.map(|(name, about, choices)| Preset {
        name: name.into(),
        about: about.into(),
        choices,
    })
    .into()
}

/// The user's own, and what was chosen last.
// shortcut: they are read from the preferences each time they are asked for, which are in memory.
// Keep them if someone has hundreds.
pub fn saved(prefs: &Prefs) -> Vec<Preset> {
    let all: Vec<(String, String)> = prefs.get(SAVED).unwrap_or_default();
    let read = |(name, text): (String, String)| {
        let choices = parse(&text)?;
        let about = match choices.sheet_name() {
            Some(sheet) if choices.format == Format::Pdf => {
                tr!("export.choices.pdf_on_sheet", sheet = sheet)
            }
            _ => Format::NAMES[choices.format as usize].into(),
        };
        Some(Preset {
            name,
            about,
            choices,
        })
    };
    all.into_iter().filter_map(read).collect()
}

fn parse(text: &str) -> Option<Choices> {
    let mut from = parse_owned(text).ok()?;
    // What was kept before there were formulas, and then sounds, says nothing about them.
    if let Some(kinds) = from.get_mut("kinds").and_then(Value::as_array_mut)
        && matches!(kinds.len(), 5 | 6)
    {
        kinds.resize(7, true.into());
    }
    Choices::restore(&from)
}

fn text(choices: &Choices) -> String {
    let bytes = to_vec(&choices.store()).unwrap_or_default();
    String::from_utf8(bytes).unwrap_or_default()
}

fn store(prefs: &mut Prefs, all: &[Preset]) {
    let all: Vec<_> = all
        .iter()
        .map(|p| (p.name.clone(), text(&p.choices)))
        .collect();
    // They still hold for this run if the disk refuses, and the window says so.
    let _ = prefs.set(SAVED, &all);
}

fn tidy(name: &str) -> Option<String> {
    let name: String = name.trim().chars().take(NAME_LIMIT).collect();
    (!name.is_empty()).then_some(name)
}

/// Keeps the choices as `name`. One of the user's with that name is replaced.
pub fn save(prefs: &mut Prefs, name: &str, choices: &Choices) -> bool {
    let Some(name) = tidy(name) else {
        return false;
    };
    let mut all = saved(prefs);
    let choices = choices.general();
    match all.iter_mut().find(|p| p.name == name) {
        Some(preset) => preset.choices = choices,
        None => all.push(Preset {
            name,
            about: String::new(),
            choices,
        }),
    }
    store(prefs, &all);
    true
}

/// Renames one, unless the name is empty or another has it.
pub fn rename(prefs: &mut Prefs, index: usize, name: &str) -> bool {
    let (Some(name), mut all) = (tidy(name), saved(prefs)) else {
        return false;
    };
    let taken = all.iter().position(|p| p.name == name);
    if taken.is_some_and(|other| other != index) || index >= all.len() {
        return false;
    }
    all[index].name = name;
    store(prefs, &all);
    true
}

pub fn remove(prefs: &mut Prefs, index: usize) -> Option<(usize, Preset)> {
    let mut all = saved(prefs);
    let gone = (index < all.len()).then(|| all.remove(index))?;
    store(prefs, &all);
    Some((index, gone))
}

/// Puts back what `remove` took out.
pub fn restore(prefs: &mut Prefs, (index, preset): (usize, Preset)) {
    let mut all = saved(prefs);
    all.insert(index.min(all.len()), preset);
    store(prefs, &all);
}

/// The preset these choices are the same as: the user's own first.
pub fn named(prefs: &Prefs, choices: &Choices) -> Option<Preset> {
    let told = choices.told();
    let mut all = saved(prefs).into_iter().chain(starters());
    all.find(|p| p.choices.told() == told)
}

/// What was chosen the last time.
pub fn last(prefs: &Prefs) -> Choices {
    let text: Option<String> = prefs.get(LAST);
    text.and_then(|text| parse(&text)).unwrap_or_default()
}

pub fn remember(prefs: &mut Prefs, choices: &Choices) {
    let _ = prefs.set(LAST, &text(&choices.general()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_is_read_and_written_down_again() {
        let read = |typed| pages(typed, 6).map(|picked| spell(&picked));
        assert_eq!(read("1-3, 5").as_deref(), Some("1-3, 5"));
        assert_eq!(read(" 5;3 - 1 ").as_deref(), Some("1-3, 5"));
        assert_eq!(read("4-").as_deref(), Some("4-6"));
        assert_eq!(read("1,2,").as_deref(), Some("1, 2"));
        for typed in [
            "",
            ",",
            "0",
            "7",
            "2-9",
            "a",
            "1-2-3",
            "-2",
            "99999999999999999999",
        ] {
            assert_eq!(read(typed), None, "{typed}");
        }
        assert_eq!(spell(&[false; 3]), "");
    }

    #[test]
    fn choices_are_kept_and_rubbish_is_not_believed() {
        let own = Choices {
            format: Format::Tldraw,
            range: "2".into(),
            which: Which::Range,
            margins: [3.0; 4],
            author: "Someone".into(),
            ..Choices::default()
        };
        assert_eq!(parse(&text(&own)), Some(own.clone()));
        let odd = parse(r#"{"sheet": 900, "dpi": 1e9, "margins": [1, 2, 3, "NaN"]}"#).unwrap();
        assert_eq!(odd.sheet, FORMATS.len() + 1);
        assert_eq!((odd.dpi, odd.margins[3]), (1200.0, 0.0));
        assert_eq!(parse("no"), None);

        let mut prefs = Prefs::memory();
        remember(&mut prefs, &own);
        let back = last(&prefs);
        assert_eq!((back.which, &*back.range), (Which::All, ""));
        assert_eq!((back.format, &*back.author), (Format::Tldraw, "Someone"));
    }

    #[test]
    fn presets_are_saved_renamed_deleted_and_recognised() {
        let mut prefs = Prefs::memory();
        for starter in starters() {
            let found = named(&prefs, &starter.choices).unwrap();
            assert_eq!(found.name, starter.name, "no two are the same");
        }
        let mut own = Choices {
            dpi: 144.0,
            ..Choices::default()
        };
        assert_eq!(named(&prefs, &own), None);
        assert!(save(&mut prefs, " Mine ", &own));
        assert!(save(&mut prefs, "Other", &Choices::default()));
        assert!(!save(&mut prefs, "  ", &own));
        // A custom size that is not in use makes no difference.
        own.custom = [100.0; 2];
        assert_eq!(named(&prefs, &own).unwrap().name, "Mine");
        assert!(!rename(&mut prefs, 0, "Other"));
        assert!(rename(&mut prefs, 0, "Ours"));
        let gone = remove(&mut prefs, 0).unwrap();
        assert_eq!((gone.1.name.as_str(), saved(&prefs).len()), ("Ours", 1));
        restore(&mut prefs, gone);
        assert_eq!(saved(&prefs)[0].name, "Ours");
    }
}
