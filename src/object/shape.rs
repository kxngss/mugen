//! Shapes on the board: their geometry inside a frame, how they are painted, and lines that
//! stay attached to what they connect.

pub mod catalog;
pub mod label;
mod route;

pub use catalog::{CATALOG, Category, Entry, Form, Param, entry, found, known};
pub use route::{Bind, detach, ends, follow, remap, set_ends, snap_end, spots, walls};

use super::blend::Blend;
use super::frame::{Frame, View, around, join};
use super::outline::{Outline, Run, distance, trim_end};
use super::text::parts::Parts;
use super::{AlignX, AlignY, text};
use crate::canvas::page_morph::Thread;
use crate::tools::field::choices;
use rune::shape::{Area, FillRule, Gradient, LineJoin, Path};
use rune::{BlendMode, Color, El, LineCap, Shape, StrokeStyle, el};
use std::sync::{Arc, Mutex};

choices!(Fill { None = "None", Solid = "Solid", Gradient = "Gradient", Pattern = "Pattern" });
choices!(Ramp { Linear = "Linear", Radial = "Radial" });
choices!(Pattern {
    Lines = "Lines", Cross = "Crosshatch", Dots = "Dots", Checks = "Checks", Zigzag = "Zigzag",
    Waves = "Waves", Bricks = "Bricks",
});
choices!(Dash {
    Solid = "Solid", Dashed = "Dashed", Dotted = "Dotted", DashDot = "Dash-dot", Long = "Long",
    Custom = "Custom",
});
choices!(Cap { Round = "Round", Flat = "Flat", Square = "Square" });
choices!(Join { Round = "Round", Sharp = "Sharp", Bevel = "Bevel" });
choices!(
    /// What a line ends in. `Auto` is what the shape itself comes with.
    Head {
        Auto = "Auto", None = "None", Triangle = "Triangle", TriangleOpen = "Open triangle",
        Arrow = "Arrow", Barbed = "Barbed", Circle = "Circle", CircleOpen = "Open circle",
        Square = "Square", SquareOpen = "Open square", Diamond = "Diamond",
        DiamondOpen = "Open diamond", Bar = "Bar", Many = "Crow's foot", OneMany = "One or many",
        Half = "Half arrow",
    }
);

/// How a line gets from one end to the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Straight,
    Elbow,
    Curved,
}

/// Everything about a shape but its geometry. Lengths are board points, shares are percentages.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub fill: Fill,
    /// `None` colours follow the page's ink.
    pub color: Option<u32>,
    pub fill_opacity: f64,
    pub ramp: Ramp,
    pub color2: Option<u32>,
    pub ramp_angle: f64,
    pub balance: f64,
    pub spread: f64,
    pub pattern: Pattern,
    pub pattern_color: Option<u32>,
    pub pattern_back: bool,
    pub pattern_gap: f64,
    pub pattern_weight: f64,
    pub pattern_angle: f64,
    pub stroke: bool,
    pub stroke_color: Option<u32>,
    pub stroke_opacity: f64,
    pub width: f64,
    pub dash: Dash,
    pub dash_on: f64,
    pub dash_off: f64,
    pub cap: Cap,
    pub join: Join,
    pub head_start: Head,
    pub head_end: Head,
    pub head_size: f64,
    /// Room between a line's end and what it is attached to.
    pub gap: f64,
    /// Where an elbow turns or how far a curve swings, in percent.
    pub bend: f64,
    /// Where words on a line lie, in percent of the way along it.
    pub label_at: f64,
    pub label_side: label::Side,
    pub shadow: bool,
    pub shadow_color: Option<u32>,
    pub shadow_opacity: f64,
    pub shadow_blur: f64,
    pub shadow_x: f64,
    pub shadow_y: f64,
    pub opacity: f64,
    pub blend: Blend,
    /// The words inside.
    pub text: text::Look,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            fill: Fill::None,
            color: None,
            fill_opacity: 100.0,
            ramp: Ramp::Linear,
            color2: Some(crate::interface::theme::starter::FADE),
            ramp_angle: 90.0,
            balance: 50.0,
            spread: 100.0,
            pattern: Pattern::Lines,
            pattern_color: None,
            pattern_back: false,
            pattern_gap: 12.0,
            pattern_weight: 1.5,
            pattern_angle: 45.0,
            stroke: true,
            stroke_color: None,
            stroke_opacity: 100.0,
            width: 2.0,
            dash: Dash::Solid,
            dash_on: 4.0,
            dash_off: 3.0,
            cap: Cap::Round,
            join: Join::Round,
            head_start: Head::Auto,
            head_end: Head::Auto,
            head_size: 5.0,
            gap: 4.0,
            bend: 50.0,
            label_at: 50.0,
            label_side: label::Side::On,
            shadow: false,
            shadow_color: Some(0),
            shadow_opacity: 35.0,
            shadow_blur: 16.0,
            shadow_x: 0.0,
            shadow_y: 6.0,
            opacity: 100.0,
            blend: Blend::Normal,
            text: text::Look {
                size: 16.0,
                weight: 500.0,
                align: AlignX::Center,
                down: AlignY::Middle,
                sizing: text::Sizing::Fixed,
                padding: 8.0,
                ..text::Look::default()
            },
        }
    }
}

/// What a shape or a line in a mind map bears. `crate::tools::mind_map` keeps it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mind {
    /// What hangs on it is folded away.
    pub folded: bool,
    /// It is itself on a branch that is.
    pub away: bool,
}
crate::file::stored!(Mind { folded, away } or Self::default());

pub struct ShapeBody {
    pub entry: &'static Entry,
    /// The entry's parameters, in its order.
    pub values: [f64; 3],
    pub radius: f64,
    pub look: Look,
    /// Points of lines and freeform shapes, as shares of the frame from its centre.
    pub points: Vec<[f64; 2]>,
    pub binds: [Option<Bind>; 2],
    pub mind: Option<Mind>,
    pub words: String,
    pub parts: Parts,
    /// The words show in a field meanwhile, so a line only leaves room for them.
    pub unseen: bool,
    measured: Mutex<label::Measured>,
    /// At the detail of zoom 1, which bounds ask for all the time, and at the last other one.
    flat: Mutex<[Option<(Key, Arc<Flat>)>; 2]>,
}

