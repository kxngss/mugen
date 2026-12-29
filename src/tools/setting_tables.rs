//! The tables of every tool's settings, which the tool panel, search, presets and storage all go
//! by.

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
use super::field::{Control, Field, Value, field, fine, slide};
use super::laser;
use super::tool_options::Tools;
use crate::object::{ink, shape};
use std::sync::LazyLock;

const PT: &str = "pt";
const PC: &str = "%";
const DEG: &str = "°";

pub(super) static INK: LazyLock<Vec<Field>> = LazyLock::new(|| {
    use ink::{Grain, Line, Tip};
    vec![
        field!("ink.size", "Size", "Brush", "width thickness", fine(0.5, 200.0, 0.5, PT), num ink.size, |_| true),
        field!("ink.color", "Colour", "Brush", "color ink", color ink.color, |_| true),
        field!("ink.opacity", "Opacity", "Brush", "transparent alpha", slide(1.0, 100.0, 1.0, PC), num ink.opacity, |_| true),
        field!("ink.flow", "Flow", "Brush", "build up density", slide(1.0, 100.0, 1.0, PC), num ink.flow, |_| true),
        field!("ink.hardness", "Hardness", "Brush", "soft edge blur", slide(0.0, 100.0, 1.0, PC), num ink.hardness, |_| true),
        field!("ink.blend", "Blend mode", "Brush", "multiply screen marker highlighter", pick crate::object::blend::Blend, ink.blend, |_| true),
        field!("pencil.outline", "Show the size of the tip", "Outline", "circle cursor pointer brush size", flag pencil.outline, |_| true),
        field!("pencil.outline_color", "Colour", "Outline", "color circle", color pencil.outline_color, |t| t.pencil.outline),
        field!("ink.tip", "Shape", "Tip", "nib round square", pick Tip, ink.tip, |_| true),
        field!("ink.roundness", "Roundness", "Tip", "flat calligraphy nib", slide(5.0, 100.0, 1.0, PC), num ink.roundness, |_| true),
        field!("ink.angle", "Angle", "Tip", "rotate calligraphy nib", slide(-90.0, 90.0, 1.0, DEG), num ink.angle, |t| t.ink.roundness < 100.0 || t.ink.tip == Tip::Square || t.ink.grain == Grain::Dry),
        field!("pencil.smoothing", "Smoothing", "Smoothing", "stabilizer steady", slide(0.0, 100.0, 1.0, PC), num pencil.smoothing, |_| true),
        field!("pencil.catch_up", "Finish at the pointer", "Smoothing", "catch up", flag pencil.catch_up, |t| t.pencil.smoothing > 0.0),
        field!("pencil.pressure", "Pen pressure", "Pressure and speed", "stylus width", slide(0.0, 100.0, 1.0, PC), num ink.pressure, |_| true),
        field!("pencil.pressure_curve", "Pressure curve", "Pressure and speed", "soft firm stylus", slide(-100.0, 100.0, 1.0, ""), num ink.pressure_curve, |t| t.ink.pressure > 0.0),
        field!("pencil.speed", "Thin with speed", "Pressure and speed", "velocity fast", slide(-100.0, 100.0, 1.0, PC), num ink.speed, |_| true),
        field!("ink.taper_in", "Start", "Taper", "taper thin point", fine(0.0, 400.0, 1.0, PT), num ink.taper_in, |_| true),
        field!("ink.taper_out", "End", "Taper", "taper thin point", fine(0.0, 400.0, 1.0, PT), num ink.taper_out, |_| true),
        field!("ink.grain", "Surface", "Texture", "grain chalk paper canvas dry", pick Grain, ink.grain, |_| true),
        field!("ink.grain_strength", "Strength", "Texture", "grain", slide(0.0, 100.0, 1.0, PC), num ink.grain_strength, |t| t.ink.grain != Grain::None),
        field!("ink.grain_size", "Scale", "Texture", "grain", slide(20.0, 400.0, 5.0, PC), num ink.grain_size, |t| t.ink.grain != Grain::None),
        field!("ink.spacing", "Spacing", "Dabs", "stamp dots gap", fine(0.0, 300.0, 1.0, PC), num ink.spacing, |_| true),
        field!("ink.scatter", "Scatter", "Dabs", "jitter spread random", slide(0.0, 200.0, 1.0, PC), num ink.scatter, |_| true),
        field!("ink.size_jitter", "Size jitter", "Dabs", "random vary", slide(0.0, 100.0, 1.0, PC), num ink.size_jitter, |_| true),
        field!("ink.angle_jitter", "Angle jitter", "Dabs", "random vary rotate", slide(0.0, 100.0, 1.0, PC), num ink.angle_jitter, |t| t.ink.roundness < 100.0 || t.ink.tip == Tip::Square),
        field!("ink.flow_jitter", "Flow jitter", "Dabs", "random vary tone", slide(0.0, 100.0, 1.0, PC), num ink.flow_jitter, |_| true),
        field!("ink.line", "Line style", "Line", "dash dotted solid", pick Line, ink.line, |_| true),
        field!("ink.dash", "Dash", "Line", "length", slide(1.0, 20.0, 0.5, "×"), num ink.dash, |t| matches!(t.ink.line, Line::Dashed | Line::DashDot)),
        field!("ink.gap", "Gap", "Line", "space", slide(0.5, 20.0, 0.5, "×"), num ink.gap, |t| t.ink.line != Line::Solid),
        field!("pencil.steps", "Straight lines keep to steps", "Snapping", "shift angle straight", flag pencil.steps, |_| true),
        field!("pencil.step", "Step", "Snapping", "shift angle straight", slide(5.0, 90.0, 5.0, DEG), num pencil.step, |t| t.pencil.steps),
        field!("pencil.neaten", "Hold still for a clean shape", "Snapping", "recognize shape circle rectangle triangle", flag pencil.neaten, |_| true),
    ]
});

pub(super) static TEXT: LazyLock<Vec<Field>> = LazyLock::new(|| {
    use crate::object::text::{Case, List, Overflow, Sizing};
    use crate::object::blend::Blend;
    use crate::object::{AlignX, AlignY};
    vec![
        field!(@ "text.font", "Font", "Font", "family typeface", Control::Font, |_| true,
            |t| Value::Text(t.text.font.clone()), |t, v| if let Value::Text(name) = v { t.text.font.clone_from(name) }),
        field!("text.italic", "Italic", "Font", "style slanted", mark text.italic, |_| true),
        field!("text.underline", "Underline", "Font", "style", mark text.underline, |_| true),
        field!("text.strike", "Strikethrough", "Font", "style", mark text.strike, |_| true),
        field!("text.size", "Size", "Font", "", fine(4.0, 400.0, 1.0, PT), num text.size, |_| true),
        field!("text.weight", "Weight", "Font", "bold light", slide(100.0, 900.0, 100.0, ""), num text.weight, |_| true),
        field!("text.color", "Colour", "Font", "color", color text.color, |_| true),
        field!("text.case", "Case", "Font", "upper lower title capitals", pick Case, text.case, |_| true),
        field!("text.align", "Align", "Paragraph", "left center right horizontal", pick AlignX, text.align, |_| true),
        field!("text.down", "Vertical", "Paragraph", "top middle bottom align", pick AlignY, text.down, |t| t.text.sizing == Sizing::Fixed),
        field!("text.line_gap", "Line height", "Paragraph", "spacing leading", slide(70.0, 300.0, 5.0, PC), num text.line_gap, |_| true),
        field!("text.letter_gap", "Letter spacing", "Paragraph", "tracking kerning", slide(-10.0, 50.0, 0.5, PC), num text.letter_gap, |_| true),
        field!("text.paragraph_gap", "Paragraph spacing", "Paragraph", "", slide(0.0, 100.0, 1.0, PT), num text.paragraph_gap, |_| true),
        field!("text.list", "List", "Paragraph", "bullets numbers checklist", pick List, text.list, |_| true),
        field!("text.indent", "List indent", "Paragraph", "", slide(40.0, 300.0, 5.0, PC), num text.indent, |t| t.text.list != List::None),
        field!("text.sizing", "Size to", "Box", "auto fixed width", pick Sizing, text.sizing, |_| true),
        field!("text.overflow", "Too much text", "Box", "overflow clip ellipsis shrink", pick Overflow, text.overflow, |t| t.text.sizing == Sizing::Fixed),
        field!("text.padding", "Padding", "Box", "inset margin", slide(0.0, 100.0, 1.0, PT), num text.padding, |_| true),
        field!("text.angle", "Rotation", "Box", "turn angle", slide(-180.0, 180.0, 1.0, DEG), num text.angle, |_| true),
        field!("text.fill", "Background", "Background and border", "fill", flag text.fill, |_| true),
        field!("text.fill_color", "Background colour", "Background and border", "fill color", color text.fill_color, |t| t.text.fill),
        field!("text.fill_opacity", "Background opacity", "Background and border", "fill", slide(0.0, 100.0, 1.0, PC), num text.fill_opacity, |t| t.text.fill),
        field!("text.border", "Border", "Background and border", "stroke width", slide(0.0, 40.0, 0.5, PT), num text.border, |_| true),
        field!("text.border_color", "Border colour", "Background and border", "stroke color", color text.border_color, |t| t.text.border > 0.0),
        field!("text.radius", "Corner radius", "Background and border", "rounded", fine(0.0, 200.0, 1.0, PT), num text.radius, |t| t.text.fill || t.text.border > 0.0 || t.text.sizing == Sizing::Fixed),
        field!("text.shadow", "Shadow", "Effects", "drop", flag text.shadow, |_| true),
        field!("text.shadow_color", "Shadow colour", "Effects", "color", color text.shadow_color, |t| t.text.shadow),
        field!("text.shadow_opacity", "Shadow strength", "Effects", "opacity", slide(0.0, 100.0, 1.0, PC), num text.shadow_opacity, |t| t.text.shadow),
        field!("text.shadow_blur", "Shadow softness", "Effects", "blur", slide(0.0, 80.0, 1.0, PT), num text.shadow_blur, |t| t.text.shadow),
        field!("text.shadow_x", "Shadow across", "Effects", "offset", slide(-60.0, 60.0, 1.0, PT), num text.shadow_x, |t| t.text.shadow),
        field!("text.shadow_y", "Shadow down", "Effects", "offset", slide(-60.0, 60.0, 1.0, PT), num text.shadow_y, |t| t.text.shadow),
        field!("text.outline", "Letter outline", "Effects", "stroke", slide(0.0, 20.0, 0.5, PT), num text.outline, |_| true),
        field!("text.outline_color", "Outline colour", "Effects", "stroke color", color text.outline_color, |t| t.text.outline > 0.0),
        field!("text.opacity", "Opacity", "Effects", "transparent alpha", slide(1.0, 100.0, 1.0, PC), num text.opacity, |_| true),
        field!("text.blend", "Blend mode", "Effects", "multiply screen", pick Blend, text.blend, |_| true),
    ]
});

