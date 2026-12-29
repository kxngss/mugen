//! What is printed on a page's paper, as lines: the models of `paper_shader.wgsl` without the
//! screen.

use super::{End, Item, P, Paint, Path, Pen};
use crate::interface::theme::Theme;
use crate::pages::paper::{Model, Paper};
use crate::pages::paper_shader::Base;
use rune::Color;

/// Most lines or shapes a model may take. Closer ones are thinned out.
const MOST: f64 = 20_000.0;

struct Marks {
    area: [f64; 4],
    weight: f64,
    all: Vec<Item>,
}

impl Marks {
    /// The numbers whose lattice lines from `from` on, `every` apart, cross the area on an axis.
    fn steps(&self, axis: usize, from: f64, every: f64) -> impl Iterator<Item = f64> + use<> {
        let first = ((self.area[axis] - from) / every).floor() as i64;
        let last = ((self.area[axis + 2] - from) / every).ceil() as i64;
        (first..=last).map(|n| n as f64)
    }

    fn put(&mut self, path: Path, color: Color, share: f64) {
        self.pen(path, color, share, Pen::flat(self.weight));
    }

    fn pen(&mut self, path: Path, color: Color, share: f64, pen: Pen) {
        if !path.0.is_empty() {
            let paint = Paint::from(color.alpha(color.a * share as f32));
            self.all.push(Item::Line(path, pen, paint));
        }
    }

    /// Lines across the area, `every` apart, along the other axis from `ends`.
    fn lines(&self, axis: usize, from: f64, every: f64, ends: [f64; 2]) -> Path {
        let mut path = Path::default();
        for n in self.steps(axis, from, every) {
            let at = from + n * every;
            let put = |along: f64| -> P { if axis == 1 { [along, at] } else { [at, along] } };
            path.push(ends.map(put), false);
        }
        path
    }
}

