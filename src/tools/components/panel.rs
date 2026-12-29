//! The panel of the components, where the page settings open too: pictures to click or to drag onto
//! the page, a search over them and what can be done with each.

use super::{Naming, Part, insert, keep, remove, rename, restore};
use crate::app::titlebar::BAND;
use crate::canvas::Canvas;
use crate::interface::icons::line_icon;
use crate::interface::layout::{self, Corner};
use crate::interface::motion::{DOCK, Paced, UNDOCK};
use crate::interface::panel_controls::{
    BIN, CLOSE, CONTROL, PENCIL, hairline, headline, icon_button, label, off, picked_fill,
    pressable, well,
};
use crate::interface::pointers::dress;
use crate::interface::surfaces;
use crate::interface::theme::Theme;
use crate::object::graph::plot;
use crate::object::text::folded;
use crate::pages::overview;
use rune::{
    Cursor, Drag, El, GrowthSpec, Key, KeyEvent, MagnifyEvent, Mods, Phase, PointerButton,
    ScrollSpec, Shadow, TextEdit, TextStyle, Transition, Tx, WheelEvent, col, el, memo, row, text,
    text_input,
};
use std::path::{Path, PathBuf};

const PAD: f32 = 20.0;
/// Room beside the pictures and between them.
const EDGE: f32 = 12.0;
const GAP: f32 = 8.0;
const HEADER: f32 = 64.0;
const SEARCH: f32 = 48.0;
const FOOTER: f32 = 72.0;
/// With the row that brings back what was deleted.
const TALL: f32 = 112.0;
const PICTURE: f32 = 104.0;
const NAME: f32 = 32.0;
const ACROSS: usize = 2;
/// Points a press travels before it takes the picture along.
const SLOP: f32 = 4.0;
/// Named so that the keys typed in them stay their own.
const FIELD: &str = "type-components";
const NAMED: &str = "type-component-name";

pub fn open(c: &mut Canvas, tx: &mut Tx) {
    if c.settings.is_some() {
        crate::pages::page_settings::close(c, tx);
    }
    c.app_settings = None;
    c.finish_work();
    crate::pages::pages_bar::settle(c);
    c.sidebar.menu = None;
    c.layers.forget();
    c.stock.times = 0;
    c.refit(|c| c.stock.open = true);
    c.stock.ask();
    tx.focus_when_shown("components-close", tx.focus_visible());
}

pub fn shut(c: &mut Canvas, tx: &mut Tx) {
    named(c);
    c.stock.removed = None;
    c.stock.carried = None;
    c.refit(|c| c.stock.open = false);
    tx.blur();
}

/// Escape, once nothing on the board has a use for it.
pub fn press(c: &mut Canvas, tx: &mut Tx) -> bool {
    let open = c.stock.open;
    if open {
        shut(c, tx);
    }
    open
}

/// Starts typing another name.
pub fn name(c: &mut Canvas, path: &Path, tx: &mut Tx) {
    let Some(at) = c.stock.at(path) else {
        return;
    };
    // All of it selected, so typing replaces it.
    let mut edit = TextEdit::new(c.stock.all[at].name().to_owned());
    edit.anchor = 0;
    c.stock.naming = Some(Naming {
        path: path.to_owned(),
        edit,
    });
    tx.focus_when_shown(NAMED, true);
}

/// Takes the name being typed.
fn named(c: &mut Canvas) {
    if let Some(naming) = c.stock.naming.take() {
        rename(c, &naming.path, &naming.edit.text.to_owned());
    }
}

/// The places of those the search leaves.
fn shown(c: &Canvas) -> Vec<usize> {
    let wanted: String = folded(c.stock.search.text.trim()).into_iter().collect();
    let fits = |part: &Part| {
        let name: String = folded(part.name()).into_iter().collect();
        name.contains(&wanted)
    };
    let all = c.stock.all.iter().enumerate();
    all.filter(|(_, part)| fits(part)).map(|(i, _)| i).collect()
}

