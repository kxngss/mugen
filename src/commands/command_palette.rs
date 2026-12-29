//! The command palette: a field over the board that finds and runs anything by its name.

mod entries;
mod rank;

use crate::commands::key_bindings::{self, Chord, Command};
use crate::app_settings::{self, Set};
use crate::canvas::Canvas;
use crate::file::prompts::BUTTON;
use crate::interface::surfaces;
use crate::interface::motion::{CLOSE, DROP, HOVER, LEAVE, PRESS, Paced, SORT};
use crate::interface::pointers::dress;
use crate::interface::panel_controls::hairline;
use crate::interface::theme::Theme;
use crate::app::titlebar::BAND;
use crate::interface::icons;
use crate::interface::icons::line_icon;
use entries::{End, Entry, RECENT};
use rune::{
    Cursor, El, Key, KeyEvent, LiveRegion, ScrollSpec, Span, TextEdit, TextStyle, Transition, Tx,
    col, el, row, text, text_input,
};

/// Named so that the keys typed in it stay its own.
const FIELD: &str = "type-palette";
const LIST: &str = "palette-list";
const WIDTH: f32 = 580.0;
const EDGE: f32 = 16.0;
const HEAD: f32 = 56.0;
/// Around the rows, their height and that of a heading over them.
const PAD: f32 = 7.0;
const ROW: f32 = 40.0;
const TITLE: f32 = 28.0;
/// How much of the list shows. The last row is cut, so that it is seen to go on.
const TALL: f32 = PAD + 9.5 * ROW;
/// What stands in for rows when there are none.
const NONE: f32 = 64.0;
/// Rows a page key goes past.
const LEAP: isize = 8;
/// Where the recent ones are kept.
const STORE: &str = "palette.recent";

