//! From LaTeX to outlines. RaTeX says which letter of which of its fonts goes where, and the fonts
//! say what the letters look like.

use super::tags::{Tag, tagged};
use super::{Face, Highlight, Look, Style};
use crate::formats::scene::{Item, Matrix, P, Painter, Path, Sink, Step, ribbon};
use crate::object::text::{self, parts::Parts};
use ratex_font::{FontId, get_char_metrics, katex_ttf_glyph_char};
use ratex_layout::{
    FallbackGlyphMetrics, LayoutOptions, layout_with_fallback_metrics, to_display_list,
    validate_layout,
};
use ratex_parser::{ParseError, ParseNode, Parser};
use ratex_types::{DisplayItem, MathStyle, PathCommand};
use rune::{Area, Color, FillRule, Shape};
use rune_font::{FontRef, GlyphId};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

/// A formula as outlines. Everything is measured in the size of its letters, from the top left
/// corner down.
#[derive(Default)]
pub struct Set {
    pub size: [f64; 2],
    /// Filled one after the other. One without a colour has the formula's.
    pub parts: Vec<(Option<Color>, Path)>,
    /// Left, right and middle of every line.
    pub rows: Vec<[f64; 3]>,
    /// How far down the first line stands.
    pub base: f64,
    /// How far letters reach past the size.
    pub spill: f64,
    /// Every letter, sign and bar in the parts, and what it stands for in the LaTeX.
    pub marks: Vec<Mark>,
    /// The parts cut into triangles, for the sizes they were drawn at last.
    cut: Mutex<Vec<(i32, Cuts)>>,
}

/// One letter, sign or bar of a formula.
#[derive(Clone, Debug)]
pub struct Mark {
    /// The bytes of the LaTeX it comes from. Those out of a command have none of their own.
    pub at: Option<Range<usize>>,
    /// The letter it is, if it stands for a number: `x`, or `\alpha`.
    pub letter: Option<String>,
    /// Which sign it is. Bars and signs that are drawn to measure have none.
    pub sign: Option<char>,
    pub color: Option<Color>,
    /// Where it stands on its line, and how large it is there.
    pub origin: P,
    pub scale: f64,
    /// Left, top, right and bottom of its ink.
    pub rect: [f64; 4],
    /// Its part, and the steps of that which draw it.
    part: usize,
    steps: Range<usize>,
}

type Cuts = Arc<Vec<(Option<Color>, Area)>>;

/// What is wrong with some LaTeX, and with which part of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Wrong {
    pub what: String,
    pub at: Range<usize>,
}

/// All that says how a formula comes out, whatever its size and colour.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    source: String,
    macros: Vec<[String; 2]>,
    face: Face,
    style: Style,
    align: usize,
    /// In percent.
    line_gap: u64,
    lit: Vec<Highlight>,
}

type Kept = HashMap<Key, Result<Arc<Set>, Wrong>>;
/// Formulas set lately: the same ones are drawn again and again.
static KEPT: LazyLock<Mutex<Kept>> = LazyLock::new(Default::default);
const MOST: usize = 400;
/// Bytes of LaTeX that are set at most, so one from elsewhere cannot hold up the board.
const LONGEST: usize = 20_000;

/// Stands for the formula's own colour until it is known.
const OWN: ratex_types::Color = ratex_types::Color {
    r: -1.0,
    g: -1.0,
    b: -1.0,
    a: 1.0,
};
/// How wide lines are that RaTeX gives no width for, such as those through what is cancelled.
const THIN: f64 = 0.046;
/// Height and depth of a line of plain letters, and the room under it.
const LINE: [f64; 3] = [0.84, 0.36, 0.3];
/// How high over the line letters stand on a fraction's bar is.
const AXIS: f64 = 0.25;
/// Letters are cut in units as small as those the fonts are drawn in.
pub const UNITS: f64 = 1000.0;

/// Sets a formula, or says what is wrong with it.
pub fn set(source: &str, macros: &[[String; 2]], look: &Look) -> Result<Arc<Set>, Wrong> {
    lit(source, macros, look, &[])
}

/// Sets a formula with some of its letters in colours of their own.
pub fn lit(
    source: &str,
    macros: &[[String; 2]],
    look: &Look,
    highlights: &[Highlight],
) -> Result<Arc<Set>, Wrong> {
    let key = Key {
        source: source.into(),
        macros: macros.to_vec(),
        face: look.face,
        style: look.style,
        align: look.align as usize,
        line_gap: look.line_gap.max(0.0).round() as u64,
        lit: highlights.to_vec(),
    };
    let kept = || KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(done) = kept().get(&key) {
        return done.clone();
    }
    let done = key.work().map(Arc::new);
    let mut kept = kept();
    if kept.len() >= MOST {
        kept.clear();
    }
    kept.insert(key, done.clone());
    done
}

