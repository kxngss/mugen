//! Every setting of the picked tool, in the panel the bar grows into.

mod math_modes;
mod preset_list;
mod sample_drawing;
mod section_icons;

pub use sample_drawing::landscape;

use super::controls::{self, GAP, RADIUS, TYPING};
use super::dock::{PAD as BAR_PAD, Plan};
use super::held;
use crate::app::features;
use crate::app_settings::Set;
use crate::canvas::Canvas;
use crate::interface::icons;
use crate::interface::icons::line_icon;
use crate::interface::layout::Edge;
use crate::interface::pointers::dress;
use crate::interface::motion::{
    self, ARRIVE, CASCADE, CLOSE, DEPART, FOLD, GLIDE, HOVER, LEAD, LEAVE, MELT, PRESS, Paced,
    REFOLD, RELEASE, SHOW, STAGGER, SURFACE, Timed, UNFOLD,
};
use crate::interface::panel_controls::{
    CHEVRON, CLOSE as CROSS, FOLD_ALL, RESET, UNFOLD_ALL, hairline, pressable, well,
};
use crate::interface::surfaces::words;
use crate::interface::theme::Theme;
use crate::tools::kept_settings::SIDE;
use crate::tools::tool_options::Tools;
use crate::tools::{Control, Field, Tool};
use math_modes::{MODE, modes};
use preset_list::presets;
use rune::{Anim, 
    Cursor, Drag, El, Key, KeyEvent, Phase, ScrollSpec, Shadow, Shape, StrokeStyle, TextEdit,
    TextStyle, Transition, Tx, col, el, row, text_input,
};
use sample_drawing::preview;
use std::f32::consts::PI;

const PAD: f32 = 14.0;
const WIDTH: f32 = 640.0;
const HEIGHT: f32 = 452.0;
/// The lowest the user can make it, the room that takes the drag, and a step of the arrow keys.
const LOWEST: f32 = 180.0;
const GRIP: f32 = 8.0;
const STEP: f32 = 24.0;
/// Its width beside an upright bar.
const BESIDE: f32 = 520.0;
const HEADER: f32 = 50.0;
const PREVIEW: f32 = 76.0;

/// Room around the tray, and between it and the bar.
const INSET: f32 = 5.0;
const APART: f32 = 8.0;
/// How far the tab reaches past its tool's button, and the curve it leaves the tray in.
const HUG: f32 = 3.0;
const FLARE: f32 = 10.0;
/// How far towards the bar from its place a row of settings starts.
const RISE: f32 = 12.0;

/// Whether the bar is grown, which only a tool with settings can do.
pub fn is_open(c: &Canvas) -> bool {
    c.dock.open && c.picked().has_settings()
}

/// Whether it shows as grown yet.
pub fn is_grown(c: &Canvas) -> bool {
    is_open(c) && c.dock.waits == 0
}

/// Lets the bar open once its settings are made.
pub fn poll(c: &mut Canvas, tx: &mut Tx) -> bool {
    if c.dock.waits == 0 {
        return false;
    }
    c.dock.waits -= 1;
    tx.wake_after(std::time::Duration::ZERO);
    true
}

/// Width and height of the panel, which the bar grows by away from its edge.
pub fn size(viewport: (f32, f32), plan: &Plan, set: Option<f32>) -> [f32; 2] {
    let (vw, vh) = viewport;
    let [x, y, w, h] = plan.rect();
    // As far to both sides of the bar's middle as the bar itself may reach.
    let along = |middle: f32| 2.0 * (middle - plan.span[0]).min(plan.span[1] - middle);
    // The page stays in sight past it.
    let wanted = set.map(|set| set.max(LOWEST));
    let high = |room: f32| {
        let usual = HEIGHT.min(vh * 0.62);
        wanted.unwrap_or(usual).min(room - 48.0).max(120.0)
    };
    let level = |room: f32| [WIDTH.min(along(x + w / 2.0)).max(w), high(room)];
    let upright = |room: f32| {
        let wide = BESIDE.min(room - 48.0).max(150.0_f32.min(room - 8.0));
        [wide, wanted.unwrap_or(HEIGHT).min(along(y + h / 2.0)).max(h)]
    };
    match plan.edge {
        Edge::Bottom => level(y),
        Edge::Top => level(vh - y - h),
        Edge::Left => upright(vw - x - w),
        Edge::Right => upright(x),
    }
}