/// The open palette.
pub struct Palette {
    edit: TextEdit,
    /// The words that `rows` answer, once there are any.
    seen: Option<String>,
    /// Each with the heading over it, if it is the first of its part.
    rows: Vec<(Option<&'static str>, Entry)>,
    at: usize,
    scroll: f32,
    recent: Vec<String>,
    /// What the keyboard was on, and whether that showed.
    from: Option<(String, bool)>,
}

pub fn open(c: &mut Canvas, tx: &mut Tx) {
    // Not over what waits for an answer, nor under a hand that is drawing.
    if c.palette.is_some() || c.dragging() {
        return;
    }
    let from = if c.file.menu {
        c.file.menu = false;
        tx.focus_visible().then(|| (BUTTON.to_owned(), true))
    } else {
        tx.focused().map(|key| (key.to_owned(), tx.focus_visible()))
    };
    c.hold_space(false);
    c.hover = None;
    let recent = c.presets.prefs_mut().get(STORE).unwrap_or_default();
    c.palette = Some(Palette {
        edit: TextEdit::default(),
        seen: None,
        rows: Vec::new(),
        at: 0,
        scroll: 0.0,
        recent,
        from,
    });
    refresh(c);
    tx.focus_when_shown(FIELD, false);
}

/// Puts it away. The keyboard goes back to where it was.
pub fn close(c: &mut Canvas, tx: &mut Tx) {
    if let Some(palette) = c.palette.take() {
        match palette.from {
            Some((key, ring)) => tx.focus(key, ring),
            None => tx.blur(),
        }
    }
}

/// Every key goes through here while it is open.
pub fn press(c: &mut Canvas, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(palette) = &mut c.palette else {
        return false;
    };
    let chord = Chord::of(ev, tx.physical_key());
    if (ev.mods.cmd || ev.mods.alt) && chord.and_then(key_bindings::find) == Some(Command::Palette) {
        if !tx.key_repeat() {
            close(c, tx);
        }
        return true;
    }
    let ready = tx.focused() == Some(FIELD);
    match &ev.key {
        Key::Escape => close(c, tx),
        Key::Down => go(c, 1, true, tx),
        Key::Up => go(c, -1, true, tx),
        Key::Tab => go(c, if ev.mods.shift { -1 } else { 1 }, true, tx),
        Key::PageDown => go(c, LEAP, false, tx),
        Key::PageUp => go(c, -LEAP, false, tx),
        Key::Enter => {
            if !tx.key_repeat() {
                // Typed and entered in one breath, the rows are still those of before.
                refresh(c);
                let at = c.palette.as_ref().map_or(0, |palette| palette.at);
                run(c, at, tx);
            }
        }
        // What is typed before the field is there is not lost.
        Key::Text(typed) if !ready => {
            palette.edit.text.push_str(typed);
            let end = palette.edit.text.len();
            (palette.edit.focus, palette.edit.anchor) = (end, end);
        }
        _ => return !ready,
    }
    true
}

/// Moves the light `by` rows, and round the ends if it may.
fn go(c: &mut Canvas, by: isize, round: bool, tx: &mut Tx) {
    refresh(c);
    let tall = tall(c);
    let Some(palette) = c.palette.as_mut().filter(|p| !p.rows.is_empty()) else {
        return;
    };
    let last = palette.rows.len() as isize - 1;
    let to = palette.at as isize + by;
    let to = if round {
        to.rem_euclid(last + 1)
    } else {
        to.clamp(0, last)
    };
    palette.at = to as usize;
    let (places, all) = places(&palette.rows);
    // With its heading, and the first and last with the room around them.
    let heading = if palette.rows[palette.at].0.is_some() {
        TITLE
    } else {
        0.0
    };
    let [top, bottom] = [
        places[palette.at] - heading - PAD,
        places[palette.at] + ROW + PAD,
    ];
    let to = if top < palette.scroll {
        top
    } else if bottom > palette.scroll + tall {
        bottom - tall
    } else {
        return;
    };
    let to = to.clamp(0.0, (all - tall).max(0.0));
    tx.scroll_to_with(LIST, 0.0, to, SORT.spring());
}

/// Finds the rows for what is typed now.
fn refresh(c: &mut Canvas) -> bool {
    let Some(palette) = &c.palette else {
        return false;
    };
    let typed = palette.edit.text.trim().to_owned();
    if palette.seen.as_ref() == Some(&typed) {
        return false;
    }
    let rows = if typed.is_empty() {
        let parts = entries::offer(c, &palette.recent).into_iter();
        parts
            .flat_map(|(title, rows)| {
                let rows = rows.into_iter().enumerate();
                rows.map(move |(i, entry)| ((i == 0).then_some(title), entry))
            })
            .collect()
    } else {
        let rows = entries::search(c, &typed, &palette.recent).into_iter();
        rows.map(|entry| (None, entry)).collect()
    };
    if let Some(palette) = &mut c.palette {
        (palette.rows, palette.at) = (rows, 0);
        palette.seen = Some(typed);
    }
    true
}

/// Runs each frame: follows what is typed.
pub fn step(c: &mut Canvas, tx: &mut Tx) -> bool {
    let changed = refresh(c);
    if changed && c.palette.as_ref().is_some_and(|p| p.scroll > 0.0) {
        tx.scroll_to_y(LIST, 0.0);
    }
    changed
}

fn run(c: &mut Canvas, at: usize, tx: &mut Tx) {
    let Some(palette) = &mut c.palette else {
        return;
    };
    palette.at = at;
    let Some((_, entry)) = palette.rows.get(at).filter(|(_, entry)| entry.works) else {
        return;
    };
    let (what, id) = (entry.what, entry.id.clone());
    // Pages belong to a board, and this list to the app.
    if !matches!(what, entries::What::Page(_)) {
        palette.recent.retain(|one| *one != id);
        palette.recent.insert(0, id);
        palette.recent.truncate(RECENT);
        let _ = c.presets.prefs_mut().set(STORE, &palette.recent);
    }
    if let Some(set) = what.switch() {
        // It stays, to show that it is on or off now.
        app_settings::put(c, set, f64::from(u8::from(!app_settings::on(set))));
        if let Some(palette) = &mut c.palette {
            palette.seen = None;
        }
        refresh(c);
        if let Some(palette) = &mut c.palette {
            palette.at = at.min(palette.rows.len().saturating_sub(1));
        }
        return;
    }
    let typing = c.editing.is_some() || c.sidebar.renaming() || c.layers.renaming();
    close(c, tx);
    if typing {
        // The words are done, so there is no field to go back to.
        c.finish_editing();
        crate::pages::pages_bar::settle(c);
        tx.blur();
    }
    c.overview = false;
    what.run(c, tx);
}

/// Where each row is in the list, and how tall that is.
fn places(rows: &[(Option<&'static str>, Entry)]) -> (Vec<f32>, f32) {
    let mut y = PAD;
    let places = rows.iter().map(|(title, _)| {
        if title.is_some() {
            y += TITLE;
        }
        y += ROW;
        y - ROW
    });
    let places = places.collect();
    (places, y + PAD)
}

/// The top of the window it is in, which leaves it in place while it grows and shrinks.
fn top(height: f32) -> f32 {
    (height * 0.16).max(BAND + 12.0).round()
}

/// How tall the list is in this window.
fn tall(c: &Canvas) -> f32 {
    let Some(palette) = &c.palette else {
        return 0.0;
    };
    let height = c.viewport().1;
    let room = (height - top(height) - HEAD - EDGE).max(ROW);
    let all = if palette.rows.is_empty() {
        NONE
    } else {
        places(&palette.rows).1
    };
    all.min(TALL).min(room)
}

pub fn view(c: &Canvas, (w, h): (f32, f32)) -> Vec<El> {
    let Some(palette) = &c.palette else {
        return Vec::new();
    };
    let t = c.theme();
    let width = WIDTH.min(w - 2.0 * EDGE).max(0.0);
    let tall = tall(c);
    let (places, all) = places(&palette.rows);
    let picked = palette.rows.get(palette.at);
    let field = row()
        .size(width, HEAD)
        .pl(20.0)
        .pr(16.0)
        .gap(13.0)
        .items_center()
        .child(line_icon(icons::SEARCH, 17.0, t.quiet))
        .child(
            text_input(&palette.edit, TextStyle::new(16.0, 440.0).tracking(-0.1))
                .single_line()
                .key(FIELD)
                .role("combobox")
                .label(tr!("palette.search_tools_commands_pages_and_settings"))
                .expanded(true)
                .active_descendant(picked.map_or("", |(_, entry)| &entry.id))
                .placeholder(tr!("palette.search_commands_pages_and_settings"), t.quiet)
                .color(t.ink)
                .grow(1.0)
                .on_edit_opt(|c: &mut Canvas| c.palette.as_mut().map(|palette| &mut palette.edit)),
        );
    let inner = width - 2.0 * PAD;
    let mark = picked.map(|_| {
        // One light that glides from row to row, as the one behind the open page does.
        el().key("palette-mark")
            .absolute(PAD, 0.0)
            .size(inner, ROW)
            .radius(11.0)
            .fill(t.selected.alpha(0.55))
            .border(1.0, t.rim_light.alpha(0.14))
            .offset(0.0, places[palette.at])
            .offset_motion(SORT)
            .pixel_snap_offset(false)
            .a11y_hidden()
    });
    let titles = palette
        .rows
        .iter()
        .zip(&places)
        .enumerate()
        .filter_map(|(i, ((title, _), y))| {
            let title = (*title)?;
            let words = text(title)
                .key(format!("palette-title-{i}"))
                .absolute(PAD + 13.0, y - 20.0)
                .font(TextStyle::new(11.5, 560.0))
                .color(t.quiet)
                .transition(Transition::opacity().paced(DROP, PRESS));
            Some(words)
        });
    let rows = palette.rows.iter().zip(&places).enumerate();
    let rows = rows.map(|(i, ((_, entry), y))| line(entry, i, i == palette.at, *y, inner, t));
    let none = palette.rows.is_empty().then(|| {
        row()
            .key("palette-none")
            .absolute(0.0, 0.0)
            .size(width, NONE)
            .center()
            .transition(Transition::opacity().paced(DROP, PRESS))
            .child(
                text(tr!("palette.nothing_here_goes_by_that_name"))
                    .role("status")
                    .live_region(LiveRegion::Polite)
                    .font(TextStyle::new(13.0, 460.0))
                    .color(t.quiet),
            )
    });
    let list = col()
        .key(LIST)
        .role("listbox")
        .label(tr!("palette.results"))
        .size(width, tall)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_edge_fade(18.0)
        .on_scroll_offset_state(|c: &mut Canvas, pos, tx: &mut Tx| {
            if let Some(palette) = &mut c.palette {
                palette.scroll = pos.offset[1];
            }
            tx.live_only();
        })
        .child(
            el().size(width, if palette.rows.is_empty() { NONE } else { all })
                .children(mark)
                .children(titles)
                .children(rows)
                .children(none),
        );
    let shade = el()
        .key("palette-shade")
        .absolute(0.0, 0.0)
        .size(w, h)
        .fill(t.shade.alpha(0.16))
        .transition(Transition::opacity().paced(HOVER.of(Set::Menus), LEAVE))
        .inert()
        .a11y_hidden();
    let surface = surfaces::rim(surfaces::floating(col(), 40.0, t), t)
        .key("palette")
        .role("dialog")
        .label(tr!("palette.command_palette"))
        .absolute(((w - width) / 2.0).round(), top(h))
        .w(width)
        .animated_height(HEAD + 1.0 + tall, SORT)
        .radius(19.0)
        .cursor(dress(Cursor::Default))
        .modal_tx(true, close)
        .transition(
            Transition::offset(0.0, -10.0)
                .combined(Transition::scale(0.975))
                .combined(Transition::opacity())
                .paced(DROP, CLOSE),
        )
        .child(
            el().absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .clip_rounded(19.0)
                .child(surfaces::glass(1.0, t))
                .child(
                    col()
                        .absolute(0.0, 0.0)
                        .w(width)
                        .child(field)
                        .child(el().size(width, 1.0).fill(hairline(t)))
                        .child(list),
                ),
        );
    vec![shade, surface]
}

fn line(entry: &Entry, i: usize, picked: bool, y: f32, width: f32, t: &Theme) -> El {
    let quiet = if entry.works { 1.0 } else { 0.42 };
    let plain = if entry.marks.is_empty() {
        t.ink
    } else {
        t.readout
    };
    let marks = entry.marks.iter().map(|(from, to)| Span {
        color: Some(t.ink.alpha(quiet)),
        ..Span::new(*from, *to).weight(680.0)
    });
    let end = match &entry.end {
        End::Keys(keys) if keys.is_empty() => None,
        End::Keys(keys) => Some(row().gap(3.0).children(keys.iter().map(|key| cap(key, t)))),
        End::Says(words) => Some(
            row().child(
                text(words.clone())
                    .font(TextStyle::new(12.0, 520.0).features("'tnum' 1"))
                    .color(t.icon),
            ),
        ),
    };
    row()
        .key(entry.id.clone())
        .role("option")
        .label(format!("{}, {}", entry.name, entry.kind))
        .a11y_selected(picked)
        .absolute(PAD, 0.0)
        .size(width, ROW)
        .pl(13.0)
        .pr(11.0)
        .gap(13.0)
        .items_center()
        .offset(0.0, y)
        .offset_motion(SORT)
        .pixel_snap_offset(false)
        .transition(Transition::opacity().paced(DROP, PRESS))
        .hit()
        .cursor(dress(Cursor::Pointer))
        .disabled(!entry.works)
        // The pointer has to move for it: rows also slide by under one that rests.
        .on_pointer_move_local(move |c: &mut Canvas, _, tx: &mut Tx| match &mut c.palette {
            Some(palette) if palette.at != i => palette.at = i,
            _ => tx.live_only(),
        })
        .on_press(move |c: &mut Canvas, tx: &mut Tx| run(c, i, tx))
        .child(line_icon(
            entry.icon,
            17.0,
            if picked { t.ink } else { t.icon }.alpha(quiet),
        ))
        .child(
            text(entry.name.clone())
                .font(TextStyle::new(14.0, 480.0))
                .color(plain.alpha(quiet))
                .spans(marks.collect::<Vec<_>>())
                .truncate()
                .grow(1.0)
                .shrink(),
        )
        .child(
            text(entry.kind.clone())
                .font(TextStyle::new(12.0, 450.0))
                .color(t.quiet.alpha(quiet)),
        )
        .children(end.map(|end| end.opacity(quiet)))
}

/// A key as it is on a keyboard.
fn cap(key: &str, t: &Theme) -> El {
    row()
        .h(20.0)
        .min_w(20.0)
        .px(6.0)
        .center()
        .radius(6.0)
        .fill(t.highlight.alpha(0.07))
        .border(1.0, hairline(t))
        .child(
            text(key.to_owned())
                .font(TextStyle::new(11.0, 540.0))
                .color(t.icon),
        )
}

#[cfg(test)]
mod tests;