pub(super) static ERASER: LazyLock<Vec<Field>> = LazyLock::new(|| {
    use ink::Tip;
    fn pixel(t: &Tools) -> bool {
        t.eraser.mode == EraserMode::Pixel
    }
    fn area(t: &Tools) -> bool {
        t.eraser.mode == EraserMode::Area
    }
    vec![
        field!("eraser.mode", "Erase", "Eraser", "mode whole part", pick EraserMode, eraser.mode, |_| true),
        field!("eraser.size", "Size", "Eraser", "width", fine(2.0, 400.0, 1.0, PT), num eraser.look.size, |t| !area(t)),
        field!("eraser.hardness", "Hardness", "Eraser", "soft edge", slide(0.0, 100.0, 1.0, PC), num eraser.look.hardness, pixel),
        field!("eraser.opacity", "Strength", "Eraser", "opacity partly", slide(1.0, 100.0, 1.0, PC), num eraser.look.opacity, pixel),
        field!("eraser.region", "Area", "Eraser", "rectangle lasso", pick Region, eraser.region, area),
        field!("eraser.reach", "Erase what is", "Eraser", "touched enclosed inside", pick Reach, eraser.reach, area),
        field!("eraser.outline", "Show what it erases", "Outline", "circle cursor pointer brush size", flag eraser.outline, |t| !area(t)),
        field!("eraser.outline_color", "Colour", "Outline", "color circle red area", color eraser.outline_color, |t| area(t) || t.eraser.outline),
        field!("eraser.tip", "Shape", "Tip", "round square", pick Tip, eraser.look.tip, pixel),
        field!("eraser.roundness", "Roundness", "Tip", "flat", slide(5.0, 100.0, 1.0, PC), num eraser.look.roundness, pixel),
        field!("eraser.angle", "Angle", "Tip", "rotate", slide(-90.0, 90.0, 1.0, DEG), num eraser.look.angle, |t| pixel(t) && (t.eraser.look.roundness < 100.0 || t.eraser.look.tip == Tip::Square)),
        field!("eraser.pressure", "Pen pressure", "Pressure", "stylus width", slide(0.0, 100.0, 1.0, PC), num eraser.look.pressure, pixel),
        field!("eraser.pressure_curve", "Pressure curve", "Pressure", "soft firm stylus", slide(-100.0, 100.0, 1.0, ""), num eraser.look.pressure_curve, |t| pixel(t) && t.eraser.look.pressure > 0.0),
        field!("eraser.smoothing", "Smoothing", "Pressure", "stabilizer steady", slide(0.0, 100.0, 1.0, PC), num eraser.smoothing, pixel),
        field!("eraser.ink", "Ink", "Erases", "strokes pencil types", flag eraser.on.ink, |_| true),
        field!("eraser.text", "Text", "Erases", "types", flag eraser.on.text, |t| t.eraser.mode != EraserMode::Stroke),
        field!("eraser.shapes", "Shapes", "Erases", "types", flag eraser.on.shapes, |t| t.eraser.mode != EraserMode::Stroke),
        field!("eraser.images", "Images", "Erases", "types pictures photos", flag eraser.on.images, |t| t.eraser.mode != EraserMode::Stroke),
        field!("eraser.data", "Tables and charts", "Erases", "types data graphs", flag eraser.on.data, |t| t.eraser.mode != EraserMode::Stroke),
        field!("eraser.math", "Formulas", "Erases", "types math latex", flag eraser.on.math, |t| t.eraser.mode != EraserMode::Stroke),
        field!("eraser.audio", "Audio", "Erases", "types sounds", flag eraser.on.audio, |t| t.eraser.mode != EraserMode::Stroke),
        field!("eraser.spare_locked", "Keep locked objects", "Erases", "protect respect", flag eraser.spare_locked, |_| true),
    ]
});

pub(super) static SELECT: LazyLock<Vec<Field>> = LazyLock::new(|| {
    fn any(t: &Tools) -> bool {
        t.place.count > 0
    }
    const FAR: f64 = 1e6;
    vec![
        field!(@ "select.arrange", "Arrange", "Arrange", "align distribute group lock order duplicate flip delete", Control::Actions, any,
            |_| Value::Flag(false), |_, _| {}),
        field!("place.x", "X", "Position and size", "left place", slide(-FAR, FAR, 0.1, PT), num place.x, any),
        field!("place.y", "Y", "Position and size", "top place", slide(-FAR, FAR, 0.1, PT), num place.y, any),
        field!("place.w", "Width", "Position and size", "scale", slide(1.0, FAR, 0.1, PT), num place.w, any),
        field!("place.h", "Height", "Position and size", "scale", slide(1.0, FAR, 0.1, PT), num place.h, any),
        field!("place.angle", "Rotation", "Position and size", "turn angle", slide(-180.0, 180.0, 1.0, DEG), num place.angle, any),
        field!("select.region", "Select with", "Selecting", "rectangle lasso marquee", pick Region, select.region, |_| true),
        field!("select.combine", "Selection", "Selecting", "add subtract intersect new", pick Combine, select.combine, |_| true),
        field!("select.reach", "Select what is", "Selecting", "touched enclosed inside", pick Reach, select.reach, |_| true),
        field!("select.ink", "Ink", "Selects", "strokes pencil types filter", flag select.on.ink, |_| true),
        field!("select.text", "Text", "Selects", "types filter", flag select.on.text, |_| true),
        field!("select.shapes", "Shapes", "Selects", "types filter", flag select.on.shapes, |_| true),
        field!("select.images", "Images", "Selects", "types filter pictures photos", flag select.on.images, |_| true),
        field!("select.data", "Tables and charts", "Selects", "types filter data graphs", flag select.on.data, |_| true),
        field!("select.math", "Formulas", "Selects", "types filter math latex", flag select.on.math, |_| true),
        field!("select.audio", "Audio", "Selects", "types filter sounds", flag select.on.audio, |_| true),
        field!("select.aspect", "Keep proportions", "Transform", "aspect ratio lock scale", flag select.aspect, |_| true),
        field!("select.turn_step", "Rotation step", "Transform", "shift angle", slide(1.0, 90.0, 1.0, DEG), num select.turn_step, |_| true),
        field!("select.nudge", "Arrow key step", "Transform", "nudge move", slide(0.5, 50.0, 0.5, PT), num select.nudge, |_| true),
        field!("select.big_nudge", "With Shift", "Transform", "nudge move arrow", slide(1.0, 200.0, 1.0, PT), num select.big_nudge, |_| true),
        field!("select.snap", "Snap to objects", "Snapping", "align magnet", flag select.snap, |_| true),
        field!("select.snap_sheet", "Snap to the page", "Snapping", "edge sheet magnet", flag select.snap_sheet, |_| true),
        field!("select.snap_grid", "Snap to the grid", "Snapping", "magnet", flag select.snap_grid, |_| true),
        field!("select.snap_reach", "Snap distance", "Snapping", "magnet strength", slide(2.0, 24.0, 1.0, PT), num select.snap_reach, |t| t.select.snap || t.select.snap_sheet || t.select.snap_grid),
        field!("select.guides", "Show guides", "Snapping", "lines", flag select.guides, |t| t.select.snap || t.select.snap_sheet),
        field!("select.handle", "Handle size", "Appearance", "", slide(6.0, 20.0, 1.0, PT), num select.handle, |_| true),
        field!("select.handles", "Handle shape", "Appearance", "round square", pick Handles, select.handles, |_| true),
        field!("select.outline", "Outline", "Appearance", "dashed solid", pick Outline, select.outline, |_| true),
        field!("select.weight", "Outline width", "Appearance", "", slide(0.5, 4.0, 0.5, PT), num select.weight, |_| true),
        field!("select.accent", "Colour", "Appearance", "color accent", color select.accent, |_| true),
        field!("select.readout", "Show size while dragging", "Appearance", "label measure", flag select.readout, |_| true),
    ]
});

