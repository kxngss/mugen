//! What a page draws, as objects of a board: words as text, pictures as pictures, simple shapes
//! as shapes, and all else together as artwork.

use super::content::{Mark, Reader, Veil, What, Words, boxed, joined, veiled};
use super::script;
use crate::formats::scene::{
    Corner, End, Item, Matrix, Mix, P, Paint, Path, Pen, Step, Tone, bounds,
};
use crate::formats::{Refused, object_builders, pdf};
use crate::object::blend::Blend;
use crate::object::frame::Frame;
use crate::object::image::art::MOST_TIME;
use crate::object::image::{ImageBody, Look as ImageLook};
use crate::object::shape::{Cap, Dash, Fill, Join, Look as ShapeLook, ShapeBody, entry};
use crate::object::text::{
    Look as TextLook, Sizing, TextBody,
    parts::{Parts, Style},
};
use crate::object::{AlignX, Body, Object};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

/// Pixels of a page in a point of the file.
pub const SCALE: f64 = 96.0 / 72.0;
/// With more lines and fills than this on a page they are parts of a drawing, not shapes.
const FEW: usize = 250;
/// With more pictures than this they are the pieces of one.
const FEW_PICTURES: usize = 60;
/// How far down something may go to join what it belongs to.
const BACK: usize = 256;
const CELLS: f64 = 128.0;

/// Which cells of a page something covers.
#[derive(Clone)]
struct Cover([u128; CELLS as usize]);

impl Cover {
    fn of([l, t, r, b]: [f64; 4], size: [f64; 2]) -> Self {
        let mut cover = Self([0; CELLS as usize]);
        let cell = |v: f64, long: f64| (v / long * CELLS).clamp(0.0, CELLS - 1.0) as u32;
        let (l, r) = (cell(l, size[0]), cell(r, size[0]));
        let row = (u128::MAX >> (127 - (r - l))) << l;
        for y in cell(t, size[1])..=cell(b, size[1]) {
            cover.0[y as usize] = row;
        }
        cover
    }

    fn meets(&self, other: &Self) -> bool {
        self.0.iter().zip(&other.0).any(|(a, b)| a & b != 0)
    }

    fn add(&mut self, other: &Self) {
        self.0.iter_mut().zip(&other.0).for_each(|(a, b)| *a |= b);
    }
}

struct Line {
    parts: Vec<Words>,
    /// Up along the line, and across it, from the start of its words.
    start: P,
    angle: f64,
    /// The height of its letters in points.
    size: f64,
    /// How far it goes, in points.
    long: f64,
    /// Lines under or through it: from where to where, and whether through.
    rules: Vec<([f64; 2], bool)>,
}

/// A thin line that may belong to words.
struct Rule {
    ends: [P; 2],
    tone: Tone,
}

enum Kind {
    Art(Mix, Vec<(Rc<Veil>, Item)>),
    Text(Vec<Line>),
    Ready(Box<Object>, Option<Path>),
}

struct Layer {
    kind: Kind,
    cover: Cover,
    rule: Option<Rule>,
}

pub struct Arranged {
    pub fill: Option<u32>,
    pub objects: Vec<Arc<Object>>,
}

fn blend(mix: Mix) -> Option<Blend> {
    match mix {
        Mix::Normal => Some(Blend::Normal),
        Mix::Multiply | Mix::Burn => Some(Blend::Multiply),
        Mix::Darken => Some(Blend::Darken),
        Mix::HardLight => Some(Blend::HardLight),
        Mix::Screen | Mix::Dodge => Some(Blend::Screen),
        Mix::Lighten => Some(Blend::Lighten),
        Mix::Add => Some(Blend::Add),
        _ => None,
    }
}

/// The turn of a place that neither leans nor stretches, and the lengths of its sides.
fn upright(place: &Matrix) -> Option<(f64, [f64; 2], bool)> {
    let [a, b, c, d, ..] = place.0;
    let (x, y) = (a.hypot(b), c.hypot(d));
    let square = (a * c + b * d).abs() <= 0.02 * x * y;
    (square && x > 1e-6 && y > 1e-6).then(|| (b.atan2(a), [x, y], place.area() < 0.0))
}