/// The bar with the panel it has grown into.
pub fn rect(viewport: (f32, f32), plan: &Plan, set: Option<f32>) -> [f32; 4] {
    let [wide, high] = size(viewport, plan, set);
    let [x, y, w, h] = plan.rect();
    let (left, top) = (x + (w - wide) / 2.0, y + (h - high) / 2.0);
    match plan.edge {
        Edge::Bottom => [left, y - high, wide, high + h],
        Edge::Top => [left, y, wide, high + h],
        Edge::Left => [x, top, wide + w, high],
        Edge::Right => [x - wide, top, wide + w, high],
    }
}

/// Opens a tool's settings, or closes them when they are open.
pub fn toggle(c: &mut Canvas, tool: Tool) {
    if !tool.has_settings() {
        return;
    }
    let open = is_open(c) && c.picked() == tool;
    // From one tool's settings to another's, the bar stays open.
    let waits = if is_grown(c) { 0 } else { 2 };
    c.finish_work();
    c.settle_tools();
    c.dock.close();
    if !open {
        c.set_tool(tool);
        c.dock.open = true;
        c.dock.waits = waits;
        c.dock.times += u32::from(waits > 0);
    }
}

/// How the surface moves, and the tray in it.
pub fn motion(open: bool) -> Timed {
    if open { UNFOLD } else { REFOLD }
}

/// The tray of settings, and the tab it hangs on to the bar by, which holds the tool the settings
/// are for and glides along when another is picked.
///
/// The tray has no motion of its own: it fills the surface down to the bar, so the two open as one
/// piece. The settings stand still over the bar while its edge passes them, and leave with it.
pub fn view(c: &Canvas, [width, height]: [f32; 2], plan: &Plan) -> El {
    let t = c.theme();
    let open = is_grown(c);
    let edge = plan.edge;
    let upright = edge.upright();
    let size = if upright {
        [width - INSET - APART, height - 2.0 * INSET]
    } else {
        [width - 2.0 * INSET, height - INSET - APART]
    };
    let radius = plan.radius - INSET;
    let show = |el: El| {
        el.opacity(if open { 1.0 } else { 0.0 })
            .opacity_motion(if open { SHOW } else { MELT })
    };
    let tray = show(col())
        .key("tray")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .radius(radius)
        .fill(t.tray)
        .border(1.0, hairline(t))
        .box_shadow(Shadow {
            x: 0.0,
            y: 5.0,
            blur: 16.0,
            spread: 0.0,
            color: t.shadow.alpha(0.6),
            inset: false,
        });
    // They are there, unseen, a moment before the bar opens: making them takes longer than a
    // frame may, and would hold up its first ones.
    let settings = is_open(c).then(|| {
        let follow = if c.dock.sizing { Anim::INSTANT } else { motion(true).into() };
        el()
            .key(format!("opening-{}", c.dock.times))
            .size(size[0], size[1])
            // Goes along with the bar, so that going back to the usual height is smooth.
            .animated_height(size[1], follow)
            .child(content(c, size))
            .mount_whole()
            .transition(Transition::opacity())
            .transition_motion(DEPART, DEPART)
    });
    let side = if upright {
        (height - plan.height) / 2.0
    } else {
        (width - plan.width) / 2.0
    };
    let tab = plan.on_inner(c.picked()).filter(|_| is_open(c)).map(|x| {
        let start = side + x - HUG - INSET;
        show(tab(start, size, radius, plan, t))
    });
    let layer = || col().absolute(0.0, 0.0).w_full().h_full();
    let inside = |el: El| {
        let room = |at: Edge, bar: f32| if at == edge { bar + APART } else { INSET };
        layer()
            .pl(room(Edge::Left, plan.width))
            .pt(room(Edge::Top, plan.height))
            .pr(room(Edge::Right, plan.width))
            .pb(room(Edge::Bottom, plan.height))
            .child(el)
    };
    let grip = (is_open(c) && features::places::has("panel-grip")).then(|| inside(grip(c, size, height, edge)));
    let whole = if upright {
        [width + plan.width, height]
    } else {
        [width, height + plan.height]
    };
    el().w_full()
        .h_full()
        .child(inside(tray))
        .child(
            held(layer(), edge).child(
                el().key("panel-place")
                    .size(whole[0], whole[1])
                    .children(tab),
            ),
        )
        // Over the tab, which reaches up into the tray to close the gap between the two.
        .child(inside(
            held(col(), edge)
                .key("tray-settings")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .clip_rounded(radius)
                .children(settings),
        ))
        .children(grip)
}