type Key = ([f64; 2], i32);

/// The geometry at one size and detail, around the frame's centre.
pub struct Flat {
    pub runs: Vec<Run>,
    area: Option<Area>,
    pub heads: Vec<HeadPart>,
    /// How far any of it reaches past the frame.
    past: f64,
}

pub struct HeadPart {
    pub points: Vec<[f64; 2]>,
    pub closed: bool,
    pub filled: bool,
}

impl Clone for ShapeBody {
    /// The copy is usually about to change, so it works its geometry out anew.
    fn clone(&self) -> Self {
        Self {
            entry: self.entry,
            values: self.values,
            radius: self.radius,
            look: self.look.clone(),
            points: self.points.clone(),
            binds: self.binds,
            mind: self.mind,
            words: self.words.clone(),
            parts: self.parts.clone(),
            unseen: self.unseen,
            measured: Mutex::default(),
            flat: Mutex::default(),
        }
    }
}

impl crate::file::Stored for ShapeBody {
    fn store(&self) -> rune::rune_json::Value {
        let Self {
            entry,
            values,
            radius,
            look,
            points,
            binds,
            mind,
            words,
            parts,
            unseen: _,
            measured: _,
            flat: _,
        } = self;
        rune::rune_json::json!({
            "entry": entry.store(),
            "values": values.store(),
            "radius": radius.store(),
            "look": look.store(),
            "points": points.store(),
            "binds": binds.store(),
            "mind": mind.store(),
            "words": words.store(),
            "parts": parts.store(),
        })
    }

    fn restore(from: &rune::rune_json::Value) -> Option<Self> {
        fn get<T: crate::file::Stored>(from: &rune::rune_json::Value, key: &str) -> Option<T> {
            T::restore(from.get(key)?)
        }
        let mut shape = Self {
            values: get(from, "values")?,
            radius: get(from, "radius")?,
            points: get(from, "points")?,
            binds: get(from, "binds")?,
            // There were no mind maps at first.
            mind: from.get("mind").map_or(Some(None), crate::file::Stored::restore)?,
            words: get(from, "words")?,
            parts: get(from, "parts")?,
            ..Self::new(get(from, "entry")?, get(from, "look")?)
        };
        shape.parts.suit(&shape.words);
        Some(shape)
    }
}

impl Look {
    fn line_cap(&self) -> LineCap {
        match self.cap {
            _ if self.dash == Dash::Dotted => LineCap::Round,
            Cap::Round => LineCap::Round,
            Cap::Flat => LineCap::Butt,
            Cap::Square => LineCap::Square,
        }
    }

    /// Dashes and gaps in turn for a line `width` wide, given how long it is if it closes.
    pub fn dashes(&self, width: f64, closed: Option<f64>) -> Vec<f64> {
        let pattern: &[f64] = match self.dash {
            Dash::Solid => &[],
            Dash::Dashed => &[4.0, 3.0],
            Dash::Dotted => &[0.0, 2.0],
            Dash::DashDot => &[4.0, 2.5, 0.01, 2.5],
            Dash::Long => &[9.0, 4.0],
            Dash::Custom => &[self.dash_on, self.dash_off],
        };
        // Ends that stick out take from the gap what they add to the dash.
        let past = if self.line_cap() == LineCap::Butt {
            0.0
        } else {
            1.0
        };
        let sized = pattern.iter().enumerate().map(|(i, v)| {
            let v = if i % 2 == 0 {
                (v - past).max(0.01)
            } else {
                v + past
            };
            v * width
        });
        let mut dashes: Vec<f64> = sized.collect();
        let period: f64 = dashes.iter().sum();
        if let Some(total) = closed.filter(|total| *total > period && period > 0.0) {
            // A whole number of dashes, so they meet where the outline closes.
            let by = total / period / (total / period).round();
            dashes.iter_mut().for_each(|dash| *dash *= by);
        }
        dashes
    }
}

impl ShapeBody {
    pub fn new(entry: &'static Entry, look: Look) -> Self {
        Self {
            entry,
            values: entry.defaults(),
            radius: entry.radius.unwrap_or(0.0),
            look,
            points: Vec::new(),
            binds: [None; 2],
            mind: None,
            words: String::new(),
            parts: Parts::default(),
            unseen: false,
            measured: Mutex::default(),
            flat: Mutex::default(),
        }
    }

    /// Drops the worked out geometry after a change in place.
    pub fn stale(&mut self) {
        self.flat = Mutex::default();
    }

    pub fn stroked(&self) -> bool {
        self.look.stroke || !self.entry.fills()
    }

    /// What its ends look like, start and end.
    pub fn heads(&self) -> [Head; 2] {
        if !self.entry.has_ends() {
            return [Head::None; 2];
        }
        let own = match self.entry.form {
            Form::Line(_, heads) => heads,
            _ => [Head::None; 2],
        };
        let picked = [self.look.head_start, self.look.head_end];
        [0, 1].map(|i| {
            if picked[i] == Head::Auto {
                own[i]
            } else {
                picked[i]
            }
        })
    }

    pub fn outline(&self, size: [f64; 2]) -> Outline {
        let mut outline = self.sharp(size);
        if self.entry.radius.is_some() {
            outline.round(self.radius);
        }
        outline
    }

