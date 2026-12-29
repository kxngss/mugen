//! The settings of an area under its title, or all that is looked for: categories that fold, and
//! in them one line for each setting with its control.

use super::area_face::Face;
use super::categories::{self, face};
use super::pointer_gallery::{self, Gallery};
use super::preview::{self, Clip};
use super::setting_list::{Cat, SIZES, Told, WORN, changed, reset};
use super::window::{
    BODY, Dialog, FLOW, Recording, Sizes, assign, close, find, flag, go, hover, point, scrolled,
    stop, tell, toggle_clip,
};
use super::{Kind, Set, Tab, color, features_page, on, put, toolbar_editor, why};
use crate::app::crash_log;
use crate::app::features::Feature;
use crate::audio::app_sounds::{self, When};
use crate::audio::speech::Which;
use crate::canvas::Canvas;
use crate::commands::key_bindings::{self, Command};
use crate::file::import::weight;
use crate::interface::dialog_backdrop;
use crate::interface::dialog_controls::*;
use crate::interface::dialog_parts::{NAME, PANEL, SMALL, name};
use crate::interface::motion::{COME, CREASE, FOLLOW, HOVER, LEAVE, LIGHT, SAY};
use crate::interface::panel_controls::{CHEVRON, CLOSE, RESET, label, pressable};
use crate::interface::pointers::dress;
use crate::interface::theme::area::Area;
use crate::toolbar::dock::change;
use crate::math::solver::symbolic;
use crate::tools::{convert_speech, math};
use rune::{
    Anim, Color, Cursor, El, LiveRegion, ScrollSpec, TextEdit, TextStyle, Transition, Tx, col, el,
    row, text,
};

const PLUS: &[&str] = &["M5 12h14M12 5v14"];
const PLAY: &[&str] = &["M7 4l13 8-13 8z"];
const STOP: &[&str] = &["M6 6h12v12H6z"];

/// Around a clip.
pub const CLIP: f32 = 12.0;

/// How the lines are laid out.
#[derive(Clone, Copy)]
struct Room {
    width: f32,
    stacked: bool,
    slim: bool,
}

/// What the window lists, by category.
pub fn listed(c: &Canvas, dialog: &Dialog) -> Vec<(Cat, Vec<Told>)> {
    let shown = dialog.face();
    let tabs = Tab::ALL.into_iter().filter(|tab| match shown {
        Face::Area(one) => one == *tab,
        _ => true,
    });
    let mut all: Vec<(Cat, Vec<Told>)> = Vec::new();
    for told in tabs.flat_map(Told::of) {
        let wanted = match shown {
            Face::Area(Tab::Features) if !dialog.sifted().is_empty() => {
                told.found(c, dialog.sifted())
            }
            Face::Area(_) => !matches!(told, Told::Part(_)),
            Face::Found => told.found(c, dialog.query()),
            Face::Changed => told.changed(c),
        };
        let off = match told {
            Told::Feature(feature) => !feature.is_on(),
            Told::Part(part) => !part.is_on(),
            _ => false,
        };
        let hidden = off && c.app_shell.only_on && shown == Face::Area(Tab::Features);
        if !wanted || hidden {
            continue;
        }
        match all.last_mut() {
            Some((cat, lines)) if *cat == told.cat() => lines.push(told),
            _ => all.push((told.cat(), vec![told])),
        }
    }
    all
}

pub fn section_key(cat: Cat) -> String {
    format!("sec-{}", categories::id(cat))
}

/// The room around the settings: left, right and under them.
fn edges(sizes: &Sizes) -> [f32; 3] {
    if sizes.slim {
        [10.0, 8.0, 24.0]
    } else {
        [22.0, 18.0, 40.0]
    }
}

/// The width of the settings.
fn across(sizes: &Sizes) -> f32 {
    let [left, right, _] = edges(sizes);
    (sizes.main - left - right).max(0.0)
}

/// The room for the board over the settings, on which the bars are put in their places by hand.
fn board_room(dialog: &Dialog, sizes: &Sizes) -> Option<[f32; 2]> {
    let width = across(sizes);
    let arranges = matches!(dialog.face(), Face::Area(Tab::Layout | Tab::Toolbar));
    arranges.then(|| [width, (width * 0.72).min(320.0)])
}

/// The room for the clip under a line `within` points wide.
fn clip_room(within: f32) -> [f32; 2] {
    screen((within - 2.0 * CLIP).max(0.0))
}

/// The room of a clip this wide.
pub fn screen(width: f32) -> [f32; 2] {
    [width, (width * 0.62).min(340.0)]
}

/// The room of the board that shows now. A clip and the one the bars are arranged on are never on
/// the same page.
pub fn stage_room(dialog: &Dialog, sizes: &Sizes) -> Option<[f32; 2]> {
    match dialog.clip() {
        Some(Clip::Set(_)) => Some(clip_room(across(sizes) - 8.0)),
        // The card has its own room at the sides.
        Some(Clip::Part(_)) => Some(features_page::clip_room(across(sizes))),
        None => board_room(dialog, sizes),
    }
}

