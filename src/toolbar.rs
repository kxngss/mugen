//! The bar on one edge of the window: the tools, their menus, and the panel it grows into.

pub mod controls;
pub mod dock;
mod fonts;
pub(crate) mod messages;
pub mod panel;
mod picker;
pub(crate) mod props;

use crate::app::features;
use crate::tools::{Control, Value};
use rune::WheelEvent;
use crate::commands;
use crate::interface::icons;
use crate::interface::icons::line_icon;
use crate::interface::surfaces::words;
pub use controls::TYPING;
pub use dock::Dock;

use crate::app_settings::{self, Set};
use crate::canvas::Canvas;
use crate::canvas::camera::{MAX_ZOOM, MIN_ZOOM};
use crate::commands::key_bindings::{self, Command};
use crate::file;
use crate::interface::layout::{self, Edge, Places};
use crate::interface::menu_parts::tip;
use crate::interface::motion::{GLIDE, HOVER, LEAVE, PRESS, Paced, RELEASE};
use crate::interface::pointers::dress;
use crate::interface::surfaces;
use crate::interface::theme::Theme;
use crate::pages::pages_bar::{self, reveal_active};
use crate::tools::Tool;
use dock::{Item, Plan, SEPARATOR};
use rune::{Anim, 
    Color, Cursor, Drag, El, FocusGroupAxis, HasPopup, Orientation, PointerButton, Shadow,
    TextStyle, Transition, Tx, col, el, row, text,
};
use std::f32::consts::PI;

const ICON_FIT_PATHS: [&str; 1] = [
    "M4 9V5a1 1 0 0 1 1-1h4M15 4h4a1 1 0 0 1 1 1v4M20 15v4a1 1 0 0 1-1 1h-4M9 20H5a1 1 0 0 1-1-1v-4",
];

/// Holds what is in a column against the bar's edge of the window, in the middle of it.
fn held(stack: El, edge: Edge) -> El {
    match edge {
        Edge::Bottom => stack.items_center().justify_end(),
        Edge::Top => stack.items_center().justify_start(),
        Edge::Left => stack.items_start().justify_center(),
        Edge::Right => stack.items_end().justify_center(),
    }
}

/// Whether the bar has grown over the place of the pages bar, which then makes way.
pub fn covers_pages(canvas: &Canvas, places: &Places, viewport: (f32, f32)) -> bool {
    let grown = || panel::rect(viewport, &places.bar, canvas.dock.set_height());
    panel::is_grown(canvas)
        && places.crowded(grown(), pages_bar::list(canvas, &places.pages), viewport)
}

/// Clips to the corners of the bar.
fn clipped(layer: El, plan: &Plan) -> El {
    if plan.corners == [plan.radius; 4] {
        layer.clip_rounded(plan.radius)
    } else {
        layer.clip_corners(plan.corners)
    }
}

/// The bar, and the panel it grows into: one surface that stands on the bar's edge of the window.
pub fn view(canvas: &Canvas, viewport: (f32, f32)) -> El {
    let theme = canvas.theme();
    let plan = layout::of(canvas, viewport).bar;
    let edge = plan.edge;
    let open = panel::is_grown(canvas);
    let grown = panel::size(viewport, &plan, canvas.dock.set_height());
    let [_, _, width, height] = if open {
        panel::rect(viewport, &plan, canvas.dock.set_height())
    } else {
        plan.rect()
    };
    let layer = || {
        el().absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .corners(plan.corners)
    };
    let motion = panel::motion(open);
    let surface = held(surfaces::floating(col(), 24.0, theme), edge)
        .key("toolbar-surface")
        .animated_width(width, motion)
        // A dragged edge stays under the pointer.
        .animated_height(height, if canvas.dock.sizing { Anim::INSTANT } else { motion.into() })
        .corners(plan.corners)
        .cursor(dress(Cursor::Default))
        .hit()
        .pointer_buttons([PointerButton::Middle, PointerButton::Secondary])
        .on_drag(|_: &mut Canvas, _: &mut Drag, _: &mut Tx| {})
        .on_magnify(|_: &mut Canvas, _: rune::MagnifyEvent, _: &mut Tx| true)
        .child(clipped(layer(), &plan).child(surfaces::glass(0.96, theme)))
        .child(surfaces::rim(layer(), theme))
        .child(
            clipped(layer(), &plan)
                .key("panel-room")
                .child(panel::view(canvas, grown, &plan)),
        )
        .child(bar(canvas, viewport, &plan));
    // As large as the window, and as far aside as the bar is from the middle of its edge.
    let (vw, vh) = viewport;
    let [x, y, width, height] = plan.rect();
    let dock = held(
        col().key("dock").size(vw, vh),
        edge,
    )
    .child(surface);
    match edge {
        Edge::Bottom => dock.pb(vh - y - height),
        Edge::Top => dock.pt(y),
        Edge::Left => dock.pl(x),
        Edge::Right => dock.pr(vw - x - width),
    }
    .absolute(
        if edge.upright() {
            0.0
        } else {
            x + (width - vw) / 2.0
        },
        if edge.upright() {
            y + (height - vh) / 2.0
        } else {
            0.0
        },
    )
}