/// The edge of the tray away from the bar, which is dragged to make the panel higher or lower.
/// Beside an upright bar that is its foot, and it grows to both sides of its middle.
fn grip(c: &Canvas, [width, height]: [f32; 2], high: f32, edge: Edge) -> El {
    let t = c.theme();
    // How much the panel grows for each point the edge is dragged down.
    let way = match edge {
        Edge::Bottom => -1.0,
        Edge::Top => 1.0,
        Edge::Left | Edge::Right => 2.0,
    };
    let top = if edge == Edge::Bottom { 0.0 } else { height - GRIP };
    el().w_full().h_full().child(
        el().key("panel-grip")
            .absolute(0.0, top)
            .size(width, GRIP)
            .role("separator")
            .label(tr!("toolbar.panel.resize_height"))
            .focusable(true)
            .hit()
            .focus_ring(2.0, -2.0, t.focus)
            .center()
            .cursor(dress(Cursor::ResizeNs))
            .on_drag(move |c: &mut Canvas, drag: &mut Drag, _: &mut Tx| {
                if drag.phase == Phase::Down {
                    drag.set_data_xy([high, c.dock.height.unwrap_or(0.0)]);
                    return;
                }
                let [from, had] = drag.data_xy();
                if drag.cancelled() {
                    c.dock.height = (had > 0.0).then_some(had);
                } else if drag.dy != 0.0 {
                    c.dock.height = Some((from + way * drag.dy).max(LOWEST));
                }
                c.dock.sizing = drag.phase == Phase::Move;
                if !c.dock.sizing {
                    c.dock.save_height(c.presets.prefs_mut());
                }
            })
            .on_double_press(|c: &mut Canvas, _: &mut Tx| usual_height(c))
            .on_key(move |c: &mut Canvas, key: &KeyEvent, _: &mut Tx| {
                let by = match key.key {
                    Key::Up => -STEP,
                    Key::Down => STEP,
                    _ => return false,
                };
                c.dock.height = Some((high + by * way.signum()).max(LOWEST));
                c.dock.save_height(c.presets.prefs_mut());
                true
            })
            .child(el().size(36.0, 3.0).radius(1.5).fill(t.ink.alpha(0.18))),
    )
}

/// Brings the `order`th row of the settings to rest once the tray has opened around it.
fn arrive(row: El, order: usize, c: &Canvas) -> El {
    let open = is_grown(c);
    let motion = if open {
        ARRIVE.after(LEAD + CASCADE * order.min(6) as f32)
    } else {
        DEPART.into()
    };
    let by = if open { 0.0 } else { RISE };
    let [x, y] = Edge::now().out();
    row.opacity(if open { 1.0 } else { 0.0 })
        .opacity_motion(motion)
        .offset(x * by, y * by)
        .offset_motion(motion)
        .pixel_snap_offset(false)
}