    /// The outline before its corners are rounded.
    fn sharp(&self, [w, h]: [f64; 2]) -> Outline {
        let centred = |o: Outline| o.map(|[x, y]| [x - w / 2.0, y - h / 2.0]);
        match &self.entry.form {
            Form::Box(_) | Form::Svg(_) if w < 1e-6 || h < 1e-6 => Outline::default(),
            Form::Box(draw) => centred(draw(w, h, &self.values)),
            Form::Svg(data) => centred(Outline::svg(data).fit(w, h)),
            Form::Line(..) | Form::Points { .. } => {
                let points: Vec<[f64; 2]> =
                    self.points.iter().map(|p| [p[0] * w, p[1] * h]).collect();
                match (&self.entry.form, &points[..]) {
                    (_, []) => Outline::default(),
                    (Form::Line(Route::Curved, _), [a, b, c, d]) => {
                        Outline::default().m(a[0], a[1]).c(*b, *c, *d)
                    }
                    (Form::Points { closed: true }, _) => Outline::default().poly(&points),
                    (_, [first, rest @ ..]) => rest
                        .iter()
                        .fold(Outline::default().m(first[0], first[1]), |o, p| {
                            o.l(p[0], p[1])
                        }),
                }
            }
        }
    }

    pub fn flat(&self, size: [f64; 2], zoom: f64) -> Arc<Flat> {
        let step = zoom.max(1e-6).log2().ceil() as i32;
        let mut kept = self.flat.lock().unwrap_or_else(|e| e.into_inner());
        let cache = &mut kept[usize::from(step != 0)];
        if let Some((key, flat)) = cache
            && *key == (size, step)
        {
            return flat.clone();
        }
        let scale = 2f64.powi(step);
        // Zoomed out, corners rounded by less than half a point look sharp and are slow to draw.
        let outline = if step < 0 && self.radius * scale <= 0.5 {
            self.sharp(size)
        } else {
            self.outline(size)
        };
        let mut runs = outline.flatten(0.1 / scale);
        runs.retain(|run| run.points.len() > 1);
        let closed: Vec<&Run> = runs.iter().filter(|run| run.closed).collect();
        let area = (!closed.is_empty()).then(|| area(&closed, None));
        let mut heads = Vec::new();
        if let Some(run) = runs.iter_mut().find(|run| !run.closed) {
            let kinds = self.heads();
            let total: f64 = run.points.windows(2).map(|p| distance(p[0], p[1])).sum();
            let mut length = self.look.head_size * self.look.width.max(1.5);
            let trims = kinds.map(|kind| trim(kind, length, self.look.width));
            // A line too short for its heads gets smaller ones.
            let fit = (total * 0.9 / (trims[0] + trims[1]).max(1e-9)).min(1.0);
            length *= fit;
            for (i, kind) in kinds.into_iter().enumerate() {
                if i == 0 {
                    run.points.reverse();
                }
                heads.extend(head(kind, length, &run.points));
                trim_end(&mut run.points, trims[i] * fit);
                if i == 0 {
                    run.points.reverse();
                }
            }
        }
        let past = around(
            runs.iter()
                .flat_map(|run| &run.points)
                .chain(heads.iter().flat_map(|head| &head.points))
                .copied(),
        )
        .map_or(0.0, |[l, t, r, b]| {
            let [w, h] = size.map(|v| v / 2.0);
            [-w - l, -h - t, r - w, b - h]
                .into_iter()
                .fold(0.0, f64::max)
        });
        let flat = Arc::new(Flat {
            runs,
            area,
            heads,
            past,
        });
        *cache = Some(((size, step), flat.clone()));
        flat
    }

    /// How far paint reaches past the frame.
    pub fn reach(&self, frame: &Frame) -> f64 {
        let look = &self.look;
        // Sharp corners stand out.
        let corner = if look.join == Join::Sharp { 2.5 } else { 0.5 };
        let stroke = if self.stroked() {
            look.width * corner
        } else {
            0.0
        };
        let shadow = if look.shadow {
            look.shadow_blur * 1.5 + look.shadow_x.abs().max(look.shadow_y.abs())
        } else {
            0.0
        };
        let words = if self.words.is_empty() {
            0.0
        } else if self.entry.is_path() {
            self.label_reach(frame)
        } else {
            self.look.text.size
        };
        self.flat(frame.size, 1.0).past + stroke.max(words) + shadow + 1.0
    }

    /// Whether it can be painted together with its neighbours.
    pub fn plain(&self) -> bool {
        (self.look.fill != Fill::Pattern || !self.entry.fills())
            && !self.look.shadow
            && self.words.is_empty()
    }

    pub fn paint(&self, shape: Shape, frame: &Frame, view: &View, ink: Color) -> Shape {
        let shape = self.paint_fill(shape, frame, view, ink);
        self.paint_stroke(shape, frame, view, ink)
    }

    fn paint_fill(&self, shape: Shape, frame: &Frame, view: &View, ink: Color) -> Shape {
        let look = &self.look;
        let flat = self.flat(frame.size, view.zoom);
        let Some(area) = flat.area.as_ref().filter(|_| self.entry.fills()) else {
            return shape;
        };
        let faded = |color: Option<u32>| {
            color
                .map_or(ink, Color::srgb)
                .alpha((look.fill_opacity / 100.0) as f32)
        };
        let area = || area.transformed(affine(frame, view));
        match look.fill {
            Fill::None => shape,
            Fill::Solid => shape.fill_area(&area(), faded(look.color)),
            Fill::Pattern if look.pattern_back => shape.fill_area(&area(), faded(look.color)),
            Fill::Pattern => shape,
            Fill::Gradient => {
                let stops = self.stops(ink);
                let [w, h] = frame.size;
                let gradient = match look.ramp {
                    Ramp::Linear => {
                        let (sin, cos) = look.ramp_angle.to_radians().sin_cos();
                        let k = ((w * cos).abs() + (h * sin).abs()) / 2.0;
                        let at = |k: f64| view.point(frame.to_world([cos * k, sin * k]));
                        Gradient::linear(at(-k), at(k), stops)
                    }
                    Ramp::Radial => {
                        let centre = view.point(frame.center);
                        let r = [w, h]
                            .map(|v| (v / 2.0 * look.spread / 100.0 * view.zoom).max(1e-3) as f32);
                        Gradient::radial(centre, r, stops).rotated(frame.angle as f32, centre)
                    }
                };
                shape.fill_area_gradient(&area(), gradient)
            }
        }
    }