/// The LaTeX itself, for a formula that cannot be set: one from another version of Mugen, say.
pub fn unset(source: &str) -> Arc<Set> {
    let mut set = Set::default();
    let mut path = Path::default();
    let mut x = 0.0;
    for letter in source.chars().filter(|c| !c.is_control()).take(400) {
        let (letter, wide) = stand_in(letter);
        path.0
            .extend(letter.placed(&Matrix([1.0, 0.0, 0.0, -1.0, x, 0.9])).0);
        x += wide.width;
    }
    set.size = [x.max(0.5), 1.2];
    set.rows.push([0.0, x, 0.65]);
    set.parts.push((None, path));
    Arc::new(set)
}

/// The part of some LaTeX that is the formula, without the signs that only mark it as one.
pub fn bare(source: &str) -> Range<usize> {
    let trimmed = |range: Range<usize>| {
        let inside = &source[range.clone()];
        let from = range.start + inside.len() - inside.trim_start().len();
        from..from + inside.trim().len()
    };
    let all = trimmed(0..source.len());
    for (open, close) in [("$$", "$$"), (r"\[", r"\]"), (r"\(", r"\)"), ("$", "$")] {
        let Some(inside) = source[all.clone()]
            .strip_prefix(open)
            .and_then(|rest| rest.strip_suffix(close))
        else {
            continue;
        };
        // More than one formula has signs in between, and `\$` is only the sign.
        if open.starts_with('$') && (dollar(inside) || inside.ends_with('\\')) {
            continue;
        }
        let from = all.start + open.len();
        return trimmed(from..from + inside.len());
    }
    all
}

/// Whether there is a dollar sign that is not written as `\$`.
fn dollar(source: &str) -> bool {
    let mut letters = source.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '\\' => _ = letters.next(),
            '$' => return true,
            _ => {}
        }
    }
    false
}

impl Key {
    fn work(&self) -> Result<Set, Wrong> {
        if self.source.len() > LONGEST {
            return Err(self.too_much());
        }
        let gap = self.line_gap as f64 / 100.0;
        let (nodes, before) = self.parsed(gap)?;
        let (nodes, tags) = tagged(nodes, &self.source, before);
        let nodes = dressed(nodes, self.face);
        let words = self.macros.iter().map(|[_, body]| body.as_str());
        let strange = words
            .chain([self.source.as_str()])
            .flat_map(str::chars)
            .filter(|c| !c.is_ascii())
            .map(|c| (c, stand_in(c).1));
        let strange = Arc::new(strange.collect::<HashMap<_, _>>());
        let options = LayoutOptions {
            style: match self.style {
                Style::Display => MathStyle::Display,
                Style::Inline => MathStyle::Text,
            },
            color: OWN,
            ..LayoutOptions::default()
        };
        let mut lines: Vec<&[ParseNode]> = nodes
            .split(|node| matches!(node, ParseNode::Cr { .. }))
            .collect();
        while lines.len() > 1 && lines.last().is_some_and(|line| line.is_empty()) {
            lines.pop();
        }
        let mut lists = Vec::new();
        for line in lines {
            let laid = layout_with_fallback_metrics(line, &options, strange.clone());
            validate_layout(&laid).map_err(|_| self.too_much())?;
            lists.push(to_display_list(&laid));
        }
        let wide = lists.iter().map(|list| list.width).fold(0.0, f64::max);
        let mut set = Set::default();
        let [mut base, mut deep] = [0.0; 2];
        for (i, list) in lists.iter().enumerate() {
            base += if i == 0 {
                list.height
            } else {
                let [high, low, room] = LINE.map(|v| v * gap);
                f64::max(deep, low) + room + list.height.max(high)
            };
            deep = list.depth;
            if i == 0 {
                set.base = base;
            }
            let left = (wide - list.width) * [0.0, 0.5, 1.0][self.align];
            for item in &list.items {
                set.put(item, [left, base - list.height], self, &tags);
            }
            let middle = base - AXIS.min(list.height / 2.0);
            set.rows.push([left, left + list.width, middle]);
        }
        set.size = [wide, base + deep];
        let ink = set.parts.iter().filter_map(|(_, path)| path.bounds());
        if let Some([l, t, r, b]) = ink.reduce(crate::object::frame::join) {
            let [w, h] = set.size;
            set.spill = [-l, -t, r - w, b - h].into_iter().fold(0.0, f64::max);
        }
        Ok(set)
    }

