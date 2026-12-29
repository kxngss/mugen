//! The Features area: one line for each feature with its switch, and behind each the page that tells
//! what its parts add to Mugen. All of that comes from `features`, which also does the hiding.

use super::preview::{self, Clip};
use super::area_face::Face;
use super::categories::SEARCH as LENS;
use super::rows::{CLIP, nothing, play, screen};
use super::setting_list::Told;
use super::window::{Dialog, hover, point, reveal, tell, toggle_clip, visit};
use crate::app::features::places::{Brought, Named, Place};
use crate::app::features::{self, Feature, Part};
use crate::canvas::Canvas;
use crate::interface::dialog_controls::{icon, icon_button, idle, joined, rises, switch};
use crate::interface::dialog_parts::{FIELD, PANEL, SMALL, framed};
use crate::interface::motion::{COME, CREASE, HOVER, LEAVE, SAY};
use crate::interface::panel_controls::{CHEVRON, label, pressable};
use crate::interface::pointers::dress;
use crate::interface::theme::area::Area;
use rune::{Anim, Color, Cursor, El, TextStyle, Transition, Tx, col, el, row, text, text_input};
use std::f32::consts::FRAC_PI_2;

/// The field that looks for a feature or a part.
pub const SIFT: &str = "type-features";
/// How many names a list shows before the rest folds away.
const SOME: usize = 8;
/// Room for the name of a place beside what is there.
const PLACE: f32 = 116.0;
/// Room for the name of a setting beside what it does.
const NAMED: f32 = 170.0;
/// The room at the sides of a card.
const SIDES: f32 = 30.0;

/// The room for the clip on a card `width` points wide.
pub fn clip_room(width: f32) -> [f32; 2] {
    screen((width - SIDES).max(0.0))
}

fn named(words: &str, a: &Area) -> El {
    text(words.to_owned())
        .font(TextStyle::new(14.0, 500.0))
        .color(a.ink)
        .shrink()
        .wrap()
        .a11y_hidden()
}

/// An arrow to the page behind a line.
fn onward(a: &Area) -> El {
    icon(CHEVRON, 14.0, a.quiet)
        .rotate(-FRAC_PI_2)
        .group_opacity(0.55, 1.0)
        .group_motion(HOVER, LEAVE)
}

fn main_switch(c: &Canvas, feature: Feature, a: &Area) -> El {
    let key = format!("switch-{}", feature.row());
    let flip = move |c: &mut Canvas, tx: &mut Tx| features::on_and_off::flip(c, feature, tx);
    let control = switch(key, feature.name(), feature.is_on(), 0.0, a, flip);
    idle(control, features::on_and_off::stuck(c, feature).is_some())
}

fn part_switch(c: &Canvas, part: Part, a: &Area) -> El {
    let on = part.is_on();
    let flip = move |c: &mut Canvas, tx: &mut Tx| features::on_and_off::set(c, part, !part.is_on(), tx);
    let control = switch(format!("switch-{}", part.row()), part.name(), on, 0.0, a, flip);
    idle(control, features::on_and_off::held(c, part).is_some())
}