pub fn view(c: &Canvas, dialog: &Dialog, a: &Area, sizes: &Sizes) -> El {
    let (width, head) = (sizes.main, sizes.head());
    let [left, right, foot] = edges(sizes);
    let room = Room {
        width: across(sizes),
        stacked: sizes.stacked,
        slim: sizes.slim,
    };
    let shown = dialog.face();
    let page = dialog.page();
    let all = if page.is_some() {
        Vec::new()
    } else {
        listed(c, dialog)
    };
    let cats: Vec<Cat> = all.iter().map(|(cat, _)| *cat).collect();
    let mut parts: Vec<El> = Vec::new();
    if let Some(room) = board_room(dialog, sizes) {
        parts.push(el().pb(22.0).child(preview::view(dialog, a, room)));
    }
    if matches!(shown, Face::Area(Tab::Shortcuts)) {
        let hint = tr!("settings.aside.press_keys_to_see_what_they_do");
        parts.push(el().px(8.0).pb(14.0).child(label(hint, 13.0, a.quiet).wrap()));
    }
    if matches!(shown, Face::Area(Tab::Features)) && page.is_none() {
        parts.push(features_page::search(dialog, room.width, a));
        parts.push(features_page::filter(c, dialog, room.width, a));
        if all.is_empty() {
            let none_on = c.app_shell.only_on && dialog.sifted().is_empty();
            parts.push(if none_on {
                label(tr!("features.nothing_is_on"), 13.5, a.quiet)
                    .key("app-none")
                    .role("status")
                    .px(8.0)
                    .wrap()
            } else {
                nothing(Face::Found, room.width, a)
            });
        }
    }
    for (i, (cat, lines)) in all.into_iter().enumerate() {
        parts.push(if cat == WORN && matches!(shown, Face::Area(_)) {
            let stage = preview::trial(dialog, a, [room.width - 16.0, 130.0], 90.0);
            col()
                .key(section_key(cat))
                .role("group")
                .label(crate::interface::i18n::label(cat.1))
                .w(room.width)
                .px(8.0)
                .pb(28.0)
                .child(pointer_gallery::view(c, dialog, room.width - 16.0, stage, a))
        } else {
            section(c, dialog, cat, &lines, i, room, a)
        });
    }
    if let Some(feature) = page {
        parts.extend(features_page::page(c, dialog, feature, room.width, a));
    }
    if parts.is_empty() {
        parts.push(nothing(shown, room.width, a));
    }
    let top = sizes.at[1] + head;
    let high = (sizes.height - head).max(0.0);
    let body = col()
        .key(BODY)
        .size(width, high)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_edge_fade(26.0)
        .scroll_margin(40.0)
        .on_scroll_offset_state(move |c: &mut Canvas, pos, tx: &mut Tx| {
            scrolled(c, pos, &cats, top, tx);
        })
        .child(
            col()
                .key(FLOW)
                .w(width)
                .pl(left)
                .pr(right)
                .pb(foot)
                .children(parts),
        );
    col()
        .size(width, sizes.height)
        .child(header(c, dialog, a, sizes))
        .child(body)
}

pub fn nothing(shown: Face, width: f32, a: &Area) -> El {
    let (what, hint) = match shown {
        Face::Changed => (tr!("settings.rows.everything_is_as_usual"), ""),
        _ => (
            tr!("settings.rows.nothing_is_called_that"),
            tr!("settings.rows.try_one_word_such_as_zoom"),
        ),
    };
    col()
        .key("app-none")
        .role("status")
        .w(width)
        .pt(70.0)
        .gap(4.0)
        .items_center()
        .child(text(what).font(TextStyle::new(17.0, 500.0)).color(a.ink))
        .child(label(hint, 13.5, a.quiet))
}