/// What stands behind the picked tool's icon, and behind the cogwheel while it is open.
fn raised(radius: f32, theme: &Theme) -> El {
    el().w_full()
        .h_full()
        .radius(radius)
        .fill(theme.selected)
        .box_shadow(Shadow {
            x: 0.0,
            y: 2.0,
            blur: 8.0,
            spread: 0.0,
            color: theme.shadow.alpha(0.42),
            inset: false,
        })
        .child(surfaces::chrome(radius, theme))
}

fn bar(canvas: &Canvas, viewport: (f32, f32), plan: &Plan) -> El {
    let theme = canvas.theme();
    let upright = plan.edge.upright();
    let active = canvas.tool();
    let at = plan
        .places
        .iter()
        .find(|(item, _)| *item == Item::Tool(active))
        .map(|(_, at)| *at);
    let radius = plan.tool[0].min(plan.tool[1]).min(40.0) * 0.5;
    let pill = at.map(|[x, y]| {
        el().key("tool-selection")
            .hover_group_shared(active.key())
            .absolute(0.0, 0.0)
            .size(plan.tool[0], plan.tool[1])
            .offset(x, y)
            .offset_motion(GLIDE)
            .pixel_snap_offset(false)
            // A tool that rises needs no mark under it.
            .opacity(if props::has(active) { 0.0 } else { 1.0 })
            .opacity_motion(LEAVE)
            .transition(Transition::scale(0.8).paced(GLIDE, LEAVE))
            .child(raised(radius, theme).group_fill(theme.selected_hover))
    });
    let mut items = Vec::new();
    for &(item, [x, y]) in &plan.places {
        let content = match item {
            Item::Tool(tool) => tool_button(canvas, tool, at.map(|a| [a[0] - x, a[1] - y]), plan),
            Item::Mind => action_button(
                "mind-map",
                tr!("settings.keys.mind_map"),
                key_bindings::caps(Command::MindMap),
                &crate::tools::mind_map::ICON,
                false,
                false,
                plan,
                theme,
                crate::tools::mind_map::start,
            ),
            Item::Undo => action_button(
                "undo",
                tr!("edit.undo"),
                key_bindings::caps(Command::Undo),
                icons::UNDO,
                !canvas.can_undo(),
                false,
                plan,
                theme,
                |c, tx| {
                    c.undo();
                    reveal_active(c, tx);
                },
            ),
            Item::Redo => action_button(
                "redo",
                tr!("edit.redo"),
                key_bindings::caps(Command::Redo),
                icons::REDO,
                !canvas.can_redo(),
                false,
                plan,
                theme,
                |c, tx| {
                    c.redo();
                    reveal_active(c, tx);
                },
            ),
            Item::Zoom => zoom(canvas, viewport, plan),
            Item::Gap(n) => if upright {
                el().size(plan.tool[0], SEPARATOR)
            } else {
                el().size(SEPARATOR, plan.tool[1])
            }
            .center()
            .child(
                el().key(if n == 1 {
                    "toolbar-divider".to_owned()
                } else {
                    format!("toolbar-divider-{n}")
                })
                .size(
                    if upright { 20.0 } else { 1.0 },
                    if upright { 1.0 } else { 20.0 },
                )
                .linear_gradient(
                    if upright { PI / 2.0 } else { PI },
                    [
                        (0.0, theme.rim_light.alpha(0.0)),
                        (0.5, theme.rim_cool.alpha(0.34)),
                        (1.0, theme.rim_light.alpha(0.0)),
                    ],
                ),
            ),
        };
        let held = canvas.guest.as_ref().and_then(|guest| guest.sorted);
        let ([x, y], motion) = match held.filter(|(one, _)| *one == item) {
            Some((_, at)) => (at, rune::Anim::INSTANT),
            None => ([x, y], GLIDE.into()),
        };
        items.push(
            el().key(format!("bar-{}", item.id()))
                .absolute(0.0, 0.0)
                .offset(x, y)
                .offset_motion(motion)
                .pixel_snap_offset(false)
                .transition(Transition::scale(0.6).paced(GLIDE, LEAVE))
                .child(content),
        );
    }
    // The settings come out of the menu, so it stays picked while they are open.
    let cog_open = canvas.file.menu || canvas.app_settings.is_some();
    let marked = crate::app_settings::on(Set::UnsavedMark)
        && canvas.guest.is_none()
        && file::unsaved(canvas);
    let cog = action_button(
        file::prompts::BUTTON,
        tr!("toolbar.menu"),
        Vec::new(),
        icons::COG,
        false,
        cog_open,
        plan,
        theme,
        |c, tx| {
            c.finish_work();
            c.dock.close();
            commands::cog_menu::toggle(c, tx);
        },
    )
    .press_on_return()
    .has_popup(HasPopup::Menu)
    .expanded(canvas.file.menu)
    .children(marked.then(|| {
        let [width, _] = plan.tool;
        el().key("bar-unsaved")
            .absolute(width - 12.0, 6.0)
            .size(6.0, 6.0)
            .radius(3.0)
            .fill(theme.readout)
            .transition(Transition::scale(0.0).paced(GLIDE, LEAVE))
            .a11y_hidden()
    }));
    el().key("toolbar")
        .role("toolbar")
        .label(tr!("toolbar.canvas_tools"))
        .orientation(if upright {
            Orientation::Vertical
        } else {
            Orientation::Horizontal
        })
        .focus_group_axis(if upright {
            FocusGroupAxis::Vertical
        } else {
            FocusGroupAxis::Horizontal
        })
        .focus_group_wrap(true)
        .size(plan.width, plan.height)
        .children(pill)
        .children(items)
        .child(
            el().key("bar-cog")
                .absolute(0.0, 0.0)
                .offset(plan.cog[0], plan.cog[1])
                .offset_motion(GLIDE)
                .pixel_snap_offset(false)
                .child(cog),
        )
}