pub fn arrange(reader: &mut Reader, marks: Vec<Mark>, size: [f64; 2]) -> Result<Arranged, Refused> {
    let mut fill = None;
    let mut marks = marks;
    // The first thing on many pages is their colour.
    while let Some(Mark {
        what: What::Step(Item::Fill(area, Paint::Plain(tone))),
        veil,
        mix: Mix::Normal,
    }) = marks.first()
        && tone.alpha >= 1.0
        && veil.areas.is_empty()
        && veil.mask.is_none()
        && let Some([l, t, r, b]) = boxed(&area.path).and_then(|b| joined(b, veil.rect))
        && l <= 1.0
        && t <= 1.0
        && r >= size[0] - 1.0
        && b >= size[1] - 1.0
    {
        fill = Some(tone.rgb);
        marks.remove(0);
    }
    let photo = |mark: &&Mark| matches!(&mark.what, What::Step(item) if shown(item).is_some());
    let few_pictures = marks.iter().filter(photo).count() <= FEW_PICTURES;
    let drawn = |mark: &&Mark| matches!(&mark.what, What::Step(item) if shown(item).is_none());
    let few = marks.iter().filter(drawn).count() <= FEW;
    let mut layers: Vec<Layer> = Vec::new();
    for mark in marks {
        let around = match &mark.what {
            What::Step(item) => item.bounds(),
            What::Words(words) => {
                let [l, t] = [-0.05, -0.25];
                Path::rect([l, t, words.wide + 0.05, 0.95])
                    .placed(&words.place)
                    .bounds()
            }
            What::Ink(points, width, _) => {
                let by = width / 2.0;
                let around = crate::object::frame::around(points.iter().copied());
                around.map(|[l, t, r, b]| [l - by, t - by, r + by, b + by])
            }
        };
        let Some(around) = around else { continue };
        let Some(seen) = joined(widened(around), mark.veil.rect) else {
            continue;
        };
        let cover = Cover::of(seen, size);
        let free = mark.veil.areas.is_empty() && mark.veil.mask.is_none();
        let whole = seen == widened(around);
        let ready = match &mark.what {
            What::Words(words) => {
                // Part of a letter may be cut off without it being meant.
                let most = Path::rect([0.1, 0.0, (words.wide - 0.1).max(0.1), 0.5])
                    .placed(&words.place)
                    .bounds();
                let v = mark.veil.rect;
                let seen = most
                    .is_some_and(|[l, t, r, b]| l >= v[0] && t >= v[1] && r <= v[2] && b <= v[3]);
                match line(words).filter(|_| free && seen && mark.mix == Mix::Normal) {
                    Some(line) => {
                        write(&mut layers, line, cover);
                        continue;
                    }
                    None => {
                        reader.notes.add(tr!(
                            "infinity.pdf.read.arrange.text_whose_letters_cannot_be_recovered_or"
                        ));
                        None
                    }
                }
            }
            What::Ink(points, width, tone) if free && whole => ink(points, *width, *tone, size),
            What::Step(item) if free => match shown(item) {
                Some(_) if few_pictures => picture(item, mark.veil.rect, whole),
                None if few && whole => {
                    if let Some(Layer {
                        kind: Kind::Ready(object, Some(path)),
                        ..
                    }) = layers.last_mut()
                        && mark.mix == Mix::Normal
                        && outlined(object, path, item)
                    {
                        continue;
                    }
                    match freehand(item) {
                        Some((points, width, tone)) => ink(&points, width, tone, size),
                        None => shape(item),
                    }
                }
                _ => None,
            },
            _ => None,
        };
        if let Some(mut object) = ready
            && let Some(blend) = blend(mark.mix)
        {
            set_blend(&mut object, blend);
            let path = match &mark.what {
                What::Step(Item::Fill(area, _)) => Some(area.path.clone()),
                _ => None,
            };
            layers.push(Layer {
                rule: rule(&object),
                kind: Kind::Ready(Box::new(object), path),
                cover,
            });
            continue;
        }
        let items = match mark.what {
            What::Step(item) => vec![item],
            What::Words(words) => reader.shapes(&words),
            What::Ink(points, width, tone) => vec![Item::Line(
                Path::poly(points, false),
                Pen::round(width),
                Paint::Plain(tone),
            )],
        };
        let own = items.into_iter().map(|item| (mark.veil.clone(), item));
        let same = |layer: &Layer| matches!(&layer.kind, Kind::Art(mix, _) if *mix == mark.mix);
        match below(&layers, &cover, false, same) {
            Some(i) => {
                if let Kind::Art(_, all) = &mut layers[i].kind {
                    all.extend(own);
                }
                layers[i].cover.add(&cover);
            }
            None => layers.push(Layer {
                kind: Kind::Art(mark.mix, own.collect()),
                cover,
                rule: None,
            }),
        }
    }
    let layers = ruled(paragraphs(layers));
    let mut objects = Vec::new();
    for layer in layers {
        let object = match layer.kind {
            Kind::Ready(object, _) => Some(*object),
            Kind::Text(lines) => Some(written(reader, &lines)),
            Kind::Art(mix, items) => artwork(reader, mix, items)?,
        };
        objects.extend(object.map(|mut object| {
            on_board(&mut object, size);
            Arc::new(object)
        }));
    }
    Ok(Arranged { fill, objects })
}