/// A line of the list. Its switch works by itself, and the rest of it leads to the page.
pub fn line(c: &Canvas, told: Told, width: f32, a: &Area) -> El {
    let (sign, note, held, control) = match told {
        Told::Feature(feature) => {
            let (on, all) = (feature.count(), feature.parts().len());
            let some = (on > 0 && on < all)
                .then(|| tr!("features.count_of_total", count = on, total = all));
            let control = main_switch(c, feature, a);
            (feature.icon(), some, features::on_and_off::stuck(c, feature), control)
        }
        Told::Part(part) => {
            let of = tr!("features.in_name", name = part.feature().name());
            let control = part_switch(c, part, a);
            (part.feature().icon(), Some(of), features::on_and_off::held(c, part), control)
        }
        _ => return el(),
    };
    let on = match told {
        Told::Part(part) => part.is_on(),
        Told::Feature(feature) => feature.is_on(),
        _ => false,
    };
    let words = col()
        .grow(1.0)
        .shrink()
        .gap(1.0)
        .child(
            row()
                .gap(8.0)
                .items_center()
                .child(named(told.name(), a))
                .children(note.clone().map(|note| label(note, 12.5, a.quiet))),
        )
        .child(label(told.about(), 12.5, a.quiet).wrap())
        .children(held.map(|why| label(why, 12.0, a.warning).wrap()));
    let name = match note {
        Some(note) => format!("{}, {note}", told.name()),
        None => told.name().to_owned(),
    };
    pressable(format!("open-{}", told.key()), name, a, move |c, tx| match told {
        Told::Feature(feature) => visit(c, feature, tx),
        _ => reveal(c, told, tx),
    })
    .help_row(told.about())
    .hover_group()
    .hover_fill(Color::TRANSPARENT)
    .press_fill(a.control()[2])
    .w(width)
    .min_h(58.0)
    .pl(14.0)
    .pr(12.0)
    .py(9.0)
    .gap(12.0)
    .radius(SMALL)
    .child(icon(sign, 18.0, if on { a.ink } else { a.icon }))
    .child(words)
    .child(onward(a))
    .child(control)
}

/// Goes from the page of a feature to the list, where that feature is.
pub fn back(feature: Feature, a: &Area) -> El {
    icon_button(
        "app-feature-back",
        tr!("features.all_features"),
        CHEVRON,
        [34.0, 18.0],
        a,
        move |c, tx| leave(c, feature, tx),
    )
    .rotate(FRAC_PI_2)
    .help_keys(["Esc"])
}

pub fn leave(c: &mut Canvas, feature: Feature, tx: &mut Tx) {
    reveal(c, Told::Feature(feature), tx);
    tx.focus_when_shown(format!("open-{}", feature.row()), tx.focus_visible());
}

/// What a feature is for and its switch, and under them its parts.
pub fn page(c: &Canvas, dialog: &Dialog, feature: Feature, width: f32, a: &Area) -> Vec<El> {
    let (on, all) = (feature.count(), feature.parts().len());
    let state = match features::on_and_off::stuck(c, feature) {
        Some(why) => label(why, 12.5, a.warning),
        None => {
            let words = if on > 0 {
                tr!("features.count_of_total_parts_are_on", count = on, total = all)
            } else if feature.comes() < all {
                let count = feature.comes();
                tr!("features.turns_on_what_you_had", count = count, total = all)
            } else {
                tr!("features.turns_on_everything_below").to_owned()
            };
            label(words, 12.5, a.quiet)
        }
    };
    let about = col()
        .grow(1.0)
        .shrink()
        .gap(3.0)
        .child(label(feature.about(), 14.0, a.readout).wrap())
        .child(state.wrap().role("status"));
    let head = row()
        .key("feature-head")
        .w(width)
        .pl(8.0)
        .pr(16.0)
        .pb(20.0)
        .gap(18.0)
        .items_center()
        .child(about)
        .child(main_switch(c, feature, a));
    let sifted = feature.parts().iter().filter(|part| about_it(c, **part, dialog.sifted()));
    let parts: Vec<El> = (sifted.enumerate())
        .map(|(i, part)| card(c, dialog, *part, i, width, a))
        .collect();
    let none = parts.is_empty().then(|| nothing(Face::Found, width, a));
    let search = search(dialog, width, a);
    ([head, search].into_iter().chain(parts).chain(none)).collect()
}

/// Whether every word of `search` is about a part or about one of the settings it brings.
fn about_it(c: &Canvas, part: Part, search: &str) -> bool {
    search.is_empty() || part.found(search) || {
        let search = search.to_lowercase();
        let brings = features::places::brings(c, part);
        brings.iter().flat_map(|one| &one.names).any(|one| {
            let name = one.name.to_lowercase();
            search.split_whitespace().all(|word| name.contains(word))
        })
    }
}

