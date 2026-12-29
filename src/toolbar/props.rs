//! The tools that stand in the bar as things instead of icons: the pen of the preset that was
//! picked, with a tip in its colour, an eraser in its sleeve, and a card cut to the shape that is
//! drawn next. A picked pen or eraser is raised over the bar's inner edge. They always point
//! at the middle of the window: they hang from its top, and lie across an upright bar. The card lies
//! on the bar, so it grows thicker instead of leaving it.

use super::dock::{Item, PAD, Plan};
use super::panel;
use crate::canvas::Canvas;
use crate::interface::layout::Edge;
use crate::interface::motion::{HOVER, LEAVE, LIFT, PRESS, Paced, RELEASE};
use crate::interface::surfaces::words;
use crate::interface::theme::{Theme, prop};
use crate::object::shape;
use crate::tools::Tool;
use rune::{Color, El, Shape, Transition, el};
use std::f32::consts::PI;

/// The box they are drawn in. The long ones go on below the floor they stand on.
const BOX: [f32; 2] = [24.0, 64.0];
/// Room over a button for what is raised.
const HEADROOM: f32 = 30.0;
/// How far a picked tool rises. Under the open settings there is less room.
const RISE: f32 = 18.0;
const LOW_RISE: f32 = 11.0;
/// In a bar of two rows it must stay clear of the row above.
const ROW_RISE: f32 = 5.0;
/// How thick the card is, how much thicker when picked, and in how many layers it is drawn.
const THICK: f32 = 2.2;
const STACK: f32 = 4.0;
const LAYERS: usize = 4;
/// A tool that is not picked stands in the shade.
const SHADE: [f32; 2] = [0.62, 0.86];
const LABEL_ROOM: f32 = 15.0;

/// Whether the tool stands in the bar as a thing.
pub fn has(tool: Tool) -> bool {
    matches!(tool, Tool::Pencil | Tool::Eraser | Tool::Shapes)
}

/// The tool in its button, or nothing for one that has an icon.
pub fn view(c: &Canvas, tool: Tool, plan: &Plan) -> Option<El> {
    let picked = f32::from(u8::from(c.tool() == tool));
    let paper = c.paper();
    let page = [paper.fill(c.theme()), paper.ink(c.theme())];
    let room = if panel::is_open(c) { LOW_RISE } else { RISE };
    standing(c, tool, plan, c.theme(), page, [picked, room])
}

