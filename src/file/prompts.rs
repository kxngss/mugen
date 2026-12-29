//! The warnings, and what shows while another board is on its way.

use super::{
    Asking, Why, cancel, give_up, name, open, recovery, save, save_elsewhere, start_anew, unsaved,
};
use crate::app_settings::Set;
use crate::canvas::Canvas;
use crate::file::import::ago;
use crate::interface::loading_indicator::Wait;
use crate::interface::motion::{self, HOVER, LEAVE, PRESS, Paced, RELEASE, RISE};
use crate::interface::panel_controls::pressable;
use crate::interface::pointers::dress;
use crate::interface::surfaces;
use crate::interface::theme::Theme;
use crate::pages::overview;
use crate::together;
use rune::{
    Align, Cursor, El, LiveRegion, ScrollSpec, Shadow, TextStyle, Transition, Tx, col, el, row,
    text,
};
use std::f32::consts::PI;

/// The cogwheel, which the menu and the settings come out of.
pub const BUTTON: &str = "bar-menu";
const WARNING: &str = "file-warning";
/// Stops another board from coming.
pub const GIVE_UP: &str = "opening-cancel";
const WORDS: &str = "file-warning-words";
const WIDTH: f32 = 372.0;
const PAD: f32 = 20.0;
/// How tall the pages in the warning are, and how much of that stands over its edge.
const SHEET: f32 = 176.0;
const RISE_BY: f32 = 146.0;
/// A window lower than this has no room for them.
const TALL: f32 = 450.0;

/// Gives the keyboard back to the button. A pointer has no use for that, and it would keep the bar
/// from hiding.
pub fn back_to_button(tx: &mut Tx) {
    if tx.focus_visible() {
        tx.focus(BUTTON, true);
    } else {
        tx.blur();
    }
}

/// The key of the answer to `asking` that loses nothing.
pub(super) fn safe(asking: &Asking) -> &'static str {
    match asking {
        Asking::Close => "file-save-close",
        Asking::New => "file-save-new",
        Asking::Join => "file-save-join",
        Asking::Recover => "file-recover",
        _ => "file-cancel",
    }
}