/// The tab, `start` points from the start of the tray's edge along the bar. Beside a corner of the
/// tray, where there is no room for its curve, it runs straight up the side instead.
fn tab(start: f32, size: [f32; 2], corner: f32, plan: &Plan, t: &Theme) -> El {
    let upright = plan.edge.upright();
    let along = usize::from(upright);
    let long = size[along];
    let left = start.max(0.0);
    let right = (start + plan.tool[along] + 2.0 * HUG).min(long);
    let wide = right - left;
    // The tray's edge is `corner` into the tab's box from its far end.
    let deep = plan.tool[1 - along];
    let foot = corner + APART + BAR_PAD + deep + HUG;
    let round = (plan.tool[0].min(plan.tool[1]).min(40.0) / 2.0 + HUG).min(wide / 2.0);
    let (l, r) = (FLARE, FLARE + wide);
    let (edge, turn) = (corner - 1.0, corner - 1.0 + FLARE);
    // Drawn as it hangs from a tray over it, and turned to where the bar is.
    let at = |x: f32, y: f32| match plan.edge {
        Edge::Bottom => format!("{x} {y}"),
        Edge::Top => format!("{x} {}", foot - y),
        Edge::Left => format!("{} {x}", foot - y),
        Edge::Right => format!("{y} {x}"),
    };
    let mirrored = matches!(plan.edge, Edge::Top | Edge::Right);
    let arc = |radius: f32, clockwise: bool, x: f32, y: f32| {
        let sweep = u8::from(clockwise != mirrored);
        format!("A{radius} {radius} 0 0 {sweep} {}", at(x, y))
    };
    let line_to = |x: f32, y: f32| format!("L{}", at(x, y));
    let (at_start, at_end) = (left < corner + FLARE, right > long - corner - FLARE);
    let mut side = if at_end {
        format!("M{}", at(r, 0.0))
    } else {
        format!("M{}{}", at(r + FLARE, edge), arc(FLARE, false, r, turn))
    };
    side += &line_to(r, foot - round);
    side += &arc(round, true, r - round, foot);
    side += &line_to(l + round, foot);
    side += &arc(round, true, l, foot - round);
    side += &if at_start {
        line_to(l, 0.0)
    } else {
        line_to(l, turn) + &arc(FLARE, false, l - FLARE, edge)
    };
    // From where the one side ends, back along the tray to where the other starts.
    let top = match (at_start, at_end) {
        (true, false) => line_to(l + corner, 0.0) + &line_to(l + corner, edge),
        (false, true) => line_to(r - corner, edge) + &line_to(r - corner, 0.0),
        _ => String::new(),
    };
    let line = StrokeStyle::new();
    let shape = Shape::new()
        .fill_svg(&format!("{side}{top}Z"), t.tray)
        .stroke_svg_styled(&side, 1.0, &line, hairline(t));
    // Where the box starts, across the bar and along it.
    let across = match plan.edge {
        Edge::Bottom | Edge::Right => INSET + size[1 - along] - corner,
        Edge::Top => plan.height + APART + corner - foot,
        Edge::Left => plan.width + APART + corner - foot,
    };
    let shift = INSET + left - FLARE;
    let tab = el().key("tab");
    if upright {
        tab.absolute(across, 0.0)
            .size(foot, wide + 2.0 * FLARE)
            .offset(0.0, shift)
    } else {
        tab.absolute(0.0, across)
            .size(wide + 2.0 * FLARE, foot)
            .offset(shift, 0.0)
    }
    .offset_motion(GLIDE)
    .pixel_snap_offset(false)
    .transition(Transition::opacity().paced(HOVER.of(Set::Tray), CLOSE))
    .shape(shape)
}

