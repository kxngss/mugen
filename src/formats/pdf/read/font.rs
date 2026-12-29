//! The fonts of a PDF: which letters a text has, how wide they are, and how they look.

use super::cff;
use super::cmap::Map;
use super::file::Book;
use super::names::{self, Way};
use super::syntax::{Dict, Obj, Stream};
use super::type1::Type1;
use crate::formats::object_builders;
use crate::formats::scene::{Item, Matrix, Painter, Path, Sink};
use crate::object::text::{self, parts::Parts};
use rune_font::{Cmap, FontRef, GlyphId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// A letter of a text, before it is known what it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Letter {
    pub code: u32,
    /// Its number in the font.
    pub id: u32,
    /// Whether it is the one byte that word spacing goes by.
    pub gap: bool,
}

enum Program {
    /// TrueType or OpenType, with the units in the height of a letter.
    Sfnt(Rc<[u8]>, f64),
    Cff(Rc<[u8]>, cff::Facts),
    Type1(Type1),
    /// Not in the file. A font of this computer stands in for it.
    None,
}

/// Letters that are little drawings.
pub struct Drawn {
    pub letters: HashMap<u32, Rc<Stream>>,
    pub matrix: Matrix,
    pub resources: Obj,
}

pub struct Face {
    pub id: usize,
    /// The family of this computer that comes closest.
    pub family: &'static str,
    /// Whether that is the font itself.
    pub exact: bool,
    pub weight: f64,
    pub italic: bool,
    pub drawn: Option<Drawn>,
    pub down: bool,
    program: Program,
    /// For fonts with more letters than a byte can name.
    map: Option<Map>,
    /// Whether the codes are letters themselves.
    plain: bool,
    letters: Option<Map>,
    names: Vec<Option<String>>,
    /// Whether the file says what its codes are called.
    told: bool,
    symbolic: bool,
    glyphs: Option<Rc<[u8]>>,
    widths: HashMap<u32, f64>,
    usual: Option<f64>,
    /// Letters by glyph, for fonts that only number them.
    known: HashMap<u16, char>,
    shapes: RefCell<HashMap<u32, Rc<Path>>>,
    own: RefCell<HashMap<String, (Rc<Path>, f64)>>,
}

impl Face {
    pub fn read(book: &Book, dict: &Dict, id: usize) -> Self {
        let kind = book.get(dict, "Subtype");
        let kind = kind.name().unwrap_or_default();
        let composite = kind == "Type0";
        let below = book.list(dict.raw("DescendantFonts"));
        let below = below.first().and_then(|font| book.dict(font));
        let font = below.as_ref().unwrap_or(dict);
        let about = book.dict(font.raw("FontDescriptor")).unwrap_or_default();
        let base = [(dict, "BaseFont"), (&about, "FontName"), (dict, "Name")];
        let base = base.map(|(dict, key)| book.get(dict, key));
        let base = base.iter().find_map(Obj::name).unwrap_or_default();
        // Six letters and a plus say that only some of the font is here.
        let base = match base.split_once('+') {
            Some((tag, name)) if tag.len() == 6 => name,
            _ => base,
        };
        let flags = book.get(&about, "Flags").num().unwrap_or(0.0) as u32;
        let program = program(book, &about);
        let named = Named::of(base, flags, book.get(&about, "FontWeight").num());
        let mut face = Self {
            id,
            family: named.family,
            exact: named.exact,
            weight: named.weight,
            italic: named.italic,
            drawn: None,
            down: false,
            map: None,
            plain: false,
            letters: None,
            names: Vec::new(),
            told: false,
            symbolic: flags & 4 != 0,
            glyphs: None,
            widths: HashMap::new(),
            usual: None,
            known: HashMap::new(),
            shapes: RefCell::default(),
            own: RefCell::default(),
            program,
        };
        if let Obj::Stream(stream) = book.get(dict, "ToUnicode") {
            face.letters = Some(Map::read(&book.unpacked(&stream).bytes));
        }
        if composite {
            face.many(book, dict, font);
        } else {
            face.few(book, dict, &about, base, kind);
        }
        face
    }

