//! Composes the window: the board, the controls around it and the dialogs over it, and hands
//! pointer input to them.

use super::minimap;
use crate::app::features::owners::Owned;
use crate::commands::key_bindings::Command;
use crate::tools::eyedropper;
use super::Canvas;
use super::DragMode;
use super::board_drawing::{coming, inside, overlays, stacked};
use super::camera::{WHEEL_ZOOM, sheet_rect};
use super::cursors::cursors;
use super::split_view;
use crate::app::titlebar;
use crate::app_settings::{self, Piece, Set};
use crate::commands;
use crate::export::print;
use crate::file::{self, import};
use crate::interface::layout;
use crate::interface::motion::{self, CHROME, Paced, SWITCH};
use crate::interface::pointers::{self, dress};
use crate::object::frame::View;
use crate::object::{self, Kind, Object};
use crate::pages::{find, overview, page_settings, pages_bar, paper_shader};
use crate::together;
use crate::tools::{self, convert_speech, data, image, math, shapes};
use crate::tools::{Tool, mind_map};
use crate::{export, toolbar};
use rune::{
    Cursor, Cx, Drag, El, HelpLook, MagnifyEvent, Phase, PointerButton, PointerEvent, Transition,
    Tx, WheelEvent, el,
};
use std::sync::Arc;
use std::time::Duration;

/// How far the right button may move and still be a click.
const STILL: f32 = 4.0;

pub fn view(canvas: &Canvas, cx: &mut Cx<Canvas>) -> El {
    match &canvas.stage.show {
        // The slides are in the other window.
        Some(show) if !show.here => crate::pages::present::desk(canvas, cx.window_size()),
        _ => window(canvas, cx),
    }
}

