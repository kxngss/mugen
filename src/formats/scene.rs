//! A page as plain drawing steps: paths, runs of letters, pictures and groups of them. What is
//! written to a PDF, what is read from one and what becomes pixels all goes through these.

mod draw_objects;
mod letters;
mod paper_patterns;
pub mod pixels;
#[cfg(test)]
mod tests;
#[cfg(test)]
pub use tests::gallery;

#[cfg(test)]
pub use draw_objects::moved;
pub use draw_objects::{Painter, greyed, mix, ribbon, ribbons};
pub use letters::{Font, Glyph, Run, Sink};
pub use paper_patterns::marks;

use crate::object::frame::Frame;
use crate::object::image::Picture;
use crate::object::outline::{Outline, Seg};
use rune::Color;
use std::sync::Arc;

pub type P = [f64; 2];

/// Takes `[x, y]` to `[a x + c y + e, b x + d y + f]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix(pub [f64; 6]);

impl Matrix {
    pub const SAME: Self = Self([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    pub fn moved([x, y]: P) -> Self {
        Self([1.0, 0.0, 0.0, 1.0, x, y])
    }

    pub fn scaled([x, y]: P) -> Self {
        Self([x, 0.0, 0.0, y, 0.0, 0.0])
    }

    /// From a place around the middle of a frame to the board.
    pub fn of(frame: &Frame) -> Self {
        let (sin, cos) = frame.angle.sin_cos();
        let [x, y] = frame.flip.map(|f| if f { -1.0 } else { 1.0 });
        let [cx, cy] = frame.center;
        Self([cos * x, sin * x, -sin * y, cos * y, cx, cy])
    }

    pub fn at(&self, [x, y]: P) -> P {
        let [a, b, c, d, e, f] = self.0;
        [a * x + c * y + e, b * x + d * y + f]
    }

    /// `first`, and then this one.
    pub fn after(&self, first: &Self) -> Self {
        let [a, b, c, d, e, f] = first.0;
        let [m, n, o, p, ..] = self.0;
        let [x, y] = self.at([e, f]);
        Self([
            m * a + o * b,
            n * a + p * b,
            m * c + o * d,
            n * c + p * d,
            x,
            y,
        ])
    }

    pub fn area(&self) -> f64 {
        let [a, b, c, d, ..] = self.0;
        a * d - b * c
    }

    /// How much longer lines get, taken over all directions.
    pub fn scale(&self) -> f64 {
        self.area().abs().sqrt()
    }

    pub fn back(&self) -> Option<Self> {
        let [a, b, c, d, e, f] = self.0;
        let by = 1.0 / self.area();
        by.is_finite().then(|| {
            Self([
                d * by,
                -b * by,
                -c * by,
                a * by,
                (c * f - d * e) * by,
                (b * e - a * f) * by,
            ])
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Move(P),
    Line(P),
    Curve(P, P, P),
    Close,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path(pub Vec<Step>);

/// How far along the handles of a quarter circle lie.
const ROUND: f64 = 0.552_284_749_8;

impl Path {
    pub fn poly(points: impl IntoIterator<Item = P>, closed: bool) -> Self {
        let mut path = Self::default();
        path.push(points, closed);
        path
    }

    pub fn push(&mut self, points: impl IntoIterator<Item = P>, closed: bool) {
        for (i, p) in points.into_iter().enumerate() {
            self.0
                .push(if i == 0 { Step::Move(p) } else { Step::Line(p) });
        }
        if closed {
            self.0.push(Step::Close);
        }
    }

    pub fn rect([l, t, r, b]: [f64; 4]) -> Self {
        Self::poly([[l, t], [r, t], [r, b], [l, b]], true)
    }

    /// A box with round corners, from the top left on.
    pub fn rounded([l, t, r, b]: [f64; 4], radii: [f64; 4]) -> Self {
        let most = ((r - l).min(b - t) / 2.0).max(0.0);
        let radii = radii.map(|v| v.clamp(0.0, most));
        if radii == [0.0; 4] {
            return Self::rect([l, t, r, b]);
        }
        let corners = [[l, t], [r, t], [r, b], [l, b]];
        let mut path = Self::default();
        for i in 0..4 {
            let (at, radius) = (corners[i], radii[i]);
            let toward = |other: P, by: f64| -> P {
                let away = [other[0] - at[0], other[1] - at[1]];
                let long = away[0].hypot(away[1]).max(1e-12);
                [at[0] + away[0] / long * by, at[1] + away[1] / long * by]
            };
            let (before, after) = (corners[(i + 3) % 4], corners[(i + 1) % 4]);
            let from = toward(before, radius);
            path.0.push(if i == 0 {
                Step::Move(from)
            } else {
                Step::Line(from)
            });
            if radius > 0.0 {
                let handle = radius * (1.0 - ROUND);
                path.0.push(Step::Curve(
                    toward(before, handle),
                    toward(after, handle),
                    toward(after, radius),
                ));
            }
        }
        path.0.push(Step::Close);
        path
    }

    pub fn circle(&mut self, [x, y]: P, r: f64) {
        let k = r * ROUND;
        self.0.extend([
            Step::Move([x + r, y]),
            Step::Curve([x + r, y + k], [x + k, y + r], [x, y + r]),
            Step::Curve([x - k, y + r], [x - r, y + k], [x - r, y]),
            Step::Curve([x - r, y - k], [x - k, y - r], [x, y - r]),
            Step::Curve([x + k, y - r], [x + r, y - k], [x + r, y]),
            Step::Close,
        ]);
    }

    /// The contours of a shape's outline that are closed, or those that are not.
    pub fn of(outline: &Outline, closed: bool) -> Self {
        let mut path = Self::default();
        for contour in outline.0.iter().filter(|c| c.closed == closed) {
            path.0.push(Step::Move(contour.start));
            path.0.extend(contour.segs.iter().map(|seg| match *seg {
                Seg::Line(p) => Step::Line(p),
                Seg::Cubic(a, b, p) => Step::Curve(a, b, p),
            }));
            if closed {
                path.0.push(Step::Close);
            }
        }
        path
    }

    pub fn map(&self, place: impl Fn(P) -> P) -> Self {
        let map = |step: &Step| match *step {
            Step::Move(p) => Step::Move(place(p)),
            Step::Line(p) => Step::Line(place(p)),
            Step::Curve(a, b, p) => Step::Curve(place(a), place(b), place(p)),
            Step::Close => Step::Close,
        };
        Self(self.0.iter().map(map).collect())
    }

    pub fn placed(&self, by: &Matrix) -> Self {
        self.map(|p| by.at(p))
    }

    /// As straight lines no further than `slack` from the path, and which of them are closed.
    pub fn flat(&self, slack: f64) -> Vec<(Vec<P>, bool)> {
        let mut all: Vec<(Vec<P>, bool)> = Vec::new();
        let mut start = [0.0; 2];
        for step in &self.0 {
            // After closing, a path goes on from where it began.
            if !matches!(step, Step::Move(_) | Step::Close) && all.last().is_none_or(|run| run.1) {
                all.push((vec![start], false));
            }
            match *step {
                Step::Move(p) => {
                    start = p;
                    all.push((vec![p], false));
                }
                Step::Line(p) => {
                    if let Some((points, _)) = all.last_mut() {
                        points.push(p);
                    }
                }
                Step::Curve(a, b, p) => {
                    if let Some((points, _)) = all.last_mut() {
                        let from = points[points.len() - 1];
                        let bend = |u: P, v: P, w: P| {
                            (u[0] - 2.0 * v[0] + w[0]).hypot(u[1] - 2.0 * v[1] + w[1])
                        };
                        let most = bend(from, a, b).max(bend(a, b, p));
                        let steps = (most * 0.75 / slack.max(1e-9)).sqrt().ceil();
                        let steps = steps.clamp(1.0, 256.0);
                        for i in 1..=steps as u32 {
                            let t = f64::from(i) / steps;
                            points.push(on_curve([from, a, b, p], t));
                        }
                    }
                }
                Step::Close => {
                    if let Some(run) = all.last_mut() {
                        run.1 = true;
                    }
                }
            }
        }
        all
    }

    /// The upright box around it, handles included.
    pub fn bounds(&self) -> Option<[f64; 4]> {
        let points = self.0.iter().flat_map(|step| match *step {
            Step::Move(p) | Step::Line(p) => vec![p],
            Step::Curve(a, b, p) => vec![a, b, p],
            Step::Close => Vec::new(),
        });
        crate::object::frame::around(points)
    }
}

pub fn on_curve([a, b, c, d]: [P; 4], t: f64) -> P {
    let s = 1.0 - t;
    let [i, j, k, l] = [s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t];
    [0, 1].map(|n| a[n] * i + b[n] * j + c[n] * k + d[n] * l)
}

/// A colour and how much of it shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    pub rgb: u32,
    pub alpha: f64,
}

impl From<Color> for Tone {
    fn from(color: Color) -> Self {
        Self {
            rgb: crate::object::data::rgb(color),
            alpha: f64::from(color.a),
        }
    }
}

/// Colours along a line or from one circle to another.
#[derive(Clone, Debug, PartialEq)]
pub struct Ramp {
    pub from: P,
    pub to: P,
    /// The radii of the circles around both points.
    pub radii: Option<[f64; 2]>,
    /// From where the points are to the board.
    pub place: Matrix,
    /// At rising shares of the way. At least two.
    pub stops: Vec<(f64, Tone)>,
    /// Whether the colours at its ends go on past them.
    pub on: [bool; 2],
}

impl Ramp {
    pub fn tone(&self, t: f64) -> Tone {
        let next = self.stops.partition_point(|(at, _)| *at <= t);
        let last = self.stops.len() - 1;
        if next == 0 || next > last {
            return self.stops[next.min(last)].1;
        }
        let ((from, a), (to, b)) = (self.stops[next - 1], self.stops[next]);
        mixed(a, b, (t - from) / (to - from).max(1e-12))
    }
}

/// Some of the way from one tone to another, in the numbers colours are written with.
pub fn mixed(a: Tone, b: Tone, t: f64) -> Tone {
    let part = |by: u32| {
        let [a, b] = [a.rgb, b.rgb].map(|c| f64::from(c >> by & 255));
        ((a + (b - a) * t).round() as u32) << by
    };
    Tone {
        rgb: part(16) | part(8) | part(0),
        alpha: a.alpha + (b.alpha - a.alpha) * t,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Paint {
    Plain(Tone),
    Ramp(Arc<Ramp>),
}

impl From<Color> for Paint {
    fn from(color: Color) -> Self {
        Self::Plain(color.into())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Flat,
    Round,
    Square,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    Sharp,
    Round,
    Bevel,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pen {
    pub width: f64,
    pub end: End,
    pub corner: Corner,
    /// How far sharp corners may stand out, in widths.
    pub miter: f64,
    /// Lengths of dashes and gaps in turn, and where along them a line starts.
    pub dashes: Vec<f64>,
    pub start: f64,
}

impl Pen {
    pub fn round(width: f64) -> Self {
        Self {
            width,
            end: End::Round,
            corner: Corner::Round,
            miter: 10.0,
            dashes: Vec::new(),
            start: 0.0,
        }
    }

    pub fn flat(width: f64) -> Self {
        Self {
            end: End::Flat,
            ..Self::round(width)
        }
    }
}

/// How a group mixes with what lies under it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mix {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    Dodge,
    Burn,
    HardLight,
    SoftLight,
    Difference,
    Exclusion,
    Hue,
    Saturation,
    Color,
    Luminosity,
    /// Light on light, which only the board has.
    Add,
}

/// The inside of a path.
#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub path: Path,
    /// Whether what is inside twice is outside.
    pub even: bool,
}

/// Pixels as they are written down: straight sRGB with opacity, from the top left.
#[derive(Clone, Debug, PartialEq)]
pub struct Pixels {
    pub size: [usize; 2],
    pub rgba: Vec<u8>,
}

/// A picture and how it is shown.
#[derive(Clone)]
pub struct Photo {
    pub picture: Arc<Picture>,
    /// Shares cut off at the left, top, right and bottom.
    pub crop: [f64; 4],
    /// Brightness, contrast, saturation and warmth, from -1 to 1.
    pub adjust: [f64; 4],
    pub invert: bool,
    /// Shows large pixels as squares.
    pub hard: bool,
}

/// What only pixels can show.
#[derive(Clone)]
pub enum Soft {
    /// The shadow of some steps, moved and blurred.
    Shadow {
        of: Vec<Item>,
        by: P,
        blur: f64,
        tone: Tone,
    },
    /// Ink with soft edges, dabs or grain.
    Ink {
        stroke: Arc<crate::object::ink::Stroke>,
        tone: Tone,
        seed: u64,
    },
}

#[derive(Clone, Default)]
pub struct Group {
    pub items: Vec<Item>,
    pub alpha: f64,
    pub mix: Mix,
    pub clip: Vec<Area>,
    /// What is taken away where these cover it.
    pub holes: Vec<Item>,
    /// Shows it as much as these are opaque, or bright on black if `true`.
    pub mask: Option<(Vec<Item>, bool)>,
}

impl Group {
    pub fn of(items: Vec<Item>) -> Self {
        Self {
            items,
            alpha: 1.0,
            ..Self::default()
        }
    }

    pub fn bounds(&self) -> Option<[f64; 4]> {
        self.clip.iter().fold(bounds(&self.items), |all, area| {
            let ([l, t, r, b], [x, y, u, v]) = (all?, area.path.bounds()?);
            let left = [l.max(x), t.max(y), r.min(u), b.min(v)];
            (left[0] <= left[2] && left[1] <= left[3]).then_some(left)
        })
    }

    pub fn clipped(items: Vec<Item>, area: Area) -> Item {
        Item::Group(Box::new(Self {
            clip: vec![area],
            ..Self::of(items)
        }))
    }
}

#[derive(Clone)]
pub enum Item {
    Fill(Area, Paint),
    Line(Path, Pen, Paint),
    Letters(Arc<Run>),
    /// Fills the unit square of its place, the picture's top at 0.
    Photo(Photo, Matrix),
    Soft(Soft),
    Group(Box<Group>),
    /// Steps that are shared, somewhere else and at another size.
    Placed(Arc<Vec<Arc<Item>>>, Matrix),
}

impl Item {
    pub fn fill(path: Path, paint: impl Into<Paint>) -> Self {
        Self::Fill(Area { path, even: false }, paint.into())
    }

    /// The upright box around it on the board.
    pub fn bounds(&self) -> Option<[f64; 4]> {
        let grown =
            |b: Option<[f64; 4]>, by: f64| b.map(|[l, t, r, b]| [l - by, t - by, r + by, b + by]);
        match self {
            Self::Fill(area, _) => area.path.bounds(),
            Self::Line(path, pen, _) => {
                let sharp = pen.corner == Corner::Sharp && path.0.len() > 2;
                let by = if sharp { pen.miter.min(5.0) } else { 1.5 };
                grown(path.bounds(), pen.width / 2.0 * by)
            }
            Self::Letters(run) => run.bounds(),
            Self::Photo(_, place) => Path::rect([0.0, 0.0, 1.0, 1.0]).placed(place).bounds(),
            Self::Soft(Soft::Shadow { of, by, blur, .. }) => grown(bounds(of), blur * 1.5 + 1.0)
                .map(|[l, t, r, b]| [l + by[0], t + by[1], r + by[0], b + by[1]]),
            Self::Soft(Soft::Ink { stroke, .. }) => {
                let around = crate::object::frame::around(stroke.samples().iter().map(|s| [s[0], s[1]]));
                let nib = stroke.samples().iter().map(|s| s[2]).fold(0.0, f64::max);
                grown(around, nib + stroke.reach() + 1.0)
            }
            Self::Group(group) => group.clip.iter().fold(bounds(&group.items), |all, area| {
                let ([l, t, r, b], [x, y, u, v]) = (all?, area.path.bounds()?);
                let left = [l.max(x), t.max(y), r.min(u), b.min(v)];
                (left[0] <= left[2] && left[1] <= left[3]).then_some(left)
            }),
            Self::Placed(items, place) => {
                let all = items.iter().filter_map(|item| item.bounds());
                let all = all.reduce(crate::object::frame::join)?;
                Path::rect(all).placed(place).bounds()
            }
        }
    }
}

pub fn bounds(items: &[Item]) -> Option<[f64; 4]> {
    let all = items.iter().filter_map(Item::bounds);
    all.reduce(crate::object::frame::join)
}