fn widened([l, t, r, b]: [f64; 4]) -> [f64; 4] {
    [l - 1e-3, t - 1e-3, r + 1e-3, b + 1e-3]
}

/// The highest layer that something can go into without going under what it lies on. For words
/// thin lines are no hindrance.
fn below(
    layers: &[Layer],
    cover: &Cover,
    words: bool,
    fits: impl Fn(&Layer) -> bool,
) -> Option<usize> {
    for (i, layer) in layers.iter().enumerate().rev().take(BACK) {
        if fits(layer) {
            return Some(i);
        }
        if layer.cover.meets(cover) && !(words && layer.rule.is_some()) {
            return None;
        }
    }
    None
}

/// From points of the file, with the corner of the page as their start, to the board.
fn on_board(object: &mut Object, size: [f64; 2]) {
    let frame = &mut object.frame;
    if let Body::Ink { .. } = object.body {
        return;
    }
    frame.center = [0, 1].map(|i| (frame.center[i] - size[i] / 2.0) * SCALE);
    frame.size = frame.size.map(|v| v * SCALE);
}

fn set_blend(object: &mut Object, blend: Blend) {
    match &mut object.body {
        Body::Image(body) => body.look.blend = blend,
        Body::Shape(body) => body.look.blend = blend,
        Body::Text(body) => body.look.blend = blend,
        _ => {}
    }
}

fn line(words: &Words) -> Option<Line> {
    if words.text.contains('\0') || words.face.down {
        return None;
    }
    // Upwards is the usual way for letters, so theirs is a mirrored place.
    let (angle, [x, y], up) = upright(&words.place)?;
    (up && (0.6..1.6).contains(&(x / y))).then(|| Line {
        start: words.place.at([0.0, 0.0]),
        angle,
        size: y,
        long: words.wide * x,
        parts: vec![words.clone()],
        rules: Vec::new(),
    })
}

impl Line {
    /// Where a point lies as seen from the start of the line: along it and below it.
    fn from_start(&self, p: P) -> P {
        let (sin, cos) = self.angle.sin_cos();
        let by = [p[0] - self.start[0], p[1] - self.start[1]];
        [by[0] * cos + by[1] * sin, by[1] * cos - by[0] * sin]
    }

    /// The words that say which font it has. Those in other scripts often come from another font,
    /// as they do on the board.
    fn main(&self) -> Option<&Words> {
        let foreign = |c: char| c >= '\u{590}' && !('\u{1E00}'..'\u{2C00}').contains(&c);
        let own = |w: &&Words| !w.text.contains(foreign);
        self.parts.iter().find(own)
    }

    fn like(&self, other: &Self) -> bool {
        let turn = (self.angle - other.angle).sin().abs();
        turn < 0.01
            && (self.angle - other.angle).cos() > 0.0
            && (self.size / other.size - 1.0).abs() < 0.03
            && (self.main().is_none()
                || other.main().is_none()
                || self.main().map(|w| w.face.family) == other.main().map(|w| w.face.family))
            && self.parts[0].tone.alpha == other.parts[0].tone.alpha
    }
}

/// Puts words at the end of the line they go on, or on one of their own.
fn write(layers: &mut Vec<Layer>, line: Line, cover: Cover) {
    let goes_on = |layer: &Layer| {
        let Kind::Text(lines) = &layer.kind else {
            return false;
        };
        let last = &lines[0];
        let [along, down] = last.from_start(line.start);
        let gap = (along - last.long) / line.size;
        last.like(&line) && down.abs() < 0.08 * line.size && (-0.35..1.1).contains(&gap)
    };
    let Some(i) = below(layers, &cover, true, goes_on) else {
        layers.push(Layer {
            kind: Kind::Text(vec![line]),
            cover,
            rule: None,
        });
        return;
    };
    layers[i].cover.add(&cover);
    if let Kind::Text(lines) = &mut layers[i].kind {
        let last = &mut lines[0];
        let along = last.from_start(line.start)[0];
        let gap = (along - last.long) / line.size;
        let said = |words: Option<&Words>, end: bool| {
            words.is_some_and(|w| {
                if end {
                    w.text.ends_with(char::is_whitespace)
                } else {
                    w.text.starts_with(char::is_whitespace)
                }
            })
        };
        let apart = said(last.parts.last(), true) || said(line.parts.first(), false);
        if gap > 0.16
            && !apart
            && let Some(words) = last.parts.last_mut()
        {
            words.say(" ", words.wide);
        }
        last.long = along + line.long;
        last.parts.extend(line.parts);
    }
}