/// The warning over everything but the title bar.
pub fn warning(c: &Canvas, (w, h): (f32, f32)) -> Option<El> {
    let asking = c.file.asking.as_ref()?;
    let t = c.theme();
    let file = c.file.path.as_deref().map(name);
    let back = |words| answer("file-cancel", words, t, cancel);
    let (title, words, buttons) = match asking {
        Asking::Load(path) => {
            let mut words = tr!(
                "file.view.name_replaces_all_pages_that_are_open",
                name = name(path)
            );
            if unsaved(c) {
                words += tr!("file.view.they_have_changes_that_are_not_saved");
            }
            let path = path.clone();
            let go = answer("file-replace", tr!("file.view.replace"), t, move |c, tx| {
                c.file.asking = None;
                back_to_button(tx);
                open(c, path.clone(), tx);
            });
            (
                tr!("file.view.replace_this_board"),
                words,
                vec![go, back(tr!("common.cancel"))],
            )
        }
        Asking::Close => {
            let words = match file {
                Some(file) => {
                    tr!("file.view.file_has_changes_that_are_not_saved", file = file)
                }
                None => tr!("file.view.this_board_is_not_saved_in_a").into(),
            };
            let drop = answer("file-drop", tr!("file.view.don_t_save"), t, give_up);
            let keep = answer("file-save-close", tr!("file.save"), t, |c, tx| {
                c.file.asking = None;
                save(c, Why::Closing, tx);
            });
            (
                tr!("file.view.save_your_changes"),
                words,
                vec![keep, drop, back(tr!("common.cancel"))],
            )
        }
        Asking::New => {
            let words = match file {
                Some(file) => tr!(
                    "file.view.file_has_changes_that_are_not_saved_2",
                    file = file
                ),
                None => tr!("file.view.this_board_is_not_saved_in_a_2").into(),
            };
            let keep = answer("file-save-new", tr!("file.save"), t, |c, tx| {
                c.file.asking = None;
                save(c, Why::New, tx);
            });
            let drop = answer("file-drop-new", tr!("file.view.don_t_save"), t, |c, tx| {
                start_anew(c);
                back_to_button(tx);
            });
            (
                tr!("file.view.save_your_changes"),
                words,
                vec![keep, drop, back(tr!("common.cancel"))],
            )
        }
        Asking::Join => {
            let words = match file {
                Some(file) => tr!(
                    "file.view.file_has_changes_that_are_not_saved_3",
                    file = file
                ),
                None => tr!("file.view.this_board_is_not_saved_in_a_3").into(),
            };
            let keep = answer("file-save-join", tr!("file.save"), t, |c, tx| {
                c.file.asking = None;
                save(c, Why::Join, tx);
            });
            let drop = answer("file-drop-join", tr!("file.view.don_t_save"), t, |c, tx| {
                c.file.asking = None;
                together::connect(c, tx);
            });
            (
                tr!("file.view.save_your_changes"),
                words,
                vec![keep, drop, back(tr!("common.cancel"))],
            )
        }
        Asking::Parted(title, words) => (*title, words.clone(), vec![back(tr!("common.ok"))]),
        Asking::Recover => {
            let lost = c.file.recovery.lost().first()?;
            let what = lost
                .name()
                .map_or(tr!("file.view.a_board_without_a_file").into(), |name| {
                    format!("“{name}”")
                });
            let when = match &*ago(lost.then()) {
                "" => String::new(),
                now if now == tr!("time.now") => tr!("file.view.copied_just_now").into(),
                when => tr!("file.view.copied_when", when = when),
            };
            let mut words = tr!(
                "file.view.mugen_has_changes_to_what_that_were",
                what = what,
                when = when
            );
            if unsaved(c) {
                words += tr!("file.view.it_replaces_the_board_that_is_open");
            } else if c.has_content() {
                words += tr!("file.view.it_replaces_the_board_that_is_open_2");
            }
            let take = answer("file-recover", tr!("file.menu.recover"), t, recovery::take);
            let drop = answer(
                "file-forget",
                tr!("file.view.delete_it"),
                t,
                recovery::delete,
            );
            (
                tr!("file.view.recover_your_board"),
                words,
                vec![take, drop, back(tr!("file.view.not_now"))],
            )
        }
        Asking::NotSaved(why_not, why) => {
            let why = *why;
            let other = answer(
                "file-elsewhere",
                tr!("file.view.save_elsewhere"),
                t,
                move |c, tx| {
                    c.file.asking = None;
                    save_elsewhere(c, why, tx);
                },
            );
            (
                tr!("file.view.the_board_was_not_saved"),
                tr!(
                    "file.view.why_not_everything_is_still_here_but",
                    why_not = why_not
                ),
                vec![back(tr!("common.ok")), other],
            )
        }
        Asking::Changed(file, lines) => (
            tr!("file.view.imported_with_changes"),
            tr!(
                "file.view.in_file_changes",
                file = file,
                changes = lines.join("\n")
            ),
            vec![back(tr!("common.ok"))],
        ),
        Asking::Exported(what, lines) => (
            tr!("file.view.exported_with_changes"),
            tr!(
                "file.view.in_what_changes",
                what = what,
                changes = lines.join("\n")
            ),
            vec![back(tr!("common.ok"))],
        ),
        Asking::NotExported(why_not) => (
            tr!("file.view.nothing_was_exported"),
            tr!("file.view.why_not_your_board_is_as_it", why_not = why_not),
            vec![back(tr!("common.ok"))],
        ),
        Asking::NotLoaded(why_not) => (
            tr!("file.view.the_file_was_not_imported"),
            tr!("file.view.why_not_your_board_is_as_it", why_not = why_not),
            vec![back(tr!("common.ok"))],
        ),
    };
    let shown = h >= TALL;
    let width = WIDTH.min(w - 16.0).max(0.0);
    let inner = (width - 2.0 * PAD).max(0.0);
    // The first answer is the one to take. The others share the row under it.
    let mut buttons = buttons.into_iter();
    let label = |words, color| text(words).font(TextStyle::new(14.0, 560.0)).color(color);
    let first = buttons.next().map(|(button, words)| {
        button
            .child(label(words, t.ink_dark))
            .size(inner, 44.0)
            .fill(t.readout)
            .hover_fill(t.ink)
            .press_fill(t.icon)
    });
    let each = (inner - 8.0 * (buttons.len().max(1) - 1) as f32) / buttons.len().max(1) as f32;
    let stack = buttons
        .as_slice()
        .iter()
        .any(|(_, words)| crate::interface::i18n::width(words, 14.0) + 24.0 > each);
    let others = (buttons.len() > 0).then(|| {
        let quiet = |(button, words): (El, _)| {
            button
                .child(label(words, t.readout))
                .size(if stack { inner } else { each }, 40.0)
                .fill(t.highlight.alpha(0.055))
        };
        (if stack { col() } else { row() })
            .gap(8.0)
            .children(buttons.map(quiet))
    });
    let body = col()
        .w(width)
        .padding(PAD)
        .items_center()
        .child(
            text(title)
                .font(TextStyle::new(20.0, 600.0).tracking(-0.3))
                .color(t.ink)
                .mt(6.0)
                .max_w(inner)
                .align(Align::Center)
                .wrap()
                .role("heading"),
        )
        .child(
            // A long account of what changed scrolls.
            col()
                .w(inner)
                .mt(8.0)
                .max_h(
                    (h - if shown { RISE_BY } else { 0.0 } - if stack { 238.0 } else { 190.0 })
                        .max(60.0),
                )
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .items_center()
                .child(
                    text(words)
                        .key(WORDS)
                        .w((inner - 16.0).max(0.0))
                        .font(TextStyle::new(13.5, 450.0))
                        .color(t.quiet)
                        .align(Align::Center)
                        .wrap(),
                ),
        )
        .child(col().mt(22.0).gap(8.0).children(first).children(others));
    let surface = surfaces::rim(surfaces::floating(el(), 40.0, t), t)
        // It stands before the pages and darkens them.
        .box_shadow(Shadow {
            x: 0.0,
            y: -5.0,
            blur: 18.0,
            spread: 0.0,
            color: t.shade.alpha(0.5),
            inset: false,
        })
        .key(WARNING)
        .role("alertdialog")
        .label(title)
        .described_by(WORDS)
        .w(width)
        .radius(26.0)
        .linear_gradient(PI, [(0.0, t.raised), (1.0, t.surface)])
        .hit()
        .cursor(dress(Cursor::Default))
        .modal_trap()
        .child(body);
    Some(
        col()
            .key("file-warning-room")
            .absolute(0.0, 0.0)
            .size(w, h)
            .items_center()
            .justify_center()
            .transition(Transition::opacity().paced(HOVER.of(Set::Menus), LEAVE))
            .child(
                el().absolute(0.0, 0.0)
                    .size(w, h)
                    .fill(t.shade.alpha(0.62))
                    .a11y_hidden(),
            )
            .child(
                col()
                    .w(width)
                    .pt(if shown { RISE_BY } else { 0.0 })
                    .children(shown.then(|| sheets(c, width)).into_iter().flatten())
                    .child(surface),
            ),
    )
}