    /// What it is made of, and how many bytes were put before the LaTeX to read it.
    fn parsed(&self, gap: f64) -> Result<(Vec<ParseNode>, usize), Wrong> {
        let parse = |source: &str| {
            let mut parser = Parser::new(source);
            for [name, body] in &self.macros {
                parser.gullet.set_text_macro(name, body);
            }
            if gap != 1.0 {
                let gap = gap.to_string();
                parser.gullet.set_text_macro(r"\arraystretch", &gap);
            }
            parser.parse()
        };
        let whole = parse(&self.source).map(|nodes| (nodes, 0));
        whole.or_else(|mut error| {
            // Lines that line up at `&` are often written without what goes around them.
            if error.message == "Expected 'EOF', got '&'" {
                let begin = r"\begin{aligned}";
                match parse(&format!(r"{begin}{}\end{{aligned}}", self.source)) {
                    Ok(nodes) => return Ok((nodes, begin.len())),
                    Err(other) => error = other,
                }
                if let Some(loc) = &mut error.loc {
                    (loc.start, loc.end) = (
                        loc.start.saturating_sub(begin.len()),
                        loc.end.saturating_sub(begin.len()),
                    );
                }
            }
            Err(explain(&self.source, &error))
        })
    }

    fn too_much(&self) -> Wrong {
        Wrong {
            what: tr!("object.math.set.this_is_too_much_to_set_at").into(),
            at: 0..self.source.len(),
        }
    }
}

impl Set {
    fn put(&mut self, item: &DisplayItem, [left, top]: P, key: &Key, tags: &[Tag]) {
        let bold = matches!(key.face, Face::Bold | Face::SansBold);
        let mut stands = None;
        let (color, path) = match item {
            DisplayItem::GlyphPath {
                x,
                y,
                scale,
                font,
                char_code,
                color,
            } => {
                let place = Matrix([*scale, 0.0, 0.0, -scale, left + x, top + y]);
                stands = Some(([left + x, top + y], *scale, char::from_u32(*char_code)));
                (color, glyph(font, *char_code, bold).placed(&place))
            }
            DisplayItem::Line {
                x,
                y,
                width,
                thickness,
                color,
                dashed,
            } => {
                let half = thickness * if bold { 0.8 } else { 0.5 };
                let (from, to, y) = (left + x, left + x + width, top + y);
                let step = if *dashed { 0.24 } else { width.max(1e-6) };
                let mut path = Path::default();
                for i in 0..(width / step).ceil().clamp(1.0, 2000.0) as u32 {
                    let l = from + f64::from(i) * step;
                    let r = (l + if *dashed { step / 2.0 } else { step }).min(to);
                    path.0.extend(Path::rect([l, y - half, r, y + half]).0);
                }
                (color, path)
            }
            DisplayItem::Rect {
                x,
                y,
                width,
                height,
                color,
            } => {
                let (l, t) = (left + x, top + y);
                (color, Path::rect([l, t, l + width, t + height]))
            }
            DisplayItem::Path {
                x,
                y,
                commands,
                fill,
                color,
            } => {
                let path = drawn(commands).placed(&Matrix::moved([left + x, top + y]));
                (color, if *fill { path } else { lined(&path) })
            }
        };
        let Some(rect) = path.bounds() else {
            return;
        };
        let tag = Tag::of(color, tags);
        let own = match tag {
            Some(tag) => {
                let mut all = key.lit.iter();
                let light = all.find(|one| Some(&one.letter) == tag.letter.as_ref());
                light.map(|one| Color::srgb(one.color)).or(tag.own)
            }
            None => (color.r >= 0.0).then(|| shown(color)),
        };
        // What overlaps in one part has to run the same way around, or it leaves a hole.
        let round = turns(&path) >= 0.0;
        let long = path.0.len();
        match self.parts.last_mut() {
            Some((color, last))
                if *color == own && last.0.len() < 4000 && (turns(last) >= 0.0) == round =>
            {
                last.0.extend(path.0);
            }
            _ => self.parts.push((own, path)),
        }
        let part = self.parts.len() - 1;
        let end = self.parts[part].1.0.len();
        let (origin, scale, sign) = stands.unwrap_or(([rect[0], rect[1]], 1.0, None));
        self.marks.push(Mark {
            at: tag.and_then(|tag| tag.at.clone()),
            letter: tag.and_then(|tag| tag.letter.clone()),
            sign,
            color: own,
            origin,
            scale,
            rect,
            part,
            steps: end - long..end,
        });
    }

    /// The outline of one of its marks.
    pub fn outline(&self, mark: &Mark) -> Path {
        Path(self.parts[mark.part].1.0[mark.steps.clone()].to_vec())
    }

    /// The parts in triangles, fine enough for letters `tall` pixels high.
    fn cuts(&self, tall: f64) -> Cuts {
        let level = tall.clamp(4.0, 1e6).log2().ceil() as i32;
        let mut all = self.cut.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, cuts)) = all.iter().find(|(l, _)| *l == level) {
            return cuts.clone();
        }
        let parts = self.parts.iter();
        let cuts = Arc::new(
            parts
                .map(|(color, path)| (*color, cut(path, tall)))
                .collect(),
        );
        if all.len() >= 3 {
            all.remove(0);
        }
        all.push((level, Arc::clone(&cuts)));
        cuts
    }

    /// Adds the formula to `shape`. `place` takes it from the size of its letters to pixels.
    pub fn paint(&self, shape: Shape, place: &Matrix, ink: Color) -> Shape {
        let to = place.after(&Matrix::scaled([1.0 / UNITS; 2]));
        let to = to.0.map(|v| v as f32);
        let cuts = self.cuts(place.scale());
        cuts.iter().fold(shape, |shape, (own, area)| {
            shape.fill_area(&area.transformed(to), own.unwrap_or(ink))
        })
    }
}