/// A field for one shape parameter, shown while the shape has it.
macro_rules! param {
    ($id:literal, $label:literal, $words:literal, $control:expr, $param:ident) => {
        field!(@ $id, $label, "Shape", $words, $control,
            |t| t.shapes.param(shape::Param::$param).is_some(),
            |t| Value::Num(t.shapes.param(shape::Param::$param).unwrap_or(0.0)),
            |t, v| if let Value::Num(n) = v { t.shapes.set_param(shape::Param::$param, *n) })
    };
}

pub(super) static SHAPES: LazyLock<Vec<Field>> = LazyLock::new(|| {
    use crate::object::blend::Blend;
    use crate::object::{AlignX, AlignY};
    use shape::{Cap, Dash, Fill, Form, Head, Join, Pattern, Ramp, Route};
    fn fills(t: &Tools) -> bool {
        t.shapes.entry().fills()
    }
    fn fill(t: &Tools, kind: Fill) -> bool {
        fills(t) && t.shapes.look.fill == kind
    }
    fn stroked(t: &Tools) -> bool {
        t.shapes.look.stroke || !fills(t)
    }
    fn ends(t: &Tools) -> bool {
        t.shapes.entry().has_ends()
    }
    fn line(t: &Tools) -> bool {
        t.shapes.entry().is_line()
    }
    fn shadow(t: &Tools) -> bool {
        t.shapes.look.shadow
    }
    fn words(t: &Tools) -> bool {
        t.shapes.entry().has_text()
    }
    vec![
        field!(@ "shapes.kind", "Shape", "Shape", "picker kind", Control::Shapes, |_| true,
            |t| Value::Text(t.shapes.kind.clone()), |t, v| if let Value::Text(id) = v && shape::known(id).is_some() { t.shapes.kind.clone_from(id) }),
        param!(
            "shapes.sides",
            "Sides",
            "polygon corners",
            slide(3.0, 24.0, 1.0, ""),
            Sides
        ),
        param!(
            "shapes.points",
            "Points",
            "star",
            slide(3.0, 40.0, 1.0, ""),
            Points
        ),
        param!(
            "shapes.depth",
            "Depth",
            "star inner",
            slide(2.0, 95.0, 1.0, PC),
            Depth
        ),
        param!(
            "shapes.head_length",
            "Head",
            "arrow length",
            slide(10.0, 150.0, 1.0, PC),
            HeadLength
        ),
        param!(
            "shapes.shaft",
            "Shaft",
            "arrow thickness",
            slide(5.0, 100.0, 1.0, PC),
            Shaft
        ),
        param!(
            "shapes.notch",
            "Notch",
            "cut",
            slide(0.0, 50.0, 1.0, PC),
            Notch
        ),
        param!(
            "shapes.slant",
            "Slant",
            "skew",
            slide(0.0, 49.0, 1.0, PC),
            Slant
        ),
        param!(
            "shapes.peak",
            "Peak",
            "tip place",
            slide(0.0, 100.0, 1.0, PC),
            Peak
        ),
        param!(
            "shapes.thick",
            "Thickness",
            "ring",
            slide(3.0, 97.0, 1.0, PC),
            Thick
        ),
        param!(
            "shapes.start",
            "Start angle",
            "arc pie",
            slide(-180.0, 180.0, 1.0, DEG),
            Start
        ),
        param!(
            "shapes.sweep",
            "Sweep",
            "arc pie angle",
            slide(5.0, 360.0, 1.0, DEG),
            Sweep
        ),
        param!(
            "shapes.fold",
            "Depth",
            "cube cylinder 3d",
            slide(5.0, 60.0, 1.0, PC),
            Fold
        ),
        param!(
            "shapes.curl",
            "Curl",
            "bracket depth",
            slide(2.0, 50.0, 1.0, PC),
            Curl
        ),
        param!(
            "shapes.teeth",
            "Teeth",
            "count rays scallops",
            slide(3.0, 40.0, 1.0, ""),
            Teeth
        ),
        param!(
            "shapes.tail_x",
            "Tail across",
            "callout pointer",
            slide(-150.0, 250.0, 1.0, PC),
            TailX
        ),
        param!(
            "shapes.tail_y",
            "Tail down",
            "callout pointer",
            slide(-150.0, 250.0, 1.0, PC),
            TailY
        ),
        field!(@ "shapes.radius", "Corner radius", "Shape", "rounded", fine(0.0, 200.0, 1.0, PT),
            |t| t.shapes.entry().radius.is_some(),
            |t| Value::Num(t.shapes.form().1),
            |t, v| if let Value::Num(n) = v { t.shapes.set_form(|form| form.1 = *n) }),
        field!("shapes.fill", "Fill", "Fill", "solid gradient pattern none", pick Fill, shapes.look.fill, fills),
        field!("shapes.color", "Fill colour", "Fill", "color", color shapes.look.color, |t| fills(t) && t.shapes.look.fill != Fill::None && (t.shapes.look.fill != Fill::Pattern || t.shapes.look.pattern_back)),
        field!("shapes.fill_opacity", "Fill opacity", "Fill", "transparent alpha", slide(0.0, 100.0, 1.0, PC), num shapes.look.fill_opacity, |t| fills(t) && t.shapes.look.fill != Fill::None),
        field!("shapes.ramp", "Gradient", "Fill", "linear radial", pick Ramp, shapes.look.ramp, |t| fill(t, Fill::Gradient)),
        field!("shapes.color2", "Second colour", "Fill", "gradient color end", color shapes.look.color2, |t| fill(t, Fill::Gradient)),
        field!("shapes.ramp_angle", "Gradient angle", "Fill", "direction", slide(0.0, 360.0, 1.0, DEG), num shapes.look.ramp_angle, |t| fill(t, Fill::Gradient) && t.shapes.look.ramp == Ramp::Linear),
        field!("shapes.balance", "Gradient balance", "Fill", "middle", slide(5.0, 95.0, 1.0, PC), num shapes.look.balance, |t| fill(t, Fill::Gradient)),
        field!("shapes.spread", "Gradient spread", "Fill", "radius", slide(20.0, 200.0, 1.0, PC), num shapes.look.spread, |t| fill(t, Fill::Gradient) && t.shapes.look.ramp == Ramp::Radial),
        field!("shapes.pattern", "Pattern", "Fill", "lines hatch dots checks waves bricks", pick Pattern, shapes.look.pattern, |t| fill(t, Fill::Pattern)),
        field!("shapes.pattern_color", "Pattern colour", "Fill", "color", color shapes.look.pattern_color, |t| fill(t, Fill::Pattern)),
        field!("shapes.pattern_back", "Pattern background", "Fill", "behind", flag shapes.look.pattern_back, |t| fill(t, Fill::Pattern)),
        field!("shapes.pattern_gap", "Pattern spacing", "Fill", "gap", slide(4.0, 80.0, 1.0, PT), num shapes.look.pattern_gap, |t| fill(t, Fill::Pattern)),
        field!("shapes.pattern_weight", "Pattern weight", "Fill", "width", slide(0.5, 20.0, 0.5, PT), num shapes.look.pattern_weight, |t| fill(t, Fill::Pattern) && t.shapes.look.pattern != Pattern::Checks),
        field!("shapes.pattern_angle", "Pattern angle", "Fill", "rotate", slide(0.0, 180.0, 1.0, DEG), num shapes.look.pattern_angle, |t| fill(t, Fill::Pattern)),
        field!("shapes.stroke", "Outline", "Outline", "stroke border", flag shapes.look.stroke, fills),
        field!("shapes.stroke_color", "Outline colour", "Outline", "stroke line color", color shapes.look.stroke_color, stroked),
        field!("shapes.width", "Width", "Outline", "stroke thickness line", fine(0.5, 60.0, 0.5, PT), num shapes.look.width, stroked),
        field!("shapes.stroke_opacity", "Outline opacity", "Outline", "transparent alpha", slide(0.0, 100.0, 1.0, PC), num shapes.look.stroke_opacity, stroked),
        field!(@ "shapes.dash", "Line style", "Outline", "dash dotted solid", Control::Choice(Dash::NAMES), stroked,
            |t| Value::Pick(t.shapes.look.dash as usize),
            |t, v| if let Value::Pick(i) = v && let Some(one) = Dash::ALL.get(*i) { t.shapes.look.dash = *one }),
        field!("shapes.dash_on", "Dash", "Outline", "length", slide(0.0, 20.0, 0.5, "×"), num shapes.look.dash_on, |t| stroked(t) && t.shapes.look.dash == Dash::Custom),
        field!("shapes.dash_off", "Gap", "Outline", "space", slide(1.0, 20.0, 0.5, "×"), num shapes.look.dash_off, |t| stroked(t) && t.shapes.look.dash == Dash::Custom),
        field!("shapes.cap", "Ends", "Outline", "cap round flat square", pick Cap, shapes.look.cap, |t| stroked(t) && t.shapes.look.dash != Dash::Dotted && (t.shapes.look.dash != Dash::Solid || !fills(t))),
        field!("shapes.join", "Corners", "Outline", "join miter bevel round", pick Join, shapes.look.join, |t| stroked(t) && t.shapes.look.dash == Dash::Solid),
        field!("shapes.head_start", "Start", "Arrowheads", "arrow head end", pick Head, shapes.look.head_start, ends),
        field!("shapes.head_end", "End", "Arrowheads", "arrow head", pick Head, shapes.look.head_end, ends),
        field!("shapes.head_size", "Head size", "Arrowheads", "arrow", slide(2.0, 12.0, 0.5, "×"), num shapes.look.head_size, ends),
        field!("shapes.connect", "Attach to objects", "Connector", "stick follow snap", flag shapes.connect, line),
        field!("shapes.gap", "Gap", "Connector", "distance", slide(0.0, 40.0, 1.0, PT), num shapes.look.gap, |t| line(t) && t.shapes.connect),
        field!("shapes.bend", "Bend", "Connector", "curve elbow", slide(0.0, 100.0, 1.0, PC), num shapes.look.bend, |t| matches!(t.shapes.entry().form, Form::Line(Route::Elbow | Route::Curved, _))),
        field!("shapes.label_side", "Label place", "Text inside", "words label arrow line above below", pick crate::object::shape::label::Side, shapes.look.label_side, |t| t.shapes.entry().is_path()),
        field!("shapes.label_at", "Label position", "Text inside", "words label arrow line along", slide(0.0, 100.0, 1.0, PC), num shapes.look.label_at, |t| t.shapes.entry().is_path()),
        field!("shapes.text_font", "Font size", "Text inside", "words label", fine(4.0, 200.0, 1.0, PT), num shapes.look.text.size, words),
        field!(@ "shapes.text_family", "Font", "Text inside", "family typeface words label", Control::Font, words,
            |t| Value::Text(t.shapes.look.text.font.clone()), |t, v| if let Value::Text(name) = v { t.shapes.look.text.font.clone_from(name) }),
        field!("shapes.text_weight", "Font weight", "Text inside", "bold words label", slide(100.0, 900.0, 100.0, ""), num shapes.look.text.weight, words),
        field!("shapes.text_italic", "Italic", "Text inside", "words label", flag shapes.look.text.italic, words),
        field!("shapes.text_color", "Text colour", "Text inside", "color words label", color shapes.look.text.color, words),
        field!("shapes.text_align", "Align text", "Text inside", "left center right", pick AlignX, shapes.look.text.align, words),
        field!("shapes.text_down", "Text height", "Text inside", "top middle bottom vertical align", pick AlignY, shapes.look.text.down, words),
        field!("shapes.text_padding", "Text padding", "Text inside", "inset margin", slide(0.0, 60.0, 1.0, PT), num shapes.look.text.padding, words),
        field!("shapes.opacity", "Opacity", "Effects", "transparent alpha", slide(1.0, 100.0, 1.0, PC), num shapes.look.opacity, |_| true),
        field!("shapes.blend", "Blend mode", "Effects", "multiply screen", pick Blend, shapes.look.blend, |_| true),
        field!("shapes.shadow", "Shadow", "Effects", "drop", flag shapes.look.shadow, |_| true),
        field!("shapes.shadow_color", "Shadow colour", "Effects", "color", color shapes.look.shadow_color, shadow),
        field!("shapes.shadow_opacity", "Shadow strength", "Effects", "opacity", slide(0.0, 100.0, 1.0, PC), num shapes.look.shadow_opacity, shadow),
        field!("shapes.shadow_blur", "Shadow softness", "Effects", "blur", slide(0.0, 80.0, 1.0, PT), num shapes.look.shadow_blur, shadow),
        field!("shapes.shadow_x", "Shadow across", "Effects", "offset", slide(-60.0, 60.0, 1.0, PT), num shapes.look.shadow_x, shadow),
        field!("shapes.shadow_y", "Shadow down", "Effects", "offset", slide(-60.0, 60.0, 1.0, PT), num shapes.look.shadow_y, shadow),
        field!("shapes.center", "Draw from the centre", "Drawing", "alt middle", flag shapes.center, |t| !matches!(t.shapes.entry().form, Form::Points { .. })),
        field!("shapes.constrain", "Keep proportions", "Drawing", "shift aspect square", flag shapes.constrain, |t| !line(t) && !matches!(t.shapes.entry().form, Form::Points { .. })),
        field!("shapes.close", "Close the outline", "Drawing", "freeform polygon", flag shapes.close, |t| matches!(t.shapes.entry().form, Form::Points { closed: true })),
        field!("shapes.then_select", "Select after drawing", "Drawing", "switch tool", flag shapes.then_select, |_| true),
    ]
});