/// The board with all there is around it, or a slide while presenting.
pub fn window(canvas: &Canvas, cx: &mut Cx<Canvas>) -> El {
    let size = cx.window_size();
    if let Some(reduced) = motion::overruled() {
        cx.reduced_motion(reduced);
    }
    canvas.window.set((size, cx.is_reduced_motion()));
    canvas
        .painted
        .set(!cx.shader_status(&paper_shader::spec()).is_pending());
    // The preview wears the pointers of the window it is in.
    if canvas.guest.is_none() {
        pointers::ready(cx.env().scale);
        object::image::art::ready(cx.env().scale);
    }
    let look = if canvas.settings.is_some()
        || canvas.stock.is_open()
        || canvas.app_settings.is_some()
        || canvas.export.is_some()
        || canvas.import.is_some()
        || canvas.together.is_some()
    {
        page_settings::tooltips(canvas.theme())
    } else {
        HelpLook::system(true)
    };
    // What has no delay of its own always came a little sooner: after 0.5 s to the others' 0.6.
    cx.help_look(look.delay(app_settings::tip_delay() / 1.2));
    let sheet = sheet_rect(canvas);
    let (over_page, cursor) = if together::marks::votes(canvas) {
        (dress(Cursor::Pointer), dress(Cursor::Pointer))
    } else {
        cursors(canvas, sheet.is_some())
    };
    let look = canvas.look();
    // Ink keeps inside the page's border, wherever the sheet is on its way to.
    let page = match (&canvas.tide, sheet) {
        (Some(tide), _) => tide.rect(&look),
        _ => look.rect,
    };
    let [x, y, w, h] = [page[0] + 1.5, page[1] + 1.5, page[2] - 3.0, page[3] - 3.0];
    let pane = canvas.pane(size);
    let (left, top) = (x.max(pane[0]), y.max(pane[1]));
    let (right, bottom) = ((x + w).min(pane[2]), (y + h).min(pane[3]));
    let clip = [left, top, right.max(left), bottom.max(top)].map(f64::from);
    let window = [f64::from(size.0), f64::from(size.1)];
    let mut on_page = Vec::new();
    if let Some(morph) = &canvas.morph {
        // Lines fly. Fills and words fade out of the old page and into the new.
        let t = morph.progress();
        let (old, camera) = &canvas.morph_from;
        let solid = |objects: &[Arc<Object>], view: View, shown: f32| {
            let ink = canvas.ink_color();
            (shown > 0.0).then(|| {
                el().absolute(0.0, 0.0)
                    .w_full()
                    .h_full()
                    .layer_opacity(shown.min(1.0))
                    .children(
                        objects
                            .iter()
                            .filter(|o| o.kind() != Kind::Ink && view.shows(o.bounds()))
                            .filter_map(|o| o.layer(&view, clip, ink, true)),
                    )
            })
        };
        let past = View {
            origin: camera.0,
            zoom: camera.1,
            size: window,
        };
        on_page.extend(solid(old, past, 1.0 - t / 0.3).map(|el| el.key("morph-old")));
        on_page.push(
            inside(
                clip,
                window,
                el().absolute(0.0, 0.0).w_full().h_full().shape(morph.shape(
                    || canvas.threads(),
                    canvas.ink_color(),
                    canvas.theme.reflection_cool,
                    canvas.theme.reflection_warm,
                )),
            )
            // It lands exactly on the page, so leaving must not fade over it.
            .key("morph")
            .transition(Transition::none()),
        );
        let next = solid(&canvas.seen(), canvas.board_view(), (t - 0.65) / 0.35);
        on_page.extend(next.map(|el| el.key("morph-new")));
        on_page.extend(coming(canvas, clip, false));
    } else {
        on_page = stacked(canvas, clip);
    }
    let mut content = vec![paper_shader::view(&look, canvas.tide.as_ref(), &canvas.theme).key("paper")];
    content.extend(on_page);
    content.extend(sheet.map(|[x, y, w, h]| {
        el().key("sheet")
            .absolute(x, y)
            .size(w, h)
            .instant_changes()
            .cursor(over_page)
    }));
    content.extend(overlays(canvas));
    if let Some(aside) = split_view::aside(canvas) {
        let own = el().absolute(0.0, 0.0).w_full().h_full().children(content);
        let own = inside(pane.map(f64::from), window, own).key("own-view");
        // Another page may have paper of its own, so the window's colour is not enough.
        content = vec![own, aside];
        content.extend(split_view::mark(canvas));
    }
    let board = el()
        .key("board")
        .lang("")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .children(content)
        .cursor(cursor)
        .on_pointer_move_local(|canvas: &mut Canvas, ev: PointerEvent, tx: &mut Tx| {
            if canvas.is_aside([ev.x, ev.y]) {
                canvas.hover = None;
                return;
            }
            canvas.hover = Some([ev.x, ev.y]);
            let at = canvas.world([ev.x, ev.y]);
            shapes::hover(canvas, at, tx.mods());
        })
        .on_hover_change(|canvas: &mut Canvas, inside, _: &mut Tx| {
            if !inside {
                canvas.hover = None;
            }
        })
        .pointer_buttons([PointerButton::Middle, PointerButton::Secondary])
        .on_drag(|canvas: &mut Canvas, drag: &mut Drag, tx: &mut Tx| {
            if drag.phase == Phase::Down {
                canvas.turn_to([drag.x, drag.y]);
                if canvas.dock.dropping && tx.button() == PointerButton::Primary {
                    canvas.drag_mode = None;
                    eyedropper::take(canvas, [drag.x, drag.y]);
                    return;
                }
            }
            // With settings open, a press on the board only puts them away.
            if drag.phase == Phase::Down
                && tx.button() == PointerButton::Primary
                && canvas.tool() != Tool::Hand
                && toolbar::panel::is_open(canvas)
            {
                canvas.drag_mode = None;
                toolbar::panel::close(canvas, tx);
                return;
            }
            let mode = if drag.phase == Phase::Down {
                // The board stays where it was grabbed or drawn on.
                canvas.glide = None;
                canvas.morph = None;
                let tool = canvas.tool();
                let on_page = canvas.on_page([drag.x, drag.y]);
                let works = !together::marks::votes(canvas)
                    && (tools::rubs(drag) && on_page
                        || tx.button() == PointerButton::Primary
                            && tool != Tool::Hand
                            && (tool == Tool::Select || on_page));
                if tools::rubs(drag) {
                    canvas.finish_work();
                }
                canvas.clicking = !works && tx.button() == PointerButton::Secondary;
                if !works
                    && tx.button() == PointerButton::Secondary
                    && !app_settings::on(Set::RightPans)
                {
                    canvas.drag_mode = None;
                    return;
                }
                let next = if works { DragMode::Work } else { DragMode::Pan };
                canvas.drag_mode = Some(next);
                next
            } else {
                canvas.clicking &= drag.dx.hypot(drag.dy) <= STILL && !drag.cancelled();
                if drag.phase == Phase::Up && std::mem::take(&mut canvas.clicking) {
                    canvas.drag_mode = None;
                    image::picture_menu::click(canvas, [drag.x, drag.y], tx);
                    math::formula_menu::click(canvas, [drag.x, drag.y], tx);
                    convert_speech::click(canvas, [drag.x, drag.y], tx);
                    return;
                }
                let Some(active) = canvas.drag_mode else {
                    return;
                };
                active
            };
            match mode {
                DragMode::Work => {
                    canvas.hover = Some([drag.x, drag.y]);
                    tools::drag(canvas, drag, tx);
                }
                // What may still be a click moves nothing. Once it is not, the board catches up.
                DragMode::Pan if drag.phase != Phase::Down && !canvas.clicking => {
                    // Move by increments so zooming mid-drag stays anchored.
                    let [x, y] = drag.data_xy();
                    canvas.pan_by(drag.dx - x, drag.dy - y);
                    drag.set_data_xy([drag.dx, drag.dy]);
                }
                DragMode::Pan => {}
            }
            if drag.phase == Phase::Up {
                canvas.drag_mode = None;
                // The Hand has nothing else to do with a click.
                if mode == DragMode::Pan
                    && tx.button() == PointerButton::Primary
                    && drag.dx.hypot(drag.dy) <= STILL
                    && !drag.cancelled()
                {
                    if together::marks::votes(canvas) {
                        together::marks::vote(canvas, [drag.x, drag.y]);
                    } else if canvas.tool() == Tool::Hand {
                        tools::link::click(canvas, [drag.x, drag.y], tx);
                    }
                }
            }
        })
        .accepts_extensions(&[&image::TYPES[..], &crate::audio::TYPES[..], &["md", "mmd"]].concat())
        .on_drop_files(|canvas: &mut Canvas, files, tx: &mut Tx| {
            canvas.dropping = false;
            let at = dropped_at(canvas, tx);
            image::take_files(canvas, files, at);
        })
        .on_drop_hover(|canvas: &mut Canvas, over, _: &mut Tx| canvas.dropping = over)
        .on_drop_text(|canvas: &mut Canvas, words, tx: &mut Tx| {
            let at = dropped_at(canvas, tx);
            tools::clipboard::words_at(canvas, words, at);
        })
        .on_wheel(|canvas: &mut Canvas, wheel: WheelEvent, _: &mut Tx| {
            // Trackpad and touch scrolling pans; pinching is what zooms there.
            let fingers = wheel.precise || wheel.touch;
            let way = if !fingers && app_settings::on(Set::WheelReversed) {
                -1.0
            } else {
                1.0
            };
            let pans = app_settings::pick(Set::Wheel) != 0 && !wheel.mods.cmd;
            let by = way * app_settings::get(Set::PanSpeed) as f32;
            let at = [wheel.x, wheel.y];
            canvas.turn_to(at);
            if fingers {
                canvas.pan_by(wheel.dx * by, wheel.dy * by);
            } else if pans {
                canvas.wheel_by(at, [(wheel.dx * by).into(), (wheel.dy * by).into(), 0.0]);
            } else {
                if !(canvas.aids.zoom_locked && crate::app::features::Part::LockZoom.is_on()) {
                    let speed = f64::from(way) * app_settings::get(Set::WheelSpeed);
                    canvas.wheel_by(at, [0.0, 0.0, f64::from(wheel.dy) * WHEEL_ZOOM * speed]);
                }
            }
            true
        })
        .on_magnify(|canvas: &mut Canvas, pinch: MagnifyEvent, _: &mut Tx| {
            let by = f64::from(pinch.delta) * app_settings::get(Set::PinchSpeed);
            canvas.turn_to([pinch.x, pinch.y]);
            if !(canvas.aids.zoom_locked && crate::app::features::Part::LockZoom.is_on()) {
                canvas.zoom_at([pinch.x, pinch.y], (1.0 + by).max(0.05));
            }
            true
        });

    if canvas.stage.show.is_some() {
        return crate::pages::present::slide(canvas, canvas.back(), board);
    }

    let whole = canvas.app_settings.is_some()
        || canvas.export.is_some()
        || canvas.import.is_some()
        || canvas.together.is_some()
        || canvas.overview;
    let open = canvas.settings.is_some() || canvas.stock.is_open() || whole;
    // What traps the pointer leaves the title bar alone.
    let trapped = whole || canvas.file.asks() || canvas.palette.is_some();
    // In focus mode only what belongs to the page itself shows.
    let alone = canvas.calm.focus;
    let bars = !(open || alone);
    let places = layout::of(canvas, size);
    let corner = places.pages.corner;
    let [out_x, out_y] = places.bar.edge.out();
    // The layers make way for a toolbar that grows over their place.
    let grown = toolbar::panel::is_grown(canvas).then(|| toolbar::panel::rect(size, &places.bar, canvas.dock.set_height()));
    let layers = crate::pages::layers::panel::placement::spot(canvas, size)
        .filter(|_| bars)
        .filter(|spot| grown.is_none_or(|grown| !layout::overlap(grown, spot.rect)));
    let right = layers.is_some_and(|spot| spot.rect[0] + spot.rect[2] / 2.0 > size.0 / 2.0);
    // The controls over the board make way for the settings.
    let chrome = |key: String, from: [f32; 2], child: El| {
        el().key(key)
            .absolute(0.0, 0.0)
            .size(size.0, size.1)
            .transition(
                Transition::offset(from[0], from[1])
                    .combined(Transition::opacity())
                    .paced(CHROME, CHROME),
            )
            .child(child)
    };

    let root = el()
        .key("root")
        .lang(crate::interface::i18n::language())
        .w_full()
        .h_full()
        .fill(canvas.back())
        .cursor(dress(Cursor::Default))
        .on_layout_tx(|canvas: &mut Canvas, [_, _, w, h], tx: &mut Tx| {
            let gliding = canvas.gliding();
            canvas.settle_frame(tx.window_maximized(), [w, h], gliding);
        })
        .on_pointer_move(titlebar::follow)
        .on_hover_change(|canvas: &mut Canvas, inside, _: &mut Tx| {
            if !inside {
                canvas.glow = None;
                canvas.calm.pointer = None;
            }
        })
        .on_window_focus(|canvas: &mut Canvas, focused, tx: &mut Tx| {
            // The release of a held Space goes to another window.
            if !focused {
                canvas.hold_space(false);
                canvas.file.left = true;
                tx.wake_after(Duration::ZERO);
            }
        })
        .child(board)
        .children((!open).then(|| split_view::divider(canvas)).flatten())
        .child(
            titlebar::strip(
                &canvas.theme,
                canvas.glow.filter(|_| app_settings::on(Set::TitleLight)),
                size.0,
                showing_light(canvas),
            )
            .modal_exempt(trapped),
        )
        .children(if bars { super::helpers::ruler(canvas, size) } else { Vec::new() })
        .children(bars.then(|| {
            // Another edge is another bar: it leaves over the one and comes in over the other.
            chrome(
                format!("chrome-tools-{:?}", places.bar.edge),
                [80.0 * out_x, 80.0 * out_y],
                in_hand(
                    canvas,
                    Piece::Toolbar,
                    crate::interface::auto_hide::tools(canvas, size, toolbar::view(canvas, size)),
                ),
            )
        }))
        .children(
            (bars && !toolbar::covers_pages(canvas, &places, size)).then(|| {
                chrome(
                    format!("chrome-pages-{corner:?}"),
                    [if corner.right() { 300.0 } else { -300.0 }, 0.0],
                    in_hand(canvas, Piece::Pages, pages_bar::view(canvas, size)),
                )
            }),
        )
        .children(bars.then(|| together::status_chips::view(canvas, size)).flatten())
        .children(
            layers
                .and_then(|_| crate::pages::layers::panel::view(canvas, size))
                .map(|panel| {
                    chrome(
                        "chrome-layers".into(),
                        [if right { 300.0 } else { -300.0 }, 0.0],
                        in_hand(canvas, Piece::Layers, panel),
                    )
                }),
        )
        // Over the layers panel, so that it stays in reach wherever it is moved.
        .children(
            (canvas.dock.minimap && Command::Minimap.allowed() && !open && !alone)
                .then(|| minimap::place(canvas, size))
                .flatten()
                .map(|[x, y]| el().absolute(x, y).child(minimap::view(canvas))),
        )
        .children(if open || alone {
            Vec::new()
        } else {
            let [x, y] = minimap::place(canvas, size).unwrap_or_else(|| {
                let [_, _, right, bottom] = crate::interface::layout::free(canvas, size);
                [right - 192.0, bottom - 132.0]
            });
            super::helpers::views(canvas, [x + 192.0, y + 132.0])
        })
        .children(pages_bar::menu(canvas))
        .children(layers.map_or_else(Vec::new, |_| crate::pages::layers::panel::menu::menu(canvas)))
        .children(
            (!open && !alone)
                .then(|| image::picture_menu::view(canvas))
                .flatten(),
        )
        .children(
            (!open && !alone)
                .then(|| image::picture_menu::menu(canvas))
                .flatten(),
        )
        .children((!open && !alone).then(|| convert_speech::menu(canvas)).flatten())
        .children((!open || canvas.stock.is_open() && !whole).then(|| {
            chrome(
                format!("chrome-messages-{:?}", places.bar.edge),
                [80.0 * out_x, 80.0 * out_y],
                toolbar::messages::messages(canvas, size),
            )
        }))
        .children(
            (!open && !alone)
                .then(|| tools::word_format_bar::bar(canvas, size))
                .flatten(),
        )
        .children(
            (!open && !alone)
                .then(|| tools::link::bar(canvas, size))
                .flatten(),
        )
        .children(
            (!open && !alone)
                .then(|| tools::code::bar(canvas, size))
                .flatten(),
        )
        .children(
            (!open && !alone)
                .then(|| crate::pages::present::card(canvas, size))
                .flatten(),
        )
        .children(
            (!open)
                .then(|| tools::code::view(canvas, size))
                .flatten(),
        )
        .children((!open).then(|| tools::link::view(canvas)).flatten())
        .children(if open {
            Vec::new()
        } else {
            data::cell_controls::view(canvas, size)
                .into_iter()
                .chain(mind_map::node_controls::bar(canvas, size))
                .collect()
        })
        .children(if open {
            Vec::new()
        } else {
            math::view(canvas, size)
        })
        .children((!open && alone).then(|| crate::interface::auto_hide::exit(canvas)))
        .children((!open).then(|| find::view(canvas, size)).flatten())
        .children(page_settings::view(canvas, size))
        .children(page_settings::popup(canvas, size))
        .children(crate::tools::components::view(canvas, size))
        .children(crate::tools::components::carried(canvas))
        .children(overview::view(canvas, size))
        .children(app_settings::window::view(canvas, size))
        .children(app_settings::window::popup(canvas))
        .children(export::view(canvas, size))
        .children(export::popup(canvas, size))
        .children(import::view(canvas, size))
        .children(together::view(canvas, size))
        .children(together::popup(canvas))
        .children(file::prompts::opening(canvas, size))
        .children(file::prompts::warning(canvas, size))
        .child(in_hand(
            canvas,
            Piece::Buttons,
            titlebar::controls(
                &canvas.theme,
                alone,
                cx.is_maximized() || canvas.filled(),
                cx.window_focused(),
                light_under_controls(canvas, size),
            )
            // The window can still be moved, put away and closed.
            .modal_exempt(trapped),
        ))
        .children(commands::cog_menu::view(canvas))
        .children(print::view(canvas))
        .children(math::formula_menu::room(canvas))
        .children(crate::commands::command_palette::view(canvas, size));
    // A spring chasing an edge that moves every frame only lags behind it.
    if canvas.gliding() || motion::overruled() == Some(true) {
        root.instant_changes()
    } else {
        root
    }
}