/// Looks for something among the features, or among the parts of the open one.
pub fn search(dialog: &Dialog, width: f32, a: &Area) -> El {
    let words = tr!("common.search");
    let field = row().size(width, FIELD).px(12.0).gap(9.0).items_center();
    let field = framed(field, dialog.sift.focused, true, a)
        .child(icon(LENS, 15.0, a.quiet).a11y_hidden())
        .child(
            text_input(&dialog.sift, TextStyle::new(13.5, 500.0))
                .single_line()
                .key(SIFT)
                .label(words)
                .placeholder(words, a.quiet)
                .color(a.ink)
                .grow(1.0)
                .on_edit(|c: &mut Canvas| match &mut c.app_settings {
                    Some(dialog) => &mut dialog.sift,
                    None => c.app_shell.left(|d| &mut d.sift),
                }),
        );
    el().key("features-search").w(width).pb(16.0).child(field)
}

/// A part with its switch, a clip of it at work, and what it adds.
fn card(c: &Canvas, dialog: &Dialog, part: Part, order: usize, width: f32, a: &Area) -> El {
    let (told, on) = (Told::Part(part), part.is_on());
    let clip = Clip::Part(part);
    let open = dialog.clip() == Some(clip);
    let names = |parts: &[Part]| {
        let names: Vec<&str> = parts.iter().map(|part| part.name()).collect();
        names.join(" · ")
    };
    // What goes along with it, before anybody presses the switch.
    let along: Vec<Part> = if on {
        features::needed_by(part)
    } else {
        let missing = features::needs(part).iter().filter(|part| !part.is_on());
        missing.copied().collect()
    };
    let along = (!along.is_empty()).then(|| {
        if on {
            tr!("features.also_turns_off_names", names = names(&along))
        } else {
            tr!("features.also_turns_on_names", names = names(&along))
        }
    });
    let words = col()
        .grow(1.0)
        .shrink()
        .gap(2.0)
        .hit()
        .cursor(dress(Cursor::Pointer))
        .on_press(move |c: &mut Canvas, tx: &mut Tx| toggle_clip(c, clip, tx))
        .child(
            row()
                .gap(7.0)
                .items_center()
                .child(named(part.name(), a))
                .child(play(dialog, told, clip, a)),
        )
        .child(label(part.about(), 12.5, a.quiet).wrap())
        .children(along.map(|along| label(along, 12.5, a.readout).wrap()))
        .children(features::on_and_off::held(c, part).map(|why| label(why, 12.5, a.warning).wrap()));
    let head = row()
        .w_full()
        .gap(14.0)
        .items_center()
        .child(words)
        .child(part_switch(c, part, a));
    let inner = width - SIDES;
    let fold = |key: &'static str, held: Option<El>| {
        el().key(key).w(inner).animated_height_auto(open, CREASE).children(held)
    };
    let clip_view = open.then(|| {
        el().w(inner).pt(CLIP).child(preview::view(dialog, a, clip_room(width)))
    });
    // What the page scrolls to. With its settings a card can be higher than the window.
    let seen = col()
        .key(format!("seen-{}", part.row()))
        .w_full()
        .child(head)
        .child(fold("clip", clip_view));
    let settings = fold("settings", open.then(|| adds(c, dialog, part, inner, a)));
    col()
        .key(format!("row-{}", part.row()))
        .role("group")
        .label(part.name())
        .w(width)
        .mb(10.0)
        .pl(14.0)
        .pr(16.0)
        .py(12.0)
        .radius(PANEL)
        .fill(a.card())
        .on_hover_change(move |c: &mut Canvas, over, tx: &mut Tx| hover(c, told, over, tx))
        .on_focus_within_change(move |c: &mut Canvas, focused, _: &mut Tx| {
            if focused {
                point(c, told);
            }
        })
        .transition(Transition::offset(0.0, 14.0).combined(Transition::opacity()))
        .transition_motion(COME, Anim::INSTANT)
        .enter_delay(rises(order))
        .child(seen)
        .child(settings)
}