    /// A font whose letters have more than one byte.
    fn many(&mut self, book: &Book, dict: &Dict, font: &Dict) {
        let map = match book.get(dict, "Encoding") {
            Obj::Stream(stream) => {
                let mut map = Map::read(&book.unpacked(&stream).bytes);
                if map
                    .base
                    .as_deref()
                    .is_some_and(|b| b.starts_with("Identity"))
                {
                    map.on(Map::same(false));
                }
                map
            }
            other => {
                let name = other.name().unwrap_or("Identity-H");
                self.plain = name.contains("UCS2") || name.contains("UTF16");
                Map::same(name.ends_with("-V") || name == "V")
            }
        };
        self.down = map.down;
        self.map = Some(map);
        if let Obj::Stream(stream) = book.get(font, "CIDToGIDMap") {
            self.glyphs = Some(book.unpacked(&stream).bytes);
        }
        self.usual = Some(book.get(font, "DW").num().unwrap_or(1000.0) / 1000.0);
        // `5 [500 600]` from the fifth on, or `5 9 500` for all of them.
        let widths = book.list(font.raw("W"));
        let mut at = 0;
        while let Some(first) = widths.get(at).and_then(Obj::num) {
            match (widths.get(at + 1), widths.get(at + 2)) {
                (Some(Obj::List(own)), _) => {
                    for (i, width) in own.iter().enumerate() {
                        if let Some(width) = book.resolved(width).num() {
                            self.widths.insert(first as u32 + i as u32, width / 1000.0);
                        }
                    }
                    at += 2;
                }
                (Some(Obj::Num(last)), Some(Obj::Num(width))) => {
                    let last = (*last).min(first + 65535.0) as u32;
                    for i in first as u32..=last {
                        self.widths.insert(i, width / 1000.0);
                    }
                    at += 3;
                }
                _ => break,
            }
        }
        // The font itself may know which letters its glyphs are for.
        if self.letters.is_none()
            && let Program::Sfnt(data, _) = &self.program
            && let Ok(cmap) = FontRef::from_data(data).and_then(|font| font.cmap())
        {
            for letter in (0x20..0x3000).chain(0xFB00..0xFB07).chain(0x4E00..0xA000) {
                let Some(letter) = char::from_u32(letter) else {
                    continue;
                };
                if let Some(glyph) = cmap.map(letter).filter(|glyph| glyph.0 != 0) {
                    self.known.entry(glyph.0).or_insert(letter);
                }
            }
        }
    }

    fn few(&mut self, book: &Book, dict: &Dict, about: &Dict, base: &str, kind: &str) {
        let from = book.get(dict, "FirstChar").num().unwrap_or(0.0).max(0.0) as u32;
        let mut unit = 1000.0;
        if kind == "Type3" {
            let matrix = book.exactly(dict.raw("FontMatrix"));
            let matrix = Matrix(matrix.unwrap_or([0.001, 0.0, 0.0, 0.001, 0.0, 0.0]));
            unit = 1.0 / matrix.0[0].abs().max(1e-9);
            self.drawn = Some(Drawn {
                letters: HashMap::new(),
                matrix,
                resources: dict.raw("Resources").clone(),
            });
        }
        for (i, width) in book.list(dict.raw("Widths")).iter().take(256).enumerate() {
            if let Some(width) = width.num() {
                self.widths.insert(from + i as u32, width / unit);
            }
        }
        let missing = book.get(about, "MissingWidth").num();
        self.usual = missing
            .map(|v| v / 1000.0)
            .filter(|_| !self.widths.is_empty());
        let encoding = book.get(dict, "Encoding");
        let changes = book.dict(&encoding);
        let way = |object: &Obj| match object.name()? {
            "WinAnsiEncoding" => Some(Way::Windows),
            "MacRomanEncoding" => Some(Way::Mac),
            "StandardEncoding" => Some(Way::Standard),
            _ => None,
        };
        let mut told = way(&encoding);
        if let Some(changes) = &changes {
            told = way(&book.get(changes, "BaseEncoding"));
        }
        self.told = told.is_some() || changes.is_some();
        let low = base.to_ascii_lowercase();
        let here = !matches!(self.program, Program::None);
        let usual = if low.starts_with("symbol") && !here {
            Some(Way::Symbol)
        } else if low.contains("dingbats") && !here {
            Some(Way::Dingbats)
        } else if here && (self.symbolic || told.is_none()) {
            // The font has its own way.
            None
        } else if kind == "TrueType" {
            Some(Way::Windows)
        } else {
            Some(Way::Standard)
        };
        let own: HashMap<u8, String> = match &self.program {
            Program::Type1(font) => font.by_code.clone(),
            Program::Cff(_, facts) => {
                let names: HashMap<u16, &String> = facts
                    .by_name
                    .iter()
                    .map(|(name, glyph)| (*glyph, name))
                    .collect();
                let all = facts.by_code.iter();
                all.filter_map(|(code, glyph)| Some((*code, (*names.get(glyph)?).clone())))
                    .collect()
            }
            _ => HashMap::new(),
        };
        self.names = (0..=255)
            .map(|code| match told.or(usual) {
                Some(way) => way.letter(code).and_then(names::name),
                None => own.get(&code).cloned(),
            })
            .collect();
        if let Some(changes) = &changes {
            let mut code = 0;
            for change in book.list(changes.raw("Differences")) {
                match change {
                    Obj::Num(v) => code = v.max(0.0) as usize,
                    Obj::Name(name) => {
                        if let Some(place) = self.names.get_mut(code) {
                            *place = Some(name.to_string());
                        }
                        code += 1;
                    }
                    _ => {}
                }
            }
        }
        if let Some(drawn) = &mut self.drawn {
            let all = book.dict(dict.raw("CharProcs")).unwrap_or_default();
            for (code, name) in self.names.iter().enumerate() {
                if let Some(name) = name
                    && let Obj::Stream(stream) = book.get(&all, name)
                {
                    drawn.letters.insert(code as u32, stream);
                }
            }
        }
    }