fn picture(c: &Canvas, part: &Part, size: [f32; 2]) -> El {
    let (page, window) = (part.page(), c.viewport().0);
    let look = ([page.version, plot::made()], size.map(f32::to_bits), window.to_bits());
    memo(format!("component-picture-{}", part.path.display()), look, || {
        let view = overview::whole(page, size, 0.0, window);
        overview::drawn(page, &view, false, c.theme()).clip_rounded(8.0)
    })
}

/// Takes a picture along with the pointer, and puts the component where it is let go.
fn drag(c: &mut Canvas, path: &PathBuf, d: &mut Drag, tx: &mut Tx) {
    // A finger scrolls the list.
    if d.touch() {
        return;
    }
    match d.phase {
        Phase::Down => c.stock.dragged = false,
        Phase::Move => {
            if c.stock.carried.is_some() || d.dx.hypot(d.dy) > SLOP {
                c.stock.dragged = true;
                c.stock.carried = Some((path.clone(), d.window));
                tx.animated();
            }
        }
        Phase::Up => {
            let panel = layout::settings(c.viewport());
            if let Some((path, at)) = c.stock.carried.take()
                && !d.cancelled()
                && !layout::overlap([at[0], at[1], 0.0, 0.0], panel)
            {
                c.turn_to(at);
                let at = c.world(at);
                insert(c, &path, Some(at));
            }
        }
    }
}

/// The picture under the pointer that carries it.
pub fn carried(c: &Canvas) -> Option<El> {
    let (path, [x, y]) = c.stock.carried.as_ref()?;
    let part = &c.stock.all[c.stock.at(path)?];
    let size = [150.0, PICTURE];
    let shadow = Shadow {
        x: 0.0,
        y: 8.0,
        blur: 24.0,
        spread: 0.0,
        color: c.theme().shade.alpha(0.4),
        inset: false,
    };
    Some(
        el().key("component-carried")
            .absolute(x - size[0] / 2.0, y - size[1] / 2.0)
            .size(size[0], size[1])
            .radius(8.0)
            .box_shadow(shadow)
            .opacity(0.9)
            .a11y_hidden()
            .child(picture(c, part, size)),
    )
}

fn tile(c: &Canvas, part: &Part, width: f32) -> El {
    let t = c.theme();
    let path = &part.path;
    let id = path.file_stem().unwrap_or_default().to_string_lossy();
    let (put, held) = (path.clone(), path.clone());
    let insertion = tr!("stock.insert_name", name = part.name());
    let card = pressable(format!("component-{id}"), insertion, t, move |c, _| {
        if !std::mem::take(&mut c.stock.dragged) {
            insert(c, &put, None);
        }
    })
    .size(width, PICTURE)
    .radius(8.0)
    .border(1.0, hairline(t))
    .on_drag(move |c: &mut Canvas, d: &mut Drag, tx: &mut Tx| drag(c, &held, d, tx))
    .child(picture(c, part, [width, PICTURE]));
    let naming = c.stock.naming.as_ref().filter(|naming| naming.path == *path);
    let under = match naming {
        Some(naming) => row().size(width, NAME).items_center().child(name_field(naming, width, t)),
        None => {
            let (named, gone) = (path.clone(), path.clone());
            row()
                .size(width, NAME)
                .pl(4.0)
                .items_center()
                .child(
                    text(part.name().to_owned())
                        .font(TextStyle::new(12.5, 500.0))
                        .color(t.ink)
                        .grow(1.0)
                        .shrink()
                        .truncate(),
                )
                .child(icon_button(
                    format!("component-rename-{id}"),
                    tr!("export.menus.rename_name", name = part.name()),
                    PENCIL,
                    26.0,
                    t,
                    move |c, tx| name(c, &named, tx),
                ))
                .child(icon_button(
                    format!("component-delete-{id}"),
                    tr!("export.menus.delete_name", name = part.name()),
                    BIN,
                    26.0,
                    t,
                    move |c, _| remove(c, &gone),
                ))
        }
    };
    col().w(width).child(card).child(under)
}

