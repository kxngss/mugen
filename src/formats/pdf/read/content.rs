//! Runs what a page says to draw, and gives it as drawing steps and words.

use super::color::Space;
use super::file::{Book, find};
use super::font::{Face, Letter};
use super::function::Function;
use super::picture::{self, Missing};
use super::shade::{self, Shade};
use super::syntax::{Dict, Lexer, Obj, Stream, is_space};
use crate::formats::object_builders::Pictures;
use crate::formats::scene::pixels::stroked;
use crate::formats::scene::{
    Area, Corner, End, Group, Item, Matrix, Mix, P, Paint, Painter, Path, Pen, Photo, Ramp, Step,
    Tone,
};
use crate::formats::{Notes, Refused};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

/// Most words in the pages of one file, and most things they may draw.
const MOST_WORDS: usize = 20_000_000;
const MOST_MARKS: usize = 1_000_000;
/// How deep drawings may lie in each other.
const DEEP: usize = 24;
/// Most copies of a tile that are drawn one by one.
const MOST_TILES: f64 = 4000.0;

/// What keeps to a part of the page.
#[derive(Clone)]
pub struct Veil {
    /// Everything shows only in here.
    pub rect: [f64; 4],
    pub areas: Vec<Area>,
    pub mask: Option<(Rc<Vec<Item>>, bool)>,
}

/// Words in a row.
#[derive(Clone)]
pub struct Words {
    pub face: Rc<Face>,
    pub text: String,
    /// From units of the letters' size, upwards, to the page.
    pub place: Matrix,
    /// How far the words go, in units of their size.
    pub wide: f64,
    pub letters: Vec<(Letter, f64)>,
    /// Where each character of `text` begins.
    pub starts: Vec<f64>,
    pub tone: Tone,
    pub bold: bool,
}

#[derive(Clone)]
pub enum What {
    Step(Item),
    Words(Words),
    /// Written by hand: points, how wide, and the colour.
    Ink(Vec<P>, f64, Tone),
}

/// One thing on the page.
#[derive(Clone)]
pub struct Mark {
    pub what: What,
    pub veil: Rc<Veil>,
    pub mix: Mix,
}

/// A letter that is a little drawing, and whether it leaves its colour to the text.
type Glyph = (Arc<Vec<Arc<Item>>>, bool);

impl Words {
    /// Adds characters that begin at `at`.
    pub fn say(&mut self, text: &str, at: f64) {
        self.text += text;
        self.starts.extend(text.chars().map(|_| at));
    }
}

/// What all pages of a file share.
pub struct Reader<'a> {
    pub book: &'a Book<'a>,
    pub pictures: Pictures,
    pub painter: Painter,
    pub notes: Notes,
    faces: HashMap<u32, Rc<Face>>,
    photos: HashMap<(u32, u32, u64), Option<Photo>>,
    glyphs: HashMap<(usize, u32, u32, u64), Glyph>,
    /// Parts of drawings that are switched off.
    off: HashSet<u32>,
    words: usize,
    marks: usize,
    count: usize,
}

#[derive(Clone)]
struct Ink {
    space: Space,
    numbers: Vec<f64>,
    pattern: Option<Obj>,
}

impl Ink {
    fn plain(space: Space) -> Self {
        Self {
            numbers: space.first(),
            space,
            pattern: None,
        }
    }
}

#[derive(Clone)]
struct State {
    to: Matrix,
    fill: Ink,
    line: Ink,
    alphas: [f64; 2],
    mix: Mix,
    veil: Rc<Veil>,
    pen: Pen,
    face: Option<Rc<Face>>,
    size: f64,
    gap: f64,
    word_gap: f64,
    wide: f64,
    lead: f64,
    rise: f64,
    mode: u8,
}

enum Painted {
    Paint(Paint),
    /// Drawn in the area that is painted.
    Under(Vec<Item>),
}

/// The drawing under way.
struct Run {
    state: State,
    stack: Vec<State>,
    path: Path,
    at: P,
    clip: Option<bool>,
    text: [Matrix; 2],
    /// Letters that cut off what comes after them.
    cut: Path,
    resources: Dict,
    /// Which of the marked parts we are in are hidden.
    hidden: Vec<bool>,
    /// Set in letters that take the colour of the text.
    plain: bool,
    out: Vec<Mark>,
    depth: usize,
    /// From the patterns of this drawing to the page.
    base: Matrix,
}

pub fn joined([l, t, r, b]: [f64; 4], [x, y, u, v]: [f64; 4]) -> Option<[f64; 4]> {
    let both = [l.max(x), t.max(y), r.min(u), b.min(v)];
    (both[0] < both[2] && both[1] < both[3]).then_some(both)
}

/// Whether a path is an upright box.
pub fn boxed(path: &Path) -> Option<[f64; 4]> {
    let mut points = Vec::new();
    for (i, step) in path.0.iter().enumerate() {
        match step {
            Step::Move(p) if i == 0 => points.push(*p),
            Step::Line(p) => points.push(*p),
            Step::Close => {}
            _ => return None,
        }
    }
    if points.len() == 5 && points[0] == points[4] {
        points.pop();
    }
    let [a, b, c, d] = points[..] else {
        return None;
    };
    let same = |a: f64, b: f64| (a - b).abs() < 1e-3;
    let across = same(a[1], b[1]) && same(b[0], c[0]) && same(c[1], d[1]) && same(d[0], a[0]);
    let down = same(a[0], b[0]) && same(b[1], c[1]) && same(c[0], d[0]) && same(d[1], a[1]);
    (across || down).then(|| {
        [
            a[0].min(c[0]),
            a[1].min(c[1]),
            a[0].max(c[0]),
            a[1].max(c[1]),
        ]
    })
}

impl Veil {
    fn cut(&self, area: Area) -> Self {
        let mut veil = self.clone();
        let nothing = [0.0; 4];
        let around = area.path.bounds().unwrap_or(nothing);
        veil.rect = joined(veil.rect, around).unwrap_or(nothing);
        if boxed(&area.path).is_none() {
            veil.areas.push(area);
        }
        veil
    }
}

fn mix(name: &str) -> Option<Mix> {
    Some(match name {
        "Normal" | "Compatible" => Mix::Normal,
        "Multiply" => Mix::Multiply,
        "Screen" => Mix::Screen,
        "Overlay" => Mix::Overlay,
        "Darken" => Mix::Darken,
        "Lighten" => Mix::Lighten,
        "ColorDodge" => Mix::Dodge,
        "ColorBurn" => Mix::Burn,
        "HardLight" => Mix::HardLight,
        "SoftLight" => Mix::SoftLight,
        "Difference" => Mix::Difference,
        "Exclusion" => Mix::Exclusion,
        "Hue" => Mix::Hue,
        "Saturation" => Mix::Saturation,
        "Color" => Mix::Color,
        "Luminosity" => Mix::Luminosity,
        _ => return None,
    })
}

