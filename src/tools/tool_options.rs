//! What each tool is set to, and how that is read from an object and written to one.

use super::After;
use super::Combine;
use super::Enter;
use super::EraserMode;
use super::Goes;
use super::Handles;
use super::Ink;
use super::Lines;
use super::Outline;
use super::Reach;
use super::Region;
use super::Side;
use super::Source;
use super::laser;
use crate::object::{Body, Kind, Object, ink, shape};
use std::collections::BTreeMap;
use std::sync::Arc;

/// How the pencil moves, next to how its ink looks.
#[derive(Clone, Debug, PartialEq)]
pub struct Pencil {
    pub smoothing: f64,
    /// The line ends where the pointer does, however far smoothing left it behind.
    pub catch_up: bool,
    /// Straight lines, drawn with Shift, keep to steps of an angle.
    pub steps: bool,
    pub step: f64,
    /// Holding still turns a rough outline into a clean one.
    pub neaten: bool,
    /// The tip is outlined at the pointer.
    pub outline: bool,
    pub outline_color: Option<u32>,
}

/// Kinds of objects a tool works on.
#[derive(Clone, Debug, PartialEq)]
pub struct Filter {
    pub ink: bool,
    pub text: bool,
    pub shapes: bool,
    pub images: bool,
    pub data: bool,
    pub math: bool,
    pub audio: bool,
}

impl Filter {
    pub fn takes(&self, object: &Object) -> bool {
        match object.kind() {
            Kind::Ink => self.ink,
            Kind::Text => self.text,
            Kind::Shape => self.shapes,
            Kind::Image => self.images,
            Kind::Data => self.data,
            Kind::Math | Kind::Graph => self.math,
            Kind::Audio => self.audio,
        }
    }
}