/// An icon with its name under it when the bar shows names. Along the top of the window the name
/// is over it, as the tools hang down there.
fn faced(icon: El, name: &'static str, color: Color, plan: &Plan) -> El {
    let name = plan.labels.then(|| words(name, 10.0, color));
    let face = col().items_center().gap(2.0);
    if plan.edge == Edge::Top {
        face.children(name).child(icon)
    } else {
        face.child(icon).children(name)
    }
}

/// `to` is how far away the picked tool's button is, which is where the pill stands.
fn tool_button(canvas: &Canvas, tool: Tool, to: Option<[f32; 2]>, plan: &Plan) -> El {
    let theme = canvas.theme();
    let key = tool.key();
    let [width, height] = plan.tool;
    let radius = width.min(height).min(40.0) * 0.5;
    let thing = props::view(canvas, tool, plan);
    let face = |color: Color| {
        // Data wears the kind it places, and Math what it does.
        let icon = if tool == Tool::Data {
            line_icon(icons::form(canvas.kit.now.data.form), plan.icon, color)
        } else if tool == Tool::Math {
            line_icon(icons::side(canvas.kit.now.math.side), plan.icon, color)
        } else {
            line_icon(icons::tool(tool), plan.icon, color)
        };
        faced(
            icon.group_scale(1.08)
                .group_press_scale(0.85)
                .press_motion(PRESS, RELEASE),
            tool.name(),
            color,
            plan,
        )
    };
    // The contrast mask moves with the pill, and its icon the other way to stay still.
    let mask = to.filter(|_| thing.is_none()).map(|[x, y]| {
        el().absolute(0.0, 0.0)
            .size(width, height)
            .clip_rounded(radius)
            .child(
                el().absolute(0.0, 0.0)
                    .size(width, height)
                    .clip_rounded(radius)
                    .radius(radius)
                    .offset(x, y)
                    .offset_motion(GLIDE)
                    .pixel_snap_offset(false)
                    .group_press()
                    .press_fill(theme.selected_press)
                    .center()
                    .child(
                        face(theme.on_selected)
                            .offset(-x, -y)
                            .offset_motion(GLIDE)
                            .pixel_snap_offset(false),
                    ),
            )
    });
    let grown = panel::is_open(canvas) && canvas.picked() == tool;
    let button = el()
        .key(key)
        .role("button")
        .label(tool.name())
        .checked(to == Some([0.0; 2]))
        .focusable(true)
        .focus_group_item(true)
        .focus_ring(1.5, 0.75, theme.focus)
        .hit()
        .size(width, height)
        .radius(radius)
        .center()
        .cursor(dress(Cursor::Pointer))
        .hover_group_shared(key)
        .press_group()
        .hover_motion(HOVER, LEAVE)
        .press_motion(PRESS, RELEASE)
        .on_press(move |c: &mut Canvas, tx: &mut Tx| c.pick(tool, tx));
    let button = match thing {
        Some(thing) => button.child(thing),
        None => button
            .hover_fill(theme.highlight.alpha(0.055))
            .press_fill(theme.highlight.alpha(0.10))
            .child(face(theme.icon))
            .children(mask),
    };
    let button = if tool.has_settings() {
        button
            .expanded(grown)
            .on_secondary_press(move |c: &mut Canvas, _, _: &mut Tx| panel::toggle(c, tool))
            .on_long_press(move |c: &mut Canvas, _, _: &mut Tx| panel::toggle(c, tool))
            .on_wheel(move |c: &mut Canvas, wheel: WheelEvent, _: &mut Tx| {
                if !features::places::has("tool-scroll") {
                    return false;
                }
                // A notch is a step. A trackpad sends many small turns, which add up to one.
                c.dock.scrolled += if wheel.precise { wheel.dy / 40.0 } else { wheel.dy.signum() };
                let steps = c.dock.scrolled.trunc();
                c.dock.scrolled -= steps;
                if steps != 0.0 {
                    resize(c, tool, f64::from(steps));
                }
                true
            })
    } else {
        button
    };
    let button = tip(button, tool.name(), key_bindings::caps(tool.command())).help_side(plan.edge.inner());
    match tool {
        Tool::Hand if app_settings::on(Set::SpaceHand) => button
            .help_row(tr!("toolbar.hold_to_pan"))
            .help_keys(key_bindings::caps(Command::LendHand)),
        Tool::Hand => button,
        Tool::Laser => button
            .help_row(tr!("tools.laser.hold_to_draw_ink_that_fades"))
            .help_row(tr!("toolbar.right_click_for_settings")),
        _ => button.help_row(tr!("toolbar.right_click_for_settings")),
    }
}

