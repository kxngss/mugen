//! Every shape there is: its name, how it is found and how it is drawn. Ids are kept on disk, so
//! they are never renamed or used again.

use super::Head::{self, None as Bare, Triangle};
use super::Route;
use crate::object::outline::Outline;
use Category::*;
use Param::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Lines,
    Arrows,
    Basic,
    Polygons,
    Stars,
    Flowchart,
    Callouts,
    Brackets,
    Symbols,
}

impl Category {
    pub const ALL: [Self; 9] = [
        Lines, Arrows, Basic, Polygons, Stars, Flowchart, Callouts, Brackets, Symbols,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Lines => "Lines and connectors",
            Arrows => "Arrows",
            Basic => "Basic shapes",
            Polygons => "Polygons",
            Stars => "Stars",
            Flowchart => "Flowchart",
            Callouts => "Callouts",
            Brackets => "Brackets",
            Symbols => "Symbols",
        }
    }
}

/// What sets one shape of a kind apart from another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Param {
    Sides,
    Points,
    Depth,
    HeadLength,
    Shaft,
    Notch,
    Slant,
    Peak,
    Thick,
    Start,
    Sweep,
    Fold,
    Curl,
    Teeth,
    TailX,
    TailY,
}

pub enum Form {
    /// Between two ends.
    Line(Route, [Head; 2]),
    /// Clicked point by point.
    Points { closed: bool },
    /// From width, height and the parameters in `Entry::params` order.
    Box(fn(f64, f64, &[f64; 3]) -> Outline),
    /// Path data, stretched to fill the box.
    Svg(&'static str),
}

pub struct Entry {
    pub id: &'static str,
    pub name: &'static str,
    pub category: Category,
    pub words: &'static str,
    pub form: Form,
    /// Size when placed with a click.
    pub size: [f64; 2],
    pub params: &'static [(Param, f64)],
    /// The corner radius it starts with, if it has straight corners to round.
    pub radius: Option<f64>,
    /// Whether its sides are always equal.
    pub equal: bool,
    /// Where words go, as shares of the box. None fit where it is empty.
    pub text: [f64; 4],
}

const NO_TEXT: [f64; 4] = [0.0; 4];

const fn new(
    id: &'static str,
    name: &'static str,
    category: Category,
    words: &'static str,
    form: Form,
) -> Entry {
    Entry {
        id,
        name,
        category,
        words,
        form,
        size: [120.0, 120.0],
        params: &[],
        radius: None,
        equal: false,
        text: [0.08, 0.08, 0.92, 0.92],
    }
}

impl Entry {
    const fn size(mut self, w: f64, h: f64) -> Self {
        self.size = [w, h];
        self
    }
    const fn with(mut self, params: &'static [(Param, f64)]) -> Self {
        self.params = params;
        self
    }
    const fn r(mut self, radius: f64) -> Self {
        self.radius = Some(radius);
        self
    }
    const fn equal(mut self) -> Self {
        self.equal = true;
        self
    }
    const fn text(mut self, l: f64, t: f64, r: f64, b: f64) -> Self {
        self.text = [l, t, r, b];
        self
    }
    const fn bare(mut self) -> Self {
        self.text = NO_TEXT;
        self
    }

    pub fn defaults(&self) -> [f64; 3] {
        let mut values = [0.0; 3];
        for (value, (_, default)) in values.iter_mut().zip(self.params) {
            *value = *default;
        }
        values
    }

    pub fn has_text(&self) -> bool {
        self.text != NO_TEXT || self.is_path()
    }

    /// Whether words lie along it rather than in it.
    pub fn is_path(&self) -> bool {
        matches!(self.form, Form::Line(..) | Form::Points { closed: false })
    }

    pub fn is_line(&self) -> bool {
        matches!(self.form, Form::Line(..))
    }

    /// Whether arrowheads go on its ends.
    pub fn has_ends(&self) -> bool {
        self.is_line() || matches!(self.form, Form::Points { closed: false }) || self.id == "arc"
    }

    /// Whether it has an inside to fill.
    pub fn fills(&self) -> bool {
        !self.has_ends() && self.category != Brackets
    }
}

/// The entry with this id, or a rectangle for one this version does not know.
pub fn entry(id: &str) -> &'static Entry {
    known(id).unwrap_or(&CATALOG[RECT])
}

pub fn known(id: &str) -> Option<&'static Entry> {
    CATALOG.iter().find(|e| e.id == id)
}

/// Shapes a search finds, best first.
pub fn found(query: &str) -> Vec<&'static Entry> {
    let query = query.trim().to_lowercase();
    let tokens: Vec<&str> = query.split_whitespace().collect();
    let mut hits: Vec<(usize, &Entry)> = CATALOG
        .iter()
        .filter_map(|e| {
            let name = crate::interface::i18n::label(e.name).to_lowercase();
            let starts = |text: &str, token: &str| {
                text.split([' ', '-', '/'])
                    .any(|word| word.starts_with(token))
            };
            let category = crate::interface::i18n::label(e.category.name()).to_lowercase();
            let hit = tokens.iter().all(|token| {
                starts(&name, token)
                    || starts(e.words, token)
                    || starts(&category, token)
                    || starts(e.id, token)
            });
            hit.then(|| {
                let rank = if name.starts_with(&query) {
                    0
                } else if tokens.iter().all(|token| starts(&name, token)) {
                    1
                } else if tokens.iter().all(|token| starts(e.words, token)) {
                    2
                } else {
                    3
                };
                (rank, e)
            })
        })
        .collect();
    hits.sort_by_key(|(rank, _)| *rank);
    hits.into_iter().map(|(_, e)| e).collect()
}

fn o() -> Outline {
    Outline::default()
}

fn rect(w: f64, h: f64, _: &[f64; 3]) -> Outline {
    o().poly(&[[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]])
}

fn ellipse(w: f64, h: f64, _: &[f64; 3]) -> Outline {
    o().ellipse([w / 2.0, h / 2.0], [w / 2.0, h / 2.0])
}

fn capsule(w: f64, h: f64, _: &[f64; 3]) -> Outline {
    let k = w.min(h) / 2.0;
    o().arc([w - k, k], [k, k], 270.0, 360.0)
        .arc([w - k, h - k], [k, k], 0.0, 90.0)
        .arc([k, h - k], [k, k], 90.0, 180.0)
        .arc([k, k], [k, k], 180.0, 270.0)
        .z()
}