/// Puts lines under each other that belong together.
fn paragraphs(layers: Vec<Layer>) -> Vec<Layer> {
    let mut all: Vec<Layer> = Vec::new();
    for layer in layers {
        let Kind::Text(own) = &layer.kind else {
            all.push(layer);
            continue;
        };
        let line = &own[0];
        let goes_on = |layer: &Layer| {
            let Kind::Text(lines) = &layer.kind else {
                return false;
            };
            let last = &lines[lines.len() - 1];
            let [left, down] = last.from_start(line.start);
            let lead = down / line.size;
            let before = lines.len().checked_sub(2).map(|i| {
                let step = lines[i].from_start(last.start)[1];
                (step - down).abs() < 0.1 * line.size
            });
            last.like(line)
                && (0.85..2.1).contains(&lead)
                && before.unwrap_or(true)
                && side(lines.iter().chain([line])).is_some()
                // A line of a list begins anew.
                && left.abs() < last.long.max(line.long)
        };
        let i = below(&all, &layer.cover, true, goes_on);
        match i.map(|i| &mut all[i]) {
            Some(under) => {
                under.cover.add(&layer.cover);
                if let (Kind::Text(lines), Kind::Text(own)) = (&mut under.kind, layer.kind) {
                    lines.extend(own);
                }
            }
            None => all.push(layer),
        }
    }
    all
}

/// A thin upright box or line.
fn rule(object: &Object) -> Option<Rule> {
    let (Body::Shape(body), frame) = (&object.body, &object.frame) else {
        return None;
    };
    let [w, h] = frame.size;
    let look = &body.look;
    let plain = object.blend() == Blend::Normal && look.dash == Dash::Solid;
    let (color, opacity) = match body.entry.id {
        "rect" if h <= 3.0 && w > h * 2.0 && !look.stroke => (look.color, look.fill_opacity),
        "line" => (look.stroke_color, look.stroke_opacity),
        _ => return None,
    };
    let ends = match body.entry.id {
        "line" => match body.world_points(frame)[..] {
            [a, b] if look.width <= 3.0 * SCALE => [a, b],
            _ => return None,
        },
        _ => [-w / 2.0, w / 2.0].map(|x| frame.to_world([x, 0.0])),
    };
    let tone = Tone {
        rgb: color?,
        alpha: opacity / 100.0,
    };
    plain.then_some(Rule { ends, tone })
}

/// Gives the lines under and through words to them.
fn ruled(mut layers: Vec<Layer>) -> Vec<Layer> {
    let mut at = 0;
    while at < layers.len() {
        let Some(rule) = layers[at].rule.take() else {
            at += 1;
            continue;
        };
        let from = at.saturating_sub(BACK);
        let to = (at + BACK).min(layers.len());
        let mut found = false;
        for layer in &mut layers[from..to] {
            let Kind::Text(lines) = &mut layer.kind else {
                continue;
            };
            for line in lines {
                let [[a, y], [b, v]] = rule.ends.map(|p| line.from_start(p));
                let (a, b) = (a.min(b), a.max(b));
                let slack = line.size * 0.2;
                let through = (-0.4..-0.18).contains(&(y / line.size));
                let near = through || (0.02..0.3).contains(&(y / line.size));
                let own = |w: &Words| w.tone == rule.tone;
                if near
                    && (y - v).abs() < line.size * 0.02
                    && a >= -slack
                    && b <= line.long + slack
                    && b - a > slack
                    && line.parts.iter().any(own)
                {
                    line.rules.push(([a, b], through));
                    found = true;
                    break;
                }
            }
            if found {
                break;
            }
        }
        if found {
            layers.remove(at);
        } else {
            at += 1;
        }
    }
    layers
}

/// The side that lines share, and how far in the first one begins.
fn side<'a>(lines: impl Iterator<Item = &'a Line>) -> Option<(AlignX, f64)> {
    let lines: Vec<&Line> = lines.collect();
    let first = lines[0];
    let ends: Vec<[f64; 2]> = lines
        .iter()
        .map(|line| {
            let from = first.from_start(line.start)[0];
            [from, from + line.long]
        })
        .collect();
    let slack = first.size * 0.2;
    let same = |at: fn(&[f64; 2]) -> f64, ends: &[[f64; 2]]| {
        ends.iter()
            .all(|end| (at(end) - at(&ends[0])).abs() < slack)
    };
    if same(|e| e[0], &ends) {
        return Some((AlignX::Left, 0.0));
    }
    if same(|e| (e[0] + e[1]) / 2.0, &ends) {
        return Some((AlignX::Center, 0.0));
    }
    let inset = ends[0][0] - ends[1][0];
    if (0.0..first.size * 4.0).contains(&inset) && same(|e| e[0], &ends[1..]) {
        return Some((AlignX::Left, inset));
    }
    same(|e| e[1], &ends).then_some((AlignX::Right, 0.0))
}

