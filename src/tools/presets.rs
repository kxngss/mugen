//! The presets of the tools: the ones Mugen comes with, and which settings a preset leaves alone.

use super::EraserMode;
use super::Side;
use super::Tool;
use super::field;
use super::field::{Field, Value};
use super::kept_settings::{SIDE, Values};
use super::laser;
use crate::app::features;
use crate::app::features::owners::Owned;
use crate::object::{ink, shape};

/// A named set of values for one tool.
#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub tool: Tool,
    pub name: String,
    pub values: Values,
}

impl Preset {
    /// Whether it is a style of graphs, not of formulas. Those say which side they are for.
    pub(super) fn graphs(&self) -> bool {
        self.values.iter().any(|(id, _)| id == SIDE)
    }
}

/// Whether all that a preset sets can also be set by hand. Pens keep their look without that.
pub(super) fn whole(preset: &Preset) -> bool {
    preset.tool == Tool::Pencil
        || preset.values.iter().all(|(id, value)| {
            let known = field(id).zip(Value::load(value));
            known.is_none_or(|(field, value)| field.allowed() && features::owners::takes(field, &value))
        })
}

/// Whether a setting's value belongs to the current shape, not to the tool.
pub(super) fn by_shape(field: &Field) -> bool {
    field.section == "Shape" && field.id != "shapes.kind"
}

/// Whether a setting is about one object and says nothing about the next.
pub(super) fn own(id: &str) -> bool {
    id.starts_with("image.crop")
        || matches!(
            id,
            "text.angle"
                | "data.rows"
                | "data.cols"
                | "data.title"
                | "data.title_x"
                | "data.title_y"
                | "data.min"
                | "data.max"
                | "graph.title"
                | "graph.title_x"
                | "graph.title_y"
                | "graph.x_min"
                | "graph.x_max"
                | "graph.min"
                | "graph.max"
                | "graph.step"
        )
}

/// Whether a preset leaves a setting alone, as it is a style and not what is drawn.
pub(super) fn beyond_style(field: &Field) -> bool {
    by_shape(field)
        || own(field.id)
        || field.id.starts_with("eraser.outline")
        || field.id.starts_with("pencil.outline")
        || matches!(
            field.id,
            "shapes.kind" | "data.kind" | "graph.kind" | "math.source" | "math.side"
        )
        || ["latex.", "trace.", "read."]
            .iter()
            .any(|way| field.id.starts_with(way))
}