const ALL_KINDS: Filter = Filter {
    ink: true,
    text: true,
    shapes: true,
    images: true,
    data: true,
    math: true,
    audio: true,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Eraser {
    pub mode: EraserMode,
    pub look: ink::Look,
    pub smoothing: f64,
    pub region: Region,
    pub reach: Reach,
    pub on: Filter,
    pub spare_locked: bool,
    /// What it takes away is outlined at the pointer.
    pub outline: bool,
    pub outline_color: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Select {
    pub region: Region,
    pub combine: Combine,
    pub reach: Reach,
    pub on: Filter,
    pub aspect: bool,
    pub turn_step: f64,
    pub snap: bool,
    pub snap_sheet: bool,
    pub snap_grid: bool,
    pub snap_reach: f64,
    pub guides: bool,
    pub nudge: f64,
    pub big_nudge: f64,
    pub handle: f64,
    pub handles: Handles,
    pub outline: Outline,
    pub weight: f64,
    pub accent: Option<u32>,
    pub readout: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shapes {
    /// Id of the entry drawn next.
    pub kind: String,
    /// Parameters and corner radius of the entries that were changed.
    pub values: BTreeMap<String, ([f64; 3], f64)>,
    pub look: shape::Look,
    pub center: bool,
    pub constrain: bool,
    pub connect: bool,
    pub close: bool,
    pub then_select: bool,
}

impl Shapes {
    pub fn entry(&self) -> &'static shape::Entry {
        shape::entry(&self.kind)
    }

    /// Parameters and corner radius of the shape drawn next.
    pub fn form(&self) -> ([f64; 3], f64) {
        let entry = self.entry();
        self.values
            .get(entry.id)
            .copied()
            .unwrap_or_else(|| (entry.defaults(), entry.radius.unwrap_or(0.0)))
    }

    pub(super) fn set_form(&mut self, change: impl FnOnce(&mut ([f64; 3], f64))) {
        let mut form = self.form();
        change(&mut form);
        self.values.insert(self.entry().id.into(), form);
    }

    pub(super) fn param(&self, param: shape::Param) -> Option<f64> {
        let i = self.entry().params.iter().position(|(p, _)| *p == param)?;
        Some(self.form().0[i])
    }

    pub(super) fn set_param(&mut self, param: shape::Param, value: f64) {
        if let Some(i) = self.entry().params.iter().position(|(p, _)| *p == param) {
            self.set_form(|(values, _)| values[i] = value);
        }
    }
}

/// Typing LaTeX.
#[derive(Clone, Debug, PartialEq)]
pub struct Latex {
    pub preview: bool,
    pub enter: Enter,
    /// The box is there again for the next formula.
    pub stay: bool,
    /// An opened bracket is closed at once.
    pub brackets: bool,
    pub symbols: bool,
    /// How many formulas typed before are offered again.
    pub recent: f64,
    pub size: f64,
    /// Commands of the user's own, one in each line.
    pub macros: String,
}

/// Writing formulas by hand.
#[derive(Clone, Debug, PartialEq)]
pub struct Trace {
    pub auto: bool,
    /// Seconds.
    pub pause: f64,
    /// How far apart strokes of one formula may be, on screen.
    pub gap: f64,
    pub ink: Ink,
    pub color: Option<u32>,
    pub size: f64,
    pub opacity: f64,
    pub smoothing: f64,
    pub after: After,
    pub match_size: bool,
    pub match_color: bool,
    pub confirm: bool,
    /// How sure the reading has to be, or it asks.
    pub sure: f64,
}

/// Reading formulas off a part of the board.
#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub region: Region,
    pub reach: Reach,
    pub on: Filter,
    pub goes: Goes,
    pub after: After,
    pub lines: Lines,
    pub match_size: bool,
    pub match_color: bool,
    pub confirm: bool,
    pub sure: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Math {
    pub side: Side,
    pub graph: crate::object::graph::Look,
    pub source: Source,
    pub look: crate::object::math::Look,
    pub latex: Latex,
    pub trace: Trace,
    pub area: Area,
}

/// Where the selection lies, for typing it in. Filled in only while there is one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub count: usize,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub angle: f64,
}

/// Everything all the tools are set to.
#[derive(Clone, Debug, PartialEq)]
pub struct Tools {
    pub ink: ink::Look,
    pub pencil: Pencil,
    pub text: crate::object::text::Look,
    pub eraser: Eraser,
    pub select: Select,
    pub shapes: Shapes,
    pub image: crate::object::image::Look,
    pub audio: crate::object::audio::Look,
    pub data: crate::object::data::Look,
    pub math: Math,
    pub laser: laser::Look,
    pub place: Place,
}

impl Default for Tools {
    fn default() -> Self {
        Self {
            ink: ink::Look::default(),
            pencil: Pencil {
                smoothing: 0.0,
                catch_up: true,
                steps: true,
                step: 15.0,
                neaten: true,
                outline: true,
                outline_color: None,
            },
            text: Default::default(),
            eraser: Eraser {
                mode: EraserMode::Pixel,
                look: ink::Look {
                    size: 24.0,
                    ..ink::Look::default()
                },
                smoothing: 0.0,
                region: Region::Rect,
                reach: Reach::Touched,
                on: ALL_KINDS,
                spare_locked: true,
                outline: true,
                outline_color: Some(crate::interface::theme::starter::ERASER),
            },
            select: Select {
                region: Region::Rect,
                combine: Combine::Replace,
                reach: Reach::Touched,
                on: ALL_KINDS,
                aspect: false,
                turn_step: 15.0,
                snap: true,
                snap_sheet: true,
                snap_grid: false,
                snap_reach: 6.0,
                guides: true,
                nudge: 1.0,
                big_nudge: 10.0,
                handle: 8.0,
                handles: Handles::Square,
                outline: Outline::Solid,
                weight: 1.0,
                accent: Some(crate::interface::theme::starter::ACCENT),
                readout: true,
            },
            shapes: Shapes {
                kind: "rounded".into(),
                values: BTreeMap::new(),
                look: Default::default(),
                center: false,
                constrain: false,
                connect: true,
                close: true,
                then_select: false,
            },
            image: Default::default(),
            audio: Default::default(),
            data: Default::default(),
            math: Math {
                side: Side::Typing,
                graph: Default::default(),
                source: Source::Latex,
                look: Default::default(),
                latex: Latex {
                    preview: true,
                    enter: Enter::Place,
                    stay: false,
                    brackets: true,
                    symbols: true,
                    recent: 12.0,
                    size: 15.0,
                    macros: String::new(),
                },
                trace: Trace {
                    auto: true,
                    pause: 1.2,
                    gap: 140.0,
                    ink: Ink::Pencil,
                    color: None,
                    size: 3.0,
                    opacity: 100.0,
                    smoothing: 0.0,
                    after: After::Remove,
                    match_size: true,
                    match_color: true,
                    confirm: false,
                    sure: 60.0,
                },
                area: Area {
                    region: Region::Rect,
                    reach: Reach::Touched,
                    on: ALL_KINDS,
                    goes: Goes::Place,
                    after: After::Remove,
                    lines: Lines::One,
                    match_size: true,
                    match_color: true,
                    confirm: false,
                    sure: 60.0,
                },
            },
            laser: Default::default(),
            place: Place::default(),
        }
    }
}

impl Tools {
    /// The settings everything starts at, for the shape these are about.
    pub fn base(&self) -> Self {
        let mut base = Self::default();
        base.shapes.kind.clone_from(&self.shapes.kind);
        base.place = self.place;
        base
    }

    /// Takes over how `object` looks.
    pub fn read(&mut self, object: &Object) {
        match &object.body {
            Body::Ink { stroke, .. } => self.ink = stroke.look.clone(),
            Body::Text(text) => {
                self.text = text.look.clone();
                self.text.angle = degrees(object.frame.angle);
            }
            Body::Shape(shape) => {
                self.shapes.look = shape.look.clone();
                self.shapes.kind = shape.entry.id.into();
                self.shapes
                    .values
                    .insert(shape.entry.id.into(), (shape.values, shape.radius));
            }
            Body::Image(image) => self.image = image.look.clone(),
            Body::Audio(audio) => self.audio = audio.look.clone(),
            Body::Data(data) => self.data = data.look.clone(),
            Body::Math(math) => {
                self.math.side = Side::Typing;
                self.math.look = math.look.clone();
            }
            Body::Graph(graph) => {
                self.math.side = Side::Visualization;
                self.math.graph = graph.look.clone();
            }
        }
    }

    /// Gives `object` the look of its kind.
    pub(super) fn write(&self, object: &mut Object) {
        match &mut object.body {
            Body::Ink { stroke, .. } => *stroke = Arc::new(stroke.restyled(self.ink.clone())),
            Body::Text(body) => {
                body.look = self.text.clone();
                object.frame.angle = self.text.angle.to_radians();
                object.frame = body.fit(&object.frame);
            }
            Body::Shape(shape) => {
                shape.look = self.shapes.look.clone();
                if shape.entry.id != self.shapes.kind {
                    let next = self.shapes.entry();
                    // Lines and clicked points hold their own geometry.
                    if !matches!(shape.entry.form, shape::Form::Points { .. })
                        && !matches!(next.form, shape::Form::Points { .. })
                        && shape.entry.is_line() == next.is_line()
                    {
                        shape.entry = next;
                    }
                }
                if shape.entry.id == self.shapes.kind {
                    (shape.values, shape.radius) = self.shapes.form();
                }
            }
            Body::Image(image) => {
                let mut look = self.image.clone();
                let crop = look.crop();
                look.set_crop(image.look.crop());
                image.look = look;
                object.frame = image.crop(&object.frame, crop);
            }
            Body::Audio(audio) => audio.look = self.audio.clone(),
            Body::Data(data) => object.frame = data.relook(&object.frame, self.data.clone()),
            Body::Math(math) => {
                math.look = self.math.look.clone();
                object.frame = math.fit(&object.frame);
            }
            Body::Graph(graph) => {
                graph.look = self.math.graph.clone();
                object.frame = graph.fit(&object.frame);
            }
        }
    }
}

/// An angle from -180 to 180.
pub fn degrees(radians: f64) -> f64 {
    let degrees = radians.to_degrees().rem_euclid(360.0);
    let degrees = if degrees > 180.0 {
        degrees - 360.0
    } else {
        degrees
    };
    (degrees * 100.0).round() / 100.0
}