impl<'a> Reader<'a> {
    pub fn new(book: &'a Book<'a>) -> Self {
        let mut off = HashSet::new();
        let root = book.dict(book.trailer.raw("Root")).unwrap_or_default();
        if let Some(all) = book.dict(root.raw("OCProperties"))
            && let Some(usual) = book.dict(all.raw("D"))
        {
            let refs = |dict: &Dict, key: &str| match book.get(dict, key) {
                Obj::List(all) => all
                    .iter()
                    .filter_map(|o| match o {
                        Obj::Ref(id) => Some(*id),
                        _ => None,
                    })
                    .collect(),
                _ => Vec::new(),
            };
            if book.get(&usual, "BaseState").name() == Some("OFF") {
                off.extend(refs(&all, "OCGs"));
                refs(&usual, "ON").iter().for_each(|id| {
                    off.remove(id);
                });
            }
            off.extend(refs(&usual, "OFF"));
        }
        Self {
            book,
            pictures: Pictures::new(),
            painter: Painter::new(),
            notes: Notes::default(),
            faces: HashMap::new(),
            photos: HashMap::new(),
            glyphs: HashMap::new(),
            off,
            words: 0,
            marks: 0,
            count: 0,
        }
    }

    /// Everything on a page. `to` takes the page to a sheet of `size`.
    pub fn page(&mut self, page: &Dict, to: Matrix, size: [f64; 2]) -> Result<Vec<Mark>, Refused> {
        let mut bytes = Vec::new();
        let contents = page.raw("Contents");
        let parts = match self.book.resolved(contents) {
            Obj::List(_) => self.book.list(contents),
            other => vec![other],
        };
        for part in parts {
            if let Obj::Stream(stream) = part {
                bytes.extend_from_slice(&self.book.unpacked(&stream).bytes);
                bytes.push(b'\n');
            }
        }
        let resources = self.book.dict(page.raw("Resources")).unwrap_or_default();
        let mut run = Run::new(to, [0.0, 0.0, size[0], size[1]], resources);
        self.run(&mut run, &bytes)?;
        for note in self.book.list(page.raw("Annots")) {
            if let Some(note) = self.book.dict(&note) {
                self.note(&mut run, &note, to, size)?;
            }
        }
        Ok(run.out)
    }

    /// Something laid on the page: a comment, a stamp, a field of a form.
    fn note(
        &mut self,
        run: &mut Run,
        note: &Dict,
        to: Matrix,
        size: [f64; 2],
    ) -> Result<(), Refused> {
        let book = self.book;
        let flags = book.get(note, "F").num().unwrap_or(0.0) as u32;
        let kind = book.get(note, "Subtype");
        let kind = kind.name().unwrap_or_default();
        // Hidden ones, and those that never show on the page.
        if flags & (2 | 32) != 0 || kind == "Popup" {
            return Ok(());
        }
        if kind == "Ink" && !note.raw("InkList").is_null() {
            return self.written(run, note, to, size);
        }
        let looks = book.dict(note.raw("AP")).unwrap_or_default();
        let look = match book.get(&looks, "N") {
            Obj::Dict(states) => {
                let state = book.get(note, "AS");
                book.get(&states, state.name().unwrap_or("Off"))
            }
            other => other,
        };
        let Obj::Stream(look) = look else {
            match kind {
                "Link" => self
                    .notes
                    .add(tr!("infinity.excalidraw.a_link_was_left_out")),
                "Widget" => {}
                _ => self.notes.add(tr!(
                    "infinity.pdf.read.content.a_comment_without_a_look_of_its"
                )),
            }
            return Ok(());
        };
        let Some(rect) = book.exactly::<4>(note.raw("Rect")) else {
            return Ok(());
        };
        let rect = [
            rect[0].min(rect[2]),
            rect[1].min(rect[3]),
            rect[0].max(rect[2]),
            rect[1].max(rect[3]),
        ];
        // Its own box is stretched to the place it has on the page.
        let own = book.exactly(look.dict.raw("Matrix"));
        let own = own.map_or(Matrix::SAME, Matrix);
        let around = book.exactly::<4>(look.dict.raw("BBox"));
        let around = around.and_then(|b| Path::rect(b).placed(&own).bounds());
        let Some([l, t, r, b]) = around else {
            return Ok(());
        };
        let by = |long: f64, own: f64| if own > 0.0 { long / own } else { 1.0 };
        let (x, y) = (by(rect[2] - rect[0], r - l), by(rect[3] - rect[1], b - t));
        let fit = Matrix([x, 0.0, 0.0, y, rect[0] - l * x, rect[1] - t * y]);
        run.state = State::new(to.after(&fit), [0.0, 0.0, size[0], size[1]]);
        run.stack.clear();
        run.hidden.clear();
        if kind == "Highlight" {
            // Drawn as with a marker, whether the file says so or not.
            run.state.mix = Mix::Multiply;
        }
        self.form(run, &look)
    }

    /// Ink that was put on a page later.
    fn written(
        &mut self,
        run: &mut Run,
        note: &Dict,
        to: Matrix,
        size: [f64; 2],
    ) -> Result<(), Refused> {
        let book = self.book;
        run.state = State::new(to, [0.0, 0.0, size[0], size[1]]);
        run.hidden.clear();
        let style = book.dict(note.raw("BS")).unwrap_or_default();
        let border = book.numbers(note.raw("Border"));
        let width = book.get(&style, "W").num().or(border.get(2).copied());
        let color = book.numbers(note.raw("C"));
        let space = match color.len() {
            1 => Space::Grey,
            4 => Space::Cmyk,
            _ => Space::Rgb,
        };
        let alpha = book.get(note, "CA").num().unwrap_or(1.0).clamp(0.0, 1.0);
        for line in book.list(note.raw("InkList")) {
            let numbers = book.numbers(&line);
            let points: Vec<P> = numbers
                .chunks_exact(2)
                .map(|p| to.at([p[0], p[1]]))
                .filter(|p| p.iter().all(|v| v.is_finite() && v.abs() < 1e9))
                .collect();
            if !points.is_empty() {
                let width = width.unwrap_or(1.0).max(0.25) * to.scale();
                let tone = space.tone(&color, alpha);
                self.put(run, What::Ink(points, width, tone))?;
            }
        }
        Ok(())
    }

    fn put(&mut self, run: &mut Run, what: What) -> Result<(), Refused> {
        if run.hidden.contains(&true) {
            return Ok(());
        }
        self.marks += 1;
        if self.marks > MOST_MARKS {
            return Err(Refused::Huge);
        }
        run.out.push(Mark {
            what,
            veil: run.state.veil.clone(),
            mix: run.state.mix,
        });
        Ok(())
    }

    fn step(&mut self, run: &mut Run, item: Item) -> Result<(), Refused> {
        // What cannot be seen need not be kept.
        let shows = item.bounds().is_some_and(|[l, t, r, b]| {
            let grown = [l - 0.01, t - 0.01, r + 0.01, b + 0.01];
            joined(grown, run.state.veil.rect).is_some()
        });
        if shows {
            self.put(run, What::Step(item))?;
        }
        Ok(())
    }

    fn run(&mut self, run: &mut Run, bytes: &[u8]) -> Result<(), Refused> {
        let mut lexer = Lexer::new(bytes, 0);
        let mut given: Vec<Obj> = Vec::new();
        while let Some(object) = lexer.object(false) {
            let Obj::Word(word) = object else {
                if given.len() < 64 {
                    given.push(object);
                }
                continue;
            };
            self.words += 1;
            if self.words > MOST_WORDS {
                return Err(Refused::Huge);
            }
            if &*word == "BI" {
                self.inline(run, &mut lexer)?;
            } else {
                self.word(run, &word, &given)?;
            }
            given.clear();
        }
        Ok(())
    }