/// Makes what `tool` draws larger by `steps`, or smaller below zero, and says how large it is.
pub fn resize(c: &mut Canvas, tool: Tool, steps: f64) {
    let shown = c.shown();
    let sized = c.tables(tool).into_iter().find_map(|field| {
        let size = field.label == "Size" && (field.shown)(&shown);
        match (size, field.control, (field.get)(&shown)) {
            (true, Control::Slider { step, .. }, Value::Num(now)) => Some((field, step, now)),
            _ => None,
        }
    });
    let Some((field, step, now)) = sized else {
        return;
    };
    // A tenth at a time, and never less than the slider's own step.
    c.set_tool_value(field, &Value::Num(now + steps * (now * 0.1).max(step)));
    c.settle_tools();
    if let Value::Num(size) = (field.get)(&c.shown()) {
        c.say(tr!("toolbar.size_is", name = tool.name(), size = size));
    }
}

/// An icon button that fades and stops answering when it has nothing to do. It stays in the
/// tab order, so a keyboard user is not dropped when the last undo is used. While what it opens is
/// `open`, it is marked like the picked tool and its icon has turned.
#[allow(clippy::too_many_arguments)]
fn action_button(
    key: &'static str,
    label: &'static str,
    keys: Vec<String>,
    icon: &'static [&'static str],
    disabled: bool,
    open: bool,
    plan: &Plan,
    theme: &Theme,
    on_press: impl Fn(&mut Canvas, &mut Tx) + 'static,
) -> El {
    let [width, height] = plan.tool;
    let radius = width.min(height).min(40.0) * 0.5;
    let color = if open { theme.on_selected } else { theme.icon };
    let button = el()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .focus_group_item(true)
        .focus_ring(1.5, -1.5, theme.focus)
        .hit()
        .size(width, height)
        .radius(radius)
        .center()
        .child(
            el().key(format!("{key}-open"))
                .absolute(0.0, 0.0)
                .size(width, height)
                .opacity(if open { 1.0 } else { 0.0 })
                .opacity_motion(LEAVE)
                .scale(if open { 1.0 } else { 0.8 })
                .scale_motion(GLIDE)
                .child(raised(radius, theme)),
        )
        .child(
            faced(
                line_icon(icon, plan.icon, color)
                    .rotate(if open { PI / 2.0 } else { 0.0 })
                    .rotate_motion(GLIDE),
                label,
                color,
                plan,
            )
            .opacity(if disabled { 0.24 } else { 1.0 })
            .opacity_motion(LEAVE),
        );
    let button = if disabled {
        button.disabled(true).cursor(dress(Cursor::Default))
    } else {
        button
            .fill(theme.highlight.alpha(0.0))
            .hover_fill(theme.highlight.alpha(0.055))
            .press_fill(theme.highlight.alpha(0.10))
            .hover_motion(HOVER, LEAVE)
            .press_motion(PRESS, RELEASE)
            .press_scale(0.89)
            .cursor(dress(Cursor::Pointer))
            .on_press(on_press)
    };
    tip(button, label, keys).help_side(plan.edge.inner())
}