    /// The letters of a text.
    pub fn split(&self, bytes: &[u8]) -> Vec<Letter> {
        let Some(map) = &self.map else {
            let letter = |b: &u8| Letter {
                code: (*b).into(),
                id: (*b).into(),
                gap: *b == 32,
            };
            return bytes.iter().map(letter).collect();
        };
        let (mut all, mut rest) = (Vec::new(), bytes);
        while !rest.is_empty() {
            let (code, long) = map.next(rest);
            all.push(Letter {
                code,
                id: map.number(code, long).unwrap_or(0),
                gap: long == 1 && code == 32,
            });
            rest = &rest[long.max(1)..];
        }
        all
    }

    /// What a letter is, or nothing if the file does not let one know.
    pub fn text(&self, letter: Letter) -> Option<String> {
        let good = |text: &str| {
            let private = |c: char| matches!(c, '\u{E000}'..='\u{F8FF}' | '\u{FFFD}');
            let bad = text.chars().any(|c| private(c) || c.is_control());
            (!bad && !text.is_empty()).then(|| text.to_owned())
        };
        if let Some(text) = self
            .letters
            .as_ref()
            .and_then(|map| map.letters(letter.code))
        {
            return good(text);
        }
        if self.map.is_none() {
            let name = self.names.get(letter.code as usize)?.as_ref()?;
            return names::letters(name).and_then(|text| good(&text));
        }
        if self.plain {
            return good(&char::from_u32(letter.code)?.to_string());
        }
        let known = self.known.get(&self.glyph(letter)?)?;
        good(&known.to_string())
    }

    /// Its number among the glyphs of a font that has any.
    fn glyph(&self, letter: Letter) -> Option<u16> {
        let code = letter.code;
        if self.map.is_some() {
            if let Program::Cff(_, facts) = &self.program
                && facts.numbered
            {
                return facts.by_number.get(&letter.id).copied();
            }
            return match &self.glyphs {
                Some(all) => {
                    let at = letter.id as usize * 2;
                    let pair = all.get(at..at + 2)?;
                    Some(u16::from_be_bytes([pair[0], pair[1]]))
                }
                None => u16::try_from(letter.id).ok(),
            };
        }
        let name = self.names.get(code as usize).and_then(Option::as_ref);
        match &self.program {
            Program::Cff(_, facts) => {
                let named = name.and_then(|name| facts.by_name.get(name));
                named.or_else(|| facts.by_code.get(&(code as u8))).copied()
            }
            Program::Sfnt(data, _) => {
                let font = FontRef::from_data(data).ok()?;
                let found = |glyph: Option<GlyphId>| glyph.map(|g| g.0).filter(|g| *g != 0);
                let cmap = font.cmap().ok();
                let table = |platform: u16, encoding: u16| {
                    let cmap = cmap.as_ref()?;
                    let mut all = cmap.records();
                    let record =
                        all.find(|r| r.platform_id == platform && r.encoding_id == encoding)?;
                    cmap.subtable_data(&record)
                };
                let at = |table: Option<&[u8]>, code: u32| found(Cmap::map_subtable(table?, code));
                let by_code = || {
                    let symbol = table(3, 0);
                    [0xF000, 0, 0xF100, 0xF200]
                        .into_iter()
                        .find_map(|base| at(symbol, base + code))
                        .or_else(|| at(table(1, 0), code))
                };
                let by_name = || {
                    let name = name?;
                    let text = names::letters(name);
                    let letter = text.as_ref().and_then(|text| text.chars().next());
                    letter
                        .and_then(|letter| found(cmap.as_ref()?.map(letter)))
                        .or_else(|| {
                            let same = |code: &u8| Way::Mac.letter(*code) == letter;
                            let code = (0x20..=255).find(same)?;
                            at(table(1, 0), code.into())
                        })
                        .or_else(|| font.post().ok()?.glyph_id_by_name(name))
                };
                let either = if self.symbolic || !self.told {
                    by_code().or_else(by_name)
                } else {
                    by_name().or_else(by_code)
                };
                // A font with no tables at all numbers them itself.
                either.or_else(|| cmap.is_none().then_some(code as u16))
            }
            _ => None,
        }
    }