/// The same in a bar of the colours `t`, over a page that has a colour and an ink. `picked` tells how
/// far it is picked, and how high it may rise then.
pub(crate) fn standing(
    c: &Canvas,
    tool: Tool,
    plan: &Plan,
    t: &Theme,
    page: [Color; 2],
    [picked, room]: [f32; 2],
) -> Option<El> {
    if !has(tool) {
        return None;
    }
    let [width, height] = plan.tool;
    let scale = plan.icon / 18.0;
    let rows = plan.lines > 1;
    let edge = plan.edge;
    let upright = edge.upright();
    let [out_x, out_y] = edge.out();
    let rise = picked * if rows { ROW_RISE } else { room } * scale.min(1.1);
    // It stands on the bar's edge of the window, or on its name. In an upright bar the name is
    // beside it instead.
    let deep = if upright { width } else { height };
    let floor = match (plan.labels && !upright, rows) {
        (true, _) => height - LABEL_ROOM,
        (false, true) => deep,
        (false, false) => deep + PAD - 1.0,
    };
    let clear = height - if plan.labels { LABEL_ROOM } else { 0.0 };
    let wide = BOX[0] * scale;
    let left = (width - wide) / 2.0;
    let [rest, hovered] = SHADE.map(|shade| shade + (1.0 - shade) * picked);
    let shaded = |thing: El| {
        thing
            .group_opacity(rest, hovered)
            .group_motion(HOVER, LEAVE)
            .group_press_scale(0.94)
            .press_motion(PRESS, RELEASE)
            .a11y_hidden()
    };
    let raised = |thing: El, [x, y]: [f32; 2]| {
        thing
            .absolute(0.0, 0.0)
            .offset(x, y)
            .offset_motion(LIFT)
            .pixel_snap_offset(false)
    };
    let key = format!("thing-{}", tool.key());
    let stage = if tool == Tool::Shapes {
        let [rim, face] = shape::card(
            c.kit.now.shapes.entry(),
            &c.kit.now.shapes.look,
            [wide; 2],
            page[0],
            page[1],
        );
        let stack = picked * STACK * scale;
        let room = if plan.labels { clear + 4.0 } else { height };
        let from = if plan.labels && edge == Edge::Top {
            LABEL_ROOM - 4.0
        } else {
            0.0
        };
        let layers = (0..=LAYERS).map(|i| {
            let by = stack * i as f32 / LAYERS as f32 - THICK;
            raised(el().size(wide, wide), [0.0, -by]).shape(rim.clone())
        });
        shaded(el().absolute(left, from + (room - wide - THICK) / 2.0))
            .size(wide, wide)
            .children(layers)
            .child(
                raised(el().size(wide, wide), [0.0, -stack])
                    .key(key)
                    .shape(face),
            )
    } else {
        // Names make an upright bar wider, and a raised tool still has to reach its outer edge.
        let scale = scale.max((floor + RISE - 4.0) / BOX[1]);
        let wide = BOX[0] * scale;
        let left = (width - wide) / 2.0;
        let tall = BOX[1] * scale;
        let (name, art, foot) = if tool == Tool::Eraser {
            ("Eraser", eraser(), 19.2)
        } else {
            let ink = c.kit.now.ink.color;
            let (art, foot) = pen(&c.kit.pen, ink.map_or(page[1], Color::srgb));
            (&*c.kit.pen, art, foot)
        };
        let foot = foot * scale;
        let to = [-out_x * rise, -out_y * rise];
        // Another pen comes up out of the bar as the last one goes down into it.
        let from = Transition::offset(out_x * 44.0 * scale, out_y * 44.0 * scale);
        let art = shaded(el().key(format!("pen-{name}")).absolute(0.0, 0.0))
            .size(wide, tall)
            .shape(art)
            .transition(from.paced(LIFT, LEAVE));
        // Darker towards the floor, so it stands in the bar and not in front of it.
        let dusk = |y: f32, angle: f32, floor: Color| {
            el().absolute((width - foot) / 2.0, y)
                .size(foot, 14.0)
                .linear_gradient(angle, [(0.0, floor.alpha(0.0)), (1.0, floor.alpha(0.6))])
                .a11y_hidden()
        };
        let place = |thing: El, to: [f32; 2]| raised(thing, to).key(key);
        let stage = el().clip_rounded(0.0);
        match edge {
            Edge::Bottom => stage
                .absolute(0.0, -HEADROOM)
                .size(width, HEADROOM + floor)
                .child(
                    el().absolute(left, HEADROOM + 4.0)
                        .child(place(el().size(wide, tall), to).child(art)),
                )
                .child(dusk(HEADROOM + floor - 14.0, PI, t.surface_low)),
            Edge::Top => stage
                .absolute(0.0, height - floor)
                .size(width, HEADROOM + floor)
                .child(
                    el().absolute(left, floor - 4.0 - tall)
                        .child(place(el().size(wide, tall), to).child(art.scale_xy(1.0, -1.0))),
                )
                .child(dusk(0.0, 0.0, t.surface_top)),
            // Turned a quarter, and on the right also mirrored, so the light still comes from above.
            Edge::Left | Edge::Right => {
                let long = HEADROOM + floor;
                let (from, middle, art, dark, angle) = if edge == Edge::Left {
                    let art = art.rotate(PI / 2.0);
                    (width - floor, floor - 4.0 - tall / 2.0, art, 0.0, PI * 1.5)
                } else {
                    let art = art.scale_xy(-1.0, 1.0).rotate(-PI / 2.0);
                    let middle = HEADROOM + 4.0 + tall / 2.0;
                    (-HEADROOM, middle, art, long - 14.0, PI / 2.0)
                };
                let shade = t.surface_low.mix(t.surface_top, 0.5);
                // The first one lies at the bar's round end, which cuts it off.
                let first = !rows && plan.places.first().is_some_and(|p| p.0 == Item::Tool(tool));
                let (above, round) = if first {
                    (PAD - 1.0, plan.radius - 1.0)
                } else {
                    (0.0, 0.0)
                };
                let corners = match edge {
                    Edge::Left => [round, 0.0, 0.0, 0.0],
                    _ => [0.0, round, 0.0, 0.0],
                };
                stage
                    .absolute(from, -above)
                    .size(long, (above + clear).max(2.0 * round))
                    .clip_corners(corners)
                    .child(
                        el().absolute(middle - wide / 2.0, above + (clear - tall) / 2.0)
                            .child(place(el().size(wide, tall), to).child(art)),
                    )
                    .child(
                        el().absolute(dark, above + (clear - foot) / 2.0)
                            .size(14.0, foot)
                            .linear_gradient(
                                angle,
                                [(0.0, shade.alpha(0.0)), (1.0, shade.alpha(0.6))],
                            )
                            .a11y_hidden(),
                    )
            }
        }
    };
    let color = t.icon.mix(t.on_selected, picked);
    let name = plan.labels.then(|| {
        rune::row()
            .absolute(
                0.0,
                if edge == Edge::Top {
                    0.0
                } else {
                    height - LABEL_ROOM
                },
            )
            .size(width, LABEL_ROOM)
            .center()
            .child(words(tool.name(), 10.0, color))
    });
    Some(el().size(width, height).child(stage).children(name))
}

