//! The drawing tools: what they are set to, how settings reach the objects they apply to, and
//! what is kept between runs.

pub mod eyedropper;
pub mod audio;
pub mod clipboard;
pub mod code;
pub mod components;
pub mod convert_speech;
pub mod copy_style;
pub mod data;
pub mod eraser;
pub mod field;
pub mod hide_objects;
pub mod image;
pub(crate) mod kept_settings;
pub mod laser;
pub mod link;
pub mod math;
pub mod mind_map;
pub mod pencil;
mod presets;
pub mod select;
pub mod setting_notes;
mod setting_tables;
pub mod shapes;
pub mod text;
pub(crate) mod tool_options;
pub mod word_format_bar;

use crate::app::features;
use crate::app::features::owners::Owned;
use crate::canvas::Canvas;
use crate::commands::key_bindings::Command;
use crate::object::{Body, Kind, Object, shape};
pub use field::{Control, Field, Value};
use field::{choices, field};
use kept_settings::{MADE_FROM, PEN, SIDE, Values};
use presets::{Preset, beyond_style, built_in, own};
use rune::{Drag, Phase, Tx};
use setting_tables::{AUDIO, DATA, ERASER, IMAGE, INK, LASER, MATH, SELECT, SHAPES, TEXT};
use std::sync::Arc;
use tool_options::Tools;

/// What the pointer does on the board.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tool {
    #[default]
    Pencil,
    Text,
    Eraser,
    Select,
    Shapes,
    Image,
    Data,
    Hand,
    Math,
    Audio,
    Laser,
}

impl Tool {
    /// New ones go last: the tool Mugen starts with is stored by its place here.
    pub const ALL: [Self; 11] = [
        Self::Pencil,
        Self::Text,
        Self::Eraser,
        Self::Select,
        Self::Shapes,
        Self::Image,
        Self::Data,
        Self::Hand,
        Self::Math,
        Self::Audio,
        Self::Laser,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Pencil => tr!("settings.pencil"),
            Self::Text => tr!("settings.text"),
            Self::Eraser => tr!("settings.eraser"),
            Self::Select => tr!("settings.select"),
            Self::Shapes => tr!("settings.shapes"),
            Self::Image => tr!("settings.image"),
            Self::Data => tr!("settings.data"),
            Self::Hand => tr!("settings.hand"),
            Self::Math => tr!("settings.math"),
            Self::Audio => tr!("settings.audio"),
            Self::Laser => tr!("tools.laser.laser"),
        }
    }

    /// The shortcut that picks it.
    pub fn command(self) -> Command {
        match self {
            Self::Pencil => Command::Pencil,
            Self::Text => Command::Text,
            Self::Eraser => Command::Eraser,
            Self::Select => Command::Select,
            Self::Shapes => Command::Shapes,
            Self::Image => Command::Image,
            Self::Data => Command::Data,
            Self::Hand => Command::Hand,
            Self::Laser => Command::Laser,
            Self::Math => Command::Math,
            Self::Audio => Command::Audio,
        }
    }

    /// Element key of its button, and its name in what is stored.
    pub fn key(self) -> &'static str {
        match self {
            Self::Pencil => "tool-pencil",
            Self::Text => "tool-text",
            Self::Eraser => "tool-eraser",
            Self::Select => "tool-select",
            Self::Shapes => "tool-shapes",
            Self::Image => "tool-image",
            Self::Data => "tool-data",
            Self::Hand => "tool-hand",
            Self::Math => "tool-math",
            Self::Audio => "tool-audio",
            Self::Laser => "tool-laser",
        }
    }

    /// Whether it has anything to set.
    pub fn has_settings(self) -> bool {
        self != Self::Hand
    }
}

choices!(EraserMode { Pixel = "Pixel", Stroke = "Stroke", Object = "Object", Area = "Area" });
choices!(
    /// The way an area is marked.
    Region { Rect = "Rectangle", Lasso = "Lasso" }
);
choices!(
    /// When an object counts as inside an area.
    Reach { Touched = "Touched", Enclosed = "Enclosed" }
);
choices!(
    /// What a new selection does to the one there is.
    Combine { Replace = "New", Add = "Add", Subtract = "Subtract", Intersect = "Intersect" }
);
choices!(Handles { Square = "Square", Round = "Round" });
choices!(Outline { Solid = "Solid", Dashed = "Dashed" });