    #[allow(clippy::too_many_lines)]
    fn word(&mut self, run: &mut Run, word: &str, given: &[Obj]) -> Result<(), Refused> {
        let n = |i: usize| given.get(i).and_then(Obj::num).unwrap_or(0.0);
        let p = |i: usize| [n(i), n(i + 1)];
        let numbers = || -> Vec<f64> { given.iter().filter_map(Obj::num).collect() };
        let state = &mut run.state;
        match word {
            "q" => {
                if run.stack.len() < 512 {
                    let same = state.clone();
                    run.stack.push(same);
                }
            }
            "Q" => {
                if let Some(before) = run.stack.pop() {
                    run.state = before;
                }
            }
            "cm" => {
                let by = Matrix([n(0), n(1), n(2), n(3), n(4), n(5)]);
                let to = state.to.after(&by);
                if to.0.iter().all(|v| v.is_finite() && v.abs() < 1e12) {
                    state.to = to;
                }
            }
            "w" => state.pen.width = n(0).abs(),
            "J" => {
                state.pen.end = [End::Flat, End::Round, End::Square][(n(0) as usize).min(2)];
            }
            "j" => {
                let corners = [Corner::Sharp, Corner::Round, Corner::Bevel];
                state.pen.corner = corners[(n(0) as usize).min(2)];
            }
            "M" => state.pen.miter = n(0).max(1.0),
            "d" => state.dash(
                &given.first().map_or(Vec::new(), |o| self.book.numbers(o)),
                n(1),
            ),
            "gs" => self.settings(run, given)?,
            "m" => {
                run.at = p(0);
                run.path.0.push(Step::Move(run.at));
            }
            "l" => run.go(Step::Line(p(0)), p(0)),
            "c" => run.go(Step::Curve(p(0), p(2), p(4)), p(4)),
            "v" => run.go(Step::Curve(run.at, p(0), p(2)), p(2)),
            "y" => run.go(Step::Curve(p(0), p(2), p(2)), p(2)),
            "h" => {
                if !matches!(run.path.0.last(), None | Some(Step::Close)) {
                    run.path.0.push(Step::Close);
                }
            }
            "re" => {
                let [x, y, w, h] = [n(0), n(1), n(2), n(3)];
                run.path
                    .push([[x, y], [x + w, y], [x + w, y + h], [x, y + h]], true);
                run.at = [x, y];
            }
            "S" => self.paint(run, None, true)?,
            "s" => {
                run.path.0.push(Step::Close);
                self.paint(run, None, true)?;
            }
            "f" | "F" => self.paint(run, Some(false), false)?,
            "f*" => self.paint(run, Some(true), false)?,
            "B" => self.paint(run, Some(false), true)?,
            "B*" => self.paint(run, Some(true), true)?,
            "b" | "b*" => {
                run.path.0.push(Step::Close);
                self.paint(run, Some(word == "b*"), true)?;
            }
            "n" => self.paint(run, None, false)?,
            "W" => run.clip = Some(false),
            "W*" => run.clip = Some(true),
            "CS" | "cs" => {
                let own = run.resources.raw("ColorSpace").clone();
                let space = given
                    .first()
                    .and_then(|name| Space::read(self.book, name, &own));
                let ink = Ink::plain(space.unwrap_or(Space::Grey));
                run.color(word == "cs", ink);
            }
            "SC" | "SCN" | "sc" | "scn" => {
                let fill = word.starts_with('s');
                let old = if fill { &state.fill } else { &state.line };
                let pattern = given.last().and_then(Obj::name).map(|name| {
                    let all = self.book.dict(run.resources.raw("Pattern"));
                    let found = all.map(|all| all.raw(name).clone());
                    found.unwrap_or_default()
                });
                let ink = Ink {
                    space: old.space.clone(),
                    numbers: numbers(),
                    pattern,
                };
                run.color(fill, ink);
            }
            "G" | "g" | "RG" | "rg" | "K" | "k" => {
                let space = match word {
                    "G" | "g" => Space::Grey,
                    "RG" | "rg" => Space::Rgb,
                    _ => Space::Cmyk,
                };
                let ink = Ink {
                    space,
                    numbers: numbers(),
                    pattern: None,
                };
                run.color(word.starts_with(char::is_lowercase), ink);
            }
            "sh" => {
                let all = self.book.dict(run.resources.raw("Shading"));
                let name = given.first().and_then(Obj::name).unwrap_or_default();
                if let Some(shading) = all.map(|all| all.raw(name).clone()) {
                    let to = run.state.to;
                    let area = run.state.veil.rect;
                    let alpha = run.state.alphas[0];
                    if let Some(items) = self.shade(run, &shading, &to, alpha, area, false) {
                        for item in items {
                            self.step(run, item)?;
                        }
                    }
                }
            }
            "Do" => {
                let name = given.first().and_then(Obj::name).unwrap_or_default();
                let all = self.book.dict(run.resources.raw("XObject"));
                let object = all.map_or(Obj::Null, |all| all.raw(name).clone());
                let Obj::Stream(stream) = self.book.resolved(&object) else {
                    return Ok(());
                };
                if self.is_off(stream.dict.raw("OC")) {
                    return Ok(());
                }
                if self.book.get(&stream.dict, "Subtype").name() == Some("Form") {
                    self.form(run, &stream)?;
                } else {
                    let id = match object {
                        Obj::Ref(id) => Some(id),
                        _ => None,
                    };
                    self.photo(run, &stream, id)?;
                }
            }
            "BDC" | "BMC" => {
                let hidden = given.first().and_then(Obj::name) == Some("OC")
                    && given.get(1).and_then(Obj::name).is_some_and(|name| {
                        let all = self.book.dict(run.resources.raw("Properties"));
                        all.is_some_and(|all| self.is_off(all.raw(name)))
                    });
                if run.hidden.len() < 4096 {
                    run.hidden.push(hidden);
                }
            }
            "EMC" => {
                run.hidden.pop();
            }
            "d1" => run.plain = true,
            "BT" => run.text = [Matrix::SAME; 2],
            "ET" => {
                if !run.cut.0.is_empty() {
                    let area = Area {
                        path: std::mem::take(&mut run.cut),
                        even: false,
                    };
                    run.state.veil = Rc::new(run.state.veil.cut(area));
                }
            }
            "Tc" => state.gap = n(0),
            "Tw" => state.word_gap = n(0),
            "Tz" => state.wide = n(0) / 100.0,
            "TL" => state.lead = n(0),
            "Ts" => state.rise = n(0),
            "Tr" => state.mode = n(0).clamp(0.0, 7.0) as u8,
            "Tf" => {
                state.size = n(1);
                let all = self.book.dict(run.resources.raw("Font"));
                let name = given.first().and_then(Obj::name).unwrap_or_default();
                let font = all.map_or(Obj::Null, |all| all.raw(name).clone());
                run.state.face = self.face(&font);
            }
            "Td" => run.next(p(0)),
            "TD" => {
                state.lead = -n(1);
                run.next(p(0));
            }
            "Tm" => run.text = [Matrix([n(0), n(1), n(2), n(3), n(4), n(5)]); 2],
            "T*" => run.next([0.0, -run.state.lead]),
            "Tj" => self.text(run, given)?,
            "TJ" => {
                if let Some(Obj::List(all)) = given.first() {
                    self.text(run, all)?;
                }
            }
            "'" => {
                run.next([0.0, -run.state.lead]);
                self.text(run, given)?;
            }
            "\"" => {
                (state.word_gap, state.gap) = (n(0), n(1));
                run.next([0.0, -run.state.lead]);
                self.text(run, given.get(2..).unwrap_or_default())?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Whether a part belongs to a layer that is switched off.
    fn is_off(&self, layer: &Obj) -> bool {
        if let Obj::Ref(id) = layer
            && self.off.contains(id)
        {
            return true;
        }
        let Some(dict) = self.book.dict(layer) else {
            return false;
        };
        // Or to several layers at once, of which one has to be on.
        let all = match dict.raw("OCGs") {
            Obj::List(all) => all.to_vec(),
            Obj::Null => return false,
            one => vec![one.clone()],
        };
        let off = |o: &Obj| matches!(o, Obj::Ref(id) if self.off.contains(id));
        !all.is_empty() && all.iter().all(off)
    }

    fn face(&mut self, font: &Obj) -> Option<Rc<Face>> {
        let id = match font {
            Obj::Ref(id) => Some(*id),
            _ => None,
        };
        if let Some(face) = id.and_then(|id| self.faces.get(&id)) {
            return Some(face.clone());
        }
        let dict = self.book.dict(font)?;
        self.count += 1;
        let face = Rc::new(Face::read(self.book, &dict, self.count));
        if let Some(id) = id {
            self.faces.insert(id, face.clone());
        }
        Some(face)
    }

    fn settings(&mut self, run: &mut Run, given: &[Obj]) -> Result<(), Refused> {
        let book = self.book;
        let name = given.first().and_then(Obj::name).unwrap_or_default();
        let all = book.dict(run.resources.raw("ExtGState"));
        let Some(dict) = all.and_then(|all| book.dict(all.raw(name))) else {
            return Ok(());
        };
        for (key, value) in &dict.0 {
            let value = book.resolved(value);
            let number = value.num();
            let state = &mut run.state;
            match (&**key, number) {
                ("LW", Some(v)) => state.pen.width = v.abs(),
                ("LC" | "LJ" | "ML", Some(_)) => {
                    let word = match &**key {
                        "LC" => "J",
                        "LJ" => "j",
                        _ => "M",
                    };
                    self.word(run, word, &[value])?;
                }
                ("D", _) => {
                    let all = book.list(&value);
                    let dashes = all.first().map_or(Vec::new(), |o| book.numbers(o));
                    state.dash(&dashes, all.get(1).and_then(Obj::num).unwrap_or(0.0));
                }
                ("Font", _) => {
                    if let Obj::List(all) = &value {
                        state.size = all.get(1).and_then(Obj::num).unwrap_or(1.0);
                        run.state.face = all.first().and_then(|font| self.face(font));
                    }
                }
                ("ca", Some(v)) => state.alphas[0] = v.clamp(0.0, 1.0),
                ("CA", Some(v)) => state.alphas[1] = v.clamp(0.0, 1.0),
                ("BM", _) => {
                    let names = match &value {
                        Obj::List(_) => book.list(&value),
                        one => vec![one.clone()],
                    };
                    let known = names.iter().filter_map(Obj::name).find_map(mix);
                    state.mix = known.unwrap_or_default();
                }
                ("SMask", _) => {
                    let mask = match book.dict(&value) {
                        Some(mask) => self.mask(run, &mask)?,
                        None => None,
                    };
                    let mut veil = Veil::clone(&run.state.veil);
                    veil.mask = mask;
                    run.state.veil = Rc::new(veil);
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn mask(&mut self, run: &Run, mask: &Dict) -> Result<Option<(Rc<Vec<Item>>, bool)>, Refused> {
        let book = self.book;
        let Obj::Stream(form) = book.get(mask, "G") else {
            return Ok(None);
        };
        let bright = book.get(mask, "S").name() != Some("Alpha");
        let page = run.state.veil.rect;
        let mut items = self.drawing(run, &form, run.state.to, page)?;
        if bright {
            // What lies around the drawing counts as this colour, which is mostly black.
            let group = book.dict(form.dict.raw("Group")).unwrap_or_default();
            let space = Space::read(book, group.raw("CS"), run.resources.raw("ColorSpace"));
            let back = book.numbers(mask.raw("BC"));
            if let Some(space) = space.filter(|_| !back.is_empty()) {
                let tone = space.tone(&back, 1.0);
                if tone.rgb != 0 {
                    items.insert(0, Item::fill(Path::rect(page), Paint::Plain(tone)));
                }
            }
        }
        if Function::read(book, mask.raw("TR")).is_some_and(|by| by.at(&[0.0])[..] == [1.0]) {
            // Only ever used to turn a mask around.
            let full = Tone {
                rgb: 0xFF_FFFF,
                alpha: 1.0,
            };
            let mut turned = Group::of(items);
            turned.mix = Mix::Difference;
            items = vec![
                Item::fill(Path::rect(page), Paint::Plain(full)),
                Item::Group(Box::new(turned)),
            ];
        }
        Ok(Some((Rc::new(items), bright)))
    }

    /// A drawing by itself, as steps on the page.
    fn drawing(
        &mut self,
        run: &Run,
        form: &Stream,
        to: Matrix,
        rect: [f64; 4],
    ) -> Result<Vec<Item>, Refused> {
        let mut own = Run::new(to, rect, run.resources.clone());
        own.depth = run.depth + 1;
        own.base = run.base;
        self.inner(&mut own, form)?;
        Ok(self.flat(own.out))
    }

    /// Runs a drawing with its own box and place.
    fn inner(&mut self, run: &mut Run, form: &Stream) -> Result<(), Refused> {
        if run.depth > DEEP {
            return Ok(());
        }
        let book = self.book;
        if let Some(own) = book.exactly(form.dict.raw("Matrix")) {
            run.state.to = run.state.to.after(&Matrix(own));
        }
        run.base = run.state.to;
        if let Some(around) = book.exactly::<4>(form.dict.raw("BBox")) {
            let area = Area {
                path: Path::rect(around).placed(&run.state.to),
                even: false,
            };
            run.state.veil = Rc::new(run.state.veil.cut(area));
        }
        if let Some(own) = book.dict(form.dict.raw("Resources")) {
            run.resources = own;
        }
        let bytes = book.unpacked(form).bytes;
        self.run(run, &bytes)
    }

    fn form(&mut self, run: &mut Run, form: &Stream) -> Result<(), Refused> {
        if run.depth > DEEP {
            return Ok(());
        }
        let group = self.book.dict(form.dict.raw("Group"));
        let state = &run.state;
        let faded = state.alphas[0] < 1.0 || state.mix != Mix::Normal || state.veil.mask.is_some();
        if group.is_some() && faded {
            // It is mixed first, and then laid down as one.
            let items = self.drawing(run, form, run.state.to, run.state.veil.rect)?;
            let whole = Group {
                alpha: run.state.alphas[0],
                ..Group::of(items)
            };
            return self.step(run, Item::Group(Box::new(whole)));
        }
        let mut own = Run::new(run.state.to, run.state.veil.rect, run.resources.clone());
        own.state = run.state.clone();
        own.depth = run.depth + 1;
        own.hidden = run.hidden.clone();
        own.plain = run.plain;
        own.out = std::mem::take(&mut run.out);
        let done = self.inner(&mut own, form);
        run.out = own.out;
        done
    }

    /// Marks as steps, words as their shapes.
    pub fn flat(&mut self, marks: Vec<Mark>) -> Vec<Item> {
        let mut out: Vec<Item> = Vec::new();
        let mut open: Option<(Rc<Veil>, Vec<Item>)> = None;
        let close = |open: &mut Option<(Rc<Veil>, Vec<Item>)>, out: &mut Vec<Item>| {
            if let Some((veil, items)) = open.take() {
                out.extend(veiled(&veil, items));
            }
        };
        for mark in marks {
            let mut items = match mark.what {
                What::Step(item) => vec![item],
                What::Words(words) => self.shapes(&words),
                What::Ink(points, width, tone) => {
                    let path = Path::poly(points, false);
                    vec![Item::Line(path, Pen::round(width), Paint::Plain(tone))]
                }
            };
            if mark.mix != Mix::Normal {
                items = vec![Item::Group(Box::new(Group {
                    mix: mark.mix,
                    ..Group::of(items)
                }))];
            }
            if !open
                .as_ref()
                .is_some_and(|(veil, _)| Rc::ptr_eq(veil, &mark.veil))
            {
                close(&mut open, &mut out);
                open = Some((mark.veil, Vec::new()));
            }
            if let Some((_, all)) = &mut open {
                all.extend(items);
            }
        }
        close(&mut open, &mut out);
        out
    }

    /// The letters of words as shapes.
    pub fn shapes(&mut self, words: &Words) -> Vec<Item> {
        if let Some(drawn) = &words.face.drawn {
            let mut all = Vec::new();
            for (letter, at) in &words.letters {
                let glyph = self.glyph(&words.face, *letter, words.tone, &Dict::default(), 0);
                if let Ok(Some((items, _))) = glyph {
                    let to = words.place.after(&Matrix::moved([*at, 0.0]));
                    all.push(Item::Placed(items, to.after(&drawn.matrix)));
                }
            }
            return all;
        }
        let mut path = Path::default();
        for (letter, at) in &words.letters {
            let shape = words.face.outline(*letter, &mut self.painter);
            let to = words.place.after(&Matrix::moved([*at, 0.0]));
            path.0.extend(shape.placed(&to).0);
        }
        if path.0.is_empty() {
            return Vec::new();
        }
        let paint = Paint::Plain(words.tone);
        let mut all = Vec::new();
        if words.bold {
            let width = words.place.scale() / 40.0;
            all.push(Item::Line(path.clone(), Pen::round(width), paint.clone()));
        }
        all.push(Item::fill(path, paint));
        all
    }

    fn paint(&mut self, run: &mut Run, fill: Option<bool>, line: bool) -> Result<(), Refused> {
        let path = std::mem::take(&mut run.path);
        let clip = run.clip.take();
        let on_page = path.placed(&run.state.to);
        let finite = on_page
            .bounds()
            .is_some_and(|b| b.iter().all(|v| v.is_finite() && v.abs() < 1e9));
        if finite {
            if let Some(even) = fill {
                let area = Area {
                    path: on_page.clone(),
                    even,
                };
                for item in self.filled(run, area, true)? {
                    self.step(run, item)?;
                }
            }
            if line {
                for item in self.lined(run, &path, &on_page)? {
                    self.step(run, item)?;
                }
            }
        }
        if let Some(even) = clip {
            let path = if finite { on_page } else { Path::default() };
            run.state.veil = Rc::new(run.state.veil.cut(Area { path, even }));
        }
        Ok(())
    }

    fn filled(&mut self, run: &Run, area: Area, fill: bool) -> Result<Vec<Item>, Refused> {
        let around = area.path.bounds();
        let Some(around) = around.and_then(|b| joined(grown(b), run.state.veil.rect)) else {
            return Ok(Vec::new());
        };
        Ok(match self.painted(run, fill, around)? {
            Some(Painted::Paint(paint)) => vec![Item::Fill(area, paint)],
            Some(Painted::Under(items)) if !items.is_empty() => vec![Group::clipped(items, area)],
            _ => Vec::new(),
        })
    }

    fn lined(&mut self, run: &Run, path: &Path, on_page: &Path) -> Result<Vec<Item>, Refused> {
        let state = &run.state;
        let scale = state.to.scale();
        let [a, b, c, d, ..] = state.to.0;
        let (x, y) = (a.hypot(b), c.hypot(d));
        // The thinnest line there is, as every program shows one.
        let least = 0.25;
        let even = (x - y).abs() <= 0.02 * x.max(y) && (a * c + b * d).abs() <= 0.02 * x * y;
        let dots = path.0.iter().all(|step| matches!(step, Step::Move(_)));
        if dots {
            return Ok(Vec::new());
        }
        let around = on_page.bounds().map(|[l, t, r, b]| {
            let by = state.pen.width * x.max(y) * state.pen.miter.max(1.5) + 1.0;
            [l - by, t - by, r + by, b + by]
        });
        let Some(around) = around.and_then(|b| joined(b, state.veil.rect)) else {
            return Ok(Vec::new());
        };
        let painted = self.painted(run, false, around)?;
        let state = &run.state;
        let plain = |paint| {
            let pen = Pen {
                width: (state.pen.width * scale).max(least),
                dashes: state.pen.dashes.iter().map(|v| v * scale).collect(),
                start: state.pen.start * scale,
                ..state.pen.clone()
            };
            Item::Line(on_page.clone(), pen, paint)
        };
        let outline = || {
            let mut all = Path::default();
            for points in stroked(path, &state.pen, &state.to) {
                all.push(points, true);
            }
            Area {
                path: all,
                even: false,
            }
        };
        let thin = state.pen.width * x.min(y) < least;
        Ok(match painted {
            Some(Painted::Paint(paint)) if even || thin => vec![plain(paint)],
            Some(Painted::Paint(paint)) => vec![Item::Fill(outline(), paint)],
            Some(Painted::Under(items)) if !items.is_empty() => {
                vec![Group::clipped(items, outline())]
            }
            _ => Vec::new(),
        })
    }

    /// What the chosen colour or pattern puts into a part of the page.
    fn painted(
        &mut self,
        run: &Run,
        fill: bool,
        area: [f64; 4],
    ) -> Result<Option<Painted>, Refused> {
        let state = &run.state;
        let ink = if fill { &state.fill } else { &state.line };
        let alpha = state.alphas[usize::from(!fill)];
        let Some(pattern) = &ink.pattern else {
            let tone = ink.space.tone(&ink.numbers, alpha);
            return Ok(Some(Painted::Paint(Paint::Plain(tone))));
        };
        let pattern = self.book.resolved(pattern);
        let Some(dict) = self.book.dict(&pattern) else {
            return Ok(None);
        };
        let own = self.book.exactly(dict.raw("Matrix"));
        let to = run.base.after(&own.map_or(Matrix::SAME, Matrix));
        if self.book.get(&dict, "PatternType").num() == Some(2.0) {
            let shading = dict.raw("Shading").clone();
            let Some(mut items) = self.shade(run, &shading, &to, alpha, area, true) else {
                return Ok(None);
            };
            if let [Item::Fill(_, paint @ Paint::Ramp(_))] = &mut items[..] {
                return Ok(Some(Painted::Paint(paint.clone())));
            }
            return Ok(Some(Painted::Under(items)));
        }
        let Obj::Stream(stream) = &pattern else {
            return Ok(None);
        };
        self.tiles(run, stream, to, ink.clone(), alpha, area)
            .map(|items| Some(Painted::Under(items)))
    }

    /// A drawing over and over.
    fn tiles(
        &mut self,
        run: &Run,
        stream: &Stream,
        to: Matrix,
        ink: Ink,
        alpha: f64,
        area: [f64; 4],
    ) -> Result<Vec<Item>, Refused> {
        let book = self.book;
        let number = |key: &str| book.get(&stream.dict, key).num();
        let (Some(around), Some(back)) = (book.exactly::<4>(stream.dict.raw("BBox")), to.back())
        else {
            return Ok(Vec::new());
        };
        let step = |key: &str, usual: f64| {
            let v = number(key).unwrap_or(0.0).abs();
            if v > 1e-6 { v } else { usual.abs().max(1e-3) }
        };
        let across = step("XStep", around[2] - around[0]);
        let down = step("YStep", around[3] - around[1]);
        if run.depth > DEEP {
            return Ok(Vec::new());
        }
        let mut own = Run::new(Matrix::SAME, [-1e9, -1e9, 1e9, 1e9], run.resources.clone());
        own.depth = run.depth + 1;
        if number("PaintType") == Some(2.0) {
            // Drawn in the colour that is chosen with it.
            let under = match &ink.space {
                Space::Pattern(Some(under)) => Space::clone(under),
                _ => Space::Grey,
            };
            let ink = Ink {
                space: under,
                pattern: None,
                ..ink
            };
            (own.state.fill, own.state.line) = (ink.clone(), ink);
            own.plain = true;
        }
        let mut placed = stream.clone();
        placed.dict.0.retain(|(key, _)| &**key != "Matrix");
        self.inner(&mut own, &placed)?;
        let tile: Vec<Arc<Item>> = self.flat(own.out).into_iter().map(Arc::new).collect();
        let Some([l, t, r, b]) = Path::rect(area).placed(&back).bounds() else {
            return Ok(Vec::new());
        };
        let from = [
            ((l - around[2]) / across).ceil(),
            ((t - around[3]) / down).ceil(),
        ];
        let to_ = [
            ((r - around[0]) / across).floor(),
            ((b - around[1]) / down).floor(),
        ];
        let count = (to_[0] - from[0] + 1.0) * (to_[1] - from[1] + 1.0);
        if tile.is_empty() || !(count > 0.0) {
            return Ok(Vec::new());
        }
        if count > MOST_TILES {
            // So small that only their mean colour is seen.
            self.notes.add(tr!(
                "infinity.pdf.read.content.a_very_fine_pattern_was_replaced_by"
            ));
            return Ok(self.mean(&tile, around, across * down, area, alpha));
        }
        self.marks += count as usize;
        if self.marks > MOST_MARKS {
            return Err(Refused::Huge);
        }
        let tile = Arc::new(tile);
        let mut items = Vec::new();
        let (columns, rows) = (
            from[0] as i64..=to_[0] as i64,
            from[1] as i64..=to_[1] as i64,
        );
        for y in rows {
            for x in columns.clone() {
                let by = Matrix::moved([x as f64 * across, y as f64 * down]);
                items.push(Item::Placed(tile.clone(), to.after(&by)));
            }
        }
        if alpha < 1.0 {
            items = vec![Item::Group(Box::new(Group {
                alpha,
                ..Group::of(items)
            }))];
        }
        Ok(items)
    }

    fn mean(
        &self,
        tile: &[Arc<Item>],
        [l, t, r, b]: [f64; 4],
        cell: f64,
        area: [f64; 4],
        alpha: f64,
    ) -> Vec<Item> {
        use crate::formats::scene::pixels::Canvas;
        const SIDE: usize = 32;
        let mut canvas = Canvas::new([SIDE; 2]);
        let by = [SIDE as f64 / (r - l), SIDE as f64 / (b - t)];
        let to = Matrix([by[0], 0.0, 0.0, by[1], -l * by[0], -t * by[1]]);
        canvas.draw(tile, &to, &Default::default());
        let mut sum = [0.0; 4];
        for px in &canvas.px {
            for (sum, v) in sum.iter_mut().zip(px) {
                *sum += f64::from(*v);
            }
        }
        let count = canvas.px.len() as f64;
        let part = |i: usize| sum[i] / sum[3].max(1e-9);
        let tone = Tone {
            rgb: super::color::packed([part(0), part(1), part(2)]),
            alpha: (sum[3] / count * (r - l) * (b - t) / cell).min(1.0) * alpha,
        };
        vec![Item::fill(Path::rect(area), Paint::Plain(tone))]
    }

    /// Flowing colours in a part of the page. `whole` fills what is around them too.
    fn shade(
        &mut self,
        run: &Run,
        shading: &Obj,
        to: &Matrix,
        alpha: f64,
        area: [f64; 4],
        whole: bool,
    ) -> Option<Vec<Item>> {
        let book = self.book;
        let spaces = run.resources.raw("ColorSpace");
        let mut items = Vec::new();
        if whole && let Some(tone) = shade::back(book, shading, spaces, alpha) {
            items.push(Item::fill(Path::rect(area), Paint::Plain(tone)));
        }
        let found = shade::read(book, &self.pictures, shading, spaces, to, alpha, area);
        let Some(found) = found else {
            self.notes.add(tr!(
                "infinity.pdf.read.content.a_colour_gradient_could_not_be_read"
            ));
            return (!items.is_empty()).then_some(items);
        };
        let own = match found {
            Shade::Ramp(ramp) => {
                let ramp: Arc<Ramp> = Arc::new(ramp);
                Item::fill(Path::rect(area), Paint::Ramp(ramp))
            }
            Shade::Photo(photo, place) => Item::Photo(photo, place),
        };
        items.push(match shade::within(book, shading, to) {
            Some(path) => Group::clipped(vec![own], Area { path, even: false }),
            None => own,
        });
        Some(items)
    }

    fn photo(&mut self, run: &mut Run, stream: &Stream, id: Option<u32>) -> Result<(), Refused> {
        let stencil = ["ImageMask", "IM"]
            .iter()
            .any(|key| self.book.get(&stream.dict, key) == Obj::Bool(true));
        let place = run.state.to.after(&Matrix([1.0, 0.0, 0.0, -1.0, 0.0, 1.0]));
        let mut alpha = run.state.alphas[0];
        let mut tone = Tone { rgb: 0, alpha: 1.0 };
        let mut under = None;
        if stencil {
            let around = Path::rect([0.0, 0.0, 1.0, 1.0]).placed(&place).bounds();
            let around = around.and_then(|b| joined(b, run.state.veil.rect));
            let Some(around) = around else { return Ok(()) };
            match self.painted(run, true, around)? {
                Some(Painted::Paint(Paint::Plain(own))) => tone.rgb = own.rgb,
                Some(Painted::Paint(paint)) => {
                    under = Some(vec![Item::fill(Path::rect(around), paint)]);
                    alpha = 1.0;
                }
                Some(Painted::Under(items)) => {
                    under = Some(items);
                    alpha = 1.0;
                }
                None => return Ok(()),
            }
        }
        let key = id.map(|id| (id, tone.rgb, tone.alpha.to_bits()));
        let known = key.and_then(|key| self.photos.get(&key)).cloned();
        let photo = known.unwrap_or_else(|| {
            let spaces = run.resources.raw("ColorSpace");
            let found = picture::read(self.book, &self.pictures, stream, spaces, tone);
            let found = match found {
                Ok(photo) => Some(photo),
                Err(why) => {
                    self.notes.add(match why {
                        Missing::Unknown => {
                            tr!("infinity.pdf.read.content.a_picture_in_a_format_mugen_cannot")
                        }
                        Missing::Damaged => {
                            tr!("infinity.pdf.read.content.a_damaged_picture_was_left_out")
                        }
                    });
                    None
                }
            };
            if let Some(key) = key {
                self.photos.insert(key, found.clone());
            }
            found
        });
        let Some(photo) = photo else { return Ok(()) };
        let mut item = Item::Photo(photo, place);
        if let Some(items) = under {
            item = Item::Group(Box::new(Group {
                mask: Some((vec![item], false)),
                ..Group::of(items)
            }));
        }
        if alpha < 1.0 {
            item = Item::Group(Box::new(Group {
                alpha,
                ..Group::of(vec![item])
            }));
        }
        self.step(run, item)
    }

    /// A picture that is written into the page itself.
    fn inline(&mut self, run: &mut Run, lexer: &mut Lexer) -> Result<(), Refused> {
        let mut dict = Dict::default();
        loop {
            match lexer.object(false) {
                Some(Obj::Name(key)) => {
                    let Some(value) = lexer.object(false) else {
                        return Ok(());
                    };
                    dict.0.push((key, value));
                }
                Some(Obj::Word(word)) if &*word == "ID" => break,
                Some(_) => {}
                None => return Ok(()),
            }
        }
        let from = lexer.at + 1;
        let rest = lexer.bytes.get(from..).unwrap_or_default();
        // Without a packing the size says where it ends. Else the end has to be looked for.
        let get = |long: &str, short: &str| {
            let found = dict.raw(long);
            if found.is_null() {
                dict.raw(short)
            } else {
                found
            }
            .clone()
        };
        let number = |long: &str, short: &str| get(long, short).num().unwrap_or(0.0).max(0.0);
        let mut skip = 0;
        if get("Filter", "F").is_null() {
            let spaces = run.resources.raw("ColorSpace");
            let space = Space::read(self.book, &get("ColorSpace", "CS"), spaces);
            let parts = space.map_or(1, |space| space.parts());
            let bits = number("BitsPerComponent", "BPC").max(1.0) as usize;
            let row = (number("Width", "W").min(1e5) as usize * parts * bits).div_ceil(8);
            skip = (row * number("Height", "H").min(1e5) as usize).min(rest.len());
        }
        let mut at = skip;
        let end = loop {
            let Some(found) = rest.get(at..).and_then(|rest| find(rest, b"EI")) else {
                break rest.len();
            };
            let here = at + found;
            let before = here == 0 || here == skip || is_space(rest[here - 1]);
            let after = rest.get(here + 2).is_none_or(|b| is_space(*b));
            // Pixels may look like the end. What follows it is text.
            let text = rest[here + 2..]
                .iter()
                .take(12)
                .all(|b| is_space(*b) || (0x20..0x7F).contains(b));
            if before && after && text {
                break here;
            }
            at = here + 2;
        };
        lexer.at = (from + end + 2).min(lexer.bytes.len());
        let stream = Stream {
            dict,
            from: 0,
            to: 0,
            own: Some(rest[..end].into()),
        };
        self.photo(run, &stream, None)
    }

    fn text(&mut self, run: &mut Run, parts: &[Obj]) -> Result<(), Refused> {
        let Some(face) = run.state.face.clone() else {
            return Ok(());
        };
        let state = &run.state;
        let (size, wide) = (state.size, state.wide);
        if size == 0.0 || wide == 0.0 {
            return Ok(());
        }
        let own = Matrix([size * wide, 0.0, 0.0, size, 0.0, state.rise]);
        // Words of letters that stand close enough to be one row.
        let mut words: Option<Words> = None;
        let mut end = 0.0;
        let mut at = 0.0;
        let mut start = run.text[0];
        let move_by = |text: &mut Matrix, x: f64, y: f64| {
            *text = text.after(&Matrix::moved([x, y]));
        };
        for part in parts {
            match part {
                Obj::Num(v) => {
                    let by = -v / 1000.0;
                    if face.down {
                        move_by(&mut run.text[0], 0.0, by * size);
                    } else {
                        move_by(&mut run.text[0], by * size * wide, 0.0);
                        at += by;
                    }
                }
                Obj::Str(bytes) => {
                    for letter in face.split(bytes) {
                        self.words += 1;
                        if self.words > MOST_WORDS {
                            return Err(Refused::Huge);
                        }
                        let width = face.width(letter, &mut self.painter);
                        let run_gap =
                            run.state.gap + if letter.gap { run.state.word_gap } else { 0.0 };
                        if !self.is_said(run, &face, letter)? {
                            self.drawn(run, &face, letter, &own)?;
                        } else {
                            let apart = at - end;
                            // A wide gap is the next column.
                            if words.is_none() || face.down || !(-0.6..1.0).contains(&apart) {
                                self.say(run, words.take())?;
                                start = run.text[0];
                                (at, end) = (0.0, 0.0);
                            }
                            let to = run.state.to.after(&start).after(&own);
                            let place = if face.down {
                                to.after(&Matrix::moved([-width / 2.0, -0.88]))
                            } else {
                                to
                            };
                            let own = words.get_or_insert_with(|| Words {
                                face: face.clone(),
                                text: String::new(),
                                place,
                                wide: 0.0,
                                letters: Vec::new(),
                                starts: Vec::new(),
                                tone: Tone { rgb: 0, alpha: 1.0 },
                                bold: false,
                            });
                            let text = face.text(letter);
                            let blank = text.as_ref().is_some_and(|t| t.trim().is_empty());
                            let spaced = own.text.ends_with(char::is_whitespace);
                            if apart > 0.16 && !blank && !spaced && !own.text.is_empty() {
                                own.say(" ", end);
                            }
                            // The mark of words that cannot be read.
                            own.say(text.as_deref().unwrap_or("\0"), at);
                            own.letters.push((letter, at));
                            if !blank {
                                own.wide = at + width;
                            }
                        }
                        if face.down {
                            move_by(&mut run.text[0], 0.0, -size + run_gap);
                        } else {
                            move_by(&mut run.text[0], (width * size + run_gap) * wide, 0.0);
                            at += width;
                            end = at;
                            at += run_gap / size;
                        }
                    }
                }
                _ => {}
            }
        }
        self.say(run, words)
    }

    /// Puts words on the page the way they are to be shown.
    fn say(&mut self, run: &mut Run, words: Option<Words>) -> Result<(), Refused> {
        let Some(mut words) = words else {
            return Ok(());
        };
        // Drawn letters have no lines around them.
        let mode = match (&words.face.drawn, run.state.mode) {
            (Some(_), 1..=2) => 0,
            (_, mode) => mode,
        };
        let finite = words.place.0.iter().all(|v| v.is_finite() && v.abs() < 1e9);
        if !finite || words.text.trim().is_empty() {
            return Ok(());
        }
        let shape = |reader: &mut Self| {
            let black = Words {
                bold: false,
                ..words.clone()
            };
            match reader.shapes(&black).pop() {
                Some(Item::Fill(area, _)) => Some(area),
                _ => None,
            }
        };
        if mode == 3 {
            self.notes.add(tr!(
                "infinity.pdf.read.content.invisible_text_such_as_behind_a_scanned"
            ));
            return Ok(());
        }
        if mode >= 4
            && let Some(area) = shape(self)
        {
            run.cut.0.extend(area.path.0);
        }
        let (fill, line) = (matches!(mode, 0 | 2 | 4 | 6), matches!(mode, 1 | 2 | 5 | 6));
        let tone = |ink: &Ink, alpha: f64| {
            let plain = ink.pattern.is_none();
            plain.then(|| ink.space.tone(&ink.numbers, alpha))
        };
        let inner = tone(&run.state.fill, run.state.alphas[0]);
        let outer = tone(&run.state.line, run.state.alphas[1]);
        if fill && let Some(tone) = inner.filter(|_| !line || inner == outer) {
            // Letters are often thickened by a line around them.
            words.tone = tone;
            words.bold = line;
            return self.put(run, What::Words(words));
        }
        let Some(area) = shape(self) else {
            return Ok(());
        };
        if fill {
            for item in self.filled(run, area.clone(), true)? {
                self.step(run, item)?;
            }
        }
        if line {
            // The path is on the page already, and so has to be brought back for its line.
            if let Some(back) = run.state.to.back() {
                let own = area.path.placed(&back);
                for item in self.lined(run, &own, &area.path)? {
                    self.step(run, item)?;
                }
            }
        }
        Ok(())
    }

    /// Whether a letter is one of a text, and not a picture that is used like a letter.
    fn is_said(&mut self, run: &Run, face: &Rc<Face>, letter: Letter) -> Result<bool, Refused> {
        let Some(drawn) = &face.drawn else {
            return Ok(true);
        };
        let ink = &run.state.fill;
        // Other sizes do not tell how large the letters are.
        let usual = (0.0003..0.0035).contains(&drawn.matrix.scale());
        if !usual || ink.pattern.is_some() || run.state.mode > 2 || face.text(letter).is_none() {
            return Ok(false);
        }
        let tone = ink.space.tone(&ink.numbers, run.state.alphas[0]);
        let glyph = self.glyph(face, letter, tone, &run.resources, run.depth)?;
        Ok(glyph.is_none_or(|(items, plain)| plain || items.is_empty()))
    }

    /// Puts a letter that is a little drawing on the page.
    fn drawn(
        &mut self,
        run: &mut Run,
        face: &Rc<Face>,
        letter: Letter,
        own: &Matrix,
    ) -> Result<(), Refused> {
        let Some(drawn) = &face.drawn else {
            return Ok(());
        };
        if run.state.mode == 3 {
            return Ok(());
        }
        let ink = &run.state.fill;
        let tone = ink.space.tone(&ink.numbers, run.state.alphas[0]);
        match self.glyph(face, letter, tone, &run.resources, run.depth)? {
            Some((items, _)) if !items.is_empty() => {
                let to = run.state.to.after(&run.text[0]).after(own);
                self.step(run, Item::Placed(items, to.after(&drawn.matrix)))
            }
            _ => Ok(()),
        }
    }

    fn glyph(
        &mut self,
        face: &Face,
        letter: Letter,
        tone: Tone,
        resources: &Dict,
        depth: usize,
    ) -> Result<Option<Glyph>, Refused> {
        let key = (face.id, letter.code, tone.rgb, tone.alpha.to_bits());
        if let Some(glyph) = self.glyphs.get(&key) {
            return Ok(Some(glyph.clone()));
        }
        let Some(drawn) = &face.drawn else {
            return Ok(None);
        };
        let Some(stream) = drawn.letters.get(&letter.code) else {
            return Ok(None);
        };
        if depth > DEEP {
            return Ok(None);
        }
        let own = self.book.dict(&drawn.resources);
        let mut inner = Run::new(
            Matrix::SAME,
            [-1e9, -1e9, 1e9, 1e9],
            own.unwrap_or_else(|| resources.clone()),
        );
        inner.depth = depth + 1;
        let ink = Ink {
            space: Space::Rgb,
            numbers: [16, 8, 0]
                .map(|by| f64::from(tone.rgb >> by & 255) / 255.0)
                .to_vec(),
            pattern: None,
        };
        (inner.state.fill, inner.state.line) = (ink.clone(), ink);
        inner.state.alphas = [tone.alpha; 2];
        let bytes = self.book.unpacked(stream).bytes;
        self.run(&mut inner, &bytes)?;
        let plain = inner.plain;
        let items: Vec<_> = self.flat(inner.out).into_iter().map(Arc::new).collect();
        let glyph = (Arc::new(items), plain);
        self.glyphs.insert(key, glyph.clone());
        Ok(Some(glyph))
    }
}

fn grown([l, t, r, b]: [f64; 4]) -> [f64; 4] {
    [l - 0.5, t - 0.5, r + 0.5, b + 0.5]
}

/// Steps with what they keep to.
pub fn veiled(veil: &Veil, items: Vec<Item>) -> Vec<Item> {
    let around = crate::formats::scene::bounds(&items);
    let Some([l, t, r, b]) = around else {
        return items;
    };
    let v = veil.rect;
    let inside = l >= v[0] - 0.01 && t >= v[1] - 0.01 && r <= v[2] + 0.01 && b <= v[3] + 0.01;
    if inside && veil.areas.is_empty() && veil.mask.is_none() {
        return items;
    }
    let mut clip = veil.areas.clone();
    if !inside {
        clip.push(Area {
            path: Path::rect(v),
            even: false,
        });
    }
    let mask = veil.mask.as_ref();
    vec![Item::Group(Box::new(Group {
        clip,
        mask: mask.map(|(items, bright)| (Vec::clone(items), *bright)),
        ..Group::of(items)
    }))]
}

impl State {
    fn new(to: Matrix, rect: [f64; 4]) -> Self {
        Self {
            to,
            fill: Ink::plain(Space::Grey),
            line: Ink::plain(Space::Grey),
            alphas: [1.0; 2],
            mix: Mix::Normal,
            veil: Rc::new(Veil {
                rect,
                areas: Vec::new(),
                mask: None,
            }),
            pen: Pen {
                corner: Corner::Sharp,
                ..Pen::flat(1.0)
            },
            face: None,
            size: 0.0,
            gap: 0.0,
            word_gap: 0.0,
            wide: 1.0,
            lead: 0.0,
            rise: 0.0,
            mode: 0,
        }
    }

    fn dash(&mut self, dashes: &[f64], start: f64) {
        let sum: f64 = dashes.iter().sum();
        let good = sum > 0.0 && dashes.iter().all(|v| *v >= 0.0) && dashes.len() <= 64;
        self.pen.dashes = if good { dashes.to_vec() } else { Vec::new() };
        self.pen.start = start;
    }
}

impl Run {
    fn new(to: Matrix, rect: [f64; 4], resources: Dict) -> Self {
        Self {
            state: State::new(to, rect),
            stack: Vec::new(),
            path: Path::default(),
            at: [0.0; 2],
            clip: None,
            text: [Matrix::SAME; 2],
            cut: Path::default(),
            resources,
            hidden: Vec::new(),
            plain: false,
            out: Vec::new(),
            depth: 0,
            base: to,
        }
    }

    fn go(&mut self, step: Step, to: P) {
        if self.path.0.is_empty() {
            self.path.0.push(Step::Move(self.at));
        }
        self.path.0.push(step);
        self.at = to;
    }

    fn color(&mut self, fill: bool, ink: Ink) {
        if self.plain {
            return;
        }
        if fill {
            self.state.fill = ink;
        } else {
            self.state.line = ink;
        }
    }

    /// The start of the next line of a text.
    fn next(&mut self, by: P) {
        let line = self.text[1].after(&Matrix::moved(by));
        self.text = [line; 2];
    }
}