fn name_field(naming: &Naming, width: f32, t: &Theme) -> El {
    text_input(&naming.edit, TextStyle::new(12.5, 500.0))
        .single_line()
        .key(NAMED)
        .label(tr!("stock.component_name"))
        .size(width, NAME - 4.0)
        .padding(6.0)
        .color(t.ink)
        .fill(t.canvas)
        .border(1.0, t.focus)
        .on_edit_opt(|c: &mut Canvas| c.stock.naming.as_mut().map(|naming| &mut naming.edit))
        .on_submit(|c: &mut Canvas, tx: &mut Tx| {
            named(c);
            tx.blur();
        })
        .on_focus_change(|c: &mut Canvas, focused, _: &mut Tx| {
            if !focused {
                named(c);
            }
        })
        .on_key_preview(|c: &mut Canvas, key: &KeyEvent, tx: &mut Tx| {
            if key.key != Key::Escape {
                return false;
            }
            c.stock.naming = None;
            tx.blur();
            true
        })
}

fn header(c: &Canvas, width: f32) -> El {
    let t = c.theme();
    let title = text(tr!("stock.components"))
        .font(TextStyle::new(23.0, 380.0).tracking(-0.4))
        .text_gradient(headline(t))
        .role("heading")
        .grow(1.0)
        .shrink()
        .truncate();
    let close = icon_button("components-close", tr!("stock.close"), CLOSE, 36.0, t, shut);
    row()
        .size(width, HEADER)
        .pl(PAD)
        .pr(PAD - 8.0)
        .items_center()
        .window_drag_thresholded()
        .child(title)
        .child(close.help_keys(["Esc"]))
}

fn search(c: &Canvas, width: f32) -> El {
    let t = c.theme();
    let field = text_input(&c.stock.search, TextStyle::new(13.5, 500.0))
        .single_line()
        .key(FIELD)
        .label(tr!("stock.search_components"))
        .placeholder(tr!("stock.search_components"), t.quiet)
        .size(width - 2.0 * EDGE, CONTROL)
        .padding(9.0)
        .color(t.ink)
        .fill(well(t))
        .border(1.0, hairline(t))
        .on_edit(|c: &mut Canvas| &mut c.stock.search);
    col().size(width, SEARCH).px(EDGE).child(field)
}

fn list(c: &Canvas, width: f32, height: f32) -> El {
    let t = c.theme();
    let shown = shown(c);
    let list = col()
        .key("components-list")
        .size(width, height)
        .px(EDGE)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_edge_fade(24.0);
    if shown.is_empty() {
        let words = match (c.stock.all.is_empty(), &c.stock.coming) {
            (true, Some(_)) => "",
            (true, None) => tr!("stock.select_something_and_save_it_here"),
            (false, _) => tr!("find.no_matches"),
        };
        return list.child(text(words).font(TextStyle::new(13.0, 450.0)).color(t.quiet).w(width - 2.0 * EDGE).padding(8.0));
    }
    let card = (width - 2.0 * EDGE - GAP * (ACROSS - 1) as f32) / ACROSS as f32;
    let pitch = PICTURE + NAME + GAP;
    let inner = width - 2.0 * EDGE;
    let rows = col()
        .key("components-rows")
        .w(inner)
        .growth(GrowthSpec::default())
        .virtual_rows(
            shown.len().div_ceil(ACROSS),
            pitch,
            |_: &Canvas, i| format!("components-row-{i}").into(),
            move |c: &Canvas, i| {
                let parts = shown.iter().skip(i * ACROSS).take(ACROSS);
                row()
                    .size(inner, pitch)
                    .gap(GAP)
                    .items_start()
                    .children(parts.filter_map(|at| Some(tile(c, c.stock.all.get(*at)?, card))))
            },
        );
    list.child(rows)
}