/// The settings that come with a part and what each does, and where in Mugen the rest of it is.
fn adds(c: &Canvas, dialog: &Dialog, part: Part, width: f32, a: &Area) -> El {
    let brings = features::places::brings(c, part);
    let settles = |one: &&Brought| matches!(one.place, Place::ToolSettings | Place::Settings);
    let settings = brings.iter().filter(settles).map(|one| {
        let title = if one.place == Place::ToolSettings {
            let tools: Vec<&str> = one.tools.iter().map(|tool| tool.name()).collect();
            tr!("features.you_can_find_these_in_the_tool_s", tools = tools.join(", "))
        } else {
            tr!("features.you_can_find_these_in_mugen_s_settings").to_owned()
        };
        let (names, more) = shown(dialog, part, one, a);
        let lines = names.iter().map(|one| setting(one, width, a));
        block(title, width, a).children(lines).children(more)
    });
    let mut rest = brings.iter().filter(|one| !settles(one)).peekable();
    let rest = rest.peek().is_some().then(|| {
        let title = tr!("features.where_to_find_it").to_owned();
        block(title, width, a).children(rest.map(|one| place(dialog, part, one, width, a)))
    });
    col()
        .key("adds")
        .w(width)
        .pt(14.0)
        .gap(16.0)
        .children(settings)
        .children(rest)
}

fn block(title: String, width: f32, a: &Area) -> El {
    let title = text(title)
        .font(TextStyle::new(12.5, 600.0))
        .color(a.readout)
        .wrap();
    col().w(width).gap(8.0).child(title)
}

/// The name of a setting in a box, and what it does beside or under it.
fn setting(one: &Named, width: f32, a: &Area) -> El {
    let beside = width >= 340.0;
    let room = if beside { NAMED } else { width };
    let name = el()
        .max_w(room)
        .px(8.0)
        .py(3.0)
        .radius(SMALL)
        .fill(a.control()[0])
        .child(label(one.name.clone(), 12.5, a.ink).shrink().wrap());
    let about = label(one.about.clone(), 12.5, a.quiet).wrap();
    if beside {
        row()
            .w(width)
            .gap(12.0)
            .items_start()
            .child(row().w(NAMED).child(name))
            .child(about.w(width - NAMED - 12.0).pt(3.0))
    } else {
        let about = about.w(width).pl(8.0);
        col().w(width).gap(2.0).items_start().child(name).child(about)
    }
}

/// The names of a list that show, and the button for the rest.
fn shown<'a>(
    dialog: &Dialog,
    part: Part,
    one: &'a Brought,
    a: &Area,
) -> (&'a [Named], Option<El>) {
    let place = one.place;
    if one.names.len() <= SOME + 2 || dialog.unfolded.contains(&(part, place)) {
        return (&one.names, None);
    }
    let words = tr!("features.and_count_more", count = one.names.len() - SOME);
    let key = format!("more-{}-{}", part.key(), place as usize);
    let more = pressable(key, words.clone(), a, move |c, _| {
        tell(c, |d| d.unfolded.push((part, place)));
    })
    .h(24.0)
    .px(8.0)
    .ml(-8.0)
    .radius(SMALL)
    .child(label(words, 12.5, a.ink));
    (&one.names[..SOME], Some(row().child(more)))
}

/// What a part brings to one place: the name of that, and beside it or above it what is there.
fn place(dialog: &Dialog, part: Part, one: &Brought, width: f32, a: &Area) -> El {
    let beside = width >= 340.0;
    let room = if beside { width - PLACE - 12.0 } else { width };
    let (names, more) = shown(dialog, part, one, a);
    let mut all = col().w(room).gap(4.0);
    if one.place == Place::Keys {
        all = all.children(names.iter().map(|one| {
            row()
                .w(room)
                .gap(10.0)
                .justify_between()
                .child(label(one.name.clone(), 12.5, a.readout).shrink().wrap())
                .child(joined(&one.keys, a))
        }));
    } else {
        let names: Vec<&str> = names.iter().map(|one| one.name.as_str()).collect();
        all = all.child(label(names.join(" · "), 12.5, a.readout).w(room).wrap());
    }
    all = all.children(more);
    let name = label(one.place.name(), 12.5, a.quiet).wrap();
    if beside {
        row()
            .w(width)
            .gap(12.0)
            .items_start()
            .child(name.w(PLACE))
            .child(all)
    } else {
        col().w(width).gap(2.0).child(name.w(width)).child(all)
    }
    .transition(Transition::opacity())
    .transition_motion(SAY, Anim::INSTANT)
}
