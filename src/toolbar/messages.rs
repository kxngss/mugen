//! The messages beside the toolbar: what was deleted or said, files on their way in, and the way
//! back to the content.

use super::ICON_FIT_PATHS;
use super::panel;
use crate::canvas::Canvas;
use crate::canvas::notices::{DELETED, SAID};
use crate::file;
use crate::interface::icons::line_icon;
use crate::interface::layout::{self, Edge, OVER};
use crate::interface::motion::{GLIDE, HOVER, LEAVE, PRESS, Paced, RELEASE, SETTLE, SETTLED};
use crate::interface::pointers::dress;
use crate::interface::surfaces::card;
use crate::interface::theme::Theme;
use crate::pages::pages_bar::reveal_active;
use crate::tools::{convert_speech, math};
use rune::{Cursor, El, LiveRegion, TextStyle, Transition, Tx, col, el, row, text};

/// Room between the bar and the window's edge, for the messages over it.
const SIDE_MARGIN: f32 = 12.0;

const PILL_H: f32 = 34.0;
const PILL_GAP: f32 = 6.0;
/// What tells of a file on its way in, with the line under it.
const WAIT_H: f32 = 68.0;

/// The deletion message and Back to content, stacked on the inner side of the toolbar. Each takes input only on
/// itself, so the canvas around them stays drawable.
pub fn messages(canvas: &Canvas, viewport: (f32, f32)) -> El {
    let t = canvas.theme();
    let (vw, vh) = viewport;
    let places = layout::of(canvas, viewport);
    let plan = &places.bar;
    let edge = plan.edge;
    // Over the panel while the bar is grown.
    let [x, y, w, h] = if panel::is_open(canvas) {
        panel::rect(viewport, plan, canvas.dock.set_height())
    } else {
        plan.rect()
    };
    let room = if edge.upright() {
        vw - places.reach(viewport) - OVER - SIDE_MARGIN
    } else {
        vw - 2.0 * SIDE_MARGIN
    };
    let spot = |width: f32, height: f32| {
        let level = (x + (w - width) * 0.5).min(vw - width).max(0.0).round();
        let middle = (y + (h - height) * 0.5).round();
        let mut at = match edge {
            Edge::Bottom => [level, y - OVER - height],
            Edge::Top => [level, y + h + OVER],
            Edge::Left => [x + w + OVER, middle],
            Edge::Right => [x - OVER - width, middle],
        };
        // Past the pages bar where that had to move in over the toolbar.
        let pages = places.pages.closed_rect(viewport);
        if !panel::is_open(canvas)
            && places.pages.corner.bottom() == (edge == Edge::Bottom)
            && layout::overlap([at[0], at[1], width, height], pages)
        {
            at[1] = if edge == Edge::Bottom {
                pages[1] - PILL_GAP - height
            } else {
                pages[1] + pages[3] + PILL_GAP
            };
        }
        [
            at[0].min(vw - width).max(0.0),
            at[1].min(vh - height).max(0.0),
        ]
    };
    let placed = |pill: El, width: f32| {
        let [x, y] = spot(width, PILL_H);
        pill.absolute(x, y)
    };
    let [out_x, out_y] = edge.out();
    let enter = || {
        Transition::offset(8.0 * out_x, 8.0 * out_y)
            .combined(Transition::opacity())
            .paced(SETTLE, SETTLED)
    };
    // Back to content moves aside for the message and back without a jump.
    let quiet = canvas.deleted().is_none() && canvas.said().is_none();
    let reading = file::awaited(canvas).map(|(what, name)| {
        let stop: fn(&mut Canvas) = file::forget;
        let title = tr!("toolbar.importing_name", name = name);
        (
            what,
            title,
            tr!("toolbar.cancel_importing_name", name = name),
            stop,
        )
    });
    let fetching = canvas.loader.late(math::FETCH).then(|| {
        let stop: fn(&mut Canvas) = math::stop_fetching;
        let title = tr!("toolbar.downloading_the_math_recognizer").to_owned();
        (
            math::FETCH.into(),
            title,
            tr!("toolbar.cancel_the_download").into(),
            stop,
        )
    });
    let engine = canvas.loader.late(math::FETCH_ENGINE).then(|| {
        let stop: fn(&mut Canvas) = math::stop_fetching_engine;
        (
            math::FETCH_ENGINE.into(),
            tr!("engine.downloading").to_owned(),
            tr!("toolbar.cancel_the_download").into(),
            stop,
        )
    });
    let awaited = reading
        .or(fetching)
        .or(engine)
        .or_else(|| convert_speech::awaited(canvas))
        .filter(|_| quiet);
    let over = match (canvas.deleted(), &awaited) {
        (Some(_), _) => PILL_H + PILL_GAP,
        (_, Some(_)) => WAIT_H + PILL_GAP,
        _ => 0.0,
    };
    let lift = if edge == Edge::Top { over } else { -over };
    let awaited = awaited.map(|(what, title, way, stop)| {
        let width = room.clamp(120.0, 372.0);
        let [x, y] = spot(width, WAIT_H);
        // Beside the mark and the way out.
        let inner = (width - 160.0).max(0.0);
        card("importing", [width, WAIT_H], 20.0, t)
            .absolute(x, y)
            .items_center()
            .pl(14.0)
            .pr(10.0)
            .gap(12.0)
            .transition(enter())
            .child(canvas.loader.mark(30.0))
            .child(
                col()
                    .w(inner)
                    .gap(3.0)
                    .child(
                        text(title)
                            .font(TextStyle::new(13.0, 540.0))
                            .color(t.ink)
                            .truncate()
                            .role("status")
                            .live_region(LiveRegion::Polite),
                    )
                    .child(canvas.loader.progress(&what, inner, t)),
            )
            .child(el().grow(1.0))
            .child(answer(
                "importing-cancel",
                tr!("common.cancel"),
                way,
                t,
                move |c, _| stop(c),
            ))
    });
    let toast_w = room.clamp(120.0, 300.0);
    let back_w = room.min(164.0);
    let said = canvas.said().map(|words| {
        // Why something went wrong takes more words.
        let width = room.min(if words.chars().count() > 48 {
            560.0
        } else {
            360.0
        });
        let turns = canvas.offered().map(|_| {
            let name = tr!("features.turn_on");
            answer("said-turn-on", name, name.to_owned(), t, crate::app::features::on_and_off::accept)
        });
        // The button and the gap before it.
        let beside = match &turns {
            Some(_) => crate::interface::i18n::width(tr!("features.turn_on"), 13.0) + 32.0,
            None => 0.0,
        };
        {
            let height = (rune::text::measure(
                words,
                &[],
                TextStyle::new(13.0, 500.0),
                Some((width - 32.0 - beside).max(1.0)),
            )
            .1 + 16.0)
                .max(PILL_H);
            let [x, y] = spot(width, height);
            card(SAID, [width, height], PILL_H * 0.5, t)
                .absolute(x, y)
                .items_center()
        }
        .role("status")
        .live_region(LiveRegion::Polite)
        .px(16.0)
        .gap(8.0)
        .justify_center()
        .transition(enter())
        .child(
            text(words.to_owned())
                .shrink()
                .wrap()
                .font(TextStyle::new(13.0, 500.0))
                .color(t.ink),
        )
        .children(turns)
    });
    let toast = canvas.gone().map(|([done, undoing], what)| {
        placed(pill(DELETED, toast_w, t), toast_w)
            .role("status")
            .live_region(LiveRegion::Polite)
            .px(14.0)
            .gap(8.0)
            .transition(enter())
            .child(
                text(tr!("toolbar.completed", done = done, what = what))
                    .font(TextStyle::new(13.0, 500.0))
                    .color(t.ink)
                    .grow(1.0)
                    .shrink()
                    .truncate(),
            )
            .child(answer(
                "undo-delete",
                tr!("edit.undo"),
                tr!("toolbar.undo_undoing_what", undoing = undoing, what = what),
                t,
                |c, tx| {
                    c.undo();
                    reveal_active(c, tx);
                },
            ))
    });
    let offered = canvas.back_to_content() && !canvas.calm.focus;
    let back = offered.then(|| {
        placed(pill("back-to-content", back_w, t), back_w)
            .role("button")
            .label(tr!("settings.back"))
            .focusable(true)
            .focus_ring(1.5, -1.5, t.focus)
            .cursor(dress(Cursor::Pointer))
            .offset(0.0, lift)
            .offset_motion(GLIDE)
            .pixel_snap_offset(false)
            .justify_center()
            .gap(8.0)
            .hover_fill(t.highlight.alpha(0.06))
            .press_fill(t.highlight.alpha(0.10))
            .hover_motion(HOVER, LEAVE)
            .press_motion(PRESS, RELEASE)
            .transition(enter())
            .on_press(|c: &mut Canvas, _: &mut Tx| c.zoom_to_fit(c.viewport()))
            .child(line_icon(&ICON_FIT_PATHS, 16.0, t.icon))
            .child(
                text(tr!("settings.back"))
                    .font(TextStyle::new(13.0, 520.0))
                    .color(t.ink),
            )
    });
    el().key("messages")
        .absolute(0.0, 0.0)
        .size(vw, vh)
        .children(said)
        .children(awaited)
        .children(toast)
        .children(back)
}

/// What can be done about a message, in it.
fn answer(
    key: &'static str,
    words: &'static str,
    label: String,
    t: &Theme,
    press: impl Fn(&mut Canvas, &mut Tx) + 'static,
) -> El {
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .focus_ring(1.5, 0.0, t.focus)
        .hit()
        .cursor(dress(Cursor::Pointer))
        .h(26.0)
        .px(10.0)
        .radius(13.0)
        .items_center()
        .hover_fill(t.highlight.alpha(0.085))
        .press_fill(t.highlight.alpha(0.14))
        .hover_motion(HOVER, LEAVE)
        .press_motion(PRESS, RELEASE)
        .on_press(press)
        .child(text(words).font(TextStyle::new(13.0, 560.0)).color(t.ink))
}

/// The glass shape both messages share. It blocks the canvas under it.
fn pill(key: &'static str, width: f32, t: &Theme) -> El {
    card(key, [width, PILL_H], PILL_H * 0.5, t).items_center()
}