pub(super) static IMAGE: LazyLock<Vec<Field>> = LazyLock::new(|| {
    use crate::object::blend::Blend;
    fn picked(t: &Tools) -> bool {
        t.place.count > 0
    }
    fn shadow(t: &Tools) -> bool {
        t.image.shadow
    }
    vec![
        field!("image.brightness", "Brightness", "Adjust", "light dark exposure", slide(-100.0, 100.0, 1.0, ""), num image.brightness, |_| true),
        field!("image.contrast", "Contrast", "Adjust", "flat strong", slide(-100.0, 100.0, 1.0, ""), num image.contrast, |_| true),
        field!("image.saturation", "Saturation", "Adjust", "colour color grey black white vivid", slide(-100.0, 100.0, 1.0, ""), num image.saturation, |_| true),
        field!("image.warmth", "Warmth", "Adjust", "temperature cold white balance", slide(-100.0, 100.0, 1.0, ""), num image.warmth, |_| true),
        field!("image.invert", "Invert colours", "Adjust", "negative dark colors", flag image.invert, |_| true),
        field!("image.pixels", "Sharp pixels", "Adjust", "pixel art nearest smooth", flag image.pixels, |_| true),
        field!("image.radius", "Corner radius", "Frame", "rounded", fine(0.0, 400.0, 1.0, PT), num image.radius, |_| true),
        field!("image.border", "Border", "Frame", "stroke width outline", fine(0.0, 60.0, 0.5, PT), num image.border, |_| true),
        field!("image.border_color", "Border colour", "Frame", "stroke color", color image.border_color, |t| t.image.border > 0.0),
        field!("image.crop_left", "Left", "Crop", "cut trim", slide(0.0, 98.0, 0.5, PC), num image.left, picked),
        field!("image.crop_right", "Right", "Crop", "cut trim", slide(0.0, 98.0, 0.5, PC), num image.right, picked),
        field!("image.crop_top", "Top", "Crop", "cut trim", slide(0.0, 98.0, 0.5, PC), num image.top, picked),
        field!("image.crop_bottom", "Bottom", "Crop", "cut trim", slide(0.0, 98.0, 0.5, PC), num image.bottom, picked),
        field!("image.opacity", "Opacity", "Effects", "transparent alpha", slide(1.0, 100.0, 1.0, PC), num image.opacity, |_| true),
        field!("image.blend", "Blend mode", "Effects", "multiply screen", pick Blend, image.blend, |_| true),
        field!("image.shadow", "Shadow", "Effects", "drop", flag image.shadow, |_| true),
        field!("image.shadow_color", "Shadow colour", "Effects", "color", color image.shadow_color, shadow),
        field!("image.shadow_opacity", "Shadow strength", "Effects", "opacity", slide(0.0, 100.0, 1.0, PC), num image.shadow_opacity, shadow),
        field!("image.shadow_blur", "Shadow softness", "Effects", "blur", slide(0.0, 80.0, 1.0, PT), num image.shadow_blur, shadow),
        field!("image.shadow_x", "Shadow across", "Effects", "offset", slide(-60.0, 60.0, 1.0, PT), num image.shadow_x, shadow),
        field!("image.shadow_y", "Shadow down", "Effects", "offset", slide(-60.0, 60.0, 1.0, PT), num image.shadow_y, shadow),
    ]
});