    /// The colours of its gradient.
    pub fn stops(&self, ink: Color) -> [(f32, Color); 3] {
        let look = &self.look;
        let [a, b] = [look.color, look.color2].map(|color| {
            color
                .map_or(ink, Color::srgb)
                .alpha((look.fill_opacity / 100.0) as f32)
        });
        [
            (0.0, a),
            ((look.balance / 100.0) as f32, a.mix(b, 0.5)),
            (1.0, b),
        ]
    }

    fn paint_stroke(&self, mut shape: Shape, frame: &Frame, view: &View, ink: Color) -> Shape {
        if !self.stroked() {
            return shape;
        }
        let look = &self.look;
        let flat = self.flat(frame.size, view.zoom);
        let wide = look.width * view.zoom;
        // Thinner than half a point it fades instead.
        let width = wide.max(0.5) as f32;
        let color = look
            .stroke_color
            .map_or(ink, Color::srgb)
            .alpha((look.stroke_opacity / 100.0 * (wide / 0.5).min(1.0)) as f32);
        let place = |points: &[[f64; 2]]| -> Vec<[f32; 2]> {
            points
                .iter()
                .map(|&p| view.point(frame.to_world(p)))
                .collect()
        };
        for run in &flat.runs {
            let parted = self.parted(frame, &run.points);
            let whole = std::slice::from_ref(&run.points);
            for points in parted.as_deref().unwrap_or(whole) {
                shape = stroke(
                    shape,
                    place(points),
                    run.closed,
                    width,
                    look,
                    view.size,
                    color,
                );
            }
        }
        for part in &flat.heads {
            let points = place(&part.points);
            shape = if part.filled {
                shape.fill(points, color)
            } else {
                shape.stroke_styled(points, part.closed, width, StrokeStyle::new(), color)
            };
        }
        shape
    }

    /// The part of the frame words go in, as a frame of its own.
    pub fn text_frame(&self, frame: &Frame) -> Frame {
        if self.entry.is_path() {
            return self.label_frame(frame);
        }
        let [l, t, r, b] = self.entry.text;
        let [w, h] = frame.size;
        let middle = [((l + r) / 2.0 - 0.5) * w, ((t + b) / 2.0 - 0.5) * h];
        Frame {
            center: frame.to_world(middle),
            size: [(r - l) * w, (b - t) * h],
            angle: frame.angle,
            flip: [false; 2],
        }
    }

    /// What automatic text shows in: the page's ink, unless the fill would hide it.
    pub fn text_ink(&self, ink: Color) -> Color {
        let filled =
            self.look.fill == Fill::Solid && self.entry.fills() && self.look.fill_opacity > 50.0;
        if !filled {
            return ink;
        }
        let back = self.look.color.map_or(ink, Color::srgb).luminance();
        if (back - ink.luminance()).abs() > 0.35 {
            ink
        } else if back > 0.2 {
            Color::BLACK
        } else {
            Color::WHITE
        }
    }

    /// Everything, with what `paint` leaves out: patterns, a shadow and words.
    pub fn view(&self, frame: &Frame, view: &View, ink: Color) -> El {
        let look = &self.look;
        let sheet = || {
            el().absolute(0.0, 0.0)
                .size(view.size[0] as f32, view.size[1] as f32)
        };
        let mut body =
            sheet()
                .instant_changes()
                .shape(self.paint_fill(Shape::new(), frame, view, ink));
        if look.fill == Fill::Pattern && self.entry.fills() {
            let flat = self.flat(frame.size, view.zoom);
            let closed: Vec<Run> = flat
                .runs
                .iter()
                .filter(|run| run.closed)
                .map(|run| Run {
                    points: run
                        .points
                        .iter()
                        .map(|&p| view.point(frame.to_world(p)).map(f64::from))
                        .collect(),
                    closed: true,
                })
                .collect();
            let around = [-8.0, -8.0, view.size[0] + 8.0, view.size[1] + 8.0];
            let outside = area(&closed.iter().collect::<Vec<_>>(), Some(around));
            body = body.child(
                super::alone(sheet().shape(self.marks(frame, view, ink))).child(
                    sheet()
                        .shape(Shape::new().fill_area(&outside, Color::BLACK))
                        .blend_mode(BlendMode::DstOut),
                ),
            );
        }
        body = body.child(sheet().shape(self.paint_stroke(Shape::new(), frame, view, ink)));
        if !self.words.is_empty() && !self.unseen {
            let place = self.text_frame(frame);
            let [x, y] = view.point(place.center);
            let [w, h] = place.size.map(|v| (v * view.zoom) as f32);
            body = body.child(
                el().absolute(x - w / 2.0, y - h / 2.0)
                    .size(w, h)
                    .rotate(place.angle as f32)
                    .child(look.text.lay(
                        &self.words,
                        &self.parts,
                        place.size,
                        view.zoom,
                        self.text_ink(ink),
                        None,
                    )),
            );
        }
        if look.shadow {
            let z = view.zoom;
            body = body.drop_shadow(
                (look.shadow_x * z) as f32,
                (look.shadow_y * z) as f32,
                (look.shadow_blur * z) as f32,
                look.shadow_color
                    .map_or(ink, Color::srgb)
                    .alpha((look.shadow_opacity / 100.0) as f32),
            );
        }
        body
    }

    /// The pattern over the whole box, to be cut to the shape.
    fn marks(&self, frame: &Frame, view: &View, ink: Color) -> Shape {
        let look = &self.look;
        let color = self.pattern_ink(ink);
        let weight = (look.pattern_weight * view.zoom).max(0.5) as f32;
        let at = |p: &[f64; 2]| view.point(frame.to_world(*p));
        let mut corners = Vec::new();
        let mut shape = Shape::new();
        for line in self.pattern(frame.size, 3.0 / view.zoom) {
            shape = match &line[..] {
                [dot] => shape.segment(at(dot), at(dot), weight, LineCap::Round, color),
                [a, b] => shape.segment(at(a), at(b), weight, LineCap::Butt, color),
                [a, b, c, d] if look.pattern == Pattern::Checks => {
                    corners.extend([a, b, c, a, c, d].map(at));
                    shape
                }
                points => shape.stroke(points.iter().map(at).collect::<Vec<_>>(), weight, color),
            };
        }
        if corners.is_empty() {
            shape
        } else {
            shape.triangles(corners, [color])
        }
    }