choices!(
    /// What the tool does: write formulas, or show them.
    Side { Typing = "Typing", Visualization = "Visualization" }
);
choices!(
    /// Where formulas come from.
    Source { Latex = "LaTeX", Trace = "Trace", Select = "Select" }
);
choices!(
    /// What Enter does to LaTeX being typed. With Shift it does the other.
    Enter { Place = "Places it", Line = "Adds a line" }
);
choices!(
    /// Whose ink a formula is written by hand with.
    Ink { Pencil = "The pencil's", Own = "Its own" }
);
choices!(
    /// What becomes of what a formula was read from.
    After { Remove = "Remove", Hide = "Hide", Keep = "Keep" }
);
choices!(
    /// Where a formula goes that was read from the board.
    Goes { Place = "In its place", Beside = "Beside it", Copy = "Clipboard only" }
);
choices!(
    /// What becomes of several lines.
    Lines { One = "One formula", Each = "One per line" }
);

/// The settings of a tool, in the order they are shown.
pub fn fields(tool: Tool) -> &'static [Field] {
    match tool {
        Tool::Pencil => &INK,
        Tool::Text => &TEXT,
        Tool::Eraser => &ERASER,
        Tool::Select => &SELECT,
        Tool::Shapes => &SHAPES,
        Tool::Image => &IMAGE,
        Tool::Data => &DATA,
        Tool::Hand => &[],
        Tool::Laser => &LASER,
        Tool::Math => &MATH,
        Tool::Audio => &AUDIO,
    }
}

pub fn field(id: &str) -> Option<&'static Field> {
    Tool::ALL
        .into_iter()
        .flat_map(fields)
        .find(|field| field.id == id)
}

/// The tool whose settings an object of a kind has.
pub fn maker(kind: Kind) -> Tool {
    match kind {
        Kind::Ink => Tool::Pencil,
        Kind::Text => Tool::Text,
        Kind::Shape => Tool::Shapes,
        Kind::Image => Tool::Image,
        Kind::Data => Tool::Data,
        Kind::Math | Kind::Graph => Tool::Math,
        Kind::Audio => Tool::Audio,
    }
}

/// Whether an object's settings are anywhere near what the panels allow. Much larger ones, or steps
/// of next to nothing between lines and dashes, would take forever to draw.
pub fn plausible(object: &Object) -> bool {
    let mut tools = Tools::default();
    tools.read(object);
    let own = fields(maker(object.kind())).iter();
    own.filter(|field| styles(field.id) == Some(object.kind()))
        .all(|field| match (field.control, (field.get)(&tools)) {
            (Control::Slider { min, max, .. }, Value::Num(n)) => {
                let steps = ["gap", "spacing", "dash"];
                let least = if min > 0.0 && steps.iter().any(|word| field.id.contains(word)) {
                    min / 100.0
                } else {
                    min.min(0.0) * 1000.0
                };
                (least..=max.max(1.0) * 1000.0).contains(&n)
            }
            _ => true,
        })
}

/// The kind of object a setting is about, if it says how one looks.
fn styles(id: &str) -> Option<Kind> {
    match id {
        "shapes.connect" | "shapes.center" | "shapes.constrain" | "shapes.close"
        | "shapes.then_select" | "math.source" | "math.side" => None,
        _ if id.starts_with("ink.") => Some(Kind::Ink),
        _ if id.starts_with("text.") => Some(Kind::Text),
        _ if id.starts_with("shapes.") => Some(Kind::Shape),
        _ if id.starts_with("image.") => Some(Kind::Image),
        _ if id.starts_with("data.") => Some(Kind::Data),
        _ if id.starts_with("math.") => Some(Kind::Math),
        _ if id.starts_with("graph.") => Some(Kind::Graph),
        _ if id.starts_with("audio.") => Some(Kind::Audio),
        _ => None,
    }
}

impl Canvas {
    /// The settings as the panels show them: those of what is selected, else the tool's own.
    pub fn shown(&self) -> Tools {
        let mut tools = self.kit.now.clone();
        // The first of each kind speaks for the rest.
        let selected = self.selected();
        for kind in [
            Kind::Ink,
            Kind::Text,
            Kind::Shape,
            Kind::Image,
            Kind::Data,
            Kind::Math,
            Kind::Graph,
            Kind::Audio,
        ] {
            if let Some(object) = selected.iter().find(|o| o.kind() == kind) {
                tools.read(object);
            }
        }
        tools.place = select::place(self);
        // With the tool in the hand its own side shows, whatever is selected.
        if self.picked() == Tool::Math {
            tools.math.side = self.kit.now.math.side;
        }
        tools
    }