/// An outline in triangles, fine enough for letters `tall` pixels high. It is `UNITS` as large.
pub fn cut(path: &Path, tall: f64) -> Area {
    let level = tall.clamp(4.0, 1e6).log2().ceil() as i32;
    let slack = 0.12 * UNITS / 2f64.powi(level);
    let path = path.map(|p| p.map(|v| v * UNITS));
    let runs = path.flat(slack).into_iter();
    let whole = runs.fold(rune::Path::new(), |whole, (run, _)| {
        let run: Vec<[f32; 2]> = run.iter().map(|p| p.map(|v| v as f32)).collect();
        whole.polygon(run)
    });
    Area::new(&whole, FillRule::NonZero)
}

pub fn shown(color: &ratex_types::Color) -> Color {
    let [r, g, b] = [color.r, color.g, color.b].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u32);
    Color::srgb(r << 16 | g << 8 | b).alpha(color.a)
}

/// How far a path goes around clockwise, or below zero the other way.
fn turns(path: &Path) -> f64 {
    let runs = path.flat(0.02);
    let around = |(run, _): &(Vec<P>, bool)| -> f64 {
        let next = run.iter().cycle().skip(1);
        run.iter()
            .zip(next)
            .map(|(a, b)| a[0] * b[1] - b[0] * a[1])
            .sum()
    };
    runs.iter().map(around).sum()
}

fn drawn(commands: &[PathCommand]) -> Path {
    let mut path = Path::default();
    let mut at = [0.0; 2];
    for command in commands {
        match *command {
            PathCommand::MoveTo { x, y } => {
                at = [x, y];
                path.0.push(Step::Move(at));
            }
            PathCommand::LineTo { x, y } => {
                at = [x, y];
                path.0.push(Step::Line(at));
            }
            PathCommand::CubicTo {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => {
                at = [x, y];
                path.0.push(Step::Curve([x1, y1], [x2, y2], at));
            }
            PathCommand::QuadTo { x1, y1, x, y } => {
                let near = |p: P| [0, 1].map(|i| p[i] + ([x1, y1][i] - p[i]) * 2.0 / 3.0);
                path.0.push(Step::Curve(near(at), near([x, y]), [x, y]));
                at = [x, y];
            }
            PathCommand::Close => path.0.push(Step::Close),
        }
    }
    path
}

/// The outline of a thin line along a path.
fn lined(path: &Path) -> Path {
    let mut out = Path::default();
    for (mut run, closed) in path.flat(0.002) {
        if closed && let Some(first) = run.first().copied() {
            run.push(first);
        }
        let run: Vec<[f64; 3]> = run.iter().map(|[x, y]| [*x, *y, THIN / 2.0]).collect();
        ribbon(&run, &mut out);
    }
    out
}

/// A letter upwards from the line it stands on.
fn glyph(font: &str, code: u32, bold: bool) -> Path {
    let Some(id) = FontId::parse(font) else {
        return Path::default();
    };
    // Signs are only in the bold fonts as they are, not under another letter.
    let heavy = match id {
        FontId::MainRegular => Some(FontId::MainBold),
        FontId::MathItalic => Some(FontId::MathBoldItalic),
        FontId::SansSerifRegular => Some(FontId::SansSerifBold),
        _ => None,
    };
    if let Some(heavy) = heavy.filter(|_| bold)
        && let Some(path) = outline(heavy, code)
    {
        let wide = |font| get_char_metrics(font, code).map_or(0.0, |m| m.width);
        let by = (wide(id) - wide(heavy)) / 2.0;
        return path.map(|[x, y]| [x + by, y]);
    }
    outline(id, code).unwrap_or_else(|| {
        let letter = char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER);
        stand_in(letter).0
    })
}

fn outline(font: FontId, code: u32) -> Option<Path> {
    let file = ratex_katex_fonts::ttf_bytes(&format!("KaTeX_{font}.ttf"))?;
    let face = FontRef::from_index(&file, 0).ok()?;
    let letter = katex_ttf_glyph_char(font, code);
    let glyph = face.cmap().ok()?.map(letter)?;
    if glyph == GlyphId::NOTDEF {
        return None;
    }
    let mut sink = Sink::default();
    face.outline_glyph(glyph, &[], &mut Default::default(), &mut sink)
        .ok()?;
    Some(sink.path.map(|p| p.map(|v| v / UNITS)))
}