fn header(c: &Canvas, dialog: &Dialog, a: &Area, sizes: &Sizes) -> El {
    let (shown, low) = (dialog.face(), sizes.low);
    let [size, drawn] = if low { [NAME, 18.0] } else { [24.0, 22.0] };
    let asking = dialog.asking && shown == Face::Changed;
    let page = dialog.page();
    let words = page.map_or(crate::interface::i18n::label(shown.name()), Feature::name);
    let title = name(words, size, a)
        .shrink()
        .wrap()
        .key(format!("app-title-{}", page.map_or(shown.name(), Feature::key)))
        .transition(Transition::offset(0.0, 5.0).combined(Transition::opacity()))
        .transition_motion(SAY, Anim::INSTANT);
    let tint = page.map_or(a.icon, |one| features_page::hue(one.section(), a));
    let sign = icon(page.map_or(shown.icon(), Feature::icon), drawn, tint);
    let some = matches!(shown, Face::Area(tab) if changed(c, tab) > 0);
    let back = some.then(|| {
        button("app-reset-tab", tr!("settings.rows.reset"), a, |c, _| {
            let tab = c.app_settings.as_ref().map(|d| d.tab);
            if let Some(tab) = tab {
                reset(c, tab);
            }
            tell(c, |d| d.recording = None);
        })
        .help(tr!("settings.rows.everything_here_back_to_the_usual"))
    });
    let any = Tab::ALL.into_iter().any(|tab| changed(c, tab) > 0);
    let all = (shown == Face::Changed && any && !asking).then(|| {
        button(
            "app-reset-all",
            tr!("settings.rows.reset_all"),
            a,
            |c, tx| {
                tell(c, |d| d.asking = true);
                tx.focus_when_shown("app-reset-no", tx.focus_visible());
            },
        )
    });
    let words = row()
        .absolute(0.0, 0.0)
        .size(sizes.main, sizes.head())
        // Where the names of the categories begin.
        .pl(edges(sizes)[0] + 8.0)
        .pr(edges(sizes)[1] + 40.0)
        .gap(12.0)
        .items_center();
    let words = if asking {
        words.child(sure(a))
    } else {
        (words.children(page.map(|feature| features_page::back(feature, a).ml(-8.0).mr(-6.0))))
            .child(sign)
            .child(title)
            .children(back)
            .children(all)
    };
    let side = 36.0;
    let close = done(a).absolute(
        sizes.main - side - edges(sizes)[1],
        (sizes.head() - side) / 2.0,
    );
    el().size(sizes.main, sizes.head())
        .child(words)
        .child(close)
}

/// Closes the window.
fn done(a: &Area) -> El {
    icon_button(
        "app-settings-done",
        tr!("settings.rows.close_settings"),
        CLOSE,
        [36.0, 16.0],
        a,
        close,
    )
    .help_keys(["Esc"])
}

/// Whether to reset all, asked in place of the title.
fn sure(a: &Area) -> El {
    row()
        .gap(8.0)
        .items_center()
        .child(
            label(
                tr!("settings.rows.reset_every_setting_and_shortcut"),
                13.0,
                a.ink,
            )
            .role("status")
            .live_region(LiveRegion::Polite),
        )
        .child(button("app-reset-no", tr!("common.cancel"), a, |c, tx| {
            tell(c, |d| d.asking = false);
            tx.focus_when_shown("app-reset-all", tx.focus_visible());
        }))
        .child(button(
            "app-reset-yes",
            tr!("settings.rows.reset_all_2"),
            a,
            |c, tx| {
                for tab in Tab::ALL {
                    reset(c, tab);
                }
                tell(c, |d| {
                    d.asking = false;
                    d.recording = None;
                });
                tx.focus("app-changed", tx.focus_visible());
            },
        ))
}

/// A category: its head, and the lines under it unless it is folded.
fn section(
    c: &Canvas,
    dialog: &Dialog,
    cat: Cat,
    lines: &[Told],
    order: usize,
    room: Room,
    a: &Area,
) -> El {
    const HEAD: f32 = 38.0;
    let (tab, group) = cat;
    let name = crate::interface::i18n::label(group);
    let mixed = !matches!(dialog.face(), Face::Area(_));
    let id = categories::id(cat);
    let open = mixed || !dialog.sifted().is_empty() || !c.app_shell.turned(&id);
    let turn = id.clone();
    let tint = (tab == Tab::Features).then(|| features_page::hue(group, a));
    let head = pressable(format!("fold-{id}"), name, a, move |c, _| {
        if !mixed {
            c.app_shell.turn(&turn);
            c.app_shell.save(c.presets.prefs_mut());
            tell(c, Dialog::shut_clip);
        }
    })
    .expanded(open)
    .hover_group()
    .h(30.0)
    .pl(8.0)
    .pr(10.0)
    .gap(7.0)
    .radius(SMALL)
    .hover_fill(Color::TRANSPARENT)
    .press_fill(Color::TRANSPARENT)
    .child(icon(face(tab, group).0, 16.0, tint.unwrap_or(a.icon)).mr(3.0))
    .child(
        text(name)
            .font(TextStyle::new(15.0, 600.0).tracking(-0.1))
            .color(tint.unwrap_or(a.ink))
            .truncate(),
    )
    .children(mixed.then(|| label(crate::interface::i18n::label(tab.name()), 12.5, a.quiet)))
    .children((!mixed).then(|| {
        icon(CHEVRON, 14.0, a.quiet)
            .rotate(if open {
                0.0
            } else {
                -std::f32::consts::FRAC_PI_2
            })
            .rotate_motion(FOLLOW)
            .group_opacity(if open { 0.0 } else { 1.0 }, 1.0)
            .group_motion(HOVER, LEAVE)
    }));
    let switches: Option<Vec<bool>> = lines.iter().map(|told| told.switch(c)).collect();
    let all = switches.filter(|all| all.len() > 2).map(|all| {
        let every = all.iter().all(|on| *on);
        let own = lines.to_vec();
        let all = switch(
            format!("all-{id}"),
            tr!("settings.rows.all_of_name", name = name),
            every,
            0.0,
            a,
            move |c, _| {
                tell(c, |d| d.wave(cat));
                for told in &own {
                    if let Told::Set(set) = told
                        && on(*set) == every
                    {
                        put(c, *set, f64::from(u8::from(!every)));
                    }
                }
            },
        )
        .help(tr!("settings.rows.all_of_them"));
        idle(all, !lines[0].works())
    });
    let rows = lines
        .iter()
        .enumerate()
        .map(|(i, told)| line(c, dialog, *told, i, room, a));
    let lines = col()
        .w(room.width)
        .radius(PANEL)
        .fill(a.card())
        .padding(4.0)
        .children(rows);
    let fold = el()
        .key("fold")
        .w(room.width)
        .animated_height_auto(open, CREASE)
        .child(lines);
    let fold = if open {
        fold
    } else {
        fold.inert().a11y_hidden()
    };
    col()
        .key(section_key(cat))
        .role("group")
        .label(name)
        .w(room.width)
        .pb(26.0)
        .transition(Transition::offset(0.0, 18.0).combined(Transition::opacity()))
        .transition_motion(COME, Anim::INSTANT)
        .enter_delay(rises(order))
        .child(
            row()
                .size(room.width, HEAD)
                .mb(4.0)
                .pr(16.0)
                .items_center()
                .justify_between()
                .child(head)
                .children(all),
        )
        .child(fold)
}