/// The pen a preset is drawn as, and how wide it stands. One this version does not know is a
/// pencil.
fn pen(preset: &str, ink: Color) -> (Shape, f32) {
    match preset {
        "Pen" => (fineliner(ink), 10.0),
        "Marker" => (marker(ink), 18.0),
        "Highlighter" => (highlighter(ink), 19.0),
        "Brush" => (brush(ink), 10.0),
        "Calligraphy" => (fountain(ink), 13.0),
        "Chalk" => (chalk(ink), 13.0),
        "Airbrush" => (can(ink), 18.0),
        _ => (pencil(ink), 16.0),
    }
}

/// A thing made of the ink's colour: its lit side, its front and its dark side. Even black ink
/// shows on the bar by the first.
fn dyed(ink: Color) -> [Color; 3] {
    [
        ink.mix(Color::WHITE, 0.26),
        ink.mix(Color::WHITE, 0.08),
        ink.mix(Color::BLACK, 0.24),
    ]
}

/// Shapes out of paths and colours, one over the other.
pub(crate) fn drawn<'a>(parts: impl IntoIterator<Item = (&'a str, Color)>) -> Shape {
    parts
        .into_iter()
        .fold(Shape::new(), |shape, (d, color)| shape.fill_svg(d, color))
        .view_box(BOX[0], BOX[1])
}

fn pencil(ink: Color) -> Shape {
    painted_pencil(prop::BARREL, ink)
}

/// A pencil in the colours of `barrel`, from its lit side to its dark one.
pub(crate) fn painted_pencil(barrel: [u32; 3], ink: Color) -> Shape {
    let [lit, front, dark] = barrel.map(Color::srgb);
    let [wood, wood_dark] = prop::WOOD.map(Color::srgb);
    drawn([
        ("M4 18.6Q6.2 15.4 8.4 18.2V64H4Z", lit),
        ("M8.4 18.2Q12 14.2 15.6 18.2V64H8.4Z", front),
        ("M15.6 18.2Q17.8 15.4 20 18.6V64H15.6Z", dark),
        (
            "M4 18.6L9.5 6.2H14.5L20 18.6Q17.8 15.4 15.6 18.2Q12 14.2 8.4 18.2Q6.2 15.4 4 18.6Z",
            wood,
        ),
        ("M14.5 6.2L20 18.6Q17.8 15.4 15.6 18.2L13.2 6.2Z", wood_dark),
        (
            "M9.5 6.2L11.2 2.2Q12 0.8 12.8 2.2L14.5 6.2Q12 7.6 9.5 6.2Z",
            ink,
        ),
        ("M4 27H20V31H4Z", ink),
    ])
}

fn eraser() -> Shape {
    painted_eraser([prop::RUBBER, prop::SLEEVE, prop::STRIPE])
}