/// The words of a line in the order they are said, with the number of their part and whether there
/// is a line under and through them.
fn spoken(line: &Line, right: bool) -> Vec<(String, usize, [bool; 2])> {
    let mut all: Vec<(char, usize, [bool; 2])> = Vec::new();
    for (i, part) in line.parts.iter().enumerate() {
        for (c, at) in part.text.chars().zip(&part.starts) {
            let x = line.from_start(part.place.at([*at, 0.0]))[0];
            let has = |through| {
                line.rules.iter().any(|([a, b], own)| {
                    *own == through && x >= a - line.size * 0.15 && x < b - line.size * 0.1
                })
            };
            let marks = [has(false), has(true)];
            all.extend(script::plain(c).chars().map(|c| (c, i, marks)));
        }
    }
    script::sort(&mut all, right, |(c, ..)| c);
    let mut out: Vec<(String, usize, [bool; 2])> = Vec::new();
    for (c, i, marks) in all {
        match out.last_mut() {
            Some((said, part, same)) if (*part, *same) == (i, marks) => said.push(c),
            _ => out.push((c.into(), i, marks)),
        }
    }
    out
}

fn written(reader: &mut Reader, lines: &[Line]) -> Object {
    let first = &lines[0];
    let parts = || lines.iter().flat_map(|line| &line.parts);
    let main = lines.iter().find_map(Line::main);
    let main = main.unwrap_or(&first.parts[0]);
    if !main.face.exact {
        reader.notes.add(tr!(
            "infinity.pdf.read.arrange.text_in_a_font_this_computer_does"
        ));
    }
    let size = first.size * SCALE;
    let heavy = |words: &Words| words.bold || words.face.weight >= 600.0;
    let bold = parts().all(heavy);
    // Words that stand out have a style of their own.
    let weight = main.face.weight.min(if bold { 900.0 } else { 500.0 });
    let italic = parts().all(|w| w.face.italic);
    let color = main.tone.rgb;
    let (align, inset) = side(lines.iter()).unwrap_or((AlignX::Left, 0.0));
    let lead = match lines {
        [] | [_] => 1.2,
        _ => {
            let last = &lines[lines.len() - 1];
            first.from_start(last.start)[1] / (lines.len() - 1) as f64 / first.size
        }
    };
    let mut look = TextLook {
        font: main.face.family.into(),
        size,
        weight: if bold { weight.max(700.0) } else { weight },
        italic,
        color: Some(color),
        align,
        line_gap: lead * 100.0,
        sizing: Sizing::Auto,
        padding: 0.0,
        opacity: first.parts[0].tone.alpha * 100.0,
        ..TextLook::default()
    };
    let mut words = String::new();
    let mut styles = Parts::default();
    if inset > 0.0 {
        let blank = look.measure("a a", &styles, None)[0] - look.measure("aa", &styles, None)[0];
        let blanks = (inset * SCALE / blank.max(size * 0.1)).round() as usize;
        words = " ".repeat(blanks);
    }
    let right = script::is_from_right(parts().flat_map(|w| w.text.chars()));
    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            words.truncate(words.trim_end_matches(' ').len());
            words.push('\n');
        }
        let said = spoken(line, right);
        let mut letters = said.iter().flat_map(|(said, ..)| said.chars());
        if !right
            && letters
                .find(|c| c.is_alphabetic())
                .is_some_and(script::from_right)
        {
            // Or the whole line would run from the right.
            words.push('\u{200E}');
        }
        for (said, i, [under, strike]) in said {
            let part = &line.parts[i];
            let from = words.len();
            words += &said;
            let own = Style {
                color: (part.tone.rgb != color).then_some(part.tone.rgb),
                bold: heavy(part) && !bold,
                italic: part.face.italic && !italic,
                underline: under,
                strike,
                ..Style::default()
            };
            if own != Style::default() {
                styles.restyle(from, words.len(), |style| style.clone_from(&own));
            }
        }
    }
    let trimmed = words.trim_end().len();
    words.truncate(trimmed);
    styles.suit(&words);
    // Another font may run wider or narrower, which room between the letters makes up for.
    let mut gaps = Vec::new();
    let mut from = 0;
    for (i, (line, said)) in lines.iter().zip(words.split('\n')).enumerate() {
        let range = from..from + said.len();
        from = range.end + 1;
        let count = said.chars().count().saturating_sub(1) as f64;
        if count > 0.0 {
            let [wide, _] = look.measure(said, &styles.part(range), None);
            let extra = if i == 0 { inset * SCALE } else { 0.0 };
            // What is measured is rounded up, and has a point to spare.
            gaps.push((line.long * SCALE + extra - (wide - 1.5)) / count);
        }
    }
    gaps.sort_by(f64::total_cmp);
    // Lines that were spread to fill a column differ. The closer ones keep to its edge.
    if let Some(gap) = gaps.get(gaps.len() / 4) {
        let gap = (gap / size * 100.0).clamp(-8.0, 25.0);
        look.letter_gap = (gap * 100.0).round() / 100.0;
    }
    // Where the first line stands in its box.
    let none = Parts::default();
    let black = rune::Color::BLACK;
    let laid = reader
        .painter
        .words(&look, "x", &none, [1e4; 2], &Matrix::SAME, black);
    let base = laid.iter().find_map(|item| match item {
        Item::Letters(run) => run.glyphs.first().map(|glyph| glyph.at[1]),
        _ => None,
    });
    let base = base.unwrap_or(size) / SCALE;
    let mut body = TextBody::new(words, look);
    body.parts = styles;
    let mut frame = body.fit(&Frame::default());
    frame.size = frame.size.map(|v| v / SCALE);
    let [w, h] = frame.size;
    // The end of the longest line has a little room that is not part of it.
    let spare = 1.0 / SCALE;
    let (from, across) = match align {
        AlignX::Left => (-inset, -w / 2.0),
        AlignX::Center => (first.long / 2.0, 0.0),
        AlignX::Right => (first.long, w / 2.0 - spare),
    };
    let (sin, cos) = first.angle.sin_cos();
    let by = [from - across, h / 2.0 - base];
    frame.center = [
        first.start[0] + by[0] * cos - by[1] * sin,
        first.start[1] + by[0] * sin + by[1] * cos,
    ];
    frame.angle = first.angle;
    Object::new(frame, Body::Text(body))
}