fn rhombus(w: f64, h: f64, _: &[f64; 3]) -> Outline {
    o().poly(&[[w / 2.0, 0.0], [w, h / 2.0], [w / 2.0, h], [0.0, h / 2.0]])
}

fn parallelogram(w: f64, h: f64, p: &[f64; 3]) -> Outline {
    let k = p[0] / 100.0 * w;
    o().poly(&[[k, 0.0], [w, 0.0], [w - k, h], [0.0, h]])
}

fn regular(w: f64, h: f64, n: usize, from: f64) -> Outline {
    ring(w, h, n, from, |_| 1.0)
}

/// `n` points around a circle, each at its own share of the radius, stretched to the box.
fn ring(w: f64, h: f64, n: usize, from: f64, at: impl Fn(usize) -> f64) -> Outline {
    let points: Vec<[f64; 2]> = (0..n)
        .map(|i| {
            let (sin, cos) = (from + 360.0 * i as f64 / n as f64).to_radians().sin_cos();
            [cos * at(i), sin * at(i)]
        })
        .collect();
    o().poly(&points).fit(w, h)
}

fn star(w: f64, h: f64, points: f64, depth: f64) -> Outline {
    ring(w, h, points as usize * 2, -90.0, |i| {
        if i % 2 == 0 { 1.0 } else { 1.0 - depth / 100.0 }
    })
}

fn block_arrow(w: f64, h: f64, p: &[f64; 3]) -> Vec<[f64; 2]> {
    let (a, s) = ((p[0] / 100.0 * h).min(w), p[1] / 100.0 * h);
    let (y1, y2) = ((h - s) / 2.0, (h + s) / 2.0);
    vec![
        [0.0, y1],
        [w - a, y1],
        [w - a, 0.0],
        [w, h / 2.0],
        [w - a, h],
        [w - a, y2],
        [0.0, y2],
    ]
}

fn double_arrow(w: f64, h: f64, p: &[f64; 3]) -> Outline {
    let (a, s) = ((p[0] / 100.0 * h).min(w / 2.0), p[1] / 100.0 * h);
    let (y1, y2) = ((h - s) / 2.0, (h + s) / 2.0);
    o().poly(&[
        [0.0, h / 2.0],
        [a, 0.0],
        [a, y1],
        [w - a, y1],
        [w - a, 0.0],
        [w, h / 2.0],
        [w - a, h],
        [w - a, y2],
        [a, y2],
        [a, h],
    ])
}

fn speech(w: f64, h: f64, p: &[f64; 3]) -> Outline {
    let tip = [p[0] / 100.0 * w, p[1] / 100.0 * h];
    let mut points = vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]];
    let (u, v) = (
        tip[0] * 2.0 / w.max(1e-9) - 1.0,
        tip[1] * 2.0 / h.max(1e-9) - 1.0,
    );
    if u.abs() <= 1.0 && v.abs() <= 1.0 {
        return o().poly(&points);
    }
    // The side the tail leaves from, clockwise from the top.
    let side = match (u.abs() > v.abs(), u > 0.0, v > 0.0) {
        (true, true, _) => 1,
        (true, false, _) => 3,
        (false, _, true) => 2,
        (false, _, false) => 0,
    };
    let (a, b) = (points[side], points[(side + 1) % 4]);
    let length = (b[0] - a[0]).abs() + (b[1] - a[1]).abs();
    let base = (length / 3.0).min(24.0);
    let along = if side % 2 == 0 {
        (tip[0] - a[0]).abs()
    } else {
        (tip[1] - a[1]).abs()
    };
    let wanted = if (tip[side % 2] - a[side % 2]) * (b[side % 2] - a[side % 2]) < 0.0 {
        0.0
    } else {
        along
    };
    let middle = wanted.clamp(length * 0.2 + base / 2.0, length * 0.8 - base / 2.0);
    let at = |s: f64| [0, 1].map(|k| a[k] + (b[k] - a[k]) * s / length.max(1e-9));
    points.splice(
        side + 1..side + 1,
        [at(middle - base / 2.0), tip, at(middle + base / 2.0)],
    );
    o().poly(&points)
}

fn tail(w: f64, h: f64, p: &[f64; 3]) -> Option<([f64; 2], f64)> {
    let tip = [p[0] / 100.0 * w, p[1] / 100.0 * h];
    let (u, v) = (
        tip[0] * 2.0 / w.max(1e-9) - 1.0,
        tip[1] * 2.0 / h.max(1e-9) - 1.0,
    );
    (u.hypot(v) > 1.0).then(|| (tip, v.atan2(u).to_degrees()))
}

fn brace(w: f64, h: f64) -> Outline {
    let e = (h / 4.0).min(w / 2.0);
    let r = [w / 2.0, e];
    o().arc([w, e], r, 270.0, 180.0)
        .arc([0.0, h / 2.0 - e], r, 0.0, 90.0)
        .arc([0.0, h / 2.0 + e], r, 270.0, 360.0)
        .arc([w, h - e], r, 180.0, 90.0)
}

/// A bracket and its mirror image at the other side.
fn pair(w: f64, one: impl Fn() -> Outline) -> Outline {
    let mut both = one();
    both.0.extend(one().map(|[x, y]| [w - x, y]).0);
    both
}

const fn line(
    id: &'static str,
    name: &'static str,
    words: &'static str,
    route: Route,
    heads: [Head; 2],
) -> Entry {
    let height = if matches!(route, Route::Straight) {
        0.0
    } else {
        100.0
    };
    let entry = new(id, name, Lines, words, Form::Line(route, heads))
        .size(160.0, height)
        .bare();
    if matches!(route, Route::Elbow) {
        entry.r(8.0)
    } else {
        entry
    }
}

const CLOUD: &str = "M24 90C10 90 0 80 0 66C0 53 9 44 20 42C20 22 34 8 52 8C66 8 77 17 80 31C92 33 100 44 100 60C100 77 89 90 75 90Z";
const RECT: usize = 10;