    pub fn pattern_ink(&self, ink: Color) -> Color {
        let look = &self.look;
        look.pattern_color
            .map_or(ink, Color::srgb)
            .alpha((look.fill_opacity / 100.0) as f32)
    }

    /// The pattern's lines around the middle of the box, no closer than `near`: a dot has one
    /// point, and a check its four corners.
    pub fn pattern(&self, size: [f64; 2], near: f64) -> Vec<Vec<[f64; 2]>> {
        let look = &self.look;
        let reach = size[0].hypot(size[1]) / 2.0 + self.flat(size, 1.0).past;
        let mut gap = look.pattern_gap;
        // Too fine to see, or too many to draw.
        while gap < near || reach / gap > 60.0 {
            gap *= 2.0;
        }
        let (sin, cos) = look.pattern_angle.to_radians().sin_cos();
        let at = |x: f64, y: f64| [x * cos - y * sin, x * sin + y * cos];
        let n = (reach / gap).ceil() as i32;
        let mut all = Vec::new();
        for i in -n..=n {
            let y = f64::from(i) * gap;
            let odd = f64::from(i.rem_euclid(2));
            match look.pattern {
                Pattern::Lines => all.push(vec![at(-reach, y), at(reach, y)]),
                Pattern::Cross => {
                    all.push(vec![at(-reach, y), at(reach, y)]);
                    all.push(vec![at(y, -reach), at(y, reach)]);
                }
                Pattern::Dots => {
                    all.extend((-n..=n).map(|j| vec![at((f64::from(j) + odd / 2.0) * gap, y)]))
                }
                Pattern::Bricks => {
                    all.push(vec![at(-reach, y), at(reach, y)]);
                    all.extend((-n / 2 - 1..=n / 2 + 1).map(|j| {
                        let x = (f64::from(j) * 2.0 + odd) * gap;
                        vec![at(x, y), at(x, y + gap)]
                    }));
                }
                Pattern::Checks => {
                    all.extend((-n..=n).filter(|j| (i + j) % 2 == 0).map(|j| {
                        let x = f64::from(j) * gap;
                        vec![
                            at(x, y),
                            at(x + gap, y),
                            at(x + gap, y + gap),
                            at(x, y + gap),
                        ]
                    }));
                }
                Pattern::Zigzag | Pattern::Waves => {
                    let steps = if look.pattern == Pattern::Waves { 8 } else { 2 };
                    let line = (-n * steps..=n * steps).map(|k| {
                        let t = f64::from(k) / f64::from(steps);
                        let up = if steps == 2 {
                            f64::from(k.rem_euclid(2)) - 0.5
                        } else {
                            (t * std::f64::consts::TAU).sin() / 2.0
                        };
                        at(t * gap, y + up * gap / 2.0)
                    });
                    all.push(line.collect());
                }
            }
        }
        all
    }

    /// Whether a world point is on the paint, or within `slack` of a line. A shape without a
    /// fill is only its outline, so what lies inside it stays in reach.
    pub fn hit(&self, frame: &Frame, at: [f64; 2], slack: f64) -> bool {
        let p = frame.to_local(at);
        let flat = self.flat(frame.size, 1.0);
        let inside = || {
            flat.area
                .as_ref()
                .is_some_and(|area| area.contains(p.map(|v| v as f32)))
        };
        if (self.filled() || !self.stroked()) && inside() {
            return true;
        }
        if !self.words.is_empty() && self.text_frame(frame).contains(at, 0.0) {
            return true;
        }
        let near = self.look.width / 2.0 + slack;
        let runs = flat.runs.iter().map(|run| (&run.points, run.closed));
        let heads = flat.heads.iter().map(|part| (&part.points, part.closed));
        self.stroked()
            && runs.chain(heads).any(|(points, closed)| {
                points
                    .windows(2)
                    .any(|pair| off(p, pair[0], pair[1]) <= near)
                    || (closed && off(p, points[points.len() - 1], points[0]) <= near)
            })
    }

    pub fn lines(&self, frame: &Frame) -> Vec<Thread> {
        let r = if self.stroked() {
            self.look.width / 2.0
        } else {
            0.5
        };
        let flat = self.flat(frame.size, 1.0);
        let runs = flat.runs.iter().map(|run| (&run.points, run.closed));
        let heads = flat.heads.iter().map(|part| (&part.points, part.closed));
        runs.chain(heads)
            .map(|(points, closed)| {
                points
                    .iter()
                    .chain(points.first().filter(|_| closed))
                    .map(|&p| {
                        let [x, y] = frame.to_world(p);
                        [x, y, r]
                    })
                    .collect()
            })
            .collect()
    }

    pub fn line_color(&self) -> Option<u32> {
        if self.stroked() {
            self.look.stroke_color
        } else {
            self.look.color
        }
    }

    pub fn filled(&self) -> bool {
        self.look.fill != Fill::None && self.entry.fills()
    }

    /// The fill for small pictures, where a pattern is only a tint.
    pub fn fill_only(
        &self,
        shape: Shape,
        frame: &Frame,
        origin: [f64; 2],
        zoom: f64,
        ink: Color,
    ) -> Shape {
        let view = View {
            origin,
            zoom,
            size: [f64::INFINITY; 2],
        };
        if self.look.fill != Fill::Pattern {
            return self.paint_fill(shape, frame, &view, ink);
        }
        let tint = self.look.pattern_color.map_or(ink, Color::srgb).alpha(0.4);
        match &self.flat(frame.size, zoom).area {
            Some(area) if self.entry.fills() => {
                shape.fill_area(&area.transformed(affine(frame, &view)), tint)
            }
            _ => shape,
        }
    }