/// What lies behind the line at hand. It follows the pointer and scrolling at once, back from a line
/// too, and glides everywhere else.
fn lit(jumps: bool, a: &Area) -> El {
    let (enter, glide) = if jumps {
        (Anim::INSTANT, Anim::INSTANT)
    } else {
        (HOVER.into(), LIGHT.into())
    };
    el().key("app-lit")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .radius(SMALL)
        .fill(a.control()[0])
        .transition(Transition::opacity())
        .transition_motion(enter, LEAVE)
        .matched("app-lit")
        .matched_motion(glide)
        .matched_in_place()
        .a11y_hidden()
}

fn line(c: &Canvas, dialog: &Dialog, told: Told, i: usize, room: Room, a: &Area) -> El {
    let within = room.width - 8.0;
    let here = dialog.lit() == Some(told) && told != Told::BarItems;
    let whole = col()
        .key(format!("row-{}", told.key()))
        .w(within)
        .radius(SMALL)
        .on_hover_change(move |c: &mut Canvas, over, tx: &mut Tx| hover(c, told, over, tx))
        .on_focus_within_change(move |c: &mut Canvas, focused, _: &mut Tx| {
            if focused {
                point(c, told);
            }
        })
        .children(here.then(|| lit(dialog.jumps, a)));
    match told {
        Told::Model(which) => whole.child(model(c, which, within, a)),
        Told::Engine => whole.child(engine(c, within, a)),
        Told::BarItems => whole.child(toolbar_editor::list(c, within, a)),
        Told::Feature(_) | Told::Part(_) => whole.child(features_page::line(c, told, within, a)),
        Told::Key(command) => shortcut(whole, dialog, command, within, a),
        Told::Leave => {
            let keys = chip(a).child(joined(&["Esc".into()], a));
            let line = beside(c, dialog, told, keys, room, a);
            whole.child(line)
        }
        _ => {
            let control = control(c, dialog, told, i, within, room, a);
            whole
                .child(beside(c, dialog, told, control, room, a))
                .children(clip(dialog, told, within, a))
        }
    }
}

/// The clip of a line that has one.
fn clipped(told: Told) -> Option<Clip> {
    match told {
        Told::Set(set) if preview::has_clip(set) => Some(Clip::Set(set)),
        _ => None,
    }
}

/// What a setting does, on a small board under its line while that is open.
fn clip(dialog: &Dialog, told: Told, within: f32, a: &Area) -> Option<El> {
    let open = dialog.clip() == Some(clipped(told)?);
    let board = open.then(|| {
        el().px(CLIP)
            .pt(2.0)
            .pb(CLIP)
            .child(preview::view(dialog, a, clip_room(within)))
    });
    Some(
        el().key("clip")
            .w(within)
            .animated_height_auto(open, CREASE)
            .children(board),
    )
}

/// Opens the clip of what `told` is, or closes it.
pub fn play(dialog: &Dialog, told: Told, clip: Clip, a: &Area) -> El {
    let open = dialog.clip() == Some(clip);
    let (word, sign) = if open {
        (tr!("settings.rows.stop"), STOP)
    } else {
        (tr!("settings.rows.play"), PLAY)
    };
    icon_button(
        format!("clip-{}", told.key()),
        format!("{word}: {}", told.name()),
        sign,
        [22.0, 13.0],
        a,
        move |c, tx| toggle_clip(c, clip, tx),
    )
    .help(word)
    .expanded(open)
}