fn content(c: &Canvas, [width, height]: [f32; 2]) -> El {
    let t = c.theme();
    let tool = c.picked();
    let inner = width - 2.0 * PAD;
    let tools = c.shown();
    let query = c.dock.search.text.trim();
    let mut sections: Vec<(&'static str, Vec<&'static Field>)> = Vec::new();
    let mut pinned: Vec<&'static Field> = Vec::new();
    for field in c.tables(tool) {
        // What Math does and its mode have their place over everything else.
        let mode = matches!(field.id, SIDE | MODE);
        if mode || !(field.shown)(&tools) || !field.finds(query) {
            continue;
        }
        // A search shows each setting where it belongs.
        if query.is_empty()
            && features::places::has("pin-")
            && can_pin(field)
            && c.dock.pinned(tool, field.id)
        {
            pinned.push(field);
            continue;
        }
        match sections
            .iter_mut()
            .find(|(title, _)| *title == field.section)
        {
            Some((_, fields)) => fields.push(field),
            None => sections.push((field.section, vec![field])),
        }
    }
    let nothing = (sections.is_empty() && pinned.is_empty()).then(|| {
        // Without its features the Selector has nothing until something is selected.
        let why = if query.is_empty() {
            tr!("toolbar.panel.nothing_to_set_yet").to_owned()
        } else {
            tr!("toolbar.panel.no_setting_matches_query", query = query)
        };
        words(why, 12.5, t.quiet).wrap().key("no-setting")
    });
    // A search shows every section unfolded, so there is nothing to fold then.
    let titles: Vec<&'static str> = if query.is_empty() {
        sections.iter().map(|(title, _)| *title).collect()
    } else {
        Vec::new()
    };
    let sections = sections
        .into_iter()
        .enumerate()
        .map(|(i, (title, fields))| {
            let open = !query.is_empty() || c.dock.unfolded(tool, title);
            let section = section(c, tool, title, &fields, &tools, open, i, inner);
            arrive(section, 3 + i, c)
        });
    let styles = features::places::has("preset-save") || !c.kit.presets_of(tool).is_empty();
    let body = col()
        // A key of its own for each tool, so one leaves as the next arrives.
        .key(format!("panel-{}", tool.key()))
        .absolute(0.0, 0.0)
        .size(width, height - HEADER)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_edge_fade(18.0)
        .transition(
            Transition::offset(0.0, 12.0)
                .combined(Transition::opacity())
                .paced(GLIDE, CLOSE),
        )
        .child(
            col()
                .w(width)
                .px(PAD)
                .pb(PAD)
                .gap(10.0)
                .children((tool == Tool::Math).then(|| arrive(modes(c, &tools, inner), 1, c)))
                .child(arrive(preview(c, tool, &tools, inner), 1, c))
                .children(styles.then(|| arrive(presets(c, tool, inner), 2, c)))
                .children((!pinned.is_empty()).then(|| {
                    arrive(pinned_card(c, tool, &pinned, &tools, inner), 3, c)
                }))
                .children(sections)
                .children(nothing),
        );
    col()
        .key("panel")
        .role("region")
        .label(tr!("palette.entries.name_settings", name = tool.name()))
        .size(width, height)
        .on_escape(escape)
        .child(arrive(header(c, tool, titles, width), 0, c))
        .child(
            el().size(width, height - HEADER)
                .clip_rounded(0.0)
                .child(body),
        )
}

fn header(c: &Canvas, tool: Tool, titles: Vec<&'static str>, width: f32) -> El {
    let t = c.theme();
    let clear = !c.dock.search.text.is_empty();
    let reset_room = if c.dock.set_height().is_some() { 39.0 } else { 0.0 };
    row()
        .size(width, HEADER)
        .px(PAD)
        .gap(9.0)
        .items_center()
        .child(line_icon(icons::tool(tool), 17.0, t.icon))
        // Beside an upright bar in a narrow window there is room for the search only.
        .children((width >= 270.0 + reset_room).then(|| {
            rune::text(tool.name())
                .font(TextStyle::new(14.0, 580.0))
                .color(t.ink)
                .role("heading")
        }))
        .child(el().grow(1.0))
        .children(c.dock.set_height().map(|_| reset_height(c)))
        .children((!titles.is_empty() && features::places::has("panel-fold-all")).then(|| fold_all(c, tool, titles)))
        .child(
            row()
                .size((width * 0.36).clamp(110.0, 220.0).min(width - 143.0 - reset_room), 30.0)
                .px(9.0)
                .gap(7.0)
                .items_center()
                .radius(RADIUS)
                .fill(well(t))
                .border(1.0, hairline(t))
                .child(line_icon(icons::SEARCH, 13.0, t.quiet))
                .child(
                    text_input(&c.dock.search, TextStyle::new(12.5, 480.0))
                        .single_line()
                        .key(format!("{TYPING}search"))
                        .label(tr!("settings.nav.search_settings"))
                        .placeholder(tr!("settings.nav.search_settings"), t.quiet)
                        .color(t.ink)
                        .grow(1.0)
                        .on_edit(|c: &mut Canvas| &mut c.dock.search)
                        .on_key_preview(|c: &mut Canvas, key: &KeyEvent, tx: &mut Tx| {
                            let escape = key.key == Key::Escape;
                            if escape {
                                c.dock.search = TextEdit::default();
                                tx.blur();
                            }
                            escape
                        }),
                )
                .children(clear.then(|| {
                    pressable(
                        "search-clear",
                        tr!("toolbar.panel.clear_search"),
                        t,
                        |c, _| {
                            c.dock.search = TextEdit::default();
                        },
                    )
                    .size(16.0, 16.0)
                    .center()
                    .radius(5.0)
                    .transition(Transition::scale(0.5).paced(HOVER, LEAVE))
                    .child(line_icon(CROSS, 11.0, t.quiet))
                })),
        )
        .child(
            pressable("panel-close", tr!("settings.rows.close_settings"), t, close)
                .size(30.0, 30.0)
                .center()
                .radius(RADIUS)
                .help(tr!("common.close"))
                .help_keys(["Esc"])
                .press_scale(0.88)
                .press_motion(PRESS, RELEASE)
                .child(line_icon(CROSS, 15.0, t.icon)),
        )
}