/// A letter no maths font has, from the computer's own fonts, and the room it takes.
// shortcut: these are set one by one and in one colour, so joined scripts come apart and emoji stay
// empty. Lay out whole words once formulas hold sentences.
fn stand_in(letter: char) -> (Path, FallbackGlyphMetrics) {
    thread_local! {
        static PAINTER: RefCell<Painter> = RefCell::new(Painter::new());
    }
    let look = text::Look {
        font: "Cambria".into(),
        size: 100.0,
        ..text::Look::default()
    };
    let words = letter.to_string();
    let items = PAINTER.with_borrow_mut(|painter| {
        let room = [1e4; 2];
        let none = Parts::default();
        painter.words(&look, &words, &none, room, &Matrix::SAME, Color::BLACK)
    });
    let mut path = Path::default();
    let mut wide = 0.0;
    for item in items {
        let Item::Letters(run) = item else { continue };
        for glyph in &run.glyphs {
            let letter = run.font.outline(glyph.id);
            path.0.extend(letter.map(|[x, y]| [x + wide, y]).0);
            wide += run.font.advance(glyph.id);
        }
    }
    let [_, low, _, high] = path.bounds().unwrap_or_default();
    let room = FallbackGlyphMetrics {
        width: wide,
        height: high.max(0.0),
        depth: (-low).max(0.0),
    };
    (path, room)
}

/// The formula in another font. What its LaTeX gives a font of its own keeps that.
fn dressed(nodes: Vec<ParseNode>, face: Face) -> Vec<ParseNode> {
    if face == Face::Classic {
        return nodes;
    }
    let Ok(mut tree) = serde_json::to_value(&nodes) else {
        return nodes;
    };
    dress(&mut tree, face);
    serde_json::from_value(tree).unwrap_or(nodes)
}

fn dress(node: &mut Value, face: Face) {
    let parts = match node {
        Value::Array(all) => {
            all.iter_mut().for_each(|one| dress(one, face));
            return;
        }
        Value::Object(parts) => parts,
        _ => return,
    };
    let says = |parts: &serde_json::Map<String, Value>, key: &str| {
        parts
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let kind = says(parts, "type");
    match kind.as_str() {
        "font" | "verb" => {}
        "text" => {
            let font = match face {
                Face::Classic | Face::Upright => return,
                Face::Bold => r"\textbf",
                Face::Sans | Face::SansBold => r"\textsf",
                Face::Typewriter => r"\texttt",
            };
            if matches!(says(parts, "font").as_str(), "" | r"\text") {
                parts.insert("font".into(), font.into());
            }
        }
        "mathord" | "textord" if says(parts, "mode") == "math" => {
            let text = says(parts, "text");
            *node = lettered(node.take(), &text, face);
        }
        // Names such as `\sin` are upright anyway.
        "op" | "operatorname" if face == Face::Upright => {}
        "op" if parts.get("symbol") == Some(&Value::Bool(false)) && parts.contains_key("name") => {
            let name = says(parts, "name");
            let limits = parts.get("limits").cloned().unwrap_or(Value::Bool(false));
            let inside = parts.get("parentIsSupSub").cloned();
            *node = json!({
                "type": "operatorname",
                "mode": "math",
                "body": name.trim_start_matches('\\').chars().map(|c| named(c, face)).collect::<Vec<_>>(),
                "alwaysHandleSupSub": limits,
                "limits": false,
                "parentIsSupSub": inside.unwrap_or(Value::Bool(false)),
            });
        }
        "operatorname" => {
            for one in parts
                .get_mut("body")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                let text = one.get("text").and_then(Value::as_str).unwrap_or_default();
                match text.chars().next().filter(|c| c.is_ascii_alphanumeric()) {
                    Some(letter) if text.len() == 1 => *one = named(letter, face),
                    _ => dress(one, face),
                }
            }
        }
        _ => parts.values_mut().for_each(|part| dress(part, face)),
    }
}

/// One upright letter of a name.
fn named(letter: char, face: Face) -> Value {
    let text = letter.to_string();
    let node = json!({ "type": "textord", "mode": "math", "text": text });
    let node = match face {
        Face::Bold => json!({ "type": "font", "mode": "math", "font": "mathbf", "body": node }),
        _ => lettered(node, &text, face),
    };
    // Bare letters of a name are always in the classic font.
    json!({ "type": "ordgroup", "mode": "math", "body": [node] })
}