/// A line's name and what is to be said of it, and its control beside them or, without the room,
/// below.
fn beside(c: &Canvas, dialog: &Dialog, told: Told, control: El, room: Room, a: &Area) -> El {
    let within = room.width - 8.0;
    let works = told.works();
    let new = told.changed(c);
    let plays = clipped(told).filter(|_| works);
    let name = row()
        .gap(7.0)
        .items_center()
        .children(new.then(|| el().size(5.0, 5.0).radius(2.5).fill(a.accent)))
        .child(
            text(told.name())
                .shrink()
                .wrap()
                .font(TextStyle::new(14.0, 500.0))
                .color(if works { a.ink } else { a.quiet })
                .a11y_hidden(),
        )
        .children(new.then(|| {
            let name = tr!("settings.rows.reset_name", name = told.name());
            let back = icon_button(
                format!("usual-{}", told.key()),
                name,
                RESET,
                [22.0, 13.0],
                a,
                move |c, _| told.reset(c),
            );
            match told.usual() {
                Some(usual) => back.help(tr!("settings.aside.usually_usual", usual = usual)),
                None => back,
            }
        }))
        .children(plays.map(|clip| play(dialog, told, clip, a)));
    let about = told.about();
    let about =
        (works && !about.is_empty()).then(|| label(about, 12.0, a.quiet).wrap());
    let reason = match told {
        Told::Set(set) => why(set),
        _ => None,
    };
    let reason = reason.map(|(words, blame)| {
        pressable(format!("why-{}", told.key()), words, a, move |c, tx| {
            find(c, Told::Set(blame), tx);
            tx.focus_when_shown(blame.entry().key, tx.focus_visible());
        })
        .radius(SMALL)
        .hover_group()
        .hover_fill(Color::TRANSPARENT)
        .press_fill(Color::TRANSPARENT)
        .child(
            label(words, 12.0, a.warning)
                .shrink()
                .wrap()
                .group_color(a.ink)
                .group_motion(HOVER, LEAVE),
        )
    });
    let words = col()
        .gap(1.0)
        .items_start()
        .child(name)
        .children(about)
        .children(reason);
    // The button is what the keyboard finds.
    let words = match plays {
        Some(clip) => words
            .hit()
            .cursor(dress(Cursor::Pointer))
            .on_press(move |c: &mut Canvas, tx: &mut Tx| toggle_clip(c, clip, tx)),
        None => words,
    };
    let below = room.stacked
        && (told == Told::BarSize
            || matches!(told, Told::Set(set)
                if matches!(set.entry().kind, Kind::Slide { .. } | Kind::Choice(_))));
    if below {
        return col()
            .w(within)
            .min_h(46.0)
            .pl(14.0)
            .pr(12.0)
            .py(6.0)
            .gap(2.0)
            .items_start()
            .child(words)
            .child(control);
    }
    row()
        .w(within)
        .min_h(46.0)
        .pl(14.0)
        .pr(12.0)
        .py(5.0)
        .gap(14.0)
        .items_center()
        .child(words.grow(1.0).shrink())
        .child(control)
}

/// The most room for a control beside a setting's name. The longest word of the name stays whole
/// next to the mark and the button that a changed setting has, and the one that plays its clip.
fn beside_name(told: Told, within: f32) -> f32 {
    let words = told.name().split_whitespace();
    let longest = words.map(|word| crate::interface::i18n::width(word, 14.0));
    let play = if clipped(told).is_some() { 29.0 } else { 0.0 };
    (within - 81.0 - play - longest.fold(0.0, f32::max)).max(120.0)
}