/// An eraser whose rubber, sleeve and stripe have these colours, each lit and shaded.
pub(crate) fn painted_eraser(parts: [[u32; 2]; 3]) -> Shape {
    let [
        [rubber, rubber_dark],
        [sleeve, sleeve_dark],
        [stripe, stripe_dark],
    ] = parts.map(|part| part.map(Color::srgb));
    drawn([
        ("M3 20V9.6Q3 6.4 6.2 5.9L17.4 4.2Q21 3.8 21 7.4V20Z", rubber),
        ("M16.4 4.35L17.4 4.2Q21 3.8 21 7.4V20H16.4Z", rubber_dark),
        ("M2.4 18H16.4V64H2.4Z", sleeve),
        ("M16.4 18H21.6V64H16.4Z", sleeve_dark),
        ("M2.4 23H16.4V26.4H2.4Z", stripe),
        ("M16.4 23H21.6V26.4H16.4Z", stripe_dark),
    ])
}

fn fineliner(ink: Color) -> Shape {
    let [lit, front, dark] = prop::BARREL.map(Color::srgb);
    let [steel, _, steel_dark] = prop::METAL.map(Color::srgb);
    let [grip, grip_dark] = prop::GRIP.map(Color::srgb);
    drawn([
        ("M11.2 5V1.6Q11.2 0.8 12 0.8Q12.8 0.8 12.8 1.6V5Z", ink),
        ("M8.6 14L10.8 4.6H13.2L15.4 14Z", steel),
        ("M12.6 14V4.6H13.2L15.4 14Z", steel_dark),
        ("M7.6 13.6H13.6V26H7Z", grip),
        ("M13.6 13.6H16.4L17 26H13.6Z", grip_dark),
        ("M7 26H9.4V64H7Z", lit),
        ("M9.4 26H14V64H9.4Z", front),
        ("M14 26H17V64H14Z", dark),
        ("M7 26H17V29.4H7Z", ink),
    ])
}

fn marker(ink: Color) -> Shape {
    let [lit, front, dark] = prop::BARREL.map(Color::srgb);
    let [grip, grip_dark] = prop::GRIP.map(Color::srgb);
    let [felt, _, felt_dark] = dyed(ink);
    drawn([
        ("M8 10V5.2Q8 4.4 8.8 4L14.6 1.2Q16 0.7 16 2.2V10Z", felt),
        ("M13.4 10V1.8L14.6 1.2Q16 0.7 16 2.2V10Z", felt_dark),
        ("M6.6 9.4H17.4V13H6.6Z", grip),
        ("M13.4 9.4H17.4V13H13.4Z", grip_dark),
        ("M3 20Q3 13 7 13H9V64H3Z", lit),
        ("M7.4 13H15.6V64H7.4Z", front),
        ("M15.6 13H17Q21 13 21 20V64H15.6Z", dark),
        ("M3 23H15.6V34H3Z", ink.mix(Color::WHITE, 0.08)),
        ("M15.6 23H21V34H15.6Z", felt_dark),
    ])
}

fn highlighter(ink: Color) -> Shape {
    let [grip, grip_dark] = prop::GRIP.map(Color::srgb);
    let [lit, front, dark] = dyed(ink);
    let label = Color::srgb(prop::RUBBER[0]);
    drawn([
        ("M6.4 10.4V6.6L17.6 1.4V10.4Z", front),
        ("M14.6 10.4V2.8L17.6 1.4V10.4Z", dark),
        ("M4.8 10H15.4V15H4.8Z", grip),
        ("M15.4 10H19.2V15H15.4Z", grip_dark),
        ("M2.5 19Q2.5 15 6 15H7.4V64H2.5Z", lit),
        ("M6.6 15H16.4V64H6.6Z", front),
        ("M16.4 15H18Q21.5 15 21.5 19V64H16.4Z", dark),
        ("M6.6 24H16.4V27H6.6Z", label),
    ])
}

fn brush(ink: Color) -> Shape {
    let [steel, steel_front, steel_dark] = prop::METAL.map(Color::srgb);
    let [wood, wood_dark] = prop::WOOD.map(Color::srgb);
    let [lit, _, dark] = dyed(ink);
    drawn([
        (
            "M12.6 0.6C10.6 5 6.4 8.4 7.8 15.6H16.2C17.6 9.4 13.4 6 12.6 0.6Z",
            lit,
        ),
        (
            "M12.6 0.6C12 6 13.8 9.6 12.8 15.6H16.2C17.6 9.4 13.4 6 12.6 0.6Z",
            dark,
        ),
        ("M7.6 15H10V26H7Z", steel),
        ("M10 15H14V26H10Z", steel_front),
        ("M14 15H16.4L17 26H14Z", steel_dark),
        ("M7.3 21.6H16.8V22.8H7.3Z", steel_dark),
        ("M7 26H13.6V64H8.6Q7 40 7 26Z", wood),
        ("M13.6 26H17Q17 40 15.4 64H13.6Z", wood_dark),
    ])
}