/// A letter or sign in another font, as far as that has it.
fn lettered(mut node: Value, text: &str, face: Face) -> Value {
    let mut letters = text.chars();
    let plain = letters
        .next()
        .filter(|c| c.is_ascii_alphanumeric() && letters.next().is_none());
    let capital = text
        .strip_prefix('\\')
        .is_some_and(|name| name.starts_with(|c: char| c.is_ascii_uppercase()));
    let font = match face {
        Face::Classic => return node,
        Face::Upright => "mathrm",
        Face::Sans => "mathsf",
        Face::Typewriter => "mathtt",
        Face::SansBold if plain.is_some() => {
            // There is no command for this font, but its letters have numbers of their own.
            let letter = plain.map(u32::from).unwrap_or_default();
            let heavy = match letter {
                0x61.. => 0x1D5EE + letter - 0x61,
                0x41.. => 0x1D5D4 + letter - 0x41,
                _ => 0x1D7EC + letter - 0x30,
            };
            let heavy = char::from_u32(heavy).unwrap_or('?');
            node["text"] = heavy.to_string().into();
            return node;
        }
        Face::Bold if plain.is_some_and(|c| c.is_ascii_digit()) => "mathbf",
        Face::Bold | Face::SansBold if capital => "mathbf",
        Face::Bold | Face::SansBold => "boldsymbol",
    };
    json!({ "type": "font", "mode": "math", "font": font, "body": node })
}

/// A parser's complaint in plain words, and the place it is about.
fn explain(source: &str, error: &ParseError) -> Wrong {
    let said = error.message.as_str();
    let end = source.len();
    let place = error
        .loc
        .as_ref()
        .map(|loc| loc.start..loc.end)
        .filter(|at| source.get(at.clone()).is_some());
    // The parser counts in the text of a command where that is wrong, so the word has to be there.
    let find = |word: &str| {
        let there = place
            .clone()
            .filter(|at| !at.is_empty() && source[at.clone()].starts_with(word));
        there.unwrap_or_else(|| match source.rfind(word) {
            Some(at) if !word.is_empty() => at..at + word.len(),
            _ => 0..end,
        })
    };
    let open = |open: &str, close: &str| {
        let at = dangling(source, open, close);
        at.map_or(end..end, |at| at..at + open.len())
    };
    let quoted = |n: usize| said.split('\'').nth(2 * n + 1).unwrap_or_default();
    let wrong = |what: String, at: Range<usize>| Wrong { what, at };
    let got = || {
        said.rsplit_once("got '")
            .map(|(_, rest)| rest.trim_end_matches('\''))
    };

    if let Some(name) = said.strip_prefix("Undefined control sequence: ") {
        return wrong(
            tr!("object.math.set.there_is_no_command_name", name = name),
            find(name),
        );
    }
    if let Some(name) = said.strip_prefix("No such environment: ") {
        let at = find(name);
        return wrong(
            tr!(
                "object.math.set.there_is_no_environment_called_name",
                name = name
            ),
            at,
        );
    }
    if said.starts_with("Double superscript") {
        let what = tr!("object.math.set.two_exponents_on_one_letter_braces_say");
        return wrong(what.into(), find("^"));
    }
    if said.starts_with("Double subscript") {
        let what = tr!("object.math.set.two_indices_on_one_letter_braces_say");
        return wrong(what.into(), find("_"));
    }
    if said.starts_with("Mismatch:") {
        let names: Vec<&str> = said.split(['{', '}']).skip(1).step_by(2).collect();
        let [begin, close] = names[..] else {
            return wrong(format!("{said}."), 0..end);
        };
        let what = format!("\\begin{{{begin}}} is closed by \\end{{{close}}}.");
        return wrong(what, find(&format!("\\end{{{close}}}")));
    }
    if said.starts_with("Expected & or") {
        return match got() {
            Some("EOF") => wrong(
                tr!("object.math.set.this_begin_has_no_end").into(),
                open("\\begin", "\\end"),
            ),
            word => {
                let word = word.unwrap_or_default();
                wrong(
                    tr!("object.math.set.word_does_not_belong_here", word = word),
                    find(word),
                )
            }
        };
    }
    if said.starts_with("Unexpected end of input in a macro argument") {
        return wrong(
            tr!("object.math.set.this_is_never_closed").into(),
            open("{", "}"),
        );
    }
    if said.starts_with("Too many expansions") || said.contains("limit exceeded") {
        let what = tr!("object.math.set.this_never_comes_to_an_end_a");
        return wrong(what.into(), 0..end);
    }
    if said.starts_with("Expected '") {
        let (want, got) = (quoted(0), got().unwrap_or_default());
        return match (want, got) {
            ("}", "EOF") => wrong(
                tr!("object.math.set.this_is_never_closed").into(),
                open("{", "}"),
            ),
            ("\\right", "EOF") => wrong(
                tr!("object.math.set.this_left_has_no_right").into(),
                open("\\left", "\\right"),
            ),
            (_, "EOF") => wrong(
                tr!("object.math.set.it_ends_where_want_should_be", want = want),
                end..end,
            ),
            ("EOF", "}") => wrong(tr!("object.math.set.this_closes_nothing").into(), find("}")),
            ("EOF", "\\right") => wrong(
                tr!("object.math.set.this_right_has_no_left").into(),
                find(got),
            ),
            ("EOF", "\\end") => wrong(
                tr!("object.math.set.this_end_has_no_begin").into(),
                find(got),
            ),
            ("EOF", "&") => wrong(
                tr!("object.math.set.only_works_in_an_environment_such_as").into(),
                find("&"),
            ),
            ("EOF", _) => wrong(
                tr!("object.math.set.got_does_not_belong_here", got = got),
                find(got),
            ),
            _ => wrong(
                tr!(
                    "object.math.set.got_stands_where_want_should_be",
                    got = got,
                    want = want
                ),
                find(got),
            ),
        };
    }
    if said.starts_with("Extra }") {
        return wrong(tr!("object.math.set.this_closes_nothing").into(), find("}"));
    }
    if said.starts_with("Expected group after") || said.starts_with("Expected group as") {
        let word = said.rsplit('\'').nth(1).unwrap_or_default();
        return wrong(
            tr!(
                "object.math.set.something_is_missing_after_word",
                word = word
            ),
            find(word),
        );
    }
    if said.starts_with("Got function") {
        let word = quoted(0);
        let what = tr!(
            "object.math.set.word_needs_something_in_braces_after_it",
            word = word
        );
        return wrong(what, find(word));
    }
    if said.starts_with("Can't use function '$'") {
        let what = tr!("object.math.set.a_only_goes_around_a_whole_formula");
        return wrong(what.into(), find("$"));
    }
    if said.starts_with("Can't use function") {
        let word = quoted(0);
        return wrong(
            tr!("object.math.set.word_does_not_work_here", word = word),
            find(word),
        );
    }
    for (start, noun) in [
        ("Invalid color", "colour"),
        ("Invalid size", "length"),
        ("Invalid unit", "unit"),
        ("Invalid delimiter", "bracket"),
    ] {
        if said.starts_with(start) {
            let word = quoted(0);
            return wrong(
                tr!("object.math.set.word_is_no_noun", word = word, noun = noun),
                find(word),
            );
        }
    }
    let what = said.trim_end_matches('.');
    wrong(format!("{what}."), place.unwrap_or(0..end))
}