/// A picture on its own, and how much of it shows through.
fn shown(item: &Item) -> Option<(&Item, f64)> {
    match item {
        Item::Photo(..) => Some((item, 1.0)),
        Item::Group(group)
            if group.mix == Mix::Normal
                && group.clip.is_empty()
                && group.holes.is_empty()
                && group.mask.is_none() =>
        {
            match &group.items[..] {
                [photo @ Item::Photo(..)] => Some((photo, group.alpha)),
                _ => None,
            }
        }
        _ => None,
    }
}

fn picture(item: &Item, veil: [f64; 4], whole: bool) -> Option<Object> {
    let (Item::Photo(photo, place), alpha) = shown(item)? else {
        return None;
    };
    let (angle, [w, h], mirrored) = upright(place)?;
    let mut frame = Frame {
        center: place.at([0.5, 0.5]),
        size: [w, h],
        angle,
        flip: [false, mirrored],
    };
    if angle.sin().abs() < 1e-3 && angle.cos() < 0.0 {
        // Half a turn and a mirror are one mirror the other way.
        frame.angle = 0.0;
        frame.flip = [true, !mirrored];
    } else if angle.abs() < 1e-3 {
        frame.angle = 0.0;
    }
    let mut body = ImageBody {
        picture: photo.picture.clone(),
        look: ImageLook {
            opacity: alpha * 100.0,
            ..ImageLook::default()
        },
    };
    if !whole {
        if frame.angle != 0.0 || frame.flip != [false; 2] {
            return None;
        }
        let around = [
            frame.center[0] - w / 2.0,
            frame.center[1] - h / 2.0,
            frame.center[0] + w / 2.0,
            frame.center[1] + h / 2.0,
        ];
        let seen = joined(around, veil)?;
        let crop = [
            (seen[0] - around[0]) / w,
            (seen[1] - around[1]) / h,
            (around[2] - seen[2]) / w,
            (around[3] - seen[3]) / h,
        ];
        frame = body.crop(&frame, crop.map(|v| v * 100.0));
    }
    Some(Object::new(frame, Body::Image(body)))
}

fn ink(points: &[P], width: f64, tone: Tone, size: [f64; 2]) -> Option<Object> {
    let look = crate::object::ink::Look {
        size: width * SCALE,
        color: Some(tone.rgb),
        opacity: tone.alpha * 100.0,
        ..crate::object::ink::Look::default()
    };
    let samples: Vec<[f64; 3]> = points
        .iter()
        .map(|p| {
            let [x, y] = [0, 1].map(|i| (p[i] - size[i] / 2.0) * SCALE);
            [x, y, width * SCALE / 2.0]
        })
        .collect();
    object_builders::ink(look, &samples)
}

/// The points of a line that was drawn by hand: round, open, and with many turns.
fn freehand(item: &Item) -> Option<(Vec<P>, f64, Tone)> {
    let Item::Line(path, pen, Paint::Plain(tone)) = item else {
        return None;
    };
    let by_hand = pen.end == End::Round
        && pen.corner == Corner::Round
        && pen.dashes.is_empty()
        && path.0.len() > 8
        && matches!(path.0[0], Step::Move(_))
        && !path.0[1..]
            .iter()
            .any(|step| matches!(step, Step::Move(_) | Step::Close));
    let run = by_hand.then(|| path.flat(0.02))?.pop()?;
    Some((run.0, pen.width, *tone))
}