pub(super) fn built_in(tool: Tool) -> Vec<Preset> {
    let preset = |name: &str, values: &[(&str, Value)]| Preset {
        tool,
        name: name.into(),
        values: values
            .iter()
            .map(|(id, value)| ((*id).to_owned(), value.save()))
            .collect(),
    };
    use crate::interface::theme::starter::MARKER;
    use Value::{Color, Flag, Num, Pick};
    match tool {
        Tool::Pencil => vec![
            preset("Pen", &[]),
            preset(
                "Pencil",
                &[
                    ("ink.size", Num(4.0)),
                    ("ink.opacity", Num(85.0)),
                    ("ink.hardness", Num(70.0)),
                    ("ink.grain", Pick(ink::Grain::Paper as usize)),
                    ("ink.grain_strength", Num(70.0)),
                    ("pencil.speed", Num(20.0)),
                ],
            ),
            preset(
                "Marker",
                &[
                    ("ink.size", Num(14.0)),
                    ("ink.tip", Pick(ink::Tip::Square as usize)),
                    ("ink.roundness", Num(45.0)),
                    ("ink.angle", Num(-30.0)),
                    ("pencil.smoothing", Num(30.0)),
                ],
            ),
            preset(
                "Highlighter",
                &[
                    ("ink.size", Num(26.0)),
                    ("ink.color", Color(Some(MARKER))),
                    ("ink.opacity", Num(70.0)),
                    ("ink.tip", Pick(ink::Tip::Square as usize)),
                    ("ink.roundness", Num(35.0)),
                    ("ink.angle", Num(90.0)),
                    ("ink.blend", Pick(crate::object::blend::Blend::Multiply as usize)),
                    ("pencil.pressure", Num(0.0)),
                ],
            ),
            preset(
                "Brush",
                &[
                    ("ink.size", Num(16.0)),
                    ("pencil.speed", Num(45.0)),
                    ("ink.taper_in", Num(40.0)),
                    ("ink.taper_out", Num(70.0)),
                    ("pencil.smoothing", Num(45.0)),
                ],
            ),
            preset(
                "Calligraphy",
                &[
                    ("ink.size", Num(14.0)),
                    ("ink.roundness", Num(12.0)),
                    ("ink.angle", Num(-40.0)),
                    ("pencil.smoothing", Num(35.0)),
                ],
            ),
            preset(
                "Chalk",
                &[
                    ("ink.size", Num(12.0)),
                    ("ink.grain", Pick(ink::Grain::Chalk as usize)),
                    ("ink.grain_strength", Num(80.0)),
                    ("ink.hardness", Num(80.0)),
                ],
            ),
            preset(
                "Airbrush",
                &[
                    ("ink.size", Num(60.0)),
                    ("ink.hardness", Num(0.0)),
                    ("ink.flow", Num(30.0)),
                    ("pencil.pressure", Num(0.0)),
                ],
            ),
        ],
        Tool::Text => vec![
            preset("Body", &[("text.size", Num(18.0))]),
            preset(
                "Heading",
                &[
                    ("text.size", Num(48.0)),
                    ("text.weight", Num(700.0)),
                    ("text.letter_gap", Num(-1.5)),
                    ("text.line_gap", Num(110.0)),
                ],
            ),
            preset(
                "Sticky note",
                &[
                    ("text.size", Num(20.0)),
                    ("text.fill", Flag(true)),
                    ("text.color", Color(Some(0x1b1b1f))),
                    ("text.padding", Num(18.0)),
                    ("text.radius", Num(6.0)),
                    ("text.shadow", Flag(true)),
                    (
                        "text.sizing",
                        Pick(crate::object::text::Sizing::Height as usize),
                    ),
                ],
            ),
            preset(
                "Code",
                &[
                    ("text.font", Value::Text("Consolas".into())),
                    ("text.size", Num(16.0)),
                    ("text.line_gap", Num(140.0)),
                ],
            ),
        ],
        Tool::Eraser => vec![
            preset("Hard", &[]),
            preset(
                "Soft",
                &[("eraser.size", Num(60.0)), ("eraser.hardness", Num(10.0))],
            ),
            preset(
                "Whole strokes",
                &[
                    ("eraser.mode", Pick(EraserMode::Stroke as usize)),
                    ("eraser.size", Num(12.0)),
                ],
            ),
        ],
        Tool::Shapes => vec![
            preset("Outline", &[]),
            preset(
                "Filled",
                &[
                    ("shapes.fill", Pick(shape::Fill::Solid as usize)),
                    ("shapes.stroke", Flag(false)),
                ],
            ),
            preset(
                "Hatched",
                &[
                    ("shapes.fill", Pick(shape::Fill::Pattern as usize)),
                    ("shapes.pattern_gap", Num(10.0)),
                ],
            ),
            preset(
                "Card",
                &[
                    ("shapes.fill", Pick(shape::Fill::Solid as usize)),
                    ("shapes.color", Color(Some(0xff_ffff))),
                    ("shapes.stroke", Flag(false)),
                    ("shapes.shadow", Flag(true)),
                ],
            ),
        ],
        Tool::Image => vec![
            preset("Plain", &[]),
            preset(
                "Polaroid",
                &[
                    ("image.border", Num(12.0)),
                    ("image.border_color", Color(Some(0xf7f7fa))),
                    ("image.shadow", Flag(true)),
                ],
            ),
            preset(
                "Soft card",
                &[
                    ("image.radius", Num(16.0)),
                    ("image.shadow", Flag(true)),
                    ("image.shadow_blur", Num(28.0)),
                    ("image.shadow_opacity", Num(28.0)),
                ],
            ),
            preset(
                "Black and white",
                &[
                    ("image.saturation", Num(-100.0)),
                    ("image.contrast", Num(12.0)),
                ],
            ),
            preset("Negative", &[("image.invert", Flag(true))]),
        ],
        Tool::Data => {
            use crate::object::data::Lines;
            vec![
                preset("Plain", &[]),
                preset(
                    "Grid",
                    &[
                        ("data.lines", Pick(Lines::All as usize)),
                        ("data.line_opacity", Num(35.0)),
                    ],
                ),
                preset(
                    "Striped",
                    &[
                        ("data.stripes", Flag(true)),
                        ("data.lines", Pick(Lines::None as usize)),
                        ("data.header_opacity", Num(12.0)),
                    ],
                ),
                preset(
                    "Card",
                    &[
                        ("data.fill_opacity", Num(100.0)),
                        ("data.radius", Num(12.0)),
                        ("data.shadow", Flag(true)),
                    ],
                ),
                preset(
                    "Smooth",
                    &[
                        ("data.smooth", Flag(true)),
                        ("data.markers", Flag(false)),
                        ("data.shade", Num(22.0)),
                        ("data.stroke", Num(3.0)),
                    ],
                ),
                preset(
                    "Labelled",
                    &[
                        ("data.values", Flag(true)),
                        ("data.scale", Flag(false)),
                        ("data.grid", Flag(false)),
                    ],
                ),
            ]
        }
        Tool::Math => {
            use crate::object::data::Legend;
            use crate::object::math::{Face, Style};
            use crate::interface::theme::starter::CHALKBOARD;
            let graph = |name: &str, values: &[(&str, Value)]| {
                let side = (SIDE, Pick(Side::Visualization as usize));
                let all: Vec<_> = values.iter().cloned().chain([side]).collect();
                preset(name, &all)
            };
            vec![
                preset("Plain", &[]),
                preset(
                    "In a sentence",
                    &[
                        ("math.size", Num(18.0)),
                        ("math.style", Pick(Style::Inline as usize)),
                        ("math.padding", Num(0.0)),
                    ],
                ),
                preset(
                    "Headline",
                    &[
                        ("math.size", Num(72.0)),
                        ("math.face", Pick(Face::Bold as usize)),
                    ],
                ),
                preset(
                    "Boxed",
                    &[
                        ("math.padding", Num(14.0)),
                        ("math.border", Num(2.0)),
                        ("math.radius", Num(6.0)),
                    ],
                ),
                preset(
                    "Card",
                    &[
                        ("math.padding", Num(20.0)),
                        ("math.fill_opacity", Num(100.0)),
                        ("math.radius", Num(12.0)),
                        ("math.shadow", Flag(true)),
                    ],
                ),
                preset(
                    "Blackboard",
                    &[
                        ("math.color", Color(Some(0xf4f1e6))),
                        ("math.padding", Num(22.0)),
                        ("math.fill", Color(Some(CHALKBOARD[0]))),
                        ("math.fill_opacity", Num(100.0)),
                        ("math.radius", Num(8.0)),
                    ],
                ),
                preset("Modern", &[("math.face", Pick(Face::Sans as usize))]),
                graph("Plain", &[]),
                graph(
                    "Card",
                    &[
                        ("graph.fill_opacity", Num(100.0)),
                        ("graph.radius", Num(12.0)),
                        ("graph.shadow", Flag(true)),
                    ],
                ),
                graph(
                    "Bold",
                    &[("graph.stroke", Num(5.0)), ("graph.weight", Num(600.0))],
                ),
                graph(
                    "Only the curve",
                    &[
                        ("graph.grid", Flag(false)),
                        ("graph.legend", Pick(Legend::None as usize)),
                    ],
                ),
            ]
        }
        Tool::Laser => vec![
            preset("Dot", &[]),
            preset(
                "Spotlight",
                &[("laser.light", Pick(laser::Light::Spotlight as usize))],
            ),
            preset(
                "Highlighter",
                &[
                    ("laser.light", Pick(laser::Light::Ring as usize)),
                    ("laser.color", Color(Some(0xffcc00))),
                    ("laser.width", Num(12.0)),
                ],
            ),
            preset(
                "Arrow",
                &[("laser.draws", Pick(laser::Draws::Arrow as usize))],
            ),
        ],
        Tool::Select | Tool::Hand | Tool::Audio => Vec::new(),
    }
}