pub(super) static DATA: LazyLock<Vec<Field>> = LazyLock::new(|| {
    use crate::object::data::{Form, Legend, Lines, Palette, Places, Stack};
    use crate::object::blend::Blend;
    use crate::object::{AlignX, AlignY};
    fn picked(t: &Tools) -> bool {
        t.place.count > 0
    }
    fn table(t: &Tools) -> bool {
        t.data.form == Form::Table
    }
    fn chart(t: &Tools) -> bool {
        !table(t)
    }
    fn round(t: &Tools) -> bool {
        matches!(t.data.form, Form::Pie | Form::Donut)
    }
    /// Has a scale beside it.
    fn plot(t: &Tools) -> bool {
        chart(t) && !round(t)
    }
    /// Has a scale beside and one under it.
    fn flat(t: &Tools) -> bool {
        plot(t) && t.data.form != Form::Radar
    }
    fn bars(t: &Tools) -> bool {
        matches!(t.data.form, Form::Columns | Form::Bars)
    }
    fn strokes(t: &Tools) -> bool {
        matches!(t.data.form, Form::Line | Form::Area | Form::Radar)
    }
    fn dots(t: &Tools) -> bool {
        strokes(t) && t.data.markers || t.data.form == Form::Scatter
    }
    fn lined(t: &Tools) -> bool {
        table(t) && t.data.lines != Lines::None
    }
    fn named(t: &Tools) -> bool {
        table(t) && (t.data.header_row || t.data.header_col)
    }
    fn backed(t: &Tools) -> bool {
        t.data.fill_opacity > 0.0
    }
    macro_rules! typed {
        ($id:literal, $label:literal, $section:literal, $words:literal, $hint:literal, $name:ident, $shown:expr) => {
            field!(@ $id, $label, $section, $words, Control::Text($hint), $shown,
                |t| Value::Text(t.data.$name.clone()), |t, v| if let Value::Text(words) = v { t.data.$name.clone_from(words) })
        };
    }
    macro_rules! tone {
        ($i:literal, $id:literal, $label:literal) => {
            field!(@ $id, $label, "Colours", "own color series palette", Control::Color, |t| chart(t) && t.data.palette == Palette::Own,
                |t| Value::Color(t.data.own[$i]), |t, v| if let Value::Color(c) = v { t.data.own[$i] = *c })
        };
    }
    vec![
        field!(@ "data.kind", "Kind", "Kind", "table chart graph column bar line area pie donut scatter radar", Control::Tiles(Form::NAMES), |_| true,
            |t| Value::Pick(t.data.form as usize),
            |t, v| if let Value::Pick(i) = v && let Some(one) = Form::ALL.get(*i) { t.data.form = *one }),
        field!("data.rows", "Rows", "Kind", "count size", slide(1.0, 60.0, 1.0, ""), num data.rows, |t| table(t) || picked(t)),
        field!("data.cols", "Columns", "Kind", "count size", slide(1.0, 20.0, 1.0, ""), num data.cols, |t| table(t) || picked(t)),
        field!("data.header_row", "First row is names", "Kind", "header heading", flag data.header_row, |_| true),
        field!("data.header_col", "First column is names", "Kind", "header heading", flag data.header_col, |_| true),
        typed!(
            "data.title",
            "Title",
            "Title",
            "heading caption name",
            "None",
            title,
            picked
        ),
        field!("data.title_size", "Title size", "Title", "heading caption", fine(6.0, 120.0, 1.0, PT), num data.title_size, |t| picked(t) && !t.data.title.is_empty()),
        field!("data.title_align", "Align title", "Title", "heading left center right", pick AlignX, data.title_align, |t| picked(t) && !t.data.title.is_empty()),
        field!(@ "data.font", "Font", "Words", "family typeface text", Control::Font, |_| true,
            |t| Value::Text(t.data.text.font.clone()), |t, v| if let Value::Text(name) = v { t.data.text.font.clone_from(name) }),
        field!("data.size", "Size", "Words", "font text", fine(4.0, 120.0, 1.0, PT), num data.text.size, |_| true),
        field!("data.weight", "Weight", "Words", "font bold text", slide(100.0, 900.0, 100.0, ""), num data.text.weight, |_| true),
        field!("data.color", "Colour", "Words", "color text ink", color data.text.color, |_| true),
        field!("data.italic", "Italic", "Words", "slanted text", flag data.text.italic, table),
        field!("data.align", "Align", "Words", "left center right text", pick AlignX, data.text.align, table),
        field!("data.down", "Vertical", "Words", "top middle bottom align text", pick AlignY, data.text.down, table),
        field!("data.numbers", "Numbers to the right", "Words", "align decimal", flag data.numbers, |t| table(t) && t.data.text.align == AlignX::Left),
        field!("data.header_weight", "Name weight", "Names", "header bold heading", slide(100.0, 900.0, 50.0, ""), num data.header_weight, named),
        field!("data.header_ink", "Name colour", "Names", "header color heading text", color data.header_ink, named),
        field!("data.header_fill", "Name background", "Names", "header color heading fill", color data.header_fill, named),
        field!("data.header_opacity", "Background opacity", "Names", "header heading fill", slide(0.0, 100.0, 1.0, PC), num data.header_opacity, named),
        field!("data.lines", "Lines", "Cells", "grid borders rows columns", pick Lines, data.lines, table),
        field!("data.line_width", "Line width", "Cells", "grid borders thickness", slide(0.5, 12.0, 0.5, PT), num data.line_width, lined),
        field!("data.line_color", "Line colour", "Cells", "grid borders color", color data.line_color, lined),
        field!("data.line_opacity", "Line opacity", "Cells", "grid borders", slide(0.0, 100.0, 1.0, PC), num data.line_opacity, lined),
        field!("data.stripes", "Striped rows", "Cells", "zebra banded", flag data.stripes, table),
        field!("data.stripe_color", "Stripe colour", "Cells", "zebra banded color", color data.stripe_color, |t| table(t) && t.data.stripes),
        field!("data.stripe_opacity", "Stripe opacity", "Cells", "zebra banded", slide(0.0, 100.0, 1.0, PC), num data.stripe_opacity, |t| table(t) && t.data.stripes),
        field!("data.padding", "Room in cells", "Cells", "padding inset margin", slide(0.0, 60.0, 1.0, PT), num data.text.padding, table),
        field!("data.palette", "Palette", "Colours", "color series scheme", pick Palette, data.palette, chart),
        field!("data.hue", "Colour", "Colours", "color series", color data.hue, |t| chart(t) && t.data.palette == Palette::Single),
        tone!(0, "data.own1", "First"),
        tone!(1, "data.own2", "Second"),
        tone!(2, "data.own3", "Third"),
        tone!(3, "data.own4", "Fourth"),
        tone!(4, "data.own5", "Fifth"),
        tone!(5, "data.own6", "Sixth"),
        tone!(6, "data.own7", "Seventh"),
        tone!(7, "data.own8", "Eighth"),
        field!("data.stack", "Series", "Marks", "stacked grouped percent", pick Stack, data.stack, |t| bars(t) || t.data.form == Form::Area),
        field!("data.bar", "Widest bar", "Marks", "thickness width column", fine(2.0, 200.0, 1.0, PT), num data.bar, bars),
        field!("data.bar_radius", "Rounded ends", "Marks", "corner radius bar column", slide(0.0, 60.0, 1.0, PT), num data.bar_radius, bars),
        field!("data.smooth", "Smooth", "Marks", "curve spline line", flag data.smooth, |t| matches!(t.data.form, Form::Line | Form::Area)),
        field!("data.stroke", "Line width", "Marks", "thickness stroke", slide(0.5, 20.0, 0.5, PT), num data.stroke, strokes),
        field!("data.markers", "Points", "Marks", "markers dots", flag data.markers, strokes),
        field!("data.marker", "Point size", "Marks", "markers dots", slide(3.0, 40.0, 1.0, PT), num data.marker, dots),
        field!("data.shade", "Shade", "Marks", "area fill opacity", slide(0.0, 100.0, 1.0, PC), num data.shade, |t| matches!(t.data.form, Form::Area | Form::Radar)),
        field!("data.hole", "Hole", "Marks", "donut ring thickness", slide(10.0, 95.0, 1.0, PC), num data.hole, |t| t.data.form == Form::Donut),
        field!("data.start", "Start angle", "Marks", "rotate turn pie", slide(-180.0, 180.0, 1.0, DEG), num data.start, round),
        field!("data.values", "Values", "Labels", "numbers data labels", flag data.values, |t| chart(t) && t.data.form != Form::Radar),
        field!("data.percent", "Percent", "Labels", "share labels", flag data.percent, round),
        field!("data.legend", "Legend", "Labels", "key names series", pick Legend, data.legend, chart),
        field!("data.names", "Names along the axis", "Labels", "category labels", flag data.names, plot),
        field!("data.scale", "Numbers along the axis", "Labels", "value scale ticks", flag data.scale, plot),
        typed!(
            "data.before",
            "Before numbers",
            "Labels",
            "prefix unit currency",
            "$",
            before,
            chart
        ),
        typed!(
            "data.after",
            "After numbers",
            "Labels",
            "suffix unit percent",
            "%",
            after,
            chart
        ),
        field!("data.places", "Decimals", "Labels", "places precision round", pick Places, data.places, chart),
        field!("data.short", "Shorten large numbers", "Labels", "thousand million compact", flag data.short, chart),
        field!("data.grid", "Grid", "Axes", "lines", flag data.grid, plot),
        field!("data.zero", "Start at zero", "Axes", "baseline scale range", flag data.zero, |t| matches!(t.data.form, Form::Line | Form::Scatter | Form::Radar)),
        typed!(
            "data.min",
            "Lowest",
            "Axes",
            "minimum scale range",
            "Automatic",
            min,
            |t| picked(t) && plot(t)
        ),
        typed!(
            "data.max",
            "Highest",
            "Axes",
            "maximum scale range",
            "Automatic",
            max,
            |t| picked(t) && plot(t)
        ),
        typed!(
            "data.title_x",
            "Title under it",
            "Axes",
            "axis name horizontal",
            "None",
            title_x,
            |t| picked(t) && flat(t)
        ),
        typed!(
            "data.title_y",
            "Title over it",
            "Axes",
            "axis name vertical",
            "None",
            title_y,
            |t| picked(t) && flat(t)
        ),
        field!("data.fill", "Background colour", "Background and border", "fill color", color data.fill, backed),
        field!("data.fill_opacity", "Background", "Background and border", "fill opacity", slide(0.0, 100.0, 1.0, PC), num data.fill_opacity, |_| true),
        field!("data.border", "Border", "Background and border", "outline stroke width", slide(0.0, 20.0, 0.5, PT), num data.border, |_| true),
        field!("data.border_color", "Border colour", "Background and border", "outline stroke color", color data.border_color, |t| t.data.border > 0.0),
        field!("data.radius", "Corner radius", "Background and border", "rounded", slide(0.0, 80.0, 1.0, PT), num data.radius, |_| true),
        field!("data.opacity", "Opacity", "Effects", "transparent alpha", slide(1.0, 100.0, 1.0, PC), num data.opacity, |_| true),
        field!("data.blend", "Blend mode", "Effects", "multiply screen", pick Blend, data.blend, |_| true),
        field!("data.shadow", "Shadow", "Effects", "drop", flag data.shadow, |_| true),
        field!("data.shadow_opacity", "Shadow strength", "Effects", "opacity", slide(0.0, 100.0, 1.0, PC), num data.shadow_opacity, |t| t.data.shadow),
        field!("data.shadow_blur", "Shadow softness", "Effects", "blur", slide(0.0, 80.0, 1.0, PT), num data.shadow_blur, |t| t.data.shadow),
        field!("data.shadow_y", "Shadow down", "Effects", "offset", slide(-60.0, 60.0, 1.0, PT), num data.shadow_y, |t| t.data.shadow),
    ]
});