/// Another board on its way: nothing can be done to this one, and once that takes long, it says so.
pub fn opening(c: &Canvas, (w, h): (f32, f32)) -> Option<El> {
    let opening = c.file.opening.as_ref()?;
    let t = c.theme();
    let wait = c.loader.wait(&opening.what());
    let title = match &opening.lost {
        Some(lost) => tr!(
            "file.view.recovering_name",
            name = lost.name().unwrap_or(tr!("settings.board").into())
        ),
        None => tr!("file.view.opening_name", name = name(&opening.path)),
    };
    let come = || Transition::opacity().paced(HOVER.of(Set::Menus), LEAVE);
    let shade = el()
        .key("opening-shade")
        .absolute(0.0, 0.0)
        .size(w, h)
        .fill(t.shade.alpha(0.72))
        .transition(come())
        .a11y_hidden();
    let words = match wait {
        Wait::Long => tr!("file.view.a_large_board_takes_a_moment"),
        _ => tr!("file.view.the_board_you_had_stays_until_this"),
    };
    let width = (w - 32.0).clamp(0.0, 420.0);
    let give_up = pressable(GIVE_UP, tr!("common.cancel"), t, cancel)
        .press_on_return()
        .focus_ring(2.0, 2.0, t.focus)
        .h(38.0)
        .px(20.0)
        .mt(22.0)
        .radius(13.0)
        .center()
        .fill(t.highlight.alpha(0.09))
        .press_scale(0.98)
        .press_motion(PRESS, RELEASE)
        .child(
            text(tr!("common.cancel"))
                .font(TextStyle::new(13.5, 560.0))
                .color(t.ink),
        );
    let middle = col()
        .key("opening-words")
        .w(width)
        .items_center()
        .transition(come())
        .child(c.loader.mark(112.0))
        .child(
            text(title.clone())
                .font(TextStyle::new(20.0, 600.0).tracking(-0.3))
                .color(t.ink)
                .mt(14.0)
                .max_w(width)
                .align(Align::Center)
                .wrap()
                .role("status")
                .live_region(LiveRegion::Polite),
        )
        .child(
            text(words)
                .font(TextStyle::new(13.5, 450.0))
                .color(t.quiet)
                .align(Align::Center)
                .mt(6.0)
                .wrap(),
        )
        .child(
            c.loader
                .progress(&opening.what(), width.min(280.0), t)
                .mt(20.0),
        )
        .child(give_up);
    let late = wait > Wait::Short;
    Some(
        col()
            .key("opening")
            .role("dialog")
            .label(title)
            .absolute(0.0, 0.0)
            .size(w, h)
            .items_center()
            .justify_center()
            .hit()
            .cursor(dress(Cursor::Default))
            .modal_trap()
            .children(late.then_some(shade))
            .children(late.then_some(middle)),
    )
}