fn control(
    c: &Canvas,
    dialog: &Dialog,
    told: Told,
    i: usize,
    within: f32,
    room: Room,
    a: &Area,
) -> El {
    let opens = move |c: &mut Canvas, _: &mut Tx| tell(c, |d| d.menu = Some(told));
    let choices = |picked: &str| {
        let open = dialog.menu == Some(told);
        // Its words end where the other controls do.
        let most = if room.stacked {
            within - 26.0
        } else {
            beside_name(told, within)
        };
        let mark = (told == Told::Set(Set::Language)).then(|| flag(super::pick(Set::Language), a));
        choice(told.key(), told.name(), mark, picked, open, a, opens)
            .max_w(most)
            .mr(-6.0)
    };
    let set = match told {
        Told::Set(set) => set,
        Told::BarSize => return choices(crate::interface::i18n::label(SIZES[c.dock.size])),
        Told::BarLabels => {
            return switch(
                "bar-labels",
                tr!("tools.labels"),
                c.dock.labels,
                0.0,
                a,
                |c, _| {
                    change(c, |dock| dock.labels = !dock.labels);
                },
            );
        }
        Told::Sound(when) => return sound_file(told, when, a),
        Told::Sample => {
            let word = if c.speech.sampling() {
                tr!("settings.rows.stop")
            } else {
                tr!("settings.rows.play")
            };
            let play = button(told.key(), word, a, |c, _| convert_speech::sample(c));
            return play.label(tr!("settings.rows.word_a_sample_of_the_voice", word = word));
        }
        Told::Picture => {
            let pick = button(told.key(), tr!("settings.rows.choose"), a, |_, tx| {
                dialog_backdrop::pick(tx)
            });
            return pick.label(tr!("settings.rows.choose_the_background_image"));
        }
        Told::Version => {
            let word = if dialog.copied {
                tr!("settings.rows.copied")
            } else {
                tr!("edit.copy")
            };
            let copy = button(told.key(), word, a, |c, tx| {
                tx.copy(crash_log::details());
                tell(c, |d| d.copied = true);
            });
            return row()
                .gap(12.0)
                .items_center()
                .child(label(crash_log::VERSION, 13.5, a.readout))
                .child(copy.label(format!("{word}: {}", tr!("settings.told.version"))));
        }
        Told::Licenses => {
            let open = button(told.key(), tr!("file.open"), a, |c, tx| {
                if !crash_log::licenses(tx) {
                    c.say(tr!("settings.rows.the_licenses_could_not_be_opened"));
                }
            });
            return open.label(tr!("settings.rows.open_the_licenses"));
        }
        Told::Logs => {
            let open = button(told.key(), tr!("file.open"), a, |c, tx| {
                if !crash_log::show(tx) {
                    c.say(tr!("settings.rows.the_folder_could_not_be_opened"));
                }
            });
            return open.label(tr!("settings.rows.open_the_crash_log_folder"));
        }
        // Drawn as lines of their own.
        Told::Feature(_)
        | Told::Part(_)
        | Told::Model(_)
        | Told::Engine
        | Told::BarItems
        | Told::Key(_)
        | Told::Leave => return el(),
    };
    let entry = set.entry();
    let control = match entry.kind {
        Kind::Switch => {
            let wait = dialog.waits(told.cat(), i);
            switch(entry.key, told.name(), on(set), wait, a, move |c, tx| {
                put(c, set, f64::from(u8::from(!on(set))));
                if set == Set::Backdrop && on(set) && !dialog_backdrop::is_own() {
                    dialog_backdrop::pick(tx);
                }
            })
        }
        Kind::Choice(_) => choices(&entry.says()),
        Kind::Color => color::control(entry, dialog.menu == Some(told), a),
        Kind::Slide { .. } => {
            let width = match room {
                Room { stacked: true, .. } => within - 26.0,
                Room { slim: true, .. } => beside_name(told, within).min(164.0),
                _ => beside_name(told, within).min(194.0),
            };
            return slider(c, entry, width, a);
        }
        // Picked in the gallery, which this opens.
        Kind::Pointer(_) => {
            let words = format!("{}: {}", told.name(), entry.says());
            pressable(entry.key, words, a, move |c, tx| {
                go(c, Tab::Cursor);
                tell(c, |d| {
                    d.search = TextEdit::default();
                    d.gallery = Gallery::of(set);
                });
                tx.focus_when_shown(entry.key, tx.focus_visible());
            })
            .h(38.0)
            .px(8.0)
            .gap(8.0)
            .radius(PANEL)
            .child(pointer_gallery::pictured(entry, 28.0, a))
            .child(label(entry.says(), 13.5, a.readout))
        }
    };
    idle(control, !super::works(set))
}

/// The file of a sound: hear it, or pick another.
fn sound_file(told: Told, when: When, a: &Area) -> El {
    let (word, sign) = if app_sounds::is_playing(when) {
        (tr!("settings.rows.stop"), STOP)
    } else {
        (tr!("settings.rows.play"), PLAY)
    };
    let named = |word: &str| format!("{word}: {}", when.name());
    let key = |part: &str| format!("{}-{part}", told.key());
    let play = icon_button(
        key("play"),
        named(word),
        sign,
        [34.0, 16.0],
        a,
        move |_, _| {
            app_sounds::toggle(when);
        },
    );
    let pick = button(
        &key("pick"),
        tr!("settings.rows.choose"),
        a,
        move |_, tx| app_sounds::pick(when, tx),
    );
    row()
        .gap(4.0)
        .items_center()
        .child(idle(play, on(Set::Mute)))
        .child(pick.label(named(tr!("settings.rows.choose_2"))))
}

