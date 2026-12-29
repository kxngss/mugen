//! What lies on a page: ink, text, shapes, pictures, tables, formulas, graphs and sounds, each in a frame that moves,
//! scales, turns and mirrors it. Objects are shared and never changed in place: an edit makes a new one, so undo
//! only holds on to the old.

pub mod audio;
pub(crate) mod blend;
pub mod data;
pub(crate) mod frame;
pub mod graph;
pub mod image;
pub mod ink;
pub mod link;
pub mod math;
pub mod outline;
pub mod shape;
pub mod text;

use crate::canvas::page_morph::Thread;
use crate::object::ink::Stroke;
use crate::tools::field::choices;
use audio::AudioBody;
use blend::{Blend, laid};
use data::DataBody;
use frame::{Frame, View, close, join};
use graph::GraphBody;
use image::ImageBody;
use link::Link;
use math::MathBody;
use rune::{Align, BlendMode, Color, El, LineCap, Shape, el};
use shape::ShapeBody;
use std::hash::{BuildHasher, RandomState};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock};
use text::TextBody;

/// A new number, for ids and for telling versions of an object apart. Every run counts from a
/// place of its own, as people who share a board must not give two things one id.
pub fn fresh() -> u64 {
    static NEXT: LazyLock<AtomicU64> = LazyLock::new(|| {
        let random = RandomState::new().hash_one(std::process::id());
        // Room for four billion in a run, and still a number that counts as positive with a sign.
        AtomicU64::new((random >> 33 << 32) + 1)
    });
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Where the eraser went through an object, in the world as it was then.
#[derive(Clone)]
pub struct Cut {
    pub path: Arc<Stroke>,
    /// The object's frame at that time, so the cut follows it from there.
    pub home: Frame,
}

#[derive(Clone)]
pub enum Body {
    /// Ink stays as it was drawn. `home` is its frame at that time.
    Ink {
        stroke: Arc<Stroke>,
        home: Frame,
    },
    Text(TextBody),
    Shape(ShapeBody),
    Image(ImageBody),
    Data(DataBody),
    Math(MathBody),
    Graph(GraphBody),
    Audio(AudioBody),
}

/// What kind of object it is, for filters and shared settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Ink,
    Text,
    Shape,
    Image,
    Data,
    Math,
    Graph,
    Audio,
}

impl Kind {
    /// Its place in a list with one switch for each kind. Graphs share that of formulas.
    pub fn place(self) -> usize {
        match self {
            Self::Graph => Self::Math as usize,
            Self::Audio => Self::Math as usize + 1,
            kind => kind as usize,
        }
    }
}

#[derive(Clone)]
pub struct Object {
    pub id: u64,
    /// Differs between any two versions of any objects, so a cached drawing is never stale.
    pub rev: u64,
    pub frame: Frame,
    pub body: Body,
    pub group: Option<u64>,
    pub locked: bool,
    pub cuts: Vec<Cut>,
    /// The layer it is on. One that its page does not have stands for the active one.
    pub layer: u64,
    /// Where all of it leads. Its words can have links of their own.
    pub link: Option<Link>,
    /// The marker it is hidden behind, or was before it was shown.
    pub veil: Option<Veil>,
    pub guard: Guard,
}

/// What a shared session has laid on an object. It means nothing outside one and is in no file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Guard {
    #[default]
    None,
    /// Only the host may touch or unlock it. It is locked too.
    Host,
    /// It stands in for somebody's note until the host reveals that.
    Cover,
}

/// What several objects are hidden behind together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Veil {
    pub set: u64,
    /// Whether they are hidden now.
    pub shut: bool,
}

impl Object {
    pub fn new(frame: Frame, body: Body) -> Self {
        Self {
            id: fresh(),
            rev: fresh(),
            frame,
            body,
            group: None,
            locked: false,
            cuts: Vec::new(),
            layer: 0,
            link: None,
            veil: None,
            guard: Guard::None,
        }
    }

    pub fn ink(stroke: Stroke) -> Self {
        let home = Frame::around(stroke.bounds());
        Self::new(
            home,
            Body::Ink {
                stroke: Arc::new(stroke),
                home,
            },
        )
    }