    /// The tables a tool's panel shows, without what is off and choices of which only one is on.
    /// The selection's own settings follow the Selector's.
    pub fn tables(&self, tool: Tool) -> Vec<&'static Field> {
        let selected = self.selected();
        let mut all: Vec<&Field> = fields(tool).iter().collect();
        if tool == Tool::Select
            && let Some(first) = selected.first()
            && selected.iter().all(|o| o.kind() == first.kind())
        {
            all.extend(
                fields(maker(first.kind()))
                    .iter()
                    .filter(|f| styles(f.id).is_some()),
            );
        }
        all.retain(|f| {
            let offered = (0..f.choices().len()).filter(|i| features::owners::offers(f, *i));
            f.allowed() && (f.choices().is_empty() || offered.count() > 1)
        });
        all
    }

    /// Changes a setting, for what is selected too. The board shows it at once, and
    /// `settle_tools` makes everything since the last one a single step to undo.
    pub fn set_tool_value(&mut self, field: &Field, value: &Value) {
        if field.id.starts_with("place.") {
            select::put(self, field, value);
            return;
        }
        let Some(kind) = styles(field.id) else {
            self.kit.put(field, value);
            return;
        };
        let ids: Vec<u64> = self
            .selected()
            .iter()
            .filter(|o| o.kind() == kind && !o.locked)
            .map(|o| o.id)
            .collect();
        // Turning what is selected says nothing about what is written next, and neither do the
        // properties of one picture or sound.
        let alone = matches!(kind, Kind::Image | Kind::Audio) && image::picture_menu::holds(self);
        if !alone && (ids.is_empty() || !own(field.id)) {
            self.kit.put(field, value);
        }
        if ids.is_empty() {
            return;
        }
        let all = self.objects();
        let walls = shape::walls(all.iter().filter(|o| self.shows(o)));
        let list = all
            .iter()
            .map(|o| {
                if ids.contains(&o.id) {
                    restyled(o, field, value, all, &walls)
                } else {
                    o.clone()
                }
            })
            .collect();
        self.try_objects(list);
    }

    /// Ends a change of settings: one step to undo, and written to disk.
    pub fn settle_tools(&mut self) {
        if self.editing.is_none() {
            self.settle_objects();
        }
        self.kit.save(self.presets.prefs_mut());
    }

    pub fn reset_field(&mut self, field: &Field) {
        let base = self.shown().base();
        self.set_tool_value(field, &(field.get)(&base));
        self.settle_tools();
    }

    pub fn use_preset(&mut self, preset: &Preset) {
        let base = self.shown().base();
        for field in fields(preset.tool) {
            // A preset is a style. It leaves the shape and where text lies alone.
            let graphs = styles(field.id) == Some(Kind::Graph);
            if beyond_style(field) || graphs != preset.graphs() {
                continue;
            }
            let value = preset
                .values
                .iter()
                .find(|(id, _)| id == field.id)
                .and_then(|(_, value)| Value::load(value))
                .unwrap_or_else(|| (field.get)(&base));
            // Pens are all of a piece. Any other preset leaves alone what is off.
            let off = !field.allowed() || !features::owners::takes(field, &value);
            if off && preset.tool != Tool::Pencil {
                continue;
            }
            self.set_tool_value(field, &value);
        }
        if preset.tool == Tool::Pencil {
            let from = preset.values.iter().find(|(id, _)| id == MADE_FROM);
            self.kit.picked = from.is_some() || built_in(Tool::Pencil).contains(preset);
            self.kit.pen = if let Some((_, from)) = from {
                from.clone()
            } else if built_in(Tool::Pencil).contains(preset) {
                preset.name.clone()
            } else {
                PEN.into()
            };
            self.kit.touch();
            self.kit.follow();
        }
        self.settle_tools();
    }

    pub fn save_preset(&mut self, tool: Tool, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        let shown = self.shown();
        let base = shown.base();
        let graphs = tool == Tool::Math && self.kit.now.math.side == Side::Visualization;
        let mut values: Values = fields(tool)
            .iter()
            .filter(|f| !beyond_style(f) && !f.id.starts_with("place."))
            .filter(|f| (styles(f.id) == Some(Kind::Graph)) == graphs)
            .map(|f| (f, (f.get)(&shown)))
            .filter(|(f, value)| *value != (f.get)(&base))
            .map(|(f, value)| (f.id.to_owned(), value.save()))
            .collect();
        if tool == Tool::Pencil && self.kit.picked {
            values.push((MADE_FROM.into(), self.kit.pen.clone()));
        }
        if graphs {
            values.push((
                SIDE.into(),
                Value::Pick(Side::Visualization as usize).save(),
            ));
        }
        let name: String = name.chars().take(32).collect();
        let mut kept = std::mem::take(&mut self.kit.presets);
        kept.retain(|p| p.tool != tool || p.name != name || !self.kit.offers(p));
        self.kit.presets = kept;
        self.kit.presets.push(Preset { tool, name, values });
        self.kit.touch();
        self.kit.save(self.presets.prefs_mut());
        true
    }

    pub fn delete_preset(&mut self, tool: Tool, name: &str) {
        let mut kept = std::mem::take(&mut self.kit.presets);
        kept.retain(|p| p.tool != tool || p.name != name || !self.kit.offers(p));
        self.kit.presets = kept;
        self.kit.touch();
        self.kit.save(self.presets.prefs_mut());
    }
}