/// The box four points make, however it is turned.
fn turned(path: &Path) -> Option<Frame> {
    let mut points: Vec<P> = Vec::new();
    for (i, step) in path.0.iter().enumerate() {
        match step {
            Step::Move(p) if i == 0 => points.push(*p),
            Step::Line(p) => points.push(*p),
            Step::Close if i == path.0.len() - 1 => {}
            _ => return None,
        }
    }
    if points.len() == 5 && object_builders::apart(points[0], points[4]) < 1e-3 {
        points.pop();
    }
    let [a, b, c, d] = points[..] else {
        return None;
    };
    let (w, h) = (object_builders::apart(a, b), object_builders::apart(b, c));
    let even = object_builders::apart([a[0] + c[0], a[1] + c[1]], [b[0] + d[0], b[1] + d[1]]) < 0.02;
    let square = ((b[0] - a[0]) * (c[0] - b[0]) + (b[1] - a[1]) * (c[1] - b[1])).abs();
    if !even || square > 0.005 * w * h || w < 0.01 || h < 0.01 {
        return None;
    }
    let mut angle = (b[1] - a[1]).atan2(b[0] - a[0]);
    let mut size = [w, h];
    // The turn that is least.
    while angle > std::f64::consts::FRAC_PI_4 + 1e-6 {
        angle -= std::f64::consts::FRAC_PI_2;
        size.reverse();
    }
    while angle < -std::f64::consts::FRAC_PI_4 - 1e-6 {
        angle += std::f64::consts::FRAC_PI_2;
        size.reverse();
    }
    if angle.abs() < 1e-4 {
        angle = 0.0;
    }
    Some(Frame {
        center: [(a[0] + c[0]) / 2.0, (a[1] + c[1]) / 2.0],
        size,
        angle,
        flip: [false; 2],
    })
}

/// Whether four curves make an upright ellipse.
fn oval(path: &Path) -> Option<Frame> {
    let curves = path.0.iter().filter(|s| matches!(s, Step::Curve(..)));
    let right = path.0.len() <= 6
        && curves.count() == 4
        && matches!(path.0[0], Step::Move(_))
        && matches!(path.0.last(), Some(Step::Close | Step::Curve(..)));
    if !right {
        return None;
    }
    let runs = path.flat(0.01);
    let points = &runs.first()?.0;
    let [l, t, r, b] = crate::object::frame::around(points.iter().copied())?;
    let (cx, cy, rx, ry) = ((l + r) / 2.0, (t + b) / 2.0, (r - l) / 2.0, (b - t) / 2.0);
    let on = |p: &P| (((p[0] - cx) / rx).hypot((p[1] - cy) / ry) - 1.0).abs() < 0.01;
    (rx > 0.01 && ry > 0.01 && points.iter().all(on)).then(|| Frame::around([l, t, r, b]))
}

/// The look of a line on a shape.
fn lined(look: &mut ShapeLook, pen: &Pen, tone: Tone) -> bool {
    let round = pen.end != End::Flat;
    look.stroke = true;
    look.stroke_color = Some(tone.rgb);
    look.stroke_opacity = tone.alpha * 100.0;
    look.width = pen.width * SCALE;
    look.cap = match pen.end {
        End::Flat => Cap::Flat,
        End::Round => Cap::Round,
        End::Square => Cap::Square,
    };
    look.join = match pen.corner {
        Corner::Sharp => Join::Sharp,
        Corner::Round => Join::Round,
        Corner::Bevel => Join::Bevel,
    };
    let past = f64::from(u8::from(round));
    match pen.dashes[..] {
        [] => true,
        [on] => dashed(look, on / pen.width + past, on / pen.width - past),
        [on, off] => dashed(look, on / pen.width + past, off / pen.width - past),
        _ => false,
    }
}

fn dashed(look: &mut ShapeLook, on: f64, off: f64) -> bool {
    look.dash = Dash::Custom;
    (look.dash_on, look.dash_off) = (on, off.max(0.1));
    on <= 50.0 && off <= 50.0
}

/// Adds a line to a shape that has only a fill, if it runs around it.
fn outlined(object: &mut Object, path: &Path, item: &Item) -> bool {
    let (Item::Line(own, pen, Paint::Plain(tone)), Body::Shape(body)) = (item, &mut object.body)
    else {
        return false;
    };
    let corners = |path: &Path| -> Vec<Step> {
        let steps = path.0.iter().filter(|s| **s != Step::Close);
        steps.copied().collect()
    };
    if body.look.stroke || corners(own) != corners(path) {
        return false;
    }
    let mut look = body.look.clone();
    let fits = lined(&mut look, pen, *tone);
    if fits {
        body.look = look;
        body.stale();
    }
    fits
}