pub(super) static MATH: LazyLock<Vec<Field>> = LazyLock::new(|| {
    use crate::object::data::{Form, Legend, Lines as Rules, Palette, Places};
    use crate::object::math::{Face, Style};
    use crate::object::blend::Blend;
    use crate::object::{AlignX, graph};
    fn writes(t: &Tools) -> bool {
        t.math.side == Side::Typing
    }
    fn typed(t: &Tools) -> bool {
        writes(t) && t.math.source == Source::Latex
    }
    fn traced(t: &Tools) -> bool {
        writes(t) && t.math.source == Source::Trace
    }
    fn own_ink(t: &Tools) -> bool {
        traced(t) && t.math.trace.ink == Ink::Own
    }
    fn read(t: &Tools) -> bool {
        writes(t) && t.math.source == Source::Select
    }
    /// Formulas read off the board that change it.
    fn put(t: &Tools) -> bool {
        read(t) && t.math.area.goes != Goes::Copy
    }
    fn shadow(t: &Tools) -> bool {
        writes(t) && t.math.look.shadow
    }
    fn graphs(t: &Tools) -> bool {
        !writes(t)
    }
    /// A graph that is there, for what is about that one only.
    fn picked(t: &Tools) -> bool {
        graphs(t) && t.place.count > 0
    }
    fn titled(t: &Tools) -> bool {
        picked(t) && !t.math.graph.chart.title.is_empty()
    }
    fn table(t: &Tools) -> bool {
        graphs(t) && t.math.graph.chart.form == Form::Table
    }
    /// Has axes.
    fn plot(t: &Tools) -> bool {
        graphs(t) && !table(t)
    }
    fn bars(t: &Tools) -> bool {
        graphs(t) && matches!(t.math.graph.chart.form, Form::Columns | Form::Bars)
    }
    fn dots(t: &Tools) -> bool {
        graphs(t) && t.math.graph.chart.form == Form::Scatter
    }
    fn strokes(t: &Tools) -> bool {
        plot(t) && !bars(t) && !dots(t)
    }
    fn lined(t: &Tools) -> bool {
        table(t) && t.math.graph.chart.lines != Rules::None
    }
    fn striped(t: &Tools) -> bool {
        table(t) && t.math.graph.chart.stripes
    }
    fn shaded(t: &Tools) -> bool {
        graphs(t) && t.math.graph.chart.shadow
    }
    macro_rules! typed {
        ($id:literal, $label:literal, $section:literal, $words:literal, $hint:literal, $($path:ident).+, $shown:expr) => {
            field!(@ $id, $label, $section, $words, Control::Text($hint), $shown,
                |t| Value::Text(t.math.graph.$($path).+.clone()), |t, v| if let Value::Text(words) = v { t.math.graph.$($path).+.clone_from(words) })
        };
    }
    macro_rules! tone {
        ($i:literal, $id:literal, $label:literal) => {
            field!(@ $id, $label, "Colours", "own color series palette", Control::Color, |t| plot(t) && t.math.graph.chart.palette == Palette::Own,
                |t| Value::Color(t.math.graph.chart.own[$i]), |t, v| if let Value::Color(c) = v { t.math.graph.chart.own[$i] = *c })
        };
    }
    vec![
        field!("math.side", "Does", "Mode", "typing visualization graph plot function", pick Side, math.side, |_| true),
        field!("math.source", "Mode", "Mode", "latex trace handwriting select recognize", pick Source, math.source, writes),
        field!("latex.preview", "Live preview", "Typing", "shows while", flag math.latex.preview, typed),
        field!("latex.stay", "Stay open for the next", "Typing", "box several keep", flag math.latex.stay, typed),
        field!("latex.brackets", "Close brackets", "Typing", "braces automatic pairs", flag math.latex.brackets, typed),
        field!("latex.symbols", "Symbols to insert", "Typing", "quick templates greek fraction root matrix palette", flag math.latex.symbols, typed),
        field!("latex.enter", "Enter", "Typing", "key return shift new line", pick Enter, math.latex.enter, typed),
        field!("latex.recent", "Recent formulas", "Typing", "history last", slide(0.0, 40.0, 1.0, ""), num math.latex.recent, typed),
        field!("latex.size", "Letters in the box", "Typing", "font size", slide(11.0, 28.0, 1.0, PT), num math.latex.size, typed),
        field!(@ "latex.macros", "Own commands", "Typing", "macros newcommand define shortcuts", Control::Lines(r"\R = \mathbb{R}"), typed,
            |t| Value::Text(t.math.latex.macros.clone()), |t, v| if let Value::Text(words) = v { t.math.latex.macros.clone_from(words) }),
        field!("trace.auto", "Convert by itself", "Trace", "automatic button", flag math.trace.auto, traced),
        field!("trace.pause", "Pause before that", "Trace", "wait delay seconds time", slide(0.3, 6.0, 0.1, "s"), num math.trace.pause, |t| traced(t) && t.math.trace.auto),
        field!("trace.gap", "Belongs together within", "Trace", "distance apart strokes group", fine(20.0, 1000.0, 5.0, PT), num math.trace.gap, traced),
        field!("trace.after", "The ink then", "Trace", "original handwriting remove hide keep", pick After, math.trace.after, traced),
        field!("trace.match_size", "As large as the writing", "Trace", "match size", flag math.trace.match_size, traced),
        field!("trace.match_color", "In the ink's colour", "Trace", "match color", flag math.trace.match_color, traced),
        field!("trace.confirm", "Ask before replacing", "Trace", "confirm check", flag math.trace.confirm, traced),
        field!("trace.sure", "Ask when less sure than", "Trace", "confidence confirm", slide(0.0, 100.0, 5.0, PC), num math.trace.sure, |t| traced(t) && !t.math.trace.confirm),
        field!("trace.ink", "Ink", "Ink while writing", "pencil brush", pick Ink, math.trace.ink, traced),
        field!("trace.size", "Ink width", "Ink while writing", "thickness size", fine(0.5, 60.0, 0.5, PT), num math.trace.size, own_ink),
        field!("trace.color", "Ink colour", "Ink while writing", "color", color math.trace.color, own_ink),
        field!("trace.opacity", "Ink opacity", "Ink while writing", "transparent", slide(5.0, 100.0, 1.0, PC), num math.trace.opacity, own_ink),
        field!("trace.smoothing", "Ink smoothing", "Ink while writing", "stabilizer steady", slide(0.0, 100.0, 1.0, PC), num math.trace.smoothing, own_ink),
        field!("read.region", "Area", "Select", "rectangle lasso", pick Region, math.area.region, read),
        field!("read.reach", "Read what is", "Select", "touched enclosed inside", pick Reach, math.area.reach, read),
        field!("read.goes", "The formula goes", "Select", "result beside place clipboard copy", pick Goes, math.area.goes, read),
        field!("read.lines", "Several lines are", "Select", "one formula each split", pick Lines, math.area.lines, read),
        field!("read.after", "The originals then", "Select", "remove hide keep", pick After, math.area.after, |t| read(t) && t.math.area.goes == Goes::Place),
        field!("read.match_size", "As large as what was read", "Select", "match size", flag math.area.match_size, put),
        field!("read.match_color", "In the ink's colour", "Select", "match color", flag math.area.match_color, put),
        field!("read.confirm", "Ask before replacing", "Select", "confirm check", flag math.area.confirm, read),
        field!("read.sure", "Ask when less sure than", "Select", "confidence confirm", slide(0.0, 100.0, 5.0, PC), num math.area.sure, |t| read(t) && !t.math.area.confirm),
        field!("read.ink", "Ink", "Reads", "strokes pencil types", flag math.area.on.ink, read),
        field!("read.text", "Text", "Reads", "types words", flag math.area.on.text, read),
        field!("read.shapes", "Shapes", "Reads", "types lines", flag math.area.on.shapes, read),
        field!("read.images", "Images", "Reads", "types pictures photos", flag math.area.on.images, read),
        field!("read.data", "Tables and charts", "Reads", "types data", flag math.area.on.data, read),
        field!("read.math", "Formulas", "Reads", "types math", flag math.area.on.math, read),
        field!("math.size", "Size", "Letters", "font height", fine(4.0, 400.0, 1.0, PT), num math.look.size, writes),
        field!("math.style", "Style", "Letters", "display inline sums fractions", pick Style, math.look.style, writes),
        field!("math.color", "Colour", "Letters", "color ink", color math.look.color, writes),
        field!("math.face", "Font", "Letters", "typeface bold sans typewriter upright", pick Face, math.look.face, writes),
        field!("math.align", "Align lines", "Lines", "left center right several", pick AlignX, math.look.align, writes),
        field!("math.line_gap", "Line spacing", "Lines", "leading height matrix rows", slide(50.0, 300.0, 5.0, PC), num math.look.line_gap, writes),
        field!("math.padding", "Padding", "Background and border", "inset margin room", slide(0.0, 100.0, 1.0, PT), num math.look.padding, writes),
        field!("math.fill_opacity", "Background", "Background and border", "fill opacity", slide(0.0, 100.0, 1.0, PC), num math.look.fill_opacity, writes),
        field!("math.fill", "Background colour", "Background and border", "fill color", color math.look.fill, |t| writes(t) && t.math.look.fill_opacity > 0.0),
        field!("math.border", "Border", "Background and border", "outline stroke width frame", slide(0.0, 20.0, 0.5, PT), num math.look.border, writes),
        field!("math.border_color", "Border colour", "Background and border", "outline stroke color", color math.look.border_color, |t| writes(t) && t.math.look.border > 0.0),
        field!("math.radius", "Corner radius", "Background and border", "rounded", slide(0.0, 80.0, 1.0, PT), num math.look.radius, |t| writes(t) && (t.math.look.border > 0.0 || t.math.look.fill_opacity > 0.0)),
        field!("math.opacity", "Opacity", "Effects", "transparent alpha", slide(1.0, 100.0, 1.0, PC), num math.look.opacity, writes),
        field!("math.blend", "Blend mode", "Effects", "multiply screen", pick Blend, math.look.blend, writes),
        field!("math.shadow", "Shadow", "Effects", "drop", flag math.look.shadow, writes),
        field!("math.shadow_opacity", "Shadow strength", "Effects", "opacity", slide(0.0, 100.0, 1.0, PC), num math.look.shadow_opacity, shadow),
        field!("math.shadow_blur", "Shadow softness", "Effects", "blur", slide(0.0, 80.0, 1.0, PT), num math.look.shadow_blur, shadow),
        field!("math.shadow_y", "Shadow down", "Effects", "offset", slide(-60.0, 60.0, 1.0, PT), num math.look.shadow_y, shadow),
        field!(@ "graph.kind", "Kind", "Kind", "graph plot chart line area scatter columns bars table of values", Control::Tiles(graph::NAMES), graphs,
            |t| Value::Pick(graph::FORMS.iter().position(|form| *form == t.math.graph.chart.form).unwrap_or(0)),
            |t, v| if let Value::Pick(i) = v && let Some(one) = graph::FORMS.get(*i) { t.math.graph.chart.form = *one }),
        typed!(
            "graph.step",
            "One value every",
            "Kind",
            "step distance spacing apart",
            "Automatic",
            step,
            |t| picked(t) && !strokes(t)
        ),
        typed!(
            "graph.title",
            "Title",
            "Title",
            "heading caption name",
            "None",
            chart.title,
            picked
        ),
        field!("graph.title_size", "Title size", "Title", "heading caption", fine(6.0, 120.0, 1.0, PT), num math.graph.chart.title_size, titled),
        field!("graph.title_align", "Align title", "Title", "heading left center right", pick AlignX, math.graph.chart.title_align, titled),
        field!(@ "graph.font", "Font", "Words", "family typeface text", Control::Font, graphs,
            |t| Value::Text(t.math.graph.chart.text.font.clone()), |t, v| if let Value::Text(name) = v { t.math.graph.chart.text.font.clone_from(name) }),
        field!("graph.size", "Size", "Words", "font text formula", fine(4.0, 120.0, 1.0, PT), num math.graph.chart.text.size, graphs),
        field!("graph.weight", "Weight", "Words", "font bold text", slide(100.0, 900.0, 100.0, ""), num math.graph.chart.text.weight, graphs),
        field!("graph.color", "Colour", "Words", "color text ink", color math.graph.chart.text.color, graphs),
        field!("graph.header_ink", "Name colour", "Names", "header color heading text", color math.graph.chart.header_ink, table),
        field!("graph.header_fill", "Name background", "Names", "header color heading fill", color math.graph.chart.header_fill, table),
        field!("graph.header_opacity", "Background opacity", "Names", "header heading fill", slide(0.0, 100.0, 1.0, PC), num math.graph.chart.header_opacity, table),
        field!("graph.lines", "Lines", "Cells", "grid borders rows columns", pick Rules, math.graph.chart.lines, table),
        field!("graph.line_width", "Line width", "Cells", "grid borders thickness", slide(0.5, 12.0, 0.5, PT), num math.graph.chart.line_width, lined),
        field!("graph.line_color", "Line colour", "Cells", "grid borders color", color math.graph.chart.line_color, lined),
        field!("graph.line_opacity", "Line opacity", "Cells", "grid borders", slide(0.0, 100.0, 1.0, PC), num math.graph.chart.line_opacity, lined),
        field!("graph.stripes", "Striped rows", "Cells", "zebra banded", flag math.graph.chart.stripes, table),
        field!("graph.stripe_color", "Stripe colour", "Cells", "zebra banded color", color math.graph.chart.stripe_color, striped),
        field!("graph.stripe_opacity", "Stripe opacity", "Cells", "zebra banded", slide(0.0, 100.0, 1.0, PC), num math.graph.chart.stripe_opacity, striped),
        field!("graph.padding", "Room in cells", "Cells", "padding inset margin", slide(0.0, 60.0, 1.0, PT), num math.graph.chart.text.padding, table),
        field!("graph.palette", "Palette", "Colours", "color series scheme", pick Palette, math.graph.chart.palette, plot),
        field!("graph.hue", "Colour", "Colours", "color series", color math.graph.chart.hue, |t| plot(t) && t.math.graph.chart.palette == Palette::Single),
        tone!(0, "graph.own1", "First"),
        tone!(1, "graph.own2", "Second"),
        tone!(2, "graph.own3", "Third"),
        tone!(3, "graph.own4", "Fourth"),
        tone!(4, "graph.own5", "Fifth"),
        tone!(5, "graph.own6", "Sixth"),
        tone!(6, "graph.own7", "Seventh"),
        tone!(7, "graph.own8", "Eighth"),
        field!("graph.bar", "Widest bar", "Marks", "thickness width column", fine(2.0, 200.0, 1.0, PT), num math.graph.chart.bar, bars),
        field!("graph.bar_radius", "Rounded ends", "Marks", "corner radius bar column", slide(0.0, 60.0, 1.0, PT), num math.graph.chart.bar_radius, bars),
        field!("graph.stroke", "Line width", "Marks", "thickness stroke curve", slide(0.5, 20.0, 0.5, PT), num math.graph.chart.stroke, strokes),
        field!("graph.marker", "Point size", "Marks", "markers dots", slide(3.0, 40.0, 1.0, PT), num math.graph.chart.marker, dots),
        field!("graph.shade", "Shade", "Marks", "area fill opacity region", slide(0.0, 100.0, 1.0, PC), num math.graph.chart.shade, strokes),
        field!("graph.crossings", "Mark crossings", "Marks", "intersection points solutions", flag math.graph.crossings, plot),
        field!("graph.coordinates", "Say where they are", "Marks", "intersection points coordinates", flag math.graph.coordinates, |t| plot(t) && t.math.graph.crossings),
        field!("graph.values", "Values", "Labels", "numbers data labels", flag math.graph.chart.values, |t| bars(t) || dots(t)),
        field!("graph.legend", "Formula", "Labels", "legend key names", pick Legend, math.graph.chart.legend, plot),
        field!("graph.names", "Numbers along x", "Labels", "scale ticks axis", flag math.graph.chart.names, plot),
        field!("graph.scale", "Numbers along y", "Labels", "value scale ticks axis", flag math.graph.chart.scale, plot),
        typed!(
            "graph.before",
            "Before numbers",
            "Labels",
            "prefix unit currency",
            "$",
            chart.before,
            graphs
        ),
        typed!(
            "graph.after",
            "After numbers",
            "Labels",
            "suffix unit percent",
            "%",
            chart.after,
            graphs
        ),
        field!("graph.places", "Decimals", "Labels", "places precision round", pick Places, math.graph.chart.places, graphs),
        field!("graph.short", "Shorten large numbers", "Labels", "thousand million compact", flag math.graph.chart.short, graphs),
        field!("graph.grid", "Grid", "Axes", "lines", flag math.graph.chart.grid, plot),
        field!("graph.zero", "Zero always in view", "Axes", "baseline scale range", flag math.graph.chart.zero, |t| graphs(t) && matches!(t.math.graph.chart.form, Form::Line | Form::Scatter)),
        field!("graph.equal", "Circles stay round", "Axes", "same scale proportions square ratio", flag math.graph.equal, strokes),
        typed!(
            "graph.x_min",
            "x from",
            "Axes",
            "minimum lowest scale range",
            "Automatic",
            x_min,
            picked
        ),
        typed!(
            "graph.x_max",
            "x to",
            "Axes",
            "maximum highest scale range",
            "Automatic",
            x_max,
            picked
        ),
        typed!(
            "graph.min",
            "y from",
            "Axes",
            "minimum lowest scale range",
            "Automatic",
            chart.min,
            |t| picked(t) && plot(t)
        ),
        typed!(
            "graph.max",
            "y to",
            "Axes",
            "maximum highest scale range",
            "Automatic",
            chart.max,
            |t| picked(t) && plot(t)
        ),
        typed!(
            "graph.title_x",
            "Title under it",
            "Axes",
            "axis name horizontal",
            "None",
            chart.title_x,
            |t| picked(t) && plot(t)
        ),
        typed!(
            "graph.title_y",
            "Title over it",
            "Axes",
            "axis name vertical",
            "None",
            chart.title_y,
            |t| picked(t) && plot(t)
        ),
        field!("graph.fill", "Background colour", "Background and border", "fill color", color math.graph.chart.fill, |t| graphs(t) && t.math.graph.chart.fill_opacity > 0.0),
        field!("graph.fill_opacity", "Background", "Background and border", "fill opacity", slide(0.0, 100.0, 1.0, PC), num math.graph.chart.fill_opacity, graphs),
        field!("graph.border", "Border", "Background and border", "outline stroke width", slide(0.0, 20.0, 0.5, PT), num math.graph.chart.border, graphs),
        field!("graph.border_color", "Border colour", "Background and border", "outline stroke color", color math.graph.chart.border_color, |t| graphs(t) && t.math.graph.chart.border > 0.0),
        field!("graph.radius", "Corner radius", "Background and border", "rounded", slide(0.0, 80.0, 1.0, PT), num math.graph.chart.radius, graphs),
        field!("graph.opacity", "Opacity", "Effects", "transparent alpha", slide(1.0, 100.0, 1.0, PC), num math.graph.chart.opacity, graphs),
        field!("graph.blend", "Blend mode", "Effects", "multiply screen", pick Blend, math.graph.chart.blend, graphs),
        field!("graph.shadow", "Shadow", "Effects", "drop", flag math.graph.chart.shadow, graphs),
        field!("graph.shadow_opacity", "Shadow strength", "Effects", "opacity", slide(0.0, 100.0, 1.0, PC), num math.graph.chart.shadow_opacity, shaded),
        field!("graph.shadow_blur", "Shadow softness", "Effects", "blur", slide(0.0, 80.0, 1.0, PT), num math.graph.chart.shadow_blur, shaded),
        field!("graph.shadow_y", "Shadow down", "Effects", "offset", slide(-60.0, 60.0, 1.0, PT), num math.graph.chart.shadow_y, shaded),
    ]
});