/// An answer to the warning, still without its words. Return gives it too.
fn answer(
    key: &'static str,
    words: &'static str,
    t: &Theme,
    press: impl Fn(&mut Canvas, &mut Tx) + 'static,
) -> (El, &'static str) {
    let button = pressable(key, words, t, press)
        .press_on_return()
        .focus_ring(2.0, 2.0, t.focus)
        .radius(13.0)
        .center()
        .press_scale(0.98)
        .press_motion(PRESS, RELEASE);
    (button, words)
}

/// The open page, and up to two more behind it, as sheets that stand in the warning like the tools in
/// the bar: what the answer is about.
fn sheets(c: &Canvas, width: f32) -> Vec<El> {
    let t = c.theme();
    let active = c.active_page_id();
    let pages = c.pages();
    let open = pages.iter().filter(|p| p.id == active);
    let others = pages.iter().filter(|p| p.id != active).take(2);
    // How far each is turned, in degrees, and moved.
    let places = [(-2.0_f32, 0.0, 0.0), (6.0, 30.0, 8.0), (-9.0, -32.0, 12.0)];
    let (vw, vh) = c.viewport();
    let all = open.chain(others).zip(places).enumerate();
    let mut all: Vec<El> = all
        .map(|(i, (page, (turn, x, y)))| {
            // A finite page has its own shape, and the board that of the window.
            let aspect = page.paper.sheet().map_or(vw / vh.max(1.0), |[l, t, r, b]| {
                ((r - l) / (b - t).max(1.0)) as f32
            });
            let w = (SHEET * aspect.clamp(0.7, 1.45)).min(width - 96.0);
            let picture = overview::kept(c, page, "warning", [w, SHEET], 0.0);
            let sheet = surfaces::floating(el(), 14.0, t)
                .size(w, SHEET)
                .radius(8.0)
                .child(picture)
                .child(
                    el().absolute(0.0, 0.0)
                        .size(w, SHEET)
                        .radius(8.0)
                        .border(1.0, t.highlight.alpha(0.16)),
                )
                .rotate(turn.to_radians());
            el().key(format!("warning-sheet-{}", page.id))
                .absolute((width - w) / 2.0 + x, y)
                .size(w, SHEET)
                .transition(Transition::offset(0.0, RISE_BY).paced(RISE.of(Set::Menus), LEAVE))
                .enter_delay(motion::delay(Set::Menus, 0.05 + 0.05 * i as f32))
                .a11y_hidden()
                .child(sheet)
        })
        .collect();
    // The open one is in front.
    all.reverse();
    all
}