/// The point of the board something is let go over, in whichever view that is.
fn dropped_at(canvas: &mut Canvas, tx: &Tx) -> Option<[f64; 2]> {
    let at = tx.drop_point().map(|p| [p.x, p.y])?;
    canvas.turn_to(at);
    Some(canvas.world(at))
}

/// On the board of the preview: a bar where the hand has it, from where it glides to its place.
fn in_hand(canvas: &Canvas, piece: Piece, bar: El) -> El {
    let Some(guest) = &canvas.guest else {
        return bar;
    };
    let by = guest.carried.filter(|(held, _)| *held == piece);
    let ([x, y], motion) = by.map_or(([0.0; 2], motion::GLIDE.into()), |(_, by)| {
        (by, rune::Anim::INSTANT)
    });
    el().absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .offset(x, y)
        .offset_motion(motion)
        .pixel_snap_offset(false)
        .child(bar)
}

/// Ink entering from `x` points aside, or leaving to it, fading as it goes.
pub(crate) fn slide(x: f32) -> Transition {
    Transition::offset(x, 0.0)
        .combined(Transition::opacity())
        .paced(SWITCH, SWITCH)
}

/// Whether what lies along the window's top is light.
fn showing_light(canvas: &Canvas) -> bool {
    !canvas.overview && canvas.back().luminance() > 0.2
}

/// Whether light paper lies under the window buttons.
fn light_under_controls(canvas: &Canvas, size: (f32, f32)) -> bool {
    let buttons = layout::buttons(layout::buttons_left(), size);
    let panel = canvas.settings.is_some() || canvas.stock.is_open();
    let panel = panel && layout::overlap(layout::settings(size), buttons);
    showing_light(canvas) && !panel
}