pub(super) static AUDIO: LazyLock<Vec<Field>> = LazyLock::new(|| {
    use crate::object::blend::Blend;
    // New sounds start as the settings of the app say.
    fn picked(t: &Tools) -> bool {
        t.place.count > 0
    }
    vec![
        field!("audio.speed", "Speed", "Playback", "tempo rate fast slow pitch", slide(0.25, 4.0, 0.05, "×"), num audio.speed, picked),
        field!("audio.volume", "Volume", "Playback", "loud quiet mute", slide(0.0, 100.0, 1.0, PC), num audio.volume, picked),
        field!("audio.reverse", "Reverse", "Playback", "backwards", flag audio.reverse, picked),
        field!("audio.looped", "Loop", "Playback", "repeat again", flag audio.looped, picked),
        field!("audio.color", "Colour", "Card", "color ink waveform", color audio.color, |_| true),
        field!("audio.fill_opacity", "Background", "Card", "fill opacity", slide(0.0, 100.0, 1.0, PC), num audio.fill_opacity, |_| true),
        field!("audio.fill", "Background colour", "Card", "fill color", color audio.fill, |t| t.audio.fill_opacity > 0.0),
        field!("audio.radius", "Corner radius", "Card", "rounded", slide(0.0, 80.0, 1.0, PT), num audio.radius, |t| t.audio.fill_opacity > 0.0),
        field!("audio.opacity", "Opacity", "Effects", "transparent alpha", slide(1.0, 100.0, 1.0, PC), num audio.opacity, |_| true),
        field!("audio.blend", "Blend mode", "Effects", "multiply screen", pick Blend, audio.blend, |_| true),
    ]
});