fn footer(c: &Canvas, width: f32, height: f32) -> El {
    let t = c.theme();
    let inner = width - 2.0 * PAD;
    let back = c.stock.removed.as_ref().map(|part| {
        let gone = tr!("stock.name_was_deleted", name = part.name());
        let gone = text(gone).font(TextStyle::new(12.5, 480.0)).color(t.quiet);
        let undo = pressable("component-back", tr!("edit.undo"), t, |c, _| restore(c))
            .h(28.0)
            .px(10.0)
            .child(label(tr!("edit.undo"), 12.5, t.ink));
        row()
            .size(inner, 32.0)
            .items_center()
            .child(gone.grow(1.0).shrink().truncate())
            .child(undo)
    });
    let words = tr!("stock.save_selection");
    let [rest, hover, down] = picked_fill(t);
    let save = pressable("component-keep", words, t, keep)
        .size(inner, 40.0)
        .center()
        .gap(9.0)
        .border(1.0, hairline(t))
        .fill(rest)
        .hover_fill(hover)
        .press_fill(down)
        .child(line_icon(&super::ICON, 16.0, t.ink))
        .child(text(words).font(TextStyle::new(13.5, 580.0)).color(t.ink));
    col()
        .size(width, height)
        .px(PAD)
        .pt(14.0)
        .gap(8.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], hairline(t))
        .children(back)
        .child(off(save, c.selection.is_empty()))
}

pub fn view(c: &Canvas, viewport: (f32, f32)) -> Option<El> {
    if !c.stock.open {
        return None;
    }
    let t = c.theme();
    let [x, _, width, height] = layout::settings(viewport);
    let buttons = layout::buttons(layout::buttons_left(), viewport);
    let under = layout::overlap([x, 0.0, width, height], buttons);
    let top = if under { BAND } else { 0.0 };
    let foot = if c.stock.removed.is_some() { TALL } else { FOOTER };
    let out = if Corner::now().right() { 1.0 } else { -1.0 };
    let room = (height - top - HEADER - SEARCH - foot).max(0.0);
    Some(
        col()
            .key("components")
            .role("dialog")
            .label(tr!("stock.components"))
            .absolute(x, 0.0)
            .size(width, height)
            .pt(top)
            .box_shadow(Shadow {
                x: -12.0 * out,
                y: 0.0,
                blur: 48.0,
                spread: 0.0,
                color: t.shade.alpha(0.42),
                inset: false,
            })
            .hit()
            .cursor(dress(Cursor::Default))
            .pointer_buttons([PointerButton::Middle, PointerButton::Secondary])
            .on_drag(|_: &mut Canvas, _: &mut Drag, _: &mut Tx| {})
            .on_wheel(|_: &mut Canvas, _: WheelEvent, _: &mut Tx| true)
            .on_magnify(|_: &mut Canvas, _: MagnifyEvent, _: &mut Tx| true)
            .on_key_preview(|c: &mut Canvas, key: &KeyEvent, tx: &mut Tx| {
                let done = key.key == Key::Escape && key.mods == Mods::NONE;
                if done && c.stock.naming.is_none() {
                    shut(c, tx);
                    return true;
                }
                false
            })
            .transition(Transition::offset(out * (width + 40.0), 0.0).paced(DOCK, UNDOCK))
            .child(surfaces::glass(1.0, t))
            .child(header(c, width))
            .child(search(c, width))
            .child(list(c, width, room))
            .child(footer(c, width, foot))
            .child(
                el().absolute(if out > 0.0 { 0.0 } else { width - 1.0 }, 0.0)
                    .size(1.0, height)
                    .fill(t.rim_light.alpha(0.20))
                    .a11y_hidden(),
            ),
    )
}