    /// Changes the frame to the tight box around `points`, given in the world.
    pub fn place(&mut self, frame: &mut Frame, points: &[[f64; 2]]) {
        let Some(bounds) = around(points.iter().copied()) else {
            return;
        };
        *frame = Frame::around(bounds);
        self.points = points
            .iter()
            .map(|&p| {
                let at = frame.to_local(p);
                [0, 1].map(|i| {
                    if frame.size[i] > 1e-9 {
                        at[i] / frame.size[i]
                    } else {
                        0.0
                    }
                })
            })
            .collect();
        self.stale();
    }

    /// Its points in the world, for lines and freeform shapes.
    pub fn world_points(&self, frame: &Frame) -> Vec<[f64; 2]> {
        self.points
            .iter()
            .map(|p| frame.to_world([p[0] * frame.size[0], p[1] * frame.size[1]]))
            .collect()
    }
}

/// From the frame to the screen, as x and y axes and an offset.
fn affine(frame: &Frame, view: &View) -> [f32; 6] {
    let (sin, cos) = frame.angle.sin_cos();
    let [fx, fy] = frame.flip.map(|f| if f { -view.zoom } else { view.zoom });
    let [x, y] = view.point(frame.center);
    [
        (cos * fx) as f32,
        (sin * fx) as f32,
        (-sin * fy) as f32,
        (cos * fy) as f32,
        x,
        y,
    ]
}

/// The inside of closed runs, or what is left of a rectangle around them.
fn area(runs: &[&Run], within: Option<[f64; 4]>) -> Area {
    let mut path = Path::new();
    let boxed = within.map(|[l, t, r, b]| {
        let far = runs
            .iter()
            .filter_map(|run| around(run.points.iter().copied()))
            .fold([l, t, r, b], join);
        let [l, t, r, b] = far;
        vec![
            [l - 8.0, t - 8.0],
            [r + 8.0, t - 8.0],
            [r + 8.0, b + 8.0],
            [l - 8.0, b + 8.0],
        ]
    });
    for points in runs.iter().map(|run| &run.points).chain(&boxed) {
        let mut points = points.iter().map(|p| p.map(|v| v as f32));
        if let Some(first) = points.next() {
            path = points
                .fold(path.move_to(first), |path, p| path.line_to(p))
                .close();
        }
    }
    Area::new(&path, FillRule::EvenOdd)
}

fn off(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = dx * dx + dy * dy;
    let t = if length > 0.0 {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p[0] - a[0] - dx * t).hypot(p[1] - a[1] - dy * t)
}

/// One run on screen, dashed as the look says.
fn stroke(
    mut shape: Shape,
    points: Vec<[f32; 2]>,
    closed: bool,
    width: f32,
    look: &Look,
    size: [f64; 2],
    color: Color,
) -> Shape {
    let cap = look.line_cap();
    let join = match look.join {
        Join::Round => LineJoin::Round,
        Join::Sharp => LineJoin::Miter,
        Join::Bevel => LineJoin::Bevel,
    };
    let style = StrokeStyle::new()
        .with_cap(cap)
        .with_join(join)
        .with_miter_limit(10.0);
    if look.dash == Dash::Solid {
        return shape.stroke_styled(points, closed, width, style, color);
    }
    let mut points = points;
    if closed {
        points.extend(points.first().copied());
    }
    let step = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let total: f32 = points.windows(2).map(|p| step(p[0], p[1])).sum();
    let dashes = look.dashes(f64::from(width), closed.then_some(f64::from(total)));
    let dashes: Vec<f32> = dashes.into_iter().map(|v| v as f32).collect();
    let style = style.with_dash_array(&dashes);
    if total < 6000.0 {
        return shape.stroke_styled(points, false, width, style, color);
    }
    // Zoomed far in, only the pieces near the window are worth cutting into dashes.
    let near = f64::from(width) * 12.0 + 64.0;
    let mut gone = 0.0_f64;
    for pair in points.windows(2) {
        let length = f64::from(step(pair[0], pair[1]));
        if let Some([from, to]) = clip(pair[0], pair[1], size, near) {
            let at = |t: f64| [0, 1].map(|i| pair[0][i] + (pair[1][i] - pair[0][i]) * t as f32);
            let offset = (gone + from * length) % f64::from(dashes.iter().sum::<f32>());
            shape = shape.stroke_styled(
                vec![at(from), at(to)],
                false,
                width,
                style.clone().with_dash_offset(offset as f32),
                color,
            );
        }
        gone += length;
    }
    shape
}

/// The part of a line inside a window grown by `near`, as shares of its length.
fn clip(a: [f32; 2], b: [f32; 2], size: [f64; 2], near: f64) -> Option<[f64; 2]> {
    let (mut from, mut to) = (0.0_f64, 1.0_f64);
    for i in 0..2 {
        let (start, by) = (f64::from(a[i]), f64::from(b[i] - a[i]));
        let (low, high) = (-near - start, size[i] + near - start);
        if by.abs() < 1e-9 {
            if low > 0.0 || high < 0.0 {
                return None;
            }
            continue;
        }
        let (enter, leave) = ((low / by).min(high / by), (low / by).max(high / by));
        (from, to) = (from.max(enter), to.min(leave));
    }
    (from < to).then_some([from, to])
}

/// How much shorter a line gets under a head.
fn trim(kind: Head, length: f64, width: f64) -> f64 {
    length
        * match kind {
            Head::Auto | Head::None | Head::Bar | Head::Many | Head::OneMany => 0.0,
            Head::Triangle => 0.9,
            Head::TriangleOpen | Head::DiamondOpen => 1.0,
            Head::Arrow | Head::Half => return width / 2.0,
            Head::Barbed => 0.65,
            Head::Circle => 0.4,
            Head::CircleOpen => 0.8,
            Head::Square => 0.35,
            Head::SquareOpen => 0.7,
            Head::Diamond => 0.5,
        }
}