fn usual_height(c: &mut Canvas) {
    c.dock.height = None;
    c.dock.save_height(c.presets.prefs_mut());
}

/// The button that goes back to the usual height.
fn reset_height(c: &Canvas) -> El {
    let t = c.theme();
    let words = tr!("toolbar.panel.reset_height");
    pressable("panel-reset-height", words, t, |c, _| usual_height(c))
    .size(30.0, 30.0)
    .center()
    .radius(RADIUS)
    .help(words)
    .press_scale(0.88)
    .press_motion(PRESS, RELEASE)
    .transition(Transition::opacity().paced(SHOW, CLOSE))
    .child(line_icon(RESET, 14.0, t.icon))
}

/// Unfolds every section if one is folded, and folds them all otherwise.
fn fold_all(c: &Canvas, tool: Tool, titles: Vec<&'static str>) -> El {
    let t = c.theme();
    let folded = titles.iter().any(|title| !c.dock.unfolded(tool, title));
    let (words, sign) = if folded {
        (tr!("features.expand_all"), UNFOLD_ALL)
    } else {
        (tr!("features.collapse_all"), FOLD_ALL)
    };
    pressable("panel-fold-all", words, t, move |c, _| {
        c.dock.unfold(tool, None);
        if folded {
            c.dock.unfold_too(tool, &titles);
        }
        c.dock.save_sections(c.presets.prefs_mut());
    })
    .size(30.0, 30.0)
    .center()
    .radius(RADIUS)
    .help(words)
    .press_scale(0.88)
    .press_motion(PRESS, RELEASE)
    .child(line_icon(sign, 17.0, t.icon))
}

/// Whether a setting has a control of its own that can stand at the top.
pub(super) fn can_pin(field: &Field) -> bool {
    !matches!(field.control, Control::Mark | Control::Actions | Control::Shapes)
}