    /// Whether a marker stands in its place.
    pub fn marked(&self) -> bool {
        self.veil.is_some_and(|veil| veil.shut)
    }

    /// Whether it is on a branch of a mind map that is folded.
    pub fn folded(&self) -> bool {
        matches!(&self.body, Body::Shape(shape) if shape.mind.is_some_and(|mind| mind.away))
    }

    /// Whether it does not show, as it is behind a marker or folded away.
    pub fn veiled(&self) -> bool {
        self.marked() || self.folded()
    }

    /// A changed version of the same object.
    pub fn with(&self, change: impl FnOnce(&mut Self)) -> Arc<Self> {
        let mut next = self.clone();
        change(&mut next);
        if let Body::Shape(shape) = &mut next.body {
            shape.stale();
        }
        next.rev = fresh();
        Arc::new(next)
    }

    /// The same object without its words, or those of a cell, while they show in a field.
    pub fn wordless(&self, cell: Option<[usize; 2]>) -> Arc<Self> {
        self.with(|o| match &mut o.body {
            Body::Text(text) => text.words.clear(),
            Body::Shape(shape) if shape.entry.is_path() => shape.unseen = true,
            Body::Shape(shape) => shape.words.clear(),
            Body::Data(data) => data.hidden = cell,
            Body::Ink { .. } | Body::Image(_) | Body::Math(_) | Body::Graph(_) | Body::Audio(_) => {
            }
        })
    }

    /// A new object just like this one.
    pub fn copy(&self) -> Self {
        Self {
            id: fresh(),
            rev: fresh(),
            guard: Guard::None,
            ..self.clone()
        }
    }

    /// The styles of its words, if they can have any.
    pub fn parts(&self) -> Option<&text::parts::Parts> {
        match &self.body {
            Body::Text(text) => Some(&text.parts),
            Body::Shape(shape) => Some(&shape.parts),
            _ => None,
        }
    }

    /// Goes through its links and those of its words, and drops those `change` gives nothing for.
    pub fn relink(&mut self, change: impl Fn(&Link) -> Option<Link>) {
        self.link = self.link.as_ref().and_then(&change);
        match &mut self.body {
            Body::Text(text) => text.parts.relink(&change),
            Body::Shape(shape) => shape.parts.relink(&change),
            _ => {}
        }
    }