pub static CATALOG: &[Entry] = &[
    line("line", "Line", "straight segment rule", Route::Straight, [Bare, Bare]),
    line("arrow", "Arrow", "pointer line", Route::Straight, [Bare, Triangle]),
    line("arrow-both", "Double arrow", "two way line", Route::Straight, [Triangle, Triangle]),
    line("elbow", "Elbow connector", "right angle step", Route::Elbow, [Bare, Bare]),
    line("elbow-arrow", "Elbow arrow", "connector step flow", Route::Elbow, [Bare, Triangle]),
    line("elbow-both", "Elbow double arrow", "connector", Route::Elbow, [Triangle, Triangle]),
    line("curve", "Curved connector", "bezier spline", Route::Curved, [Bare, Bare]),
    line("curve-arrow", "Curved arrow", "connector flow", Route::Curved, [Bare, Triangle]),
    line("curve-both", "Curved double arrow", "connector", Route::Curved, [Triangle, Triangle]),
    new("polyline", "Polyline", Lines, "path zigzag points", Form::Points { closed: false }).r(0.0).bare(),
    // Basic. `RECT` is the place of the first one.
    new("rect", "Rectangle", Basic, "box", Form::Box(rect)).size(160.0, 100.0).r(0.0),
    new("rounded", "Rounded rectangle", Basic, "box", Form::Box(rect)).size(160.0, 100.0).r(16.0),
    new("square", "Square", Basic, "box", Form::Box(rect)).r(0.0).equal(),
    new("snip", "Cut corners", Basic, "bevel octagon box", Form::Box(|w, h, p| {
        let k = p[0] / 100.0 * w.min(h);
        o().poly(&[[k, 0.0], [w - k, 0.0], [w, k], [w, h - k], [w - k, h], [k, h], [0.0, h - k], [0.0, k]])
    })).size(160.0, 100.0).with(&[(Notch, 20.0)]).r(0.0),
    new("tab", "Tab", Basic, "folder arch", Form::Box(|w, h, p| {
        let k = (p[0] / 50.0 * w.min(h)).min(w / 2.0).min(h);
        o().m(0.0, h).arc([k, k], [k, k], 180.0, 270.0).arc([w - k, k], [k, k], 270.0, 360.0).l(w, h).z()
    })).size(160.0, 80.0).with(&[(Curl, 25.0)]),
    new("capsule", "Capsule", Basic, "pill stadium", Form::Box(capsule)).size(160.0, 70.0),
    new("ellipse", "Ellipse", Basic, "oval", Form::Box(ellipse)).size(160.0, 110.0).text(0.15, 0.15, 0.85, 0.85),
    new("circle", "Circle", Basic, "round", Form::Box(ellipse)).equal().text(0.15, 0.15, 0.85, 0.85),
    new("squircle", "Squircle", Basic, "superellipse", Form::Svg("M50 0C90 0 100 10 100 50C100 90 90 100 50 100C10 100 0 90 0 50C0 10 10 0 50 0Z")),
    new("triangle", "Triangle", Basic, "delta", Form::Box(|w, h, p| {
        o().poly(&[[p[0] / 100.0 * w, 0.0], [w, h], [0.0, h]])
    })).with(&[(Peak, 50.0)]).r(0.0).text(0.25, 0.5, 0.75, 0.95),
    new("right-triangle", "Right triangle", Basic, "corner", Form::Svg("M0 0L100 100H0Z")).r(0.0).text(0.08, 0.5, 0.5, 0.95),
    new("parallelogram", "Parallelogram", Basic, "slanted", Form::Box(parallelogram)).size(160.0, 100.0).with(&[(Slant, 25.0)]).r(0.0).text(0.25, 0.08, 0.75, 0.92),
    new("trapezoid", "Trapezoid", Basic, "", Form::Box(|w, h, p| {
        let k = p[0] / 100.0 * w;
        o().poly(&[[k, 0.0], [w - k, 0.0], [w, h], [0.0, h]])
    })).size(160.0, 100.0).with(&[(Slant, 20.0)]).r(0.0).text(0.2, 0.1, 0.8, 0.92),
    new("rhombus", "Diamond", Basic, "rhombus", Form::Box(rhombus)).r(0.0).text(0.25, 0.25, 0.75, 0.75),
    new("semicircle", "Half circle", Basic, "semicircle dome", Form::Box(|w, h, _| {
        o().arc([w / 2.0, h], [w / 2.0, h], 180.0, 360.0).z()
    })).size(160.0, 80.0).text(0.15, 0.3, 0.85, 0.95),
    new("quarter", "Quarter circle", Basic, "corner", Form::Box(|w, h, _| {
        o().arc([0.0, h], [w, h], 270.0, 360.0).l(0.0, h).z()
    })).text(0.08, 0.4, 0.65, 0.92),
    new("pie", "Pie", Basic, "chart slice wedge", Form::Box(|w, h, p| {
        let (c, r) = ([w / 2.0, h / 2.0], [w / 2.0, h / 2.0]);
        if p[1] >= 360.0 { return o().ellipse(c, r); }
        o().m(c[0], c[1]).arc(c, r, p[0], p[0] + p[1]).z()
    })).with(&[(Start, -60.0), (Sweep, 300.0)]).bare(),
    new("chord", "Chord", Basic, "segment", Form::Box(|w, h, p| {
        o().arc([w / 2.0, h / 2.0], [w / 2.0, h / 2.0], p[0], p[0] + p[1]).z()
    })).with(&[(Start, 0.0), (Sweep, 220.0)]).bare(),
    new("arc", "Arc", Basic, "curve open", Form::Box(|w, h, p| {
        o().arc([w / 2.0, h / 2.0], [w / 2.0, h / 2.0], p[0], p[0] + p[1])
    })).with(&[(Start, 180.0), (Sweep, 180.0)]).bare(),
    new("ring", "Ring", Basic, "donut", Form::Box(|w, h, p| {
        let k = 1.0 - p[0] / 100.0;
        ellipse(w, h, p).ellipse([w / 2.0, h / 2.0], [w / 2.0 * k, h / 2.0 * k])
    })).with(&[(Thick, 40.0)]).text(0.25, 0.25, 0.75, 0.75),
    new("frame", "Frame", Basic, "border window", Form::Box(|w, h, p| {
        let t = p[0] / 200.0 * w.min(h);
        rect(w, h, p).poly(&[[t, t], [t, h - t], [w - t, h - t], [w - t, t]])
    })).with(&[(Thick, 25.0)]).r(0.0).text(0.2, 0.2, 0.8, 0.8),
    new("l-shape", "L shape", Basic, "corner", Form::Box(|w, h, p| {
        let t = p[0] / 100.0 * w.min(h);
        o().poly(&[[0.0, 0.0], [t, 0.0], [t, h - t], [w, h - t], [w, h], [0.0, h]])
    })).with(&[(Thick, 35.0)]).r(0.0).text(0.05, 0.7, 0.95, 0.95),
    new("cross", "Cross", Basic, "plus add", Form::Box(|w, h, p| {
        let (t, x, y) = (p[0] / 200.0 * w.min(h), w / 2.0, h / 2.0);
        o().poly(&[[x - t, 0.0], [x + t, 0.0], [x + t, y - t], [w, y - t], [w, y + t], [x + t, y + t],
            [x + t, h], [x - t, h], [x - t, y + t], [0.0, y + t], [0.0, y - t], [x - t, y - t]])
    })).with(&[(Thick, 33.0)]).r(0.0),
    new("cube", "Cube", Basic, "box 3d", Form::Box(|w, h, p| {
        let d = p[0] / 100.0 * w.min(h);
        o().poly(&[[0.0, d], [d, 0.0], [w, 0.0], [w, h - d], [w - d, h], [0.0, h]])
            .m(0.0, d).l(w - d, d).l(w - d, h).m(w - d, d).l(w, 0.0)
    })).with(&[(Fold, 25.0)]).text(0.05, 0.3, 0.75, 0.95),
    // Block arrows.
    new("arrow-right", "Right arrow", Arrows, "block", Form::Box(|w, h, p| o().poly(&block_arrow(w, h, p)))).size(160.0, 90.0).with(&[(HeadLength, 55.0), (Shaft, 50.0)]).r(0.0).text(0.05, 0.28, 0.85, 0.72),
    new("arrow-left", "Left arrow", Arrows, "block back", Form::Box(|w, h, p| o().poly(&block_arrow(w, h, p)).map(|[x, y]| [w - x, y]))).size(160.0, 90.0).with(&[(HeadLength, 55.0), (Shaft, 50.0)]).r(0.0).text(0.15, 0.28, 0.95, 0.72),
    new("arrow-up", "Up arrow", Arrows, "block", Form::Box(|w, h, p| o().poly(&block_arrow(h, w, p)).map(|[x, y]| [y, h - x]))).size(90.0, 160.0).with(&[(HeadLength, 55.0), (Shaft, 50.0)]).r(0.0).text(0.28, 0.2, 0.72, 0.95),
    new("arrow-down", "Down arrow", Arrows, "block", Form::Box(|w, h, p| o().poly(&block_arrow(h, w, p)).map(|[x, y]| [y, x]))).size(90.0, 160.0).with(&[(HeadLength, 55.0), (Shaft, 50.0)]).r(0.0).text(0.28, 0.05, 0.72, 0.8),
    new("arrow-left-right", "Left-right arrow", Arrows, "block double both", Form::Box(double_arrow)).size(160.0, 90.0).with(&[(HeadLength, 55.0), (Shaft, 50.0)]).r(0.0).text(0.2, 0.28, 0.8, 0.72),
    new("arrow-up-down", "Up-down arrow", Arrows, "block double both", Form::Box(|w, h, p| double_arrow(h, w, p).map(|[x, y]| [y, x]))).size(90.0, 160.0).with(&[(HeadLength, 55.0), (Shaft, 50.0)]).r(0.0).text(0.28, 0.2, 0.72, 0.8),
    new("arrow-four", "Four-way arrow", Arrows, "move pan block", Form::Box(|w, h, p| {
        let a = p[0] / 200.0 * w.min(h);
        let t = p[1] / 100.0 * a;
        let (x, y) = (w / 2.0, h / 2.0);
        o().poly(&[[x, 0.0], [x + a, a], [x + t, a], [x + t, y - t], [w - a, y - t], [w - a, y - a], [w, y], [w - a, y + a],
            [w - a, y + t], [x + t, y + t], [x + t, h - a], [x + a, h - a], [x, h], [x - a, h - a], [x - t, h - a], [x - t, y + t],
            [a, y + t], [a, y + a], [0.0, y], [a, y - a], [a, y - t], [x - t, y - t], [x - t, a], [x - a, a]])
    })).with(&[(HeadLength, 45.0), (Shaft, 45.0)]).r(0.0).bare(),
    new("arrow-notched", "Notched arrow", Arrows, "block swallow", Form::Box(|w, h, p| {
        let mut points = block_arrow(w, h, p);
        points.push([p[2] / 100.0 * h, h / 2.0]);
        o().poly(&points)
    })).size(160.0, 90.0).with(&[(HeadLength, 55.0), (Shaft, 50.0), (Notch, 25.0)]).r(0.0).text(0.18, 0.28, 0.85, 0.72),
    new("pointer", "Pointer", Arrows, "pentagon tag step process", Form::Box(|w, h, p| {
        let a = (p[0] / 100.0 * h).min(w);
        o().poly(&[[0.0, 0.0], [w - a, 0.0], [w, h / 2.0], [w - a, h], [0.0, h]])
    })).size(160.0, 90.0).with(&[(HeadLength, 40.0)]).r(0.0).text(0.06, 0.1, 0.8, 0.9),
    new("chevron", "Chevron", Arrows, "step process", Form::Box(|w, h, p| {
        let a = (p[0] / 100.0 * h).min(w);
        o().poly(&[[0.0, 0.0], [w - a, 0.0], [w, h / 2.0], [w - a, h], [0.0, h], [a, h / 2.0]])
    })).size(160.0, 90.0).with(&[(HeadLength, 40.0)]).r(0.0).text(0.25, 0.1, 0.8, 0.9),
    new("arrow-bent", "Bent arrow", Arrows, "turn corner", Form::Box(|w, h, p| {
        let b = p[0] / 200.0 * w.min(h);
        let s = p[1] / 100.0 * b;
        o().poly(&[[0.0, h], [0.0, b - s / 2.0], [w - b, b - s / 2.0], [w - b, 0.0], [w, b], [w - b, 2.0 * b], [w - b, b + s / 2.0], [s, b + s / 2.0], [s, h]])
    })).with(&[(HeadLength, 50.0), (Shaft, 50.0)]).r(0.0).bare(),
    new("arrow-u-turn", "U-turn arrow", Arrows, "back return", Form::Box(|w, h, p| {
        let b = p[0] / 200.0 * w.min(h);
        let s = p[1] / 100.0 * b;
        o().poly(&[[0.0, h], [0.0, 0.0], [w - b + s / 2.0, 0.0], [w - b + s / 2.0, h - b], [w, h - b], [w - b, h], [w - 2.0 * b, h - b],
            [w - b - s / 2.0, h - b], [w - b - s / 2.0, s], [s, s], [s, h]])
    })).with(&[(HeadLength, 50.0), (Shaft, 50.0)]).r(0.0).bare(),
    new("arrow-circular", "Circular arrow", Arrows, "refresh cycle rotate loop", Form::Box(|w, h, p| {
        let (ro, ri): (f64, f64) = (0.85, 0.85 * (1.0 - p[2] / 100.0));
        let end = p[0] + (p[1] - 28.0).max(5.0);
        let at = |r: f64, deg: f64| { let (s, c) = deg.to_radians().sin_cos(); [r * c, r * s] };
        let (a, tip, b) = (at((ro + 0.15).min(1.0), end), at((ro + ri) / 2.0, end + 28.0), at((ri - 0.15).max(0.0), end));
        o().arc([0.0; 2], [ro, ro], p[0], end).l(a[0], a[1]).l(tip[0], tip[1]).l(b[0], b[1])
            .arc([0.0; 2], [ri, ri], end, p[0]).z()
            .map(|[x, y]| [(x + 1.0) * w / 2.0, (y + 1.0) * h / 2.0])
    })).with(&[(Start, -90.0), (Sweep, 290.0), (Thick, 30.0)]).bare(),
    // Polygons.
    new("polygon", "Polygon", Polygons, "sides custom", Form::Box(|w, h, p| regular(w, h, p[0] as usize, -90.0))).with(&[(Sides, 6.0)]).r(0.0).text(0.2, 0.2, 0.8, 0.8),
    new("pentagon", "Pentagon", Polygons, "five", Form::Box(|w, h, _| regular(w, h, 5, -90.0))).r(0.0).text(0.2, 0.25, 0.8, 0.9),
    new("hexagon", "Hexagon", Polygons, "six", Form::Box(|w, h, _| regular(w, h, 6, 0.0))).size(140.0, 120.0).r(0.0).text(0.2, 0.15, 0.8, 0.85),
    new("heptagon", "Heptagon", Polygons, "seven", Form::Box(|w, h, _| regular(w, h, 7, -90.0))).r(0.0).text(0.2, 0.2, 0.8, 0.8),
    new("octagon", "Octagon", Polygons, "eight stop", Form::Box(|w, h, _| regular(w, h, 8, -112.5))).r(0.0).text(0.15, 0.15, 0.85, 0.85),
    new("decagon", "Decagon", Polygons, "ten", Form::Box(|w, h, _| regular(w, h, 10, -90.0))).r(0.0).text(0.15, 0.15, 0.85, 0.85),
    new("dodecagon", "Dodecagon", Polygons, "twelve", Form::Box(|w, h, _| regular(w, h, 12, -105.0))).r(0.0).text(0.15, 0.15, 0.85, 0.85),
    new("freeform", "Freeform polygon", Polygons, "custom draw points path", Form::Points { closed: true }).r(0.0).text(0.2, 0.2, 0.8, 0.8),
    // Stars.
    new("star", "Star", Stars, "custom points favorite", Form::Box(|w, h, p| star(w, h, p[0], p[1]))).with(&[(Points, 5.0), (Depth, 62.0)]).r(0.0).text(0.3, 0.35, 0.7, 0.7),
    new("star-4", "Four-point star", Stars, "", Form::Box(|w, h, p| star(w, h, 4.0, p[0]))).with(&[(Depth, 62.0)]).r(0.0).text(0.35, 0.35, 0.65, 0.65),
    new("star-6", "Six-point star", Stars, "david", Form::Box(|w, h, p| star(w, h, 6.0, p[0]))).with(&[(Depth, 42.0)]).r(0.0).text(0.25, 0.3, 0.75, 0.7),
    new("star-8", "Eight-point star", Stars, "", Form::Box(|w, h, p| star(w, h, 8.0, p[0]))).with(&[(Depth, 35.0)]).r(0.0).text(0.25, 0.25, 0.75, 0.75),
    new("star-12", "Twelve-point star", Stars, "", Form::Box(|w, h, p| star(w, h, 12.0, p[0]))).with(&[(Depth, 28.0)]).r(0.0).text(0.22, 0.22, 0.78, 0.78),
    new("burst", "Burst", Stars, "explosion sale", Form::Box(|w, h, p| star(w, h, p[0], p[1]))).with(&[(Points, 20.0), (Depth, 22.0)]).r(0.0).text(0.2, 0.2, 0.8, 0.8),
    new("seal", "Seal", Stars, "badge scallop stamp", Form::Box(|w, h, p| {
        let n = p[0] as usize;
        let at = |r: f64, deg: f64| { let (s, c) = deg.to_radians().sin_cos(); [r * c, r * s] };
        let step = 360.0 / n as f64;
        let first = at(0.88, 0.0);
        (0..n).fold(o().m(first[0], first[1]), |o, i| {
            let from = step * i as f64;
            o.c(at(1.08, from + step * 0.25), at(1.08, from + step * 0.75), at(0.88, from + step))
        }).z().fit(w, h)
    })).with(&[(Teeth, 16.0)]).text(0.18, 0.18, 0.82, 0.82),
    new("sparkle", "Sparkle", Stars, "shine ai twinkle", Form::Svg("M50 0C54 32 68 46 100 50C68 54 54 68 50 100C46 68 32 54 0 50C32 46 46 32 50 0Z")).bare(),
    // Flowchart.
    new("flow-process", "Process", Flowchart, "flowchart step", Form::Box(rect)).size(120.0, 80.0).r(0.0),
    new("flow-alternate", "Alternate process", Flowchart, "flowchart", Form::Box(rect)).size(120.0, 80.0).r(14.0),
    new("flow-decision", "Decision", Flowchart, "flowchart if branch", Form::Box(rhombus)).size(140.0, 100.0).r(0.0).text(0.25, 0.25, 0.75, 0.75),
    new("flow-terminator", "Start / End", Flowchart, "flowchart terminal", Form::Box(capsule)).size(140.0, 56.0),
    new("flow-data", "Data", Flowchart, "flowchart input output", Form::Box(parallelogram)).size(120.0, 80.0).with(&[(Slant, 20.0)]).r(0.0).text(0.2, 0.08, 0.8, 0.92),
    new("flow-document", "Document", Flowchart, "flowchart page file", Form::Svg("M0 0H100V84C75 70 62 78 50 86C36 96 18 100 0 90Z")).size(120.0, 80.0).text(0.06, 0.06, 0.94, 0.75),
    new("flow-documents", "Documents", Flowchart, "flowchart files stack", Form::Svg("M0 16H88V86C66 74 55 80 44 87C32 95 16 99 0 91ZM6 16V8H94V80L88 81V16ZM12 8V0H100V72L94 73V8Z")).size(120.0, 80.0).text(0.05, 0.2, 0.82, 0.75),
    new("flow-predefined", "Predefined process", Flowchart, "flowchart subroutine", Form::Svg("M0 0H100V100H0ZM12 0V100M88 0V100")).size(120.0, 80.0).text(0.15, 0.08, 0.85, 0.92),
    new("flow-storage", "Internal storage", Flowchart, "flowchart memory", Form::Svg("M0 0H100V100H0ZM12 0V100M0 14H100")).size(120.0, 80.0).text(0.16, 0.18, 0.95, 0.95),
    new("flow-manual-input", "Manual input", Flowchart, "flowchart keyboard", Form::Svg("M0 25L100 0V100H0Z")).size(120.0, 80.0).r(0.0).text(0.06, 0.3, 0.94, 0.94),
    new("flow-manual-operation", "Manual operation", Flowchart, "flowchart", Form::Svg("M0 0H100L80 100H20Z")).size(120.0, 80.0).r(0.0).text(0.2, 0.06, 0.8, 0.94),
    new("flow-preparation", "Preparation", Flowchart, "flowchart setup", Form::Svg("M20 0H80L100 50L80 100H20L0 50Z")).size(120.0, 80.0).r(0.0).text(0.18, 0.08, 0.82, 0.92),
    new("flow-connector", "On-page connector", Flowchart, "flowchart circle", Form::Box(ellipse)).size(56.0, 56.0).equal().text(0.15, 0.15, 0.85, 0.85),
    new("flow-offpage", "Off-page connector", Flowchart, "flowchart", Form::Svg("M0 0H100V70L50 100L0 70Z")).size(80.0, 80.0).r(0.0).text(0.08, 0.06, 0.92, 0.7),
    new("flow-database", "Database", Flowchart, "flowchart cylinder disk storage", Form::Box(|w, h, p| {
        let e = p[0] / 200.0 * h;
        let r = [w / 2.0, e];
        o().arc([w / 2.0, e], r, 180.0, 360.0).arc([w / 2.0, h - e], r, 0.0, 180.0).z().arc([w / 2.0, e], r, 180.0, 0.0)
    })).size(100.0, 110.0).with(&[(Fold, 25.0)]).text(0.08, 0.3, 0.92, 0.9),
    new("flow-delay", "Delay", Flowchart, "flowchart wait", Form::Svg("M0 0H50C78 0 100 22 100 50C100 78 78 100 50 100H0Z")).size(120.0, 80.0).text(0.06, 0.08, 0.8, 0.92),
    new("flow-display", "Display", Flowchart, "flowchart screen", Form::Svg("M0 50L18 0H80C91 0 100 22 100 50C100 78 91 100 80 100H18Z")).size(120.0, 80.0).text(0.18, 0.08, 0.88, 0.92),
    new("flow-stored-data", "Stored data", Flowchart, "flowchart", Form::Svg("M14 0H100C92 0 86 22 86 50C86 78 92 100 100 100H14C6 100 0 78 0 50C0 22 6 0 14 0Z")).size(120.0, 80.0).text(0.12, 0.08, 0.84, 0.92),
    new("flow-card", "Card", Flowchart, "flowchart punched", Form::Svg("M20 0H100V100H0V20Z")).size(120.0, 80.0).r(0.0),
    new("flow-tape", "Paper tape", Flowchart, "flowchart wave flag", Form::Svg("M0 12C17 0 33 0 50 12C67 24 83 24 100 12V88C83 100 67 100 50 88C33 76 17 76 0 88Z")).size(120.0, 80.0).text(0.06, 0.25, 0.94, 0.75),
    new("flow-merge", "Merge", Flowchart, "flowchart triangle", Form::Svg("M0 0H100L50 100Z")).size(80.0, 80.0).r(0.0).text(0.25, 0.06, 0.75, 0.5),
    new("flow-sort", "Sort", Flowchart, "flowchart", Form::Svg("M50 0L100 50L50 100L0 50ZM0 50H100")).size(80.0, 80.0).bare(),
    new("flow-collate", "Collate", Flowchart, "flowchart hourglass", Form::Svg("M0 0H100L50 50ZM50 50L100 100H0Z")).size(80.0, 80.0).bare(),
    new("flow-or", "Or", Flowchart, "flowchart logic", Form::Box(|w, h, p| {
        ellipse(w, h, p).m(w / 2.0, 0.0).l(w / 2.0, h).m(0.0, h / 2.0).l(w, h / 2.0)
    })).size(56.0, 56.0).equal().bare(),
    new("flow-sum", "Summing junction", Flowchart, "flowchart logic", Form::Box(|w, h, p| {
        let (a, b) = (0.1464, 0.8536);
        ellipse(w, h, p).m(w * a, h * a).l(w * b, h * b).m(w * b, h * a).l(w * a, h * b)
    })).size(56.0, 56.0).equal().bare(),
    // Callouts.
    new("speech", "Speech bubble", Callouts, "talk chat comment", Form::Box(speech)).size(160.0, 90.0).with(&[(TailX, 20.0), (TailY, 135.0)]).r(0.0),
    new("speech-round", "Rounded speech bubble", Callouts, "talk chat comment", Form::Box(speech)).size(160.0, 90.0).with(&[(TailX, 20.0), (TailY, 135.0)]).r(14.0),
    new("speech-oval", "Oval speech bubble", Callouts, "talk chat comment", Form::Box(|w, h, p| match tail(w, h, p) {
        Some((tip, at)) => o().arc([w / 2.0, h / 2.0], [w / 2.0, h / 2.0], at + 12.0, at + 348.0).l(tip[0], tip[1]).z(),
        None => ellipse(w, h, p),
    })).size(160.0, 90.0).with(&[(TailX, 20.0), (TailY, 125.0)]).text(0.15, 0.15, 0.85, 0.85),
    new("thought", "Thought bubble", Callouts, "think cloud dream", Form::Box(|w, h, p| {
        let mut cloud = Outline::svg(CLOUD).fit(w, h);
        if let Some((tip, at)) = tail(w, h, p) {
            let (sin, cos) = at.to_radians().sin_cos();
            let edge = [w / 2.0 * (1.0 + cos), h / 2.0 * (1.0 + sin)];
            for (t, r) in [(0.35, 0.08), (0.7, 0.055), (1.0, 0.035)] {
                let c = [0, 1].map(|k| edge[k] + (tip[k] - edge[k]) * t);
                cloud = cloud.ellipse(c, [r * w.min(h); 2]);
            }
        }
        cloud
    })).size(160.0, 90.0).with(&[(TailX, 10.0), (TailY, 140.0)]).text(0.2, 0.25, 0.8, 0.8),
    new("callout-line", "Line callout", Callouts, "note label", Form::Box(|w, h, p| {
        let tip = [p[0] / 100.0 * w, p[1] / 100.0 * h];
        let from = if tip[1] > h { [w / 2.0, h] } else if tip[1] < 0.0 { [w / 2.0, 0.0] } else if tip[0] < 0.0 { [0.0, h / 2.0] } else { [w, h / 2.0] };
        rect(w, h, p).m(from[0], from[1]).l(tip[0], tip[1])
    })).size(160.0, 90.0).with(&[(TailX, -20.0), (TailY, 150.0)]).r(0.0),
    new("shout", "Shout", Callouts, "comic bang", Form::Box(|w, h, p| star(w, h, 14.0, p[0]))).size(160.0, 110.0).with(&[(Depth, 30.0)]).r(0.0).text(0.22, 0.25, 0.78, 0.75),
    // Brackets.
    new("bracket-left", "Left bracket", Brackets, "square", Form::Box(|w, h, _| o().m(w, 0.0).l(0.0, 0.0).l(0.0, h).l(w, h))).size(30.0, 140.0).r(0.0).bare(),
    new("bracket-right", "Right bracket", Brackets, "square", Form::Box(|w, h, _| o().m(0.0, 0.0).l(w, 0.0).l(w, h).l(0.0, h))).size(30.0, 140.0).r(0.0).bare(),
    new("brackets", "Brackets", Brackets, "square pair", Form::Box(|w, h, p| {
        let u = p[0] / 100.0 * w;
        pair(w, || o().m(u, 0.0).l(0.0, 0.0).l(0.0, h).l(u, h))
    })).size(160.0, 100.0).with(&[(Curl, 10.0)]).r(0.0).text(0.15, 0.08, 0.85, 0.92),
    new("paren-left", "Left parenthesis", Brackets, "round", Form::Box(|w, h, _| o().arc([w, h / 2.0], [w, h / 2.0], 270.0, 90.0))).size(30.0, 140.0).bare(),
    new("paren-right", "Right parenthesis", Brackets, "round", Form::Box(|w, h, _| o().arc([0.0, h / 2.0], [w, h / 2.0], -90.0, 90.0))).size(30.0, 140.0).bare(),
    new("parens", "Parentheses", Brackets, "round pair", Form::Box(|w, h, p| {
        let u = p[0] / 100.0 * w;
        pair(w, || o().arc([u, h / 2.0], [u, h / 2.0], 270.0, 90.0))
    })).size(160.0, 100.0).with(&[(Curl, 12.0)]).text(0.15, 0.08, 0.85, 0.92),
    new("brace-left", "Left brace", Brackets, "curly", Form::Box(|w, h, _| brace(w, h))).size(30.0, 140.0).bare(),
    new("brace-right", "Right brace", Brackets, "curly", Form::Box(|w, h, _| brace(w, h).map(|[x, y]| [w - x, y]))).size(30.0, 140.0).bare(),
    new("braces", "Braces", Brackets, "curly pair", Form::Box(|w, h, p| {
        let u = p[0] / 100.0 * w;
        pair(w, || brace(u, h))
    })).size(160.0, 100.0).with(&[(Curl, 12.0)]).text(0.15, 0.08, 0.85, 0.92),
    // Symbols.
    new("heart", "Heart", Symbols, "love like", Form::Svg("M50 100C20 75 0 55 0 30C0 12 12 0 27 0C37 0 46 5 50 15C54 5 63 0 73 0C88 0 100 12 100 30C100 55 80 75 50 100Z")).text(0.15, 0.2, 0.85, 0.65),
    new("cloud", "Cloud", Symbols, "weather", Form::Svg(CLOUD)).size(140.0, 90.0).text(0.15, 0.35, 0.85, 0.85),
    new("lightning", "Lightning", Symbols, "bolt power flash", Form::Svg("M58 0L12 56H44L34 100L88 40H54L74 0Z")).r(0.0).bare(),
    new("moon", "Moon", Symbols, "night crescent", Form::Svg("M65 2C30 -6 0 18 0 50C0 82 30 106 65 98C45 90 32 72 32 50C32 28 45 10 65 2Z")).size(80.0, 120.0).bare(),
    new("sun", "Sun", Symbols, "day weather bright", Form::Box(|w, h, p| {
        let n = p[0] as usize;
        let at = |r: f64, deg: f64| { let (s, c) = deg.to_radians().sin_cos(); [r * c, r * s] };
        (0..n).fold(o().ellipse([0.0; 2], [0.5, 0.5]), |o, i| {
            let (deg, step) = (360.0 * i as f64 / n as f64, 360.0 / n as f64);
            o.poly(&[at(0.62, deg - step * 0.22), at(1.0, deg), at(0.62, deg + step * 0.22)])
        }).fit(w, h)
    })).with(&[(Teeth, 8.0)]).bare(),
    new("drop", "Drop", Symbols, "water teardrop", Form::Svg("M50 0C50 0 90 42 90 64C90 84 72 100 50 100C28 100 10 84 10 64C10 42 50 0 50 0Z")).size(90.0, 120.0).bare(),
    new("pin", "Location pin", Symbols, "map place marker", Form::Svg("M50 100C50 100 90 62 90 38C90 16 72 0 50 0C28 0 10 16 10 38C10 62 50 100 50 100ZM50 24C42 24 36 30 36 38C36 46 42 52 50 52C58 52 64 46 64 38C64 30 58 24 50 24Z")).size(90.0, 120.0).bare(),
    new("check", "Check mark", Symbols, "done tick yes", Form::Svg("M0 55L14 41L38 65L86 12L100 26L38 93Z")).size(120.0, 100.0).r(0.0).bare(),
    new("x-mark", "X mark", Symbols, "no wrong multiply close", Form::Svg("M15 0L50 35L85 0L100 15L65 50L100 85L85 100L50 65L15 100L0 85L35 50L0 15Z")).r(0.0).bare(),
    new("equals", "Equals", Symbols, "same math", Form::Svg("M0 0H100V35H0ZM0 65H100V100H0Z")).size(100.0, 60.0).r(0.0).bare(),
    new("ban", "Not allowed", Symbols, "forbidden stop no", Form::Box(|w, h, p| {
        ellipse(w, h, p).m(w * 0.1464, h * 0.1464).l(w * 0.8536, h * 0.8536)
    })).equal().bare(),
    new("shield", "Shield", Symbols, "security safe", Form::Svg("M50 0C65 10 82 14 100 14V50C100 75 80 92 50 100C20 92 0 75 0 50V14C18 14 35 10 50 0Z")).size(100.0, 120.0).text(0.15, 0.2, 0.85, 0.75),
    new("flag", "Flag", Symbols, "mark goal", Form::Svg("M0 0H8V6H100L80 33L100 60H8V100H0Z")).r(0.0).bare(),
    new("bookmark", "Bookmark", Symbols, "save ribbon", Form::Svg("M0 0H100V100L50 72L0 100Z")).size(70.0, 100.0).r(0.0).text(0.1, 0.05, 0.9, 0.65),
    new("tag", "Tag", Symbols, "label price", Form::Svg("M0 50L30 0H100V100H30ZM30 43C26 43 23 46 23 50C23 54 26 57 30 57C34 57 37 54 37 50C37 46 34 43 30 43Z")).size(140.0, 70.0).r(0.0).text(0.4, 0.1, 0.95, 0.9),
    new("home", "House", Symbols, "home building", Form::Svg("M50 0L100 45H86V100H14V45H0Z")).r(0.0).text(0.18, 0.48, 0.82, 0.95),
    new("person", "Person", Symbols, "user people account", Form::Svg("M50 0C36 0 26 11 26 25C26 39 36 50 50 50C64 50 74 39 74 25C74 11 64 0 50 0ZM0 100C0 72 20 58 50 58C80 58 100 72 100 100Z")).bare(),
    new("envelope", "Envelope", Symbols, "mail email letter", Form::Svg("M0 0H100V100H0ZM0 0L50 55L100 0")).size(130.0, 90.0).bare(),
    new("smile", "Smiley", Symbols, "face happy emoji", Form::Box(|w, h, p| {
        ellipse(w, h, p).ellipse([w * 0.35, h * 0.38], [w * 0.05, h * 0.07]).ellipse([w * 0.65, h * 0.38], [w * 0.05, h * 0.07])
            .arc([w / 2.0, h * 0.55], [w * 0.25, h * 0.25], 20.0, 160.0)
    })).equal().bare(),
    new("gear", "Gear", Symbols, "settings cog", Form::Box(|w, h, p| {
        let n = p[0] as usize;
        let inner = 1.0 - p[1] / 100.0;
        let step = 360.0 / n as f64;
        let points: Vec<[f64; 2]> = (0..n).flat_map(|i| {
            let at = step * i as f64 - 90.0;
            [(inner, -0.3), (1.0, -0.18), (1.0, 0.18), (inner, 0.3)].map(|(r, by)| {
                let (s, c) = (at + step * by).to_radians().sin_cos();
                [r * c, r * s]
            })
        }).collect();
        o().poly(&points).ellipse([0.0; 2], [0.35, 0.35]).fit(w, h)
    })).with(&[(Teeth, 10.0), (Depth, 22.0)]).equal().bare(),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_shape_draws_at_any_size_and_has_its_own_id() {
        assert!(CATALOG.len() >= 100, "{}", CATALOG.len());
        assert_eq!(CATALOG[RECT].id, "rect");
        let ids: HashSet<_> = CATALOG.iter().map(|e| e.id).collect();
        assert_eq!(ids.len(), CATALOG.len());
        for e in CATALOG {
            assert!(e.params.len() <= 3);
            for [w, h] in [[1.0, 1.0], [160.0, 90.0], [20.0, 900.0]] {
                let outline = match &e.form {
                    Form::Box(draw) => draw(w, h, &e.defaults()),
                    Form::Svg(data) => Outline::svg(data).fit(w, h),
                    _ => continue,
                };
                let mut rounded = outline.clone();
                rounded.round(12.0);
                for run in outline.flatten(0.1).iter().chain(&rounded.flatten(0.1)) {
                    assert!(run.points.len() > 1, "{}", e.id);
                    assert!(
                        run.points.iter().flatten().all(|v| v.is_finite()),
                        "{}",
                        e.id
                    );
                }
                assert_eq!(outline.0.iter().any(|c| c.closed), e.fills(), "{}", e.id);
            }
        }
    }

    #[test]
    fn search_puts_the_closest_name_first() {
        assert_eq!(found("arr")[0].id, "arrow");
        assert_eq!(found("if")[0].id, "flow-decision");
        assert!(found("speech round").iter().any(|e| e.id == "speech-round"));
        assert!(found("zzz").is_empty());
        assert_eq!(found("").len(), CATALOG.len());
    }
}