/// A model: what it is, and getting it, stopping that or deleting it.
fn model(c: &Canvas, which: Which, within: f32, a: &Area) -> El {
    let desk = &c.speech;
    let here = which.model().here();
    let named = |word: &str| format!("{word}: {}", which.name());
    let (word, press): (_, fn(&mut Canvas, Which)) = if desk.fetches(which) || desk.queued(which) {
        (tr!("common.cancel"), convert_speech::stop_fetching)
    } else if here {
        (tr!("common.delete"), convert_speech::delete)
    } else {
        (tr!("settings.rows.download"), convert_speech::fetch)
    };
    let act = button(which.key(), word, a, move |c, _| press(c, which)).label(named(word));
    let [languages, license] = which.facts();
    let size = weight(which.model().size());
    let failed = desk.failed.as_ref().filter(|(failed, _)| *failed == which);
    let missing = (desk.missing == Some(which) && !here).then(|| match which {
        Which::Voice => tr!("settings.rows.convert_to_audio_needs_this_model_download"),
        _ => tr!("settings.rows.convert_to_text_needs_a_model_download"),
    });
    let warning = |words: String| {
        label(words, 12.0, a.warning)
            .wrap()
            .role("status")
            .live_region(LiveRegion::Polite)
    };
    let state = if desk.fetches(which) {
        let wide = (within - 26.0 - 110.0).clamp(80.0, 320.0);
        Some(c.loader.progress(convert_speech::FETCH, wide, a).pt(4.0))
    } else if desk.queued(which) {
        Some(
            label(
                tr!("settings.rows.waits_for_the_other_download"),
                12.0,
                a.readout,
            )
            .role("status"),
        )
    } else if let Some((_, why)) = failed {
        Some(warning(why.clone()))
    } else {
        missing.map(|words| warning(words.into()))
    };
    let about = label(which.about(), 12.0, a.quiet).wrap();
    let words = col()
        .gap(2.0)
        .items_start()
        .grow(1.0)
        .shrink()
        .child(
            text(which.name())
                .font(TextStyle::new(14.0, 500.0))
                .color(a.ink),
        )
        .child(label(format!("{languages}, {size}, {license}"), 12.0, a.quiet).wrap())
        .child(about)
        .children(state);
    row()
        .w(within)
        .min_h(54.0)
        .pl(14.0)
        .pr(12.0)
        .py(8.0)
        .gap(14.0)
        .items_center()
        .child(words)
        .child(act)
}

/// The math engine: what it is, and getting it, stopping that or deleting it.
fn engine(c: &Canvas, within: f32, a: &Area) -> El {
    let told = Told::Engine;
    let fetches = math::fetching_engine(c);
    let (word, press): (_, fn(&mut Canvas)) = if fetches {
        (tr!("common.cancel"), math::stop_fetching_engine)
    } else if symbolic::here() {
        (tr!("common.delete"), math::forget_engine)
    } else {
        (tr!("settings.rows.download"), math::fetch_engine)
    };
    let act = button(told.key(), word, a, move |c, _| press(c))
        .label(format!("{word}: {}", told.name()));
    let size = weight(symbolic::ENGINE.size());
    let state = fetches.then(|| {
        let wide = (within - 26.0 - 110.0).clamp(80.0, 320.0);
        c.loader.progress(math::FETCH_ENGINE, wide, a).pt(4.0)
    });
    let words = col()
        .gap(2.0)
        .items_start()
        .grow(1.0)
        .shrink()
        .child(
            text(told.name())
                .font(TextStyle::new(14.0, 500.0))
                .color(a.ink),
        )
        .child(label(format!("SymPy 1.14, Python 3.13, {size}, BSD, PSF"), 12.0, a.quiet).wrap())
        .child(label(told.about(), 12.0, a.quiet).wrap())
        .children(state);
    row()
        .w(within)
        .min_h(54.0)
        .pl(14.0)
        .pr(12.0)
        .py(8.0)
        .gap(14.0)
        .items_center()
        .child(words)
        .child(act)
}

/// The box of a shortcut's keys.
fn chip(a: &Area) -> El {
    row()
        .h(28.0)
        .px(10.0)
        .items_center()
        .radius(SMALL)
        .fill(a.sunk(0.26))
}