fn fountain(ink: Color) -> Shape {
    let [steel, _, steel_dark] = prop::METAL.map(Color::srgb);
    let [lit, front, dark] = prop::BARREL.map(Color::srgb);
    let [grip, grip_dark] = prop::GRIP.map(Color::srgb);
    drawn([
        (
            "M12 0.8Q16.8 8 17 12.6L15.4 20H8.6L7 12.6Q7.2 8 12 0.8Z",
            steel,
        ),
        ("M12 0.8Q16.8 8 17 12.6L15.4 20H12Z", steel_dark),
        ("M12 0.8Q13.8 3.5 15 6L12 7.6L9 6Q10.2 3.5 12 0.8Z", ink),
        ("M11.6 6H12.4V12H11.6Z", grip_dark),
        ("M12 10.8A1.5 1.5 0 1 1 11.99 10.8Z", grip_dark),
        ("M8 19.4H13.8V27H6.4Z", grip),
        ("M13.8 19.4H16L17.6 27H13.8Z", grip_dark),
        ("M5.5 27H8.6V64H5.5Z", lit),
        ("M8.6 27H14.8V64H8.6Z", front),
        ("M14.8 27H18.5V64H14.8Z", dark),
        ("M5.5 27H18.5V30H5.5Z", ink),
    ])
}

fn chalk(ink: Color) -> Shape {
    let [sleeve, sleeve_dark] = prop::SLEEVE.map(Color::srgb);
    let dust = ink.mix(Color::WHITE, 0.22);
    let [lit, front, dark] = dyed(dust);
    drawn([
        ("M5.5 7.4L7 4.6L11 3.2L15.6 1.6L18.5 4V30H5.5Z", front),
        ("M5.5 7.4L7 4.6L11 3.2L15.6 1.6L18.5 4L14 6.4L9 7Z", lit),
        ("M14.6 6.2L18.5 4V30H14.6Z", dark),
        ("M5 22H14.6V64H5Z", sleeve),
        ("M14.6 22H19V64H14.6Z", sleeve_dark),
    ])
}

fn can(ink: Color) -> Shape {
    let [steel, steel_front, steel_dark] = prop::METAL.map(Color::srgb);
    let [grip, grip_dark] = prop::GRIP.map(Color::srgb);
    let [lit, front, dark] = dyed(ink);
    drawn([
        ("M9 7V2.2Q9 1 10.2 1H13.8Q15 1 15 2.2V7Z", lit),
        ("M12.8 7V1H13.8Q15 1 15 2.2V7Z", dark),
        ("M10 3H11.4V4.4H10Z", grip_dark),
        ("M7.4 6.6H14V9.6H7.4Z", grip),
        ("M14 6.6H16.6V9.6H14Z", grip_dark),
        ("M3 17Q3.4 9.6 9 9.6H10V17Z", steel),
        ("M7.6 17V9.7H15.6V17Z", steel_front),
        ("M15.6 9.7Q20.6 10 21 17H15.6Z", steel_dark),
        ("M3 17H7.6V64H3Z", lit),
        ("M7.6 17H15.6V64H7.6Z", front),
        ("M15.6 17H21V64H15.6Z", dark),
        ("M2.6 16.4H21.4V18H2.6Z", steel_dark),
        ("M3 27H15.6V30H3Z", steel_front),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::kept_settings::Kit;
    use rune::prefs::Prefs;

    #[test]
    fn every_preset_of_the_pencil_has_a_pen_of_its_own() {
        let kit = Kit::read(&Prefs::memory());
        let art = |name: &str| format!("{:?}", pen(name, Color::BLACK));
        let mut seen: Vec<String> = Vec::new();
        for (preset, _) in kit.presets_of(Tool::Pencil) {
            let one = art(&preset.name);
            assert!(!seen.contains(&one), "{}", preset.name);
            seen.push(one);
        }
        assert_eq!(art("something newer"), art("Pencil"));
    }
}