/// The settings the user pinned, which are always in sight.
fn pinned_card(c: &Canvas, tool: Tool, fields: &[&'static Field], tools: &Tools, width: f32) -> El {
    let t = c.theme();
    let width = width - 14.0;
    let half = if width >= 440.0 {
        ((width - GAP) / 2.0).floor()
    } else {
        width
    };
    let fields = fields.iter().map(|&field| {
        let width = if controls::wide(field) { width } else { half };
        controls::pinnable(c, tool, field, tools, width)
    });
    col()
        .key("pinned")
        .role("group")
        .label(tr!("toolbar.panel.pinned"))
        .w(width + 14.0)
        .px(7.0)
        .py(8.0)
        .gap(8.0)
        .radius(RADIUS)
        .fill(t.ink.alpha(0.04))
        .border(1.0, hairline(t))
        .child(words(tr!("toolbar.panel.pinned"), 12.5, t.ink))
        .child(row().w(width).flex_wrap().gap(GAP).children(fields))
}

/// Escape folds an open list of fonts first, then closes the panel.
pub fn escape(c: &mut Canvas, tx: &mut Tx) {
    match c.dock.fonts.take() {
        Some(id) => tx.focus(format!("set-{id}"), false),
        None => close(c, tx),
    }
}

/// Lets the panel sink back into the bar.
pub fn close(c: &mut Canvas, tx: &mut Tx) {
    c.settle_tools();
    c.dock.close();
    tx.focus(c.picked().key(), false);
}

#[allow(clippy::too_many_arguments)]
pub fn section(
    c: &Canvas,
    tool: Tool,
    title: &'static str,
    fields: &[&'static Field],
    tools: &Tools,
    open: bool,
    order: usize,
    width: f32,
) -> El {
    let t = c.theme();
    // The card's border and padding take their room from what is in it.
    let [across, width] = [width - 2.0, width - 14.0];
    let altered: Vec<&'static Field> = fields
        .iter()
        .filter(|f| !matches!(f.control, Control::Actions) && f.changed(tools))
        .copied()
        .collect();
    let changed = altered.len();
    let resets = changed > 0 && features::places::has("reset-section-");
    let reset_room = if resets { 26.0 } else { 0.0 };
    let head = pressable(
        format!("section-{title}"),
        crate::interface::i18n::label(title),
        t,
        move |c, tx| {
            if open {
                c.dock.fold(tool, title);
            } else if c.dock.several_unfolded(tool) {
                c.dock.unfold_too(tool, &[title]);
            } else {
                c.dock.unfold(tool, Some(title));
            }
            c.dock.save_sections(c.presets.prefs_mut());
            if !open {
                // Where it is changes as another one folds.
                tx.scroll_into_view(format!("section-{title}"));
            }
        },
    )
    .expanded(open)
    .size(across - reset_room, 30.0)
    .px(6.0)
    .gap(7.0)
    .radius(RADIUS)
    .child(
        line_icon(CHEVRON, 13.0, t.quiet)
            .rotate(if open { 0.0 } else { -PI / 2.0 })
            .rotate_motion(FOLD),
    )
    .child(line_icon(section_icons::of(title), 14.0, t.icon))
    .child(
        rune::text(crate::interface::i18n::label(title))
            .font(TextStyle::new(12.5, 560.0))
            .color(t.ink)
            .grow(1.0),
    )
    // Folded away, a section still tells that something in it was changed.
    .children((changed > 0 && !open).then(|| {
        words(
            tr!("toolbar.panel.changed_changed", changed = changed),
            11.5,
            t.quiet,
        )
        .key("changed")
    }));
    let reset = resets.then(|| {
        let name = crate::interface::i18n::label(title);
        let words = tr!("settings.rows.reset_name", name = name);
        pressable(format!("reset-section-{title}"), words, t, move |c, _| {
            for field in &altered {
                c.reset_field(field);
            }
        })
        .size(22.0, 22.0)
        .center()
        .radius(6.0)
        .help(tr!("settings.rows.reset_name", name = name))
        .transition(Transition::opacity().paced(SHOW, CLOSE))
        .child(line_icon(RESET, 12.0, t.quiet))
    });
    let head = row().w(across).items_center().child(head).children(reset);
    let half = if width >= 440.0 {
        ((width - GAP) / 2.0).floor()
    } else {
        width
    };
    let content = open.then(|| {
        row()
            .key("fields")
            .w(width)
            .pt(4.0)
            .pb(8.0)
            .flex_wrap()
            .gap(GAP)
            .transition(
                Transition::offset(0.0, -8.0)
                    .combined(Transition::opacity())
                    .paced(FOLD, CLOSE),
            )
            .children(
                fields
                    .chunk_by(|a, b| [a, b].iter().all(|f| matches!(f.control, Control::Mark)))
                    .map(|fields| match fields {
                        [field, ..] if matches!(field.control, Control::Mark) => {
                            controls::marks(c, fields, tools, half)
                        }
                        [field, ..] => {
                            let width = if controls::wide(field) { width } else { half };
                            if is_open(c) && features::places::has("pin-") && can_pin(field) {
                                controls::pinnable(c, tool, field, tools, width)
                            } else {
                                controls::view(c, field, tools, width)
                            }
                        }
                        [] => el(),
                    }),
            )
    });
    col()
        .key(format!("group-{title}"))
        .w(across + 2.0)
        .radius(RADIUS)
        .fill(t.ink.alpha(0.04))
        .border(1.0, hairline(t))
        .transition(
            Transition::offset(0.0, 14.0)
                .combined(Transition::opacity())
                .paced(SURFACE, CLOSE),
        )
        .enter_delay(motion::delay(Set::Tray, STAGGER * order.min(8) as f32))
        .child(head)
        .child(
            col()
                .key("fold")
                .w(across)
                .px(6.0)
                .animated_height_auto(open, FOLD)
                .children(content),
        )
}