    /// The links in its words, each with the boxes around its words in the world.
    pub fn word_links(&self) -> Vec<(Link, Vec<[[f64; 2]; 4]>)> {
        if !self.parts().is_some_and(text::parts::Parts::linked) {
            return Vec::new();
        }
        let (mut frame, found) = match &self.body {
            Body::Text(text) => {
                let found = text.look.linked(&text.words, &text.parts, self.frame.size);
                (self.frame, found)
            }
            Body::Shape(shape) => {
                let frame = shape.text_frame(&self.frame);
                let look = &shape.look.text;
                (frame, look.linked(&shape.words, &shape.parts, frame.size))
            }
            _ => return Vec::new(),
        };
        // Words are never mirrored.
        frame.flip = [false; 2];
        let corners = |[x, y, w, h]: [f64; 4]| {
            [[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
                .map(|p| frame.to_world([0, 1].map(|i| p[i] - frame.size[i] / 2.0)))
        };
        let placed = |boxes: Vec<[f64; 4]>| boxes.into_iter().map(corners).collect();
        found
            .into_iter()
            .map(|(link, boxes)| (link, placed(boxes)))
            .collect()
    }

    pub fn kind(&self) -> Kind {
        match self.body {
            Body::Ink { .. } => Kind::Ink,
            Body::Text(_) => Kind::Text,
            Body::Shape(_) => Kind::Shape,
            Body::Image(_) => Kind::Image,
            Body::Data(_) => Kind::Data,
            Body::Math(_) => Kind::Math,
            Body::Graph(_) => Kind::Graph,
            Body::Audio(_) => Kind::Audio,
        }
    }

    /// The drawn ink where it lies now.
    pub fn stroke(&self) -> Option<Stroke> {
        match &self.body {
            Body::Ink { stroke, home } => Some(stroke.mapped(|p| self.frame.carry(home, p))),
            _ => None,
        }
    }

    fn opacity(&self) -> f32 {
        (match &self.body {
            Body::Ink { stroke, .. } => stroke.look.opacity,
            Body::Text(text) => text.look.opacity,
            Body::Shape(shape) => shape.look.opacity,
            Body::Image(image) => image.look.opacity,
            Body::Data(data) => data.look.opacity,
            Body::Math(math) => math.look.opacity,
            Body::Graph(graph) => graph.look.chart.opacity,
            Body::Audio(audio) => audio.look.opacity,
        } / 100.0) as f32
    }

    pub fn blend(&self) -> Blend {
        match &self.body {
            Body::Ink { stroke, .. } => stroke.look.blend,
            Body::Text(text) => text.look.blend,
            Body::Shape(shape) => shape.look.blend,
            Body::Image(image) => image.look.blend,
            Body::Data(data) => data.look.blend,
            Body::Math(math) => math.look.blend,
            Body::Graph(graph) => graph.look.chart.blend,
            Body::Audio(audio) => audio.look.blend,
        }
    }

    /// Its opacity in percent and how it blends, to change.
    pub fn look_mut(&mut self) -> (&mut f64, &mut Blend) {
        match &mut self.body {
            Body::Ink { stroke, .. } => {
                let look = &mut Arc::make_mut(stroke).look;
                (&mut look.opacity, &mut look.blend)
            }
            Body::Text(text) => (&mut text.look.opacity, &mut text.look.blend),
            Body::Shape(shape) => (&mut shape.look.opacity, &mut shape.look.blend),
            Body::Image(image) => (&mut image.look.opacity, &mut image.look.blend),
            Body::Data(data) => (&mut data.look.opacity, &mut data.look.blend),
            Body::Math(math) => (&mut math.look.opacity, &mut math.look.blend),
            Body::Graph(graph) => {
                let look = &mut graph.look.chart;
                (&mut look.opacity, &mut look.blend)
            }
            Body::Audio(audio) => (&mut audio.look.opacity, &mut audio.look.blend),
        }
    }

    /// How far paint reaches past the frame.
    fn reach(&self) -> f64 {
        match &self.body {
            Body::Ink { stroke, .. } => stroke.reach() * 2.0,
            Body::Text(text) => text.reach(),
            Body::Shape(shape) => shape.reach(&self.frame),
            Body::Image(image) => image.reach(),
            Body::Data(data) => data.reach(),
            Body::Math(math) => math.reach(),
            Body::Graph(graph) => graph.reach(),
            Body::Audio(audio) => audio.reach(),
        }
    }

    /// The upright world box around everything painted.
    pub fn bounds(&self) -> [f64; 4] {
        self.frame.bounds(self.reach())
    }

    /// Whether it can be folded into one drawing with its neighbours.
    pub fn plain(&self) -> bool {
        self.cuts.is_empty()
            && self.blend() == Blend::Normal
            && self.opacity() >= 1.0
            && match &self.body {
                Body::Ink { stroke, .. } => !stroke.look.needs_layer(),
                Body::Text(_)
                | Body::Image(_)
                | Body::Data(_)
                | Body::Math(_)
                | Body::Graph(_)
                | Body::Audio(_) => false,
                Body::Shape(shape) => shape.plain(),
            }
    }

    /// Adds a plain object's paint to `shape`. `ink` stands in for automatic colours.
    pub fn paint(&self, shape: Shape, view: &View, ink: Color) -> Shape {
        if !view.shows(self.bounds()) {
            return shape;
        }
        match &self.body {
            Body::Ink { stroke, home } => {
                if self.frame == *home {
                    stroke.draw(shape, view.origin, view.zoom, view.size, ink)
                } else {
                    stroke.mapped(|p| self.frame.carry(home, p)).draw(
                        shape,
                        view.origin,
                        view.zoom,
                        view.size,
                        ink,
                    )
                }
            }
            Body::Shape(body) => body.paint(shape, &self.frame, view, ink),
            Body::Text(_)
            | Body::Image(_)
            | Body::Data(_)
            | Body::Math(_)
            | Body::Graph(_)
            | Body::Audio(_) => shape,
        }
    }

    /// The object in a layer of its own, for what cannot be folded. `clip` is the part of the
    /// window the page shows in, and `bare` whether there may be nothing under it.
    pub fn layer(&self, view: &View, clip: [f64; 4], ink: Color, bare: bool) -> Option<El> {
        let [l, t, r, b] = view.rect(self.bounds());
        let rect = [
            l.max(clip[0]).floor(),
            t.max(clip[1]).floor(),
            r.min(clip[2]).ceil(),
            b.min(clip[3]).ceil(),
        ];
        if rect[2] <= rect[0] || rect[3] <= rect[1] {
            return None;
        }
        let size = [rect[2] - rect[0], rect[3] - rect[1]];
        let inner = View {
            origin: [view.origin[0] - rect[0], view.origin[1] - rect[1]],
            size,
            ..*view
        };
        let sheet = || el().absolute(0.0, 0.0).size(size[0] as f32, size[1] as f32);
        let body = match &self.body {
            Body::Ink { stroke, .. } => {
                let ink = sheet().shape(self.paint(Shape::new(), &inner, ink));
                match stroke.look.grain_layer(&inner, self.id) {
                    Some(grain) => alone(ink).child(
                        grain
                            .absolute(0.0, 0.0)
                            .size(size[0] as f32, size[1] as f32)
                            .blend_mode(BlendMode::DstOut),
                    ),
                    None => ink,
                }
            }
            Body::Text(text) => sheet().child(text.view(&self.frame, &inner, ink)),
            Body::Shape(shape) => sheet().child(shape.view(&self.frame, &inner, ink)),
            Body::Image(image) => sheet().child(image.view(&self.frame, &inner, ink)),
            Body::Data(data) => sheet().child(data.view(&self.frame, &inner, ink)),
            Body::Math(math) => sheet().child(math.view(&self.frame, &inner, ink)),
            Body::Graph(graph) => sheet().child(graph.view(&self.frame, &inner, ink)),
            Body::Audio(audio) => sheet().child(audio.view(self.id, &self.frame, &inner, ink)),
        };
        let cuts = (!self.cuts.is_empty()).then(|| {
            let shape = self.cuts.iter().fold(Shape::new(), |shape, cut| {
                cut.path.mapped(|p| self.frame.carry(&cut.home, p)).draw(
                    shape,
                    inner.origin,
                    inner.zoom,
                    inner.size,
                    Color::BLACK.alpha((cut.path.look.opacity / 100.0) as f32),
                )
            });
            sheet().shape(shape).blend_mode(BlendMode::DstOut)
        });
        let drawn = if cuts.is_some() {
            alone(sheet()).child(body).children(cuts)
        } else {
            body
        };
        let place = [rect[0], rect[1], size[0], size[1]].map(|v| v as f32);
        Some(laid(place, drawn, self.opacity(), self.blend(), bare))
    }

    /// Whether a world point is on it, or within `slack` of it.
    pub fn hit(&self, at: [f64; 2], slack: f64) -> bool {
        if !close(self.bounds(), at, slack) {
            return false;
        }
        match &self.body {
            Body::Ink { stroke, home } => {
                let by = self.frame.scale_from(home);
                let [x, y, _] = home.carry(&self.frame, [at[0], at[1], 0.0]);
                stroke.near([x, y], slack / (by[0] * by[1]).sqrt())
            }
            Body::Text(_)
            | Body::Image(_)
            | Body::Data(_)
            | Body::Math(_)
            | Body::Graph(_)
            | Body::Audio(_) => self.frame.contains(at, slack),
            Body::Shape(shape) => shape.hit(&self.frame, at, slack),
        }
    }

    /// Its lines in the world with their ink radius, for selecting, erasing, previews and page
    /// changes.
    pub fn lines(&self) -> Vec<Thread> {
        match &self.body {
            Body::Ink { .. } => self
                .stroke()
                .map(|stroke| stroke.thread([0.0; 2], 1.0))
                .into_iter()
                .collect(),
            Body::Text(text) => text.lines(&self.frame),
            Body::Shape(shape) => shape.lines(&self.frame),
            Body::Image(image) => image.lines(&self.frame),
            Body::Data(data) => data.lines(&self.frame),
            Body::Math(math) => math.lines(&self.frame),
            Body::Graph(graph) => graph.lines(&self.frame),
            Body::Audio(audio) => audio.lines(&self.frame),
        }
    }

    /// The colour its lines show in.
    pub fn color(&self, ink: Color) -> Color {
        self.own_color().map_or(ink, Color::srgb).alpha(self.opacity())
    }

    /// The same as it was chosen, or nothing where it follows the page's ink.
    pub fn own_color(&self) -> Option<u32> {
        match &self.body {
            Body::Ink { stroke, .. } => stroke.look.color,
            Body::Text(text) => text.look.color,
            Body::Shape(shape) => shape.line_color(),
            Body::Image(image) => Some(image.tone()),
            Body::Data(data) => data.look.text.color,
            Body::Math(math) => math.look.color,
            Body::Graph(graph) => graph.look.chart.text.color,
            Body::Audio(audio) => audio.look.color,
        }
    }

    /// A small picture of it, `zoom` as large, without the parts that need a layer.
    pub fn sketch(&self, mut shape: Shape, origin: [f64; 2], zoom: f64, ink: Color) -> Shape {
        let color = self.color(ink);
        shape = match &self.body {
            Body::Shape(body) => body.fill_only(shape, &self.frame, origin, zoom, ink),
            Body::Image(_) => {
                let corners = self.frame.corners();
                let at = |p: [f64; 2]| [0, 1].map(|i| (origin[i] + p[i] * zoom) as f32);
                shape.fill(corners.map(at).to_vec(), color)
            }
            Body::Data(data) => {
                shape = data.sketch(shape, &self.frame, origin, zoom, ink);
                // The outline of a chart is only there to be selected by.
                if !data.is_table() {
                    return shape;
                }
                shape
            }
            // Letters are small enough as they are.
            Body::Math(math) => return math.sketch(shape, &self.frame, origin, zoom, ink),
            Body::Graph(graph) => return graph.sketch(shape, &self.frame, origin, zoom, ink),
            Body::Audio(audio) => return audio.sketch(shape, &self.frame, origin, zoom, ink),
            _ => shape,
        };
        // Ink has far more points than show, so only those of the small picture are worked out.
        let lines = match &self.body {
            Body::Ink { stroke, home } if self.frame == *home => vec![stroke.thread(origin, zoom)],
            Body::Ink { stroke, home } => {
                let stroke = stroke.mapped(|p| self.frame.carry(home, p));
                vec![stroke.thread(origin, zoom)]
            }
            _ => {
                let mut lines = self.lines();
                for [x, y, radius] in lines.iter_mut().flatten() {
                    *x = origin[0] + *x * zoom;
                    *y = origin[1] + *y * zoom;
                    *radius *= zoom;
                }
                lines
            }
        };
        for line in lines {
            let mut last: Option<[f32; 2]> = None;
            let count = line.len();
            for (i, &[x, y, radius]) in line.iter().enumerate() {
                let point = [x as f32, y as f32];
                // Skip subpixel movement in dense strokes at preview scale.
                if i + 1 < count
                    && last.is_some_and(|[x, y]| (point[0] - x).hypot(point[1] - y) < 0.5)
                {
                    continue;
                }
                let width = (2.0 * radius).clamp(0.75, 6.0) as f32;
                shape = shape.segment(last.unwrap_or(point), point, width, LineCap::Round, color);
                last = Some(point);
            }
        }
        shape
    }

    /// The cuts at full strength, where the object is now.
    pub fn holes(&self) -> Vec<Stroke> {
        self.cuts
            .iter()
            .filter(|cut| cut.path.look.opacity >= 100.0 && cut.path.look.flow >= 100.0)
            .map(|cut| cut.path.mapped(|p| self.frame.carry(&cut.home, p)))
            .collect()
    }

    /// Whether it is more than lines: rubbing out its outline leaves something.
    fn solid(&self) -> bool {
        match &self.body {
            Body::Ink { .. } => false,
            Body::Text(_)
            | Body::Image(_)
            | Body::Data(_)
            | Body::Math(_)
            | Body::Graph(_)
            | Body::Audio(_) => true,
            Body::Shape(shape) => shape.filled(),
        }
    }

    /// Like `hit`, but not where only rubbed out paint is.
    pub fn shows(&self, at: [f64; 2], slack: f64) -> bool {
        if !self.hit(at, slack) {
            return false;
        }
        let holes = self.holes();
        if holes.is_empty() {
            return true;
        }
        if self.solid() {
            return !holes.iter().any(|cut| cut.covers(at, slack));
        }
        self.lines().iter().any(|line| {
            dense(line, 1.0).iter().any(|&[x, y, r]| {
                (x - at[0]).hypot(y - at[1]) <= slack + r
                    && !holes.iter().any(|cut| cut.covers([x, y], r))
            })
        })
    }

    /// Whether cuts at full strength cover all of it.
    pub fn erased(&self) -> bool {
        let cuts = self.holes();
        if cuts.is_empty() {
            return false;
        }
        let gone = |[x, y, r]: [f64; 3]| cuts.iter().any(|cut| cut.covers([x, y], r));
        if self.solid() {
            let [w, h] = self.frame.size;
            (0..=12).all(|i| {
                (0..=12).all(|j| {
                    let at = [i, j].map(|v| f64::from(v) / 12.0 - 0.5);
                    let [x, y] = self.frame.to_world([at[0] * w, at[1] * h]);
                    gone([x, y, 0.0])
                })
            })
        } else {
            // Between the points too: a straight line has them only at its ends.
            self.lines()
                .iter()
                .all(|line| dense(line, 1.0).into_iter().all(gone))
        }
    }
}

/// A line with points no further apart than `step` times its radius, however straight it is.
pub fn dense(line: &[[f64; 3]], step: f64) -> Vec<[f64; 3]> {
    let mut points: Vec<[f64; 3]> = line.first().copied().into_iter().collect();
    for pair in line.windows(2) {
        let [a, b] = [pair[0], pair[1]];
        let length = (b[0] - a[0]).hypot(b[1] - a[1]);
        let gap = (a[2].min(b[2]) * step).max(1e-6);
        let parts = (length / gap).ceil().clamp(1.0, 2000.0);
        points.extend((1..=parts as u32).map(|i| {
            let t = f64::from(i) / parts;
            [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t)
        }));
    }
    points
}

/// A layer of its own, so what is cut out of it leaves everything under it alone. Only a layer that
/// is not quite opaque gets that: at this opacity it still rounds to opaque.
pub fn alone(layer: El) -> El {
    layer.layer_opacity(0.9995)
}

/// The world box around all of `objects`.
pub fn extent<'a>(objects: impl IntoIterator<Item = &'a Arc<Object>>) -> Option<[f64; 4]> {
    objects.into_iter().map(|o| o.bounds()).reduce(join)
}

/// Objects as they are drawn on the board, the lowest first, inside the part `clip` of a picture.
/// `bare` is as in `Object::layer`.
pub fn layers(
    objects: &[Arc<Object>],
    view: &View,
    clip: [f64; 4],
    ink: Color,
    bare: bool,
) -> Vec<El> {
    let [l, t, r, b] = clip.map(|v| v as f32);
    let (w, h) = (view.size[0] as f32, view.size[1] as f32);
    objects
        .chunk_by(|a, b| a.plain() && b.plain())
        .filter_map(|run| {
            if !run[0].plain() {
                return run[0].layer(view, clip, ink, bare);
            }
            let shape = run
                .iter()
                .fold(Shape::new(), |shape, o| o.paint(shape, view, ink));
            Some(
                el().absolute(l, t)
                    .size((r - l).max(0.0), (b - t).max(0.0))
                    .clip_rounded(0.0)
                    .child(el().absolute(-l, -t).size(w, h).shape(shape)),
            )
        })
        .collect()
}

/// Objects as lines and patches, for a small picture.
pub fn sketch(objects: &[Arc<Object>], origin: [f64; 2], scale: f64, ink: Color) -> Shape {
    objects
        .iter()
        .fold(Shape::new(), |shape, o| o.sketch(shape, origin, scale, ink))
}

choices!(
    /// Across, for text.
    AlignX { Left = "Left", Center = "Center", Right = "Right" }
);
choices!(
    /// Down, for text.
    AlignY { Top = "Top", Middle = "Middle", Bottom = "Bottom" }
);

impl AlignX {
    pub fn align(self) -> Align {
        match self {
            Self::Left => Align::Start,
            Self::Center => Align::Center,
            Self::Right => Align::End,
        }
    }
}

#[cfg(test)]
mod tests;