/// The model of a paper over an area of the board, to be cut to the sheet.
pub fn marks(paper: &Paper, theme: &Theme, area: [f64; 4]) -> Vec<Item> {
    let [l, t, r, b] = area;
    let (w, h) = (r - l, b - t);
    let [mut cx, mut cy] = paper.cell;
    if !(cx > 0.0 && cy > 0.0 && w > 0.0 && h > 0.0) {
        return Vec::new();
    }
    while w / cx + h / cy > MOST || w * h / (cx * cy) > MOST * 20.0 {
        (cx, cy) = (cx * 2.0, cy * 2.0);
    }
    let base = Base::new(paper);
    let [ox, oy] = base.origin;
    let sheet = paper.sheet();
    let [left, top] = sheet.map_or([0.0; 2], |[l, t, ..]| [l, t]);
    let [left, head] = [left + base.margin[0], top + base.margin[1]];
    let (rule, accent) = (paper.rule(theme), paper.accent(theme));
    let mut m = Marks {
        area,
        weight: paper.weight,
        all: Vec::new(),
    };
    let across = [l, r];
    match paper.model {
        Model::None => {}
        Model::Dots => {
            let first = ox + ((l - ox) / cx).floor() * cx;
            let mut path = Path::default();
            for n in m.steps(1, oy, cy) {
                path.push([[first, oy + n * cy], [r + cx, oy + n * cy]], false);
            }
            let pen = Pen {
                dashes: vec![0.0, cx],
                ..Pen::round((1.5 * paper.weight).max(1.0))
            };
            m.pen(path, rule, 1.0, pen);
        }
        Model::Lines => m.put(m.lines(1, oy, cy, across), rule, 1.0),
        Model::Grid => {
            let mut path = m.lines(1, oy, cy, across);
            path.0.extend(m.lines(0, ox, cx, [t, b]).0);
            m.put(path, rule, 1.0);
        }
        Model::Graph => {
            for (every, share) in [(cx, 0.42), (cx * 5.0, 1.0)] {
                let mut path = m.lines(1, oy, every, across);
                path.0.extend(m.lines(0, ox, every, [t, b]).0);
                m.put(path, rule, share);
            }
        }
        Model::Cross => {
            let arm = (cx.min(cy) * 0.16).clamp(2.0, 12.0);
            let mut path = Path::default();
            for i in m.steps(0, ox, cx) {
                for j in m.steps(1, oy, cy) {
                    let [x, y] = [ox + i * cx, oy + j * cy];
                    path.push([[x - arm, y], [x + arm, y]], false);
                    path.push([[x, y - arm], [x, y + arm]], false);
                }
            }
            m.put(path, rule, 1.0);
        }
        Model::Isometric => {
            let mut path = m.lines(0, ox, cx * 0.866_025_4, [t, b]);
            for lean in [0.577_350_3, -0.577_350_3] {
                let ys = [l, r].map(|x| (x - ox) * lean);
                let (low, high) = (ys[0].min(ys[1]), ys[0].max(ys[1]));
                let first = ((t - oy - high) / cx).floor() as i64;
                let last = ((b - oy - low) / cx).ceil() as i64;
                for n in first..=last {
                    let y = oy + n as f64 * cx;
                    path.push([[l, y + ys[0]], [r, y + ys[1]]], false);
                }
            }
            m.put(path, rule, 1.0);
        }
        Model::Hexagons => {
            let (wide, tall) = (3.0 * cx, 3f64.sqrt() * cx);
            let mut path = Path::default();
            // Two lattices of cells, each with the three sides on its lower half.
            for half in [0.0, 0.5] {
                for i in m.steps(0, ox - wide, wide) {
                    for j in m.steps(1, oy - tall, tall) {
                        let x = ox + (i - 1.0 + half) * wide;
                        let y = oy + (j - 1.0 + half) * tall;
                        let [side, foot] = [cx / 2.0, y + tall / 2.0];
                        path.push(
                            [[x + cx, y], [x + side, foot], [x - side, foot], [x - cx, y]],
                            false,
                        );
                    }
                }
            }
            m.put(path, rule, 1.0);
        }
        Model::Pentagons => {
            let bar = 0.274_291_9;
            let mut path = Path::default();
            for i in m.steps(0, ox, cx) {
                for j in m.steps(1, oy, cx) {
                    let turned = (i + j).rem_euclid(2.0) > 0.5;
                    let at = |x: f64, y: f64| -> P {
                        let [x, y] = if turned { [y, x] } else { [x, y] };
                        [ox + (i + 0.5 + x) * cx, oy + (j + 0.5 + y) * cx]
                    };
                    path.push([at(-0.5, -0.5), at(-bar, 0.0), at(-0.5, 0.5)], false);
                    path.push([at(0.5, -0.5), at(bar, 0.0), at(0.5, 0.5)], false);
                    path.push([at(-bar, 0.0), at(bar, 0.0)], false);
                }
            }
            m.put(path, rule, 1.0);
        }
        Model::Notebook | Model::Cornell => {
            let cornell = paper.model == Model::Cornell;
            let foot = if cornell && sheet.is_some() {
                top + base.foot
            } else {
                b
            };
            let from = if cornell { left.max(l) } else { l };
            let mut path = Path::default();
            for n in m.steps(1, oy, cy) {
                let y = oy + n * cy;
                let in_reach = sheet.is_none() || y > head - 0.01;
                if in_reach && y <= foot + 0.01 {
                    path.push([[from, y], [r, y]], false);
                }
            }
            m.put(path, rule, 1.0);
            let from = if cornell && sheet.is_some() { head } else { t };
            let mut path = Path::poly([[left, from], [left, foot]], false);
            if cornell {
                path.push([[l, head], [r, head]], false);
                if sheet.is_some() {
                    path.push([[l, foot], [r, foot]], false);
                }
            }
            m.put(path, accent, 1.0);
        }
        Model::Handwriting => {
            let every = cy * 3.0;
            m.put(m.lines(1, oy, every, across), rule, 0.6);
            let dash = cy * 0.8;
            let first = ox + ((l - ox) / dash).floor() * dash + dash * 0.2;
            let pen = Pen {
                dashes: vec![dash * 0.6, dash * 0.4],
                ..Pen::flat(paper.weight)
            };
            m.pen(m.lines(1, oy + cy, every, [first, r]), rule, 0.6, pen);
            m.put(m.lines(1, oy + cy * 2.0, every, across), accent, 1.0);
        }
        Model::Music => {
            let tall = cy * 4.0;
            let every = tall + cx;
            let edge = base.margin[0];
            let ends = sheet.map_or(across, |[l, _, r, _]| [l + edge, r - edge]);
            let mut path = Path::default();
            for n in m.steps(1, oy, every) {
                let y = oy + n * every;
                let whole = sheet.is_none_or(|[_, t, _, b]| {
                    y >= t + base.margin[1] / 2.0 && y + tall <= b - base.margin[1] / 2.0
                });
                if !whole {
                    continue;
                }
                for j in 0..5 {
                    let y = y + f64::from(j) * cy;
                    path.push(ends.map(|x| [x, y]), false);
                }
                if sheet.is_some() {
                    // Closed at both ends.
                    for x in ends {
                        path.push([[x, y], [x, y + tall]], false);
                    }
                }
            }
            let pen = Pen {
                end: End::Square,
                ..Pen::flat(paper.weight)
            };
            m.pen(path, rule, 1.0, pen);
        }
        Model::Calligraphy => {
            m.put(m.lines(1, oy, cy, across), rule, 1.0);
            // 55 degrees, as broad-nib italics lean.
            let lean = 0.700_207_5;
            let start = ox + oy * lean;
            let first = ((l + t * lean - start) / cx).floor() as i64;
            let last = ((r + b * lean - start) / cx).ceil() as i64;
            let mut path = Path::default();
            for n in first..=last {
                let at = start + n as f64 * cx;
                path.push([[at - t * lean, t], [at - b * lean, b]], false);
            }
            m.put(path, rule, 0.5);
        }
        Model::Polar => {
            let far = [[l, t], [r, t], [r, b], [l, b]]
                .map(|[x, y]| (x - ox).hypot(y - oy))
                .into_iter()
                .fold(0.0, f64::max);
            let mut path = Path::default();
            for n in 1..=(far / cx).ceil() as u32 {
                path.circle([ox, oy], f64::from(n) * cx);
            }
            for n in 0..24 {
                let (sin, cos) = (f64::from(n) * std::f64::consts::PI / 12.0).sin_cos();
                let at = |r: f64| [ox + cos * r, oy + sin * r];
                path.push([at(cx), at(far.max(cx))], false);
            }
            m.put(path, rule, 1.0);
        }
    }
    m.all
}