/// A head at the end of `run`, pointing the way the last stretch of it goes.
fn head(kind: Head, l: f64, run: &[[f64; 2]]) -> Vec<HeadPart> {
    let (Some(&tip), true) = (run.last(), run.len() > 1) else {
        return Vec::new();
    };
    let mut back = run.to_vec();
    trim_end(&mut back, l);
    let from = back[back.len() - 1];
    let away = distance(from, tip).max(1e-9);
    let (dx, dy) = ((tip[0] - from[0]) / away, (tip[1] - from[1]) / away);
    let part = |points: &[[f64; 2]], closed: bool, filled: bool| HeadPart {
        points: points
            .iter()
            .map(|[x, y]| {
                [
                    tip[0] + (x * dx - y * dy) * l,
                    tip[1] + (x * dy + y * dx) * l,
                ]
            })
            .collect(),
        closed,
        filled,
    };
    let circle: Vec<[f64; 2]> = (0..32)
        .map(|i| {
            let (sin, cos) = (std::f64::consts::TAU * f64::from(i) / 32.0).sin_cos();
            [-0.4 + 0.4 * cos, 0.4 * sin]
        })
        .collect();
    let triangle = [[0.0, 0.0], [-1.0, 0.45], [-1.0, -0.45]];
    let square = [[0.0, 0.35], [-0.7, 0.35], [-0.7, -0.35], [0.0, -0.35]];
    let diamond = [[0.0, 0.0], [-0.5, 0.35], [-1.0, 0.0], [-0.5, -0.35]];
    let foot = [
        part(&[[0.0, 0.45], [-0.8, 0.0]], false, false),
        part(&[[0.0, -0.45], [-0.8, 0.0]], false, false),
    ];
    match kind {
        Head::Auto | Head::None => Vec::new(),
        Head::Triangle => vec![part(&triangle, true, true)],
        Head::TriangleOpen => vec![part(&triangle, true, false)],
        Head::Arrow => vec![part(&[[-0.8, 0.5], [0.0, 0.0], [-0.8, -0.5]], false, false)],
        Head::Half => vec![part(&[[0.0, 0.0], [-0.8, -0.5]], false, false)],
        Head::Barbed => vec![part(
            &[[0.0, 0.0], [-1.0, 0.45], [-0.7, 0.0], [-1.0, -0.45]],
            true,
            true,
        )],
        Head::Circle => vec![part(&circle, true, true)],
        Head::CircleOpen => vec![part(&circle, true, false)],
        Head::Square => vec![part(&square, true, true)],
        Head::SquareOpen => vec![part(&square, true, false)],
        Head::Diamond => vec![part(&diamond, true, true)],
        Head::DiamondOpen => vec![part(&diamond, true, false)],
        Head::Bar => vec![part(&[[0.0, 0.5], [0.0, -0.5]], false, false)],
        Head::Many => foot.into(),
        Head::OneMany => {
            let bar = part(&[[-1.0, 0.45], [-1.0, -0.45]], false, false);
            foot.into_iter().chain([bar]).collect()
        }
    }
}

/// A shape as a small picture, for the picker and the bar.
pub fn picture(entry: &'static Entry, size: [f32; 2], color: Color, width: f64) -> Shape {
    let look = Look {
        width,
        head_size: 5.0,
        ..Look::default()
    };
    let (body, frame, view) = fitted(entry, look, size, width);
    body.paint(Shape::new(), &frame, &view, color)
        .view_box(size[0], size[1])
}

/// A shape as it will be drawn, on a card of the page's `paper` that is cut out around it: the
/// card's edge, to lie under it, and its face.
pub fn card(
    entry: &'static Entry,
    own: &Look,
    size: [f32; 2],
    paper: Color,
    ink: Color,
) -> [Shape; 2] {
    const CUT: f64 = 5.0;
    let edge = Color::srgb(crate::interface::theme::prop::EDGE);
    let look = Look {
        width: 1.7,
        dash: Dash::default(),
        head_size: 5.0,
        pattern_gap: 4.0,
        pattern_weight: 1.0,
        fill_opacity: 100.0,
        stroke_opacity: 100.0,
        opacity: 100.0,
        ..own.clone()
    };
    let (body, frame, view) = fitted(entry, look, size, CUT / 2.0 + 0.6);
    // It follows the ink, which is the card's own colour here.
    let mut sheet = body.clone();
    sheet.look = Look {
        fill: Fill::Solid,
        width: CUT,
        join: Join::Round,
        ..Look::default()
    };
    let cut = |color: Color| {
        if entry.fills() {
            return sheet.paint(Shape::new(), &frame, &view, color);
        }
        // A line has nothing to cut around, so it lies on a square one.
        let [w, h] = size.map(|v| v - 0.5);
        let d = format!(
            "M4 0.5H{}Q{w} 0.5 {w} 4V{}Q{w} {h} {} {h}H4Q0.5 {h} 0.5 {}V4Q0.5 0.5 4 0.5Z",
            w - 3.5,
            h - 3.5,
            w - 3.5,
            h - 3.5,
        );
        Shape::new().fill_svg(&d, color)
    };
    let face = body.paint(cut(paper), &frame, &view, ink);
    [cut(edge), face].map(|shape| shape.view_box(size[0], size[1]))
}