    /// How far a letter moves the next, in units of its size.
    pub fn width(&self, letter: Letter, painter: &mut Painter) -> f64 {
        let id = if self.map.is_some() {
            letter.id
        } else {
            letter.code
        };
        let known = self.widths.get(&id).copied().or(self.usual);
        known.unwrap_or_else(|| match self.text(letter) {
            Some(text) if self.drawn.is_none() => self.stand_in(&text, painter).1,
            _ => 0.0,
        })
    }

    /// A letter's outline, upwards from its line, in units of its size.
    pub fn outline(&self, letter: Letter, painter: &mut Painter) -> Rc<Path> {
        let key = if self.map.is_some() && !self.plain {
            letter.id
        } else {
            letter.code
        };
        if let Some(shape) = self.shapes.borrow().get(&key) {
            return shape.clone();
        }
        let shape = self.shape(letter).map(Rc::new).unwrap_or_else(|| {
            let Some(text) = self.text(letter) else {
                return Rc::default();
            };
            let (shape, wide) = self.stand_in(&text, painter);
            let own = self.width(letter, painter);
            let by = if wide > 0.0 && own > 0.0 {
                own / wide
            } else {
                1.0
            };
            Rc::new(shape.map(|[x, y]| [x * by, y]))
        });
        self.shapes.borrow_mut().insert(key, shape.clone());
        shape
    }

    fn shape(&self, letter: Letter) -> Option<Path> {
        let glyph = || Some(GlyphId(self.glyph(letter).unwrap_or(0)));
        let mut sink = Sink::default();
        let by = match &self.program {
            Program::None => return None,
            Program::Type1(font) => {
                let name = self.names.get(letter.code as usize)?.as_ref();
                let own = font.by_code.get(&(letter.code as u8));
                let name = name.filter(|name| font.has(name)).or(own);
                return Some(name.map(|name| font.outline(name)).unwrap_or_default());
            }
            Program::Sfnt(data, units) => {
                let font = FontRef::from_data(data).ok()?;
                let _ = font.outline_glyph(glyph()?, &[], &mut Default::default(), &mut sink);
                1.0 / units
            }
            Program::Cff(data, _) => {
                let font = rune_font::Cff::parse(data).ok()?;
                let _ = font.outline_glyph(glyph()?, &mut sink);
                let matrix = font.font_matrix().map(|m| f64::from(m[0]));
                matrix.filter(|v| *v > 0.0).unwrap_or(0.001)
            }
        };
        Some(sink.path.map(|p| p.map(|v| v * by)))
    }

    /// The same letters from a font of this computer, and how wide they are.
    fn stand_in(&self, text: &str, painter: &mut Painter) -> (Rc<Path>, f64) {
        if let Some(own) = self.own.borrow().get(text) {
            return own.clone();
        }
        const SIZE: f64 = 100.0;
        let look = text::Look {
            font: self.family.into(),
            size: SIZE,
            weight: self.weight,
            italic: self.italic,
            sizing: text::Sizing::Auto,
            ..text::Look::default()
        };
        let mut path = Path::default();
        let (none, black) = (Parts::default(), rune::Color::BLACK);
        let mut wide = 0.0;
        for item in painter.words(&look, text, &none, [1e4; 2], &Matrix::SAME, black) {
            let Item::Letters(run) = item else { continue };
            let start = run.glyphs.first().map_or(0.0, |glyph| glyph.at[0]) - wide * SIZE;
            for glyph in &run.glyphs {
                let by = (glyph.at[0] - start) / SIZE;
                let own = run.font.outline(glyph.id).map(|[x, y]| [x + by, y]);
                path.0.extend(own.0);
                wide = by + run.font.advance(glyph.id);
            }
        }
        let own = (Rc::new(path), wide);
        self.own.borrow_mut().insert(text.into(), own.clone());
        own
    }
}