/// `object` with one setting changed and all others as they were.
fn restyled(
    object: &Arc<Object>,
    field: &Field,
    value: &Value,
    all: &[Arc<Object>],
    walls: &[[f64; 4]],
) -> Arc<Object> {
    let mut tools = Tools::default();
    tools.read(object);
    let before = (field.get)(&tools);
    field.put(&mut tools, value);
    if before == (field.get)(&tools) {
        return object.clone();
    }
    let bend = matches!(field.id, "shapes.bend" | "shapes.kind");
    object.with(|o| {
        tools.write(o);
        // These two change the way a line takes.
        if bend && let Some(ends) = shape::ends(o) {
            let binds = match &o.body {
                Body::Shape(shape) => shape.binds,
                _ => [None; 2],
            };
            shape::set_ends(o, ends, binds, all, walls);
        }
    })
}

/// Whether a pen is held to erase: by its button, or upside down. It does so with any tool.
pub fn rubs(d: &Drag) -> bool {
    d.pointer_kind() == rune::PointerKind::Pen && d.metrics().is_some_and(|m| m.barrel || m.eraser)
}

/// A press or drag on the board with a drawing tool.
pub fn drag(c: &mut Canvas, d: &Drag, tx: &mut Tx) {
    let mut tool = c.working_tool();
    if d.phase == Phase::Down {
        c.dismiss_notice();
        if rubs(d) {
            tool = Tool::Eraser;
        }
    }
    match tool {
        Tool::Pencil => pencil::drag(c, d, tx),
        Tool::Text => text::drag(c, d, tx),
        Tool::Eraser => eraser::drag(c, d, tx),
        Tool::Select => {
            if !image::crop(c, d) && !audio::press(c, d) && !data::press(c, d, tx) {
                select::drag(c, d, tx);
            }
        }
        Tool::Shapes => shapes::drag(c, d, tx),
        Tool::Image => image::drag(c, d, tx),
        Tool::Data => data::drag(c, d, tx),
        Tool::Hand => {}
        Tool::Laser => laser::drag(c, d, tx),
        Tool::Math => math::drag(c, d, tx),
        Tool::Audio => audio::drag(c, d, tx),
    }
}

/// A gesture on the board that has not ended.
#[derive(Default)]
pub enum Work {
    #[default]
    None,
    Pencil(pencil::Pencilling),
    Text(text::Boxing),
    Erase(eraser::Erasing),
    Select(select::Work),
    Shape(shapes::Draft),
    Crop(image::Cropping),
    Data(data::Draft),
    Graph(math::place_graph::Draft),
    Border(data::Border),
    Audio(audio::Pressing),
    /// A part of the board being marked for a formula to be read off it.
    Area(math::read_area::Marking),
}

impl Work {
    pub fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }
}

#[cfg(test)]
mod tests;