/// A shortcut with its keys, each a button that takes new ones, and what is wrong with those.
fn shortcut(whole: El, dialog: &Dialog, command: Command, width: f32, a: &Area) -> El {
    let recording = dialog.recording.as_ref().filter(|r| r.command == command);
    let start = move |index| {
        move |c: &mut Canvas, _: &mut Tx| {
            tell(c, |d| {
                d.recording = Some(Recording {
                    command,
                    index,
                    refused: None,
                });
            });
        }
    };
    let name = command.name();
    let own = key_bindings::chords(command);
    let waits = |index| recording.is_some_and(|r| r.index == index);
    let [picked, _] = a.picked();
    let take = |key: String, what: String, index: Option<usize>, face: El| {
        let waiting = waits(index);
        let button = pressable(key, what, a, start(index))
            .h(28.0)
            .px(10.0)
            .radius(SMALL)
            .fill(if waiting { picked } else { a.sunk(0.26) })
            .hover_fill(if waiting { picked } else { a.sunk(0.42) })
            .press_fill(a.sunk(0.5));
        button.child(if waiting {
            label(tr!("settings.rows.press_keys"), 12.5, a.ink)
        } else {
            face
        })
    };
    let mut chips: Vec<El> = own
        .iter()
        .enumerate()
        .map(|(i, chord)| {
            let what = tr!(
                "settings.rows.change_chord_for_name",
                chord = chord,
                name = name
            );
            let key = format!("{}-{i}", command.key());
            take(key, what, Some(i), joined(&chord.caps(), a))
        })
        .collect();
    if own.is_empty() || waits(None) {
        let what = tr!("settings.rows.set_keys_for_name", name = name);
        let key = format!("{}-none", command.key());
        chips.push(take(
            key,
            what,
            None,
            label(tr!("settings.none"), 12.5, a.quiet),
        ));
    }
    let add = icon_button(
        format!("{}-add", command.key()),
        tr!("settings.rows.add_keys_for_name", name = name),
        PLUS,
        [26.0, 14.0],
        a,
        start(None),
    )
    .group_opacity(if recording.is_some() { 1.0 } else { 0.0 }, 1.0)
    .group_motion(HOVER, LEAVE);
    let new = key_bindings::altered(command);
    let back = new.then(|| {
        icon_button(
            format!("{}-reset", command.key()),
            tr!("settings.rows.reset_name", name = name),
            RESET,
            [22.0, 13.0],
            a,
            move |c, _| {
                key_bindings::reset(c, command);
                tell(c, |d| d.recording = None);
            },
        )
    });
    let controls = row()
        .gap(4.0)
        .items_center()
        .justify_end()
        .flex_wrap()
        .shrink()
        .child(add)
        .children(chips);
    let name = row()
        .gap(7.0)
        .items_center()
        .grow(1.0)
        .shrink()
        .children(new.then(|| el().size(5.0, 5.0).radius(2.5).fill(a.accent)))
        .child(
            text(name)
                .font(TextStyle::new(14.0, 500.0))
                .color(a.ink)
                .shrink()
                .wrap(),
        )
        .children(back);
    // Resetting one can bring back keys that another has taken since.
    let shared = own
        .iter()
        .find_map(|chord| key_bindings::clash(command, *chord).map(|other| (*chord, other)));
    let note = match (recording, shared) {
        (Some(recording), _) => Some(asked(recording, command, a)),
        (None, Some((chord, other))) => Some(
            label(
                tr!(
                    "settings.rows.chord_is_also_current_only_one_of",
                    chord = chord,
                    current = other.name()
                ),
                12.0,
                a.warning,
            )
            .wrap()
            .role("status"),
        ),
        (None, None) => None,
    };
    whole
        .hover_group()
        .child(
            row()
                .w(width)
                .min_h(46.0)
                .pl(14.0)
                .pr(10.0)
                .py(4.0)
                .gap(10.0)
                .items_center()
                .child(name)
                .child(controls),
        )
        .children(note.map(|note| el().w(width).px(14.0).pb(10.0).child(note)))
}

/// The line under a shortcut that waits for its keys.
fn asked(recording: &Recording, command: Command, a: &Area) -> El {
    let index = recording.index;
    let say = |words: String, color| {
        label(words, 12.0, color)
            .role("status")
            .live_region(LiveRegion::Polite)
    };
    let answer = |key: &str, words, press: Box<dyn Fn(&mut Canvas, &mut Tx)>| {
        button(key, words, a, press).h(26.0).px(10.0).radius(SMALL)
    };
    let line = row().gap(8.0).items_center().flex_wrap();
    let taken = recording
        .refused
        .map(|chord| (chord, key_bindings::clash(command, chord)));
    let line = match taken {
        Some((chord, Some(other))) if !chord.reserved() => line
            .child(say(
                tr!(
                    "settings.rows.chord_is_name",
                    chord = chord,
                    name = other.name()
                ),
                a.warning,
            ))
            .child(answer(
                "app-keys-take",
                tr!("settings.rows.use_it_here"),
                Box::new(move |c, tx| assign(c, command, index, chord, tx)),
            )),
        Some((chord, _)) => line.child(say(
            tr!("settings.rows.chord_cannot_be_changed", chord = chord),
            a.warning,
        )),
        None => line.child(say(tr!("settings.rows.esc_cancels").into(), a.quiet)),
    };
    line.children(index.map(|i| {
        answer(
            "app-keys-remove",
            tr!("tools.remove"),
            Box::new(move |c, tx| {
                let mut own = key_bindings::chords(command);
                if i < own.len() {
                    own.remove(i);
                }
                key_bindings::put(c, command, own);
                stop(c, command, tx);
            }),
        )
    }))
    .child(answer(
        "app-keys-cancel",
        tr!("common.cancel"),
        Box::new(move |c, tx| stop(c, command, tx)),
    ))
}