pub(super) static LASER: LazyLock<Vec<Field>> = LazyLock::new(|| {
    use laser::{Draws, Light};
    fn is(t: &Tools, light: Light) -> bool {
        t.laser.light == light
    }
    vec![
        field!("laser.light", "Style", "Light", "dot ring spotlight pointer", pick Light, laser.light, |_| true),
        field!("laser.size", "Size", "Light", "dot width", slide(4.0, 60.0, 1.0, PT), num laser.size, |t| !is(t, Light::Ring)),
        field!("laser.ring", "Size", "Light", "ring highlight width", slide(20.0, 300.0, 2.0, PT), num laser.ring, |t| is(t, Light::Ring)),
        field!("laser.spot", "Spotlight size", "Light", "width circle", slide(60.0, 1200.0, 10.0, PT), num laser.spot, |t| is(t, Light::Spotlight)),
        field!("laser.dark", "Darkness", "Light", "spotlight dim around", slide(10.0, 95.0, 1.0, PC), num laser.dark, |t| is(t, Light::Spotlight)),
        field!("laser.soft", "Soft edge", "Light", "spotlight blur", slide(0.0, 100.0, 1.0, PC), num laser.soft, |t| is(t, Light::Spotlight)),
        field!("laser.color", "Colour", "Light", "color red green", color laser.color, |_| true),
        field!("laser.draws", "Shape", "Drawing", "freehand line arrow rectangle ellipse", pick Draws, laser.draws, |_| true),
        field!("laser.width", "Ink width", "Drawing", "thickness", slide(1.0, 40.0, 0.5, PT), num laser.width, |_| true),
        field!("laser.stays", "Stays for", "Drawing", "fade seconds time", slide(0.5, 30.0, 0.5, "s"), num laser.stays, |_| true),
        field!("laser.together", "Fade all at once", "Drawing", "together wait vanish", flag laser.together, |_| true),
        field!("laser.ripple", "Ripple on press", "Drawing", "click wave", flag laser.ripple, |_| true),
    ]
});