/// Zoom out, the zoom itself, and zoom in. Pressing the number returns to 100%, and from there
/// fits the ink.
fn zoom(canvas: &Canvas, viewport: (f32, f32), plan: &Plan) -> El {
    let theme = canvas.theme();
    let upright = plan.edge.upright();
    let step = Plan {
        tool: plan.step,
        labels: false,
        places: Vec::new(),
        ..plan.clone()
    };
    let percent = (canvas.zoom() * 100.0).round() as u32;
    let fit = percent == 100;
    let (what, keys) = if fit {
        (tr!("toolbar.zoom_to_fit"), key_bindings::caps(Command::Fit))
    } else {
        (
            tr!("toolbar.reset_zoom_to_100"),
            key_bindings::caps(Command::ResetZoom),
        )
    };
    let readout = el()
        .key("zoom-level")
        .role("button")
        .label(tr!(
            "toolbar.what_now_percent",
            what = what,
            percent = percent
        ))
        .focusable(true)
        .focus_group_item(true)
        .focus_ring(1.5, -1.5, theme.focus)
        .hit()
        .size(plan.readout[0], plan.readout[1])
        .radius(plan.readout[1].min(40.0) * 0.5)
        .center()
        .fill(theme.highlight.alpha(0.0))
        .hover_fill(theme.highlight.alpha(0.055))
        .press_fill(theme.highlight.alpha(0.10))
        .hover_motion(HOVER, LEAVE)
        .press_motion(PRESS, RELEASE)
        .press_scale(0.94)
        .cursor(dress(Cursor::Pointer))
        .on_press(move |c: &mut Canvas, _: &mut Tx| {
            if fit {
                c.zoom_to_fit(viewport);
            } else {
                c.reset_zoom(viewport);
            }
        })
        .child(
            text(format!("{percent}%"))
                .font(TextStyle::new(if upright { 11.5 } else { 13.0 }, 520.0).features("'tnum' 1"))
                .color(theme.readout),
        );
    let out = plan.steps.then(|| {
        action_button(
            "zoom-out",
            tr!("toolbar.zoom_out"),
            key_bindings::caps(Command::ZoomOut),
            icons::MINUS,
            canvas.zoom() <= MIN_ZOOM + 1e-9,
            false,
            &step,
            theme,
            move |c, _| c.zoom_out(viewport),
        )
    });
    let into = plan.steps.then(|| {
        action_button(
            "zoom-in",
            tr!("toolbar.zoom_in"),
            key_bindings::caps(Command::ZoomIn),
            icons::PLUS,
            canvas.zoom() >= MAX_ZOOM - 1e-9,
            false,
            &step,
            theme,
            move |c, _| c.zoom_in(viewport),
        )
    });
    let readout = tip(readout, what, keys).help_side(plan.edge.inner());
    if upright {
        // Up is closer.
        col().children(into).child(readout).children(out)
    } else {
        row().children(out).child(readout).children(into)
    }
}

#[cfg(test)]
mod tests;