/// The last `open` that no `close` belongs to.
fn dangling(source: &str, open: &str, close: &str) -> Option<usize> {
    let mut waiting = Vec::new();
    let mut at = 0;
    while let Some(letter) = source[at..].chars().next() {
        let starts = |word: &str| {
            let rest = source[at..].strip_prefix(word);
            // `\left` is not the beginning of `\leftarrow`.
            rest.is_some_and(|rest| {
                !word.ends_with(char::is_alphabetic) || !rest.starts_with(char::is_alphabetic)
            })
        };
        if starts(open) {
            waiting.push(at);
        } else if starts(close) {
            waiting.pop();
        }
        at += letter.len_utf8();
        if letter == '\\' {
            at += source[at..].chars().next().map_or(0, char::len_utf8);
        }
    }
    waiting.pop()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrong(source: &str) -> (String, String) {
        let wrong = set(source, &[], &Look::default()).err().expect(source);
        (wrong.what, source[wrong.at].to_owned())
    }

    #[test]
    fn pasted_latex_loses_the_signs_around_it() {
        for (source, inside) in [
            ("x+1", "x+1"),
            ("  $x+1$ \n", "x+1"),
            ("$$ x+1 $$", "x+1"),
            (r"\(x+1\)", "x+1"),
            ("\\[\n x+1\n\\]", "x+1"),
            (r"$5\$$", r"5\$"),
            // Two formulas, a price, and signs that belong to something else.
            ("$a$ and $b$", "$a$ and $b$"),
            (r"\$5", r"\$5"),
            ("$", "$"),
            ("$$", ""),
            (r"\left(x\right)", r"\left(x\right)"),
        ] {
            assert_eq!(&source[bare(source)], inside, "{source}");
        }
    }

    #[test]
    fn mistakes_are_told_with_their_place() {
        for (source, what, at) in [
            (r"1 + \foo x", "There is no command \\foo.", r"\foo"),
            (r"\frac{a}{b", "This { is never closed.", "{"),
            ("a}", "This } closes nothing.", "}"),
            (r"\left( x", "This \\left has no \\right.", r"\left"),
            (
                r"\leftarrow \left( x",
                "This \\left has no \\right.",
                r"\left",
            ),
            (r"\begin{matrix}a", "This \\begin has no \\end.", r"\begin"),
            (
                r"\begin{nope}a\end{nope}",
                "There is no environment called nope.",
                "nope",
            ),
            (
                "é + $",
                "A $ only goes around a whole formula. The sign itself is \\$.",
                "$",
            ),
        ] {
            assert_eq!(wrong(source), (what.into(), at.into()), "{source}");
        }
        let (what, at) = wrong("x^2^3");
        assert!(
            what.starts_with("Two exponents") && at == "^",
            "{what} {at}"
        );
    }

    #[test]
    fn all_kinds_of_formulas_can_be_set() {
        let macros = [[r"\half".to_owned(), r"\frac{1}{2}".to_owned()]];
        for source in [
            r"\frac{a}{b}+\sqrt[3]{x}",
            r"x_1^2 \sum_{n=1}^{\infty}\int_0^1 \oiint",
            r"\begin{pmatrix}1&2\\3&4\end{pmatrix}",
            r"a &= b \\ &= c",
            r"\hat x\,\vec{v}\,\overline{AB}\,\cancel{y}",
            r"\alpha\beta\Gamma\Omega",
            r"\text{тест} + é",
            r"\color{red}{x}+\half",
            r"\lim_{x\to 0}\sin x + \operatorname{rank}(A)",
        ] {
            for &face in Face::ALL {
                let look = Look {
                    face,
                    ..Look::default()
                };
                let set = set(source, &macros, &look);
                let set = set.unwrap_or_else(|wrong| panic!("{source}: {wrong:?}"));
                assert!(!set.parts.is_empty() && set.size[0] > 0.3, "{source}");
            }
        }
    }

    #[test]
    fn letters_know_where_they_come_from_and_stay_where_they_were() {
        let half = [[r"\half".to_owned(), r"\frac{1}{x}".to_owned()]];
        for source in [
            r"\frac{a}{b}+\sqrt[3]{x}=-x_1^2\cdot f'",
            r"\left(\frac{x}{2}\right)^{2}-\mathbf{x}\mathrm{d}y",
            r"a &= b \\ &= {\color{red}c}\,\hat x \le \alpha",
            r"\sum_{n=1}^{\infty}n+\half+\sin x+\begin{pmatrix}1&2\\3&4\end{pmatrix}",
        ] {
            let look = Look::default();
            let key = Key {
                source: source.into(),
                macros: half.to_vec(),
                face: look.face,
                style: look.style,
                align: look.align as usize,
                line_gap: 100,
                lit: Vec::new(),
            };
            // As RaTeX sets it when nothing is tagged.
            let (nodes, before) = key.parsed(1.0).unwrap();
            let nodes = dressed(nodes, look.face);
            let options = LayoutOptions {
                color: OWN,
                ..LayoutOptions::default()
            };
            let mut plain = Set::default();
            let lines: Vec<&[ParseNode]> =
                nodes.split(|n| matches!(n, ParseNode::Cr { .. })).collect();
            let set = set(source, &half, &look).unwrap();
            if let [line] = lines[..] {
                let laid = layout_with_fallback_metrics(line, &options, Arc::default());
                for item in &to_display_list(&laid).items {
                    plain.put(item, [0.0; 2], &key, &[]);
                }
                assert_eq!(plain.marks.len(), set.marks.len(), "{source}");
                for (a, b) in plain.marks.iter().zip(&set.marks) {
                    let near = (0..4).all(|i| (a.rect[i] - b.rect[i]).abs() < 1e-6);
                    assert!(near, "{source}: {a:?} {b:?}");
                }
            }
            assert!(before == 0 || source.contains('&'));
            for mark in &set.marks {
                if let (Some(letter), Some(at)) = (&mark.letter, &mark.at) {
                    assert_eq!(&source[at.clone()], letter, "{source}");
                }
            }
            assert!(set.marks.iter().any(|mark| mark.letter.is_some()));
        }
    }

    #[test]
    fn a_highlight_colors_its_letter_everywhere_and_nothing_else() {
        let source = r"x^2+\frac{y}{x}=\text{x}";
        let one = |letter: &str, color| Highlight {
            letter: letter.into(),
            color,
        };
        let all = [one("x", 0xe03131), one("y", 0x1971c2)];
        let set = lit(source, &[], &Look::default(), &all).unwrap();
        let of = |color| {
            let own = |mark: &&Mark| mark.color == Some(Color::srgb(color));
            set.marks.iter().filter(own).count()
        };
        assert_eq!((of(0xe03131), of(0x1971c2)), (2, 1));
        let plain = super::set(source, &[], &Look::default()).unwrap();
        assert!(plain.parts.iter().all(|(color, _)| color.is_none()));
        assert_eq!(plain.size, set.size);
    }

    #[test]
    fn lines_keep_to_their_side_and_their_distance() {
        let set = |align, line_gap| {
            let look = Look {
                align,
                line_gap,
                ..Look::default()
            };
            set(r"a+b+c+d \\ x \\", &[], &look).unwrap()
        };
        use crate::object::AlignX::{Left, Right};
        let left = set(Left, 100.0);
        assert_eq!(left.rows.len(), 2, "nothing comes after the last sign");
        assert_eq!(left.rows[1][0], 0.0);
        assert_eq!(set(Right, 100.0).rows[1][1], left.size[0]);
        assert!(set(Left, 200.0).size[1] > left.size[1] + 1.0);
    }
}