/// A shape that fills a box but for `margin` on every side.
fn fitted(
    entry: &'static Entry,
    look: Look,
    [w, h]: [f32; 2],
    margin: f64,
) -> (ShapeBody, Frame, View) {
    let mut body = ShapeBody::new(entry, look);
    body.radius = body.radius.min(4.0);
    let room = [f64::from(w) - 2.0 * margin, f64::from(h) - 2.0 * margin];
    let mut frame = Frame::around([0.0, 0.0, 1.0, 1.0]);
    match entry.form {
        Form::Line(route, _) => {
            let points: &[[f64; 2]] = match route {
                Route::Straight => &[[0.05, 0.85], [0.95, 0.15]],
                Route::Elbow => &[[0.0, 0.85], [0.5, 0.85], [0.5, 0.15], [1.0, 0.15]],
                Route::Curved => &[[0.0, 0.85], [0.55, 0.85], [0.45, 0.15], [1.0, 0.15]],
            };
            body.place(
                &mut frame,
                &points
                    .iter()
                    .map(|p| [p[0] * room[0], p[1] * room[1]])
                    .collect::<Vec<_>>(),
            );
        }
        Form::Points { closed } => {
            let points: &[[f64; 2]] = if closed {
                &[
                    [0.1, 0.35],
                    [0.5, 0.0],
                    [0.65, 0.4],
                    [1.0, 0.3],
                    [0.8, 1.0],
                    [0.2, 0.9],
                ]
            } else {
                &[[0.0, 0.9], [0.3, 0.2], [0.6, 0.75], [1.0, 0.1]]
            };
            body.place(
                &mut frame,
                &points
                    .iter()
                    .map(|p| [p[0] * room[0], p[1] * room[1]])
                    .collect::<Vec<_>>(),
            );
        }
        _ => {
            let by = (room[0] / entry.size[0]).min(room[1] / entry.size[1]);
            frame.size = entry.size.map(|v| v * by);
            // Tails and the like count too.
            let past = body.flat(frame.size, 1.0).past;
            let least = frame.size[0].min(frame.size[1]);
            if past > 0.0 {
                frame.size = frame.size.map(|v| v * least / (least + 2.0 * past));
            }
        }
    }
    frame.center = [0.0; 2];
    let view = View {
        origin: [f64::from(w) / 2.0, f64::from(h) / 2.0],
        zoom: 1.0,
        size: [f64::from(w), f64::from(h)],
    };
    (body, frame, view)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxed(id: &str, look: Look) -> (ShapeBody, Frame) {
        (
            ShapeBody::new(entry(id), look),
            Frame::around([0.0, 0.0, 100.0, 60.0]),
        )
    }

    #[test]
    fn an_empty_shape_is_only_its_outline() {
        let (mut body, frame) = boxed("rect", Look::default());
        assert!(body.hit(&frame, [0.5, 30.0], 0.0) && !body.hit(&frame, [50.0, 30.0], 5.0));
        body.look.fill = Fill::Solid;
        assert!(body.hit(&frame, [50.0, 30.0], 0.0));
        let (ring, frame) = boxed(
            "ring",
            Look {
                fill: Fill::Solid,
                ..Look::default()
            },
        );
        assert!(!ring.hit(&frame, [50.0, 30.0], 0.0) && ring.hit(&frame, [8.0, 30.0], 0.0));
    }

    #[test]
    fn a_callout_reaches_out_to_its_tail() {
        let (body, frame) = boxed("speech", Look::default());
        assert!(body.reach(&frame) > 20.0);
        assert!(boxed("rect", Look::default()).0.reach(&frame) < 4.0);
    }

    #[test]
    fn arrowheads_shorten_the_line_and_fit_short_ones() {
        let mut body = ShapeBody::new(entry("arrow"), Look::default());
        let mut frame = Frame::around([0.0; 4]);
        body.place(&mut frame, &[[0.0, 0.0], [100.0, 0.0]]);
        let flat = body.flat(frame.size, 1.0);
        assert_eq!(flat.heads.len(), 1);
        let end = flat.runs[0].points.last().unwrap()[0];
        assert!((end - 41.0).abs() < 1e-6, "{end}");
        body.place(&mut frame, &[[0.0, 0.0], [4.0, 0.0]]);
        let flat = body.flat(frame.size, 1.0);
        assert!(flat.runs[0].points.last().unwrap()[0] > flat.runs[0].points[0][0]);
    }

    #[test]
    fn every_shape_paints_in_every_style() {
        let view = View {
            origin: [10.0, 10.0],
            zoom: 2.0,
            size: [400.0, 300.0],
        };
        for one in CATALOG {
            for fill in Fill::ALL {
                let mut look = Look {
                    fill: *fill,
                    dash: Dash::ALL[*fill as usize],
                    shadow: true,
                    ..Look::default()
                };
                look.pattern = Pattern::ALL[one.name.len() % Pattern::ALL.len()];
                let mut body = ShapeBody::new(one, look);
                let mut frame = Frame::around([0.0, 0.0, 100.0, 60.0]);
                if matches!(one.form, Form::Line(..) | Form::Points { .. }) {
                    body.place(
                        &mut frame,
                        &[[0.0, 0.0], [50.0, 0.0], [50.0, 40.0], [90.0, 40.0]],
                    );
                }
                assert!(
                    !body
                        .paint(Shape::new(), &frame, &view, Color::BLACK)
                        .is_empty(),
                    "{}",
                    one.id
                );
                body.words = "Words".into();
                let _ = body.view(&frame, &view, Color::BLACK);
                assert!(!body.lines(&frame).is_empty());
            }
            assert!(!picture(one, [28.0, 24.0], Color::BLACK, 1.3).is_empty());
            let look = Look::default();
            let card = card(one, &look, [24.0; 2], Color::WHITE, Color::BLACK);
            assert!(card.iter().all(|part| !part.is_empty()));
        }
    }

    #[test]
    fn a_long_dashed_line_is_cut_to_the_window() {
        assert_eq!(
            clip([-100.0, 5.0], [100.0, 5.0], [10.0, 10.0], 0.0),
            Some([0.5, 0.55])
        );
        assert_eq!(clip([0.0, 50.0], [9.0, 50.0], [10.0, 10.0], 0.0), None);
    }

    #[test]
    fn words_stay_readable_on_a_fill() {
        let (body, _) = boxed(
            "rect",
            Look {
                fill: Fill::Solid,
                ..Look::default()
            },
        );
        assert_eq!(body.text_ink(Color::BLACK), Color::WHITE);
        assert_eq!(
            boxed("rect", Look::default()).0.text_ink(Color::BLACK),
            Color::BLACK
        );
    }
}