fn shape(item: &Item) -> Option<Object> {
    let bare = ShapeLook {
        fill: Fill::None,
        stroke: false,
        ..ShapeLook::default()
    };
    let (path, look) = match item {
        Item::Fill(area, Paint::Plain(tone)) => {
            let look = ShapeLook {
                fill: Fill::Solid,
                color: Some(tone.rgb),
                fill_opacity: tone.alpha * 100.0,
                ..bare
            };
            (&area.path, look)
        }
        Item::Line(path, pen, Paint::Plain(tone)) => {
            let mut look = bare;
            if !lined(&mut look, pen, *tone) {
                return None;
            }
            if let [Step::Move(a), rest @ ..] = &path.0[..]
                && !rest.is_empty()
                && rest.len() <= 64
                && rest.iter().all(|step| matches!(step, Step::Line(_)))
            {
                let mut points = vec![*a];
                points.extend(rest.iter().filter_map(|step| match step {
                    Step::Line(p) => Some(*p),
                    _ => None,
                }));
                points.dedup();
                if points.len() < 2 {
                    return None;
                }
                let id = if points.len() == 2 {
                    "line"
                } else {
                    "polyline"
                };
                look.head_start = crate::object::shape::Head::None;
                look.head_end = crate::object::shape::Head::None;
                let mut body = ShapeBody::new(entry(id), look);
                let mut frame = Frame::default();
                body.place(&mut frame, &points);
                return Some(Object::new(frame, Body::Shape(body)));
            }
            (path, look)
        }
        _ => return None,
    };
    let (id, frame) = match turned(path) {
        Some(frame) => ("rect", frame),
        None => ("ellipse", oval(path)?),
    };
    // Thin boxes are how many programs draw lines. They are fine as boxes.
    let mut body = ShapeBody::new(entry(id), look);
    body.radius = 0.0;
    Some(Object::new(frame, Body::Shape(body)))
}

/// Everything else together, as a picture that stays sharp.
fn artwork(
    reader: &mut Reader,
    mix: Mix,
    items: Vec<(Rc<Veil>, Item)>,
) -> Result<Option<Object>, Refused> {
    let mut all: Vec<Item> = Vec::new();
    let mut items = items.into_iter().peekable();
    while let Some((veil, item)) = items.next() {
        let mut own = vec![item];
        while let Some((_, item)) = items.next_if(|(next, _)| Rc::ptr_eq(next, &veil)) {
            own.push(item);
        }
        all.extend(veiled(&veil, merged(own)));
    }
    let Some([l, t, r, b]) = bounds(&all) else {
        return Ok(None);
    };
    let size = [(r - l).max(0.1), (b - t).max(0.1)];
    let to = Matrix::moved([-l, -t]);
    let items = vec![Item::Placed(
        Arc::new(all.into_iter().map(Arc::new).collect()),
        to,
    )];
    let since = Instant::now();
    let bytes = pdf::artwork(items, size);
    let picture = bytes.and_then(|bytes| reader.pictures.decode(bytes));
    if since.elapsed() >= MOST_TIME {
        return Err(Refused::Huge);
    }
    let Some(picture) = picture else {
        reader.notes.add(tr!(
            "infinity.pdf.read.arrange.a_drawing_that_could_not_be_kept"
        ));
        return Ok(None);
    };
    let blend = blend(mix).unwrap_or_else(|| {
        reader.notes.add(tr!(
            "infinity.pdf.read.arrange.a_way_of_blending_that_mugen_does"
        ));
        Blend::Normal
    });
    let look = ImageLook {
        blend,
        ..ImageLook::default()
    };
    let frame = Frame::around([l, t, l + size[0], t + size[1]]);
    Ok(Some(object_builders::picture(picture, frame, look)))
}

/// Fills of one colour that do not touch as one, which is quicker to paint than each on its own.
fn merged(items: Vec<Item>) -> Vec<Item> {
    let mut out: Vec<Item> = Vec::new();
    // The boxes of what is in the last one.
    let mut boxes: Vec<[f64; 4]> = Vec::new();
    for item in items {
        let around = item.bounds();
        if let Item::Fill(area, Paint::Plain(tone)) = &item
            && let Some(around) = around
        {
            if let Some(Item::Fill(last, Paint::Plain(same))) = out.last_mut()
                && same == tone
                && last.even == area.even
                && boxes.len() < 64
                && !boxes.iter().any(|b| crate::object::frame::overlap(*b, around))
            {
                last.path.0.extend(&area.path.0);
                boxes.push(around);
                continue;
            }
            boxes = vec![around];
        } else {
            boxes.clear();
        }
        out.push(item);
    }
    out
}