fn program(book: &Book, about: &Dict) -> Program {
    let bytes = ["FontFile", "FontFile2", "FontFile3"]
        .iter()
        .find_map(|key| {
            let Obj::Stream(stream) = book.get(about, key) else {
                return None;
            };
            Some(book.unpacked(&stream).bytes)
        });
    let Some(bytes) = bytes else {
        return Program::None;
    };
    // The bytes themselves say what they are, which the file does not always get right.
    if bytes.starts_with(b"%!") || bytes.first() == Some(&0x80) {
        return Type1::read(&bytes).map_or(Program::None, Program::Type1);
    }
    let own = |bytes: Rc<[u8]>| {
        let facts = cff::Facts::read(&bytes).filter(|_| rune_font::Cff::parse(&bytes).is_ok())?;
        Some(Program::Cff(bytes, facts))
    };
    if bytes.starts_with(&[1, 0]) {
        return own(bytes).unwrap_or(Program::None);
    }
    let Ok(font) = FontRef::from_data(&bytes) else {
        return Program::None;
    };
    if font.has_cff()
        && let Some(table) = font.table_data(rune_font::tags::CFF)
        && let Some(own) = own(table.into())
    {
        return own;
    }
    let units = font
        .head()
        .map_or(1000.0, |head| f64::from(head.units_per_em));
    Program::Sfnt(bytes, units.max(1.0))
}

/// What the name of a font tells about it.
struct Named {
    family: &'static str,
    /// Whether that is the font itself, or one that is the same in all but its name.
    exact: bool,
    weight: f64,
    italic: bool,
}

impl Named {
    fn of(name: &str, flags: u32, weight: Option<f64>) -> Self {
        let low = name.to_ascii_lowercase();
        let has = |words: &[&str]| words.iter().any(|word| low.contains(word));
        let told = weight.filter(|w| (100.0..=900.0).contains(w));
        let weight = if has(&["semibold", "demibold", "semibd", "demi"]) {
            600.0
        } else if has(&["extrabold", "ultrabold", "black", "heavy"]) {
            800.0
        } else if has(&["bold", "-bd"]) || flags & 1 << 18 != 0 {
            700.0
        } else if has(&["medium"]) {
            500.0
        } else if has(&["light", "thin"]) {
            300.0
        } else {
            told.unwrap_or(400.0)
        };
        let italic = has(&["italic", "oblique"]) || flags & 1 << 6 != 0;
        // The family is what is left without the words for its cuts.
        let family = name.split([',', '-']).next().unwrap_or_default();
        let clean = |name: &str| -> String {
            let letters = name.chars().filter(|c| c.is_alphanumeric());
            letters.collect::<String>().to_lowercase()
        };
        let mut wanted = clean(family);
        for end in ["mt", "ps", "std", "pro", "regular", "bold", "italic"] {
            if wanted.len() > end.len() + 2 {
                wanted = wanted.strip_suffix(end).unwrap_or(&wanted).to_owned();
            }
        }
        let have = text::fonts();
        let is = |font: &&&str| {
            let font = clean(font);
            font == wanted || font == clean(family)
        };
        let same = [
            "helvetica",
            "arial",
            "nimbus",
            "liberation",
            "times",
            "courier",
        ];
        let found = have.iter().find(is).copied();
        let exact = found.is_some() || same.iter().any(|name| wanted.starts_with(name));
        let family = found.unwrap_or_else(|| {
            let known = |words: &[&str]| words.iter().any(|word| wanted.starts_with(word));
            if known(&["helvetica", "arial", "nimbussans", "liberationsans"]) {
                object_builders::font(&["Arial", "Helvetica", "Liberation Sans"])
            } else if known(&["times", "nimbusroman", "liberationserif"]) {
                object_builders::font(&["Times New Roman", "Times", "Liberation Serif"])
            } else if known(&["courier", "nimbusmono", "liberationmono"]) {
                object_builders::font(&["Courier New", "Courier", "Liberation Mono"])
            } else if known(&["symbol", "zapf"]) {
                object_builders::font(&["Segoe UI Symbol", "Apple Symbols", "DejaVu Sans"])
            } else if known(&["calibri", "carlito"]) {
                object_builders::font(&["Calibri", "Carlito"])
            } else if known(&["cambria", "cmr", "cmbx", "cmti", "lmroman", "sfrm"]) {
                object_builders::font(&["Cambria", "Georgia", "Times New Roman"])
            } else if flags & 1 != 0 || has(&["mono", "code", "consol", "typewriter", "cmtt"]) {
                object_builders::font(&object_builders::MONO)
            } else if flags & 8 != 0 {
                object_builders::font(&object_builders::HAND)
            } else if flags & 2 != 0 || object_builders::face(name) == object_builders::Face::Serif {
                object_builders::font(&["Times New Roman", "Georgia", "Liberation Serif"])
            } else {
                object_builders::font(&["Arial", "Helvetica", "Liberation Sans"])
            }
        });
        Self {
            family,
            exact,
            weight,
            italic,
        }
    }
}
