//! Links on words and objects: giving, changing, opening and removing them. A plain click never
//! opens one while something can be selected, so links do not get in the way: Ctrl and a click do,
//! and so do the Hand, the badge on a linked object and the bar under what is selected.

use super::text::{self as writing, Editing};
use super::{Tool, word_format_bar};
use crate::app::features;
use crate::canvas::Canvas;
use crate::interface::icons::line_icon;
use crate::interface::menu_parts::{menu_item, menu_surface};
use crate::interface::motion::{Paced, SETTLE, SETTLED};
use crate::interface::panel_controls::{PENCIL, hairline, pressable, well};
use crate::interface::surfaces::card;
use crate::interface::theme::Theme;
use crate::interface::{icons, layout};
use crate::object::frame::{View, close, join};
use crate::object::link::{INK, Link, MOST};
use crate::object::{Body, Object};
use crate::pages::pages_bar;
use crate::together;
use rune::{
    Align, Color, El, Key, KeyEvent, ScrollSpec, Side, TextEdit, TextStyle, Transition, Tx, col,
    el, row, text, text_input,
};
use std::sync::Arc;

/// Named so that the keys typed in it stay its own.
const FIELD: &str = "type-link";
const WIDTH: f32 = 292.0;
/// The bar under something linked.
const BAR: [f32; 2] = [264.0, 38.0];
const GAP: f32 = 12.0;
/// How large a linked object is on screen before it gets a badge, and the badge.
const SEEN: f64 = 24.0;
const BADGE: f32 = 22.0;

/// The box a link is typed or picked in, while open.
pub struct Linking {
    edit: TextEdit,
    /// What was typed is no address that opens.
    wrong: bool,
    /// The objects that get it. None stands for the selected words.
    objects: Vec<u64>,
    /// Whether the keyboard has yet to come to it.
    fresh: bool,
}

/// Where the selection leads, and whether that is only some of its words.
fn current(c: &Canvas) -> Option<(Link, bool)> {
    if let Some(Editing { id, edit, cell: None }) = &c.editing {
        let object = c.objects().iter().find(|o| o.id == *id)?;
        return stretch(object, edit.anchor, edit.focus).map(|(.., link)| (link, true));
    }
    if c.tool() != Tool::Select || !c.work.is_none() {
        return None;
    }
    let [one] = &c.selected()[..] else {
        return None;
    };
    let words = || stretch(one, 0, usize::MAX).map(|(.., link)| (link, true));
    one.link.clone().map(|link| (link, false)).or_else(words)
}

/// The first link that touches these bytes of the words, with all the bytes it is on.
fn stretch(object: &Object, a: usize, b: usize) -> Option<(usize, usize, Link)> {
    let (from, to) = (a.min(b), a.max(b));
    let mut found: Option<(usize, usize, Link)> = None;
    for (start, end, style) in object.parts()?.within(0, usize::MAX) {
        match (&mut found, style.link) {
            (Some((_, last, link)), Some(next)) if *last == start && *link == next => *last = end,
            (Some((_, last, _)), _) if *last >= from => break,
            (_, Some(link)) if start <= to => found = Some((start, end, link)),
            _ => {}
        }
    }
    found.filter(|(start, end, _)| *start <= to && *end >= from)
}

pub fn works(c: &Canvas) -> bool {
    match &c.editing {
        Some(Editing { cell, .. }) => cell.is_none(),
        None => c.selected().iter().any(|o| !o.locked),
    }
}

pub fn opens(c: &Canvas) -> bool {
    current(c).is_some()
}

/// Opens the box for the selected words, or for the selected objects.
pub fn open(c: &mut Canvas) {
    if !works(c) || together::barred(c) {
        return;
    }
    let mut objects = Vec::new();
    let mut now = None;
    if c.editing.is_some() {
        writing::poll(c);
        now = current(c).map(|(link, _)| link);
        // A caret in a link stands for all of its words.
        let id = c.editing.as_ref().map(|editing| editing.id);
        let object = c.objects().iter().find(|o| Some(o.id) == id).cloned();
        if word_format_bar::chosen(c).is_none()
            && let (Some(object), Some(editing)) = (&object, &mut c.editing)
        {
            match stretch(object, editing.edit.focus, editing.edit.focus) {
                Some((from, to, _)) => (editing.edit.anchor, editing.edit.focus) = (from, to),
                // Nothing is selected, so it is about the whole text.
                None => {
                    now.clone_from(&object.link);
                    objects = vec![object.id];
                }
            }
        }
    } else {
        for object in c.selected().iter().filter(|o| !o.locked) {
            now = now.or_else(|| object.link.clone());
            objects.push(object.id);
        }
    }
    let address = match &now {
        Some(Link::Web(address)) => address.strip_prefix("mailto:").unwrap_or(address),
        _ => "",
    };
    let mut edit = TextEdit::new(address);
    (edit.anchor, edit.focus) = (0, edit.text.len());
    c.linking = Some(Linking {
        edit,
        wrong: false,
        objects,
        fresh: true,
    });
}

/// Hands the keyboard to a box that has just opened.
pub fn poll(c: &mut Canvas, tx: &mut Tx) -> bool {
    match &mut c.linking {
        Some(linking) if linking.fresh => {
            linking.fresh = false;
            if features::places::has("link-address") {
                tx.focus_when_shown(FIELD, true);
            } else if let Some(page) = c.pages().first() {
                tx.focus_when_shown(format!("link-page-{}", page.id), true);
            }
            true
        }
        _ => false,
    }
}

fn shut(c: &mut Canvas, tx: &mut Tx) {
    c.linking = None;
    if c.editing.is_some() {
        tx.focus_when_shown(writing::FIELD, false);
    } else {
        tx.blur();
    }
}

/// The keys while the box is open.
pub fn press(c: &mut Canvas, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.key == Key::Escape {
        shut(c, tx);
        return true;
    }
    false
}

/// Links what the box is for, or takes its link away.
fn give(c: &mut Canvas, link: Option<Link>, tx: &mut Tx) {
    let Some(Linking { objects, .. }) = &c.linking else {
        return;
    };
    let ids = objects.clone();
    shut(c, tx);
    if together::barred(c) {
        return;
    }
    if ids.is_empty() {
        word_format_bar::restyle(c, |style| style.link.clone_from(&link));
    } else {
        put(c, &ids, |o| o.link.clone_from(&link));
    }
}

/// Changes objects as one step to undo, or as part of the typing under way.
fn put(c: &mut Canvas, ids: &[u64], change: impl Fn(&mut Object)) {
    let next = c.objects().iter().map(|o| {
        if ids.contains(&o.id) && !o.locked {
            o.with(|o| change(o))
        } else {
            o.clone()
        }
    });
    let next = next.collect();
    if c.editing.is_some() {
        c.try_objects(next);
    } else {
        c.commit_objects(next);
    }
}

fn submit(c: &mut Canvas, tx: &mut Tx) {
    let Some(linking) = &mut c.linking else {
        return;
    };
    if linking.edit.text.trim().is_empty() {
        return give(c, None, tx);
    }
    match Link::typed(&linking.edit.text) {
        Some(link) => give(c, Some(link), tx),
        None => linking.wrong = true,
    }
}

/// Takes away the link the bar shows.
fn remove(c: &mut Canvas, _: &mut Tx) {
    let Some((link, only_words)) = current(c) else {
        return;
    };
    if together::barred(c) {
        return;
    }
    let ids = match &c.editing {
        Some(editing) => vec![editing.id],
        None => c.selection.clone(),
    };
    put(c, &ids, |o| {
        if !only_words {
            o.link = None;
            return;
        }
        let parts = match &mut o.body {
            Body::Text(text) => &mut text.parts,
            Body::Shape(shape) => &mut shape.parts,
            _ => return,
        };
        parts.relink(&|own| (*own != link).then(|| own.clone()));
    });
}

/// Opens the box for the link the bar shows.
fn change(c: &mut Canvas, tx: &mut Tx) {
    if let Some((_, true)) = current(c)
        && c.editing.is_none()
        && let [one] = &c.selected()[..]
        && let Some((from, _, _)) = stretch(one, 0, usize::MAX)
    {
        // Words are changed where they are written.
        writing::edit(c, one.id, tx);
        if let Some(editing) = &mut c.editing {
            (editing.edit.anchor, editing.edit.focus) = (from, from);
        }
    }
    open(c);
}

/// Opens the link of the selection.
pub fn go(c: &mut Canvas, tx: &mut Tx) -> bool {
    let Some((link, _)) = current(c) else {
        return false;
    };
    follow(c, &link, tx);
    true
}

/// Goes where a link leads.
pub fn follow(c: &mut Canvas, link: &Link, tx: &mut Tx) {
    match link {
        Link::Web(_) => {
            // Whatever a board holds, only addresses of these kinds are handed to the system.
            let opened = link
                .address()
                .is_some_and(|address| tx.open_url_redacted(address).is_ok());
            if !opened {
                c.say(tr!("tools.link.this_link_cannot_be_opened"));
            }
        }
        Link::Page(id) => {
            let id = *id as usize;
            if !c.pages().iter().any(|page| page.id == id) {
                return c.say(tr!("tools.link.the_page_it_leads_to_is_gone"));
            }
            c.finish_work();
            c.select_page(id);
            pages_bar::reveal_active(c, tx);
        }
    }
}

/// The link at a point of the board: of the words there, or of the object.
pub fn at(c: &Canvas, at: [f64; 2]) -> Option<Link> {
    let slack = 3.0 / c.zoom();
    // One that is locked or belongs to somebody else opens as well.
    let object = c.near(at, slack).find(|o| c.shows(o) && o.shows(at, slack))?;
    let within = |[a, b, _, d]: &[[f64; 2]; 4]| {
        let along = |p: [f64; 2], q: [f64; 2]| {
            let [x, y] = [q[0] - p[0], q[1] - p[1]];
            let part = ((at[0] - p[0]) * x + (at[1] - p[1]) * y) / (x * x + y * y).max(1e-9);
            (0.0..=1.0).contains(&part)
        };
        along(*a, *b) && along(*a, *d)
    };
    let words = object.word_links();
    let word = words
        .into_iter()
        .find(|(_, boxes)| boxes.iter().any(within));
    word.map(|(link, _)| link).or_else(|| object.link.clone())
}

/// Opens the link at a point of the window, if there is one.
pub fn click(c: &mut Canvas, place: [f32; 2], tx: &mut Tx) -> bool {
    let Some(link) = at(c, c.world(place)) else {
        return false;
    };
    follow(c, &link, tx);
    true
}

/// The badges of linked objects, which open them.
pub fn badges(c: &Canvas, view: &View) -> Vec<El> {
    let t = c.theme();
    let linked = c.objects().iter().filter(|o| o.link.is_some() && c.shows(o));
    linked
        .filter_map(|object| {
            let link = object.link.clone()?;
            let [l, top, r, b] = view.rect(object.frame.bounds(0.0));
            if !view.shows(object.bounds()) || (r - l).max(b - top) < SEEN {
                return None;
            }
            let name = tr!("tools.link.open_name", name = link.name(c.pages()));
            let badge = pressable(format!("link-{}", object.id), name.clone(), t, move |c, tx| {
                follow(c, &link, tx);
            })
            .role("link")
            .help(name)
            .absolute(r as f32 - BADGE / 2.0, top as f32 - BADGE / 2.0)
            .size(BADGE, BADGE)
            .center()
            .radius(BADGE / 2.0)
            .fill(t.surface.alpha(0.96))
            .border(1.0, hairline(t))
            .instant_changes()
            .child(line_icon(icons::LINK, 12.0, Color::srgb(INK)));
            Some(badge)
        })
        .collect()
}

/// The box around what is selected or written in, in the window.
fn rect(c: &Canvas) -> Option<[f32; 4]> {
    let ids = match &c.editing {
        Some(editing) => std::slice::from_ref(&editing.id),
        None => &c.selection[..],
    };
    let own = |o: &&Arc<Object>| ids.contains(&o.id);
    let all = c.objects().iter().filter(own).map(|o| o.frame.bounds(0.0));
    let around = c.board_view().rect(all.reduce(join)?);
    Some(around.map(|v| v as f32))
}

/// The bar under what is linked: where it leads, and what can be done about it.
pub fn bar(c: &Canvas, viewport: (f32, f32)) -> Option<El> {
    if c.linking.is_some() || c.palette.is_some() {
        return None;
    }
    let (link, _) = current(c)?;
    let t = c.theme();
    let [l, top, r, b] = rect(c)?;
    let [width, height] = BAR;
    let [left, highest, right, lowest] = layout::over_page(c, GAP, viewport);
    let x = ((l + r - width) / 2.0).clamp(left, (right - width).max(left));
    let y = if b + GAP + height < lowest {
        b + GAP
    } else {
        (top - GAP - height).max(highest)
    };
    let name = link.name(c.pages());
    let button = |key: &'static str,
                  name: &'static str,
                  icon,
                  press: fn(&mut Canvas, &mut Tx)| {
        pressable(key, name, t, press)
            .preserve_focus_on_press(true)
            .size(28.0, 28.0)
            .radius(8.0)
            .center()
            .help(name)
            .child(line_icon(icon, 15.0, t.icon))
    };
    let leads = pressable(
        "link-open",
        tr!("tools.link.open_name", name = name.clone()),
        t,
        |c, tx| {
            go(c, tx);
        },
    )
    .role("link")
    .preserve_focus_on_press(true)
    .h(28.0)
    .px(7.0)
    .gap(7.0)
    .radius(8.0)
    .grow(1.0)
    .shrink()
    .child(line_icon(
        match link {
            Link::Web(_) => icons::OPEN,
            Link::Page(_) => icons::LINK,
        },
        14.0,
        t.quiet,
    ))
    .child(
        text(name)
            .font(TextStyle::new(12.5, 480.0))
            .color(t.ink)
            .grow(1.0)
            .shrink()
            .truncate(),
    );
    Some(
        card("link-bar", BAR, 12.0, t)
            .absolute(x, y)
            .role("toolbar")
            .label(tr!("tools.link.link"))
            .px(5.0)
            .gap(2.0)
            .items_center()
            .instant_changes()
            .transition(Transition::opacity().paced(SETTLE, SETTLED))
            .child(leads)
            .children(
                features::places::has("link-edit")
                    .then(|| {
                        let change = button(
                            "link-change",
                            tr!("tools.link.edit_link"),
                            PENCIL,
                            change,
                        );
                        let name = tr!("tools.link.remove_link");
                        [change, button("link-remove", name, icons::UNLINK, remove)]
                    })
                    .into_iter()
                    .flatten(),
            ),
    )
}

/// The box a link is typed or picked in.
pub fn view(c: &Canvas) -> Option<El> {
    let linking = c.linking.as_ref()?;
    let t: &Theme = c.theme();
    let [l, top, r, b] = rect(c)?;
    let wrong = linking.wrong;
    let input = text_input(&linking.edit, TextStyle::new(13.5, 500.0))
        .single_line()
        .key(FIELD)
        .label(tr!("tools.link.address"))
        .placeholder(tr!("tools.link.web_or_mail_address"), t.quiet)
        .invalid(wrong)
        .max_len(MOST)
        .w_full()
        .h(32.0)
        .padding(8.0)
        .radius(8.0)
        .color(t.ink)
        .fill(well(t))
        .border(1.0, if wrong { t.danger } else { hairline(t) })
        .on_edit_opt(|c: &mut Canvas| {
            let linking = c.linking.as_mut()?;
            linking.wrong = false;
            Some(&mut linking.edit)
        })
        .on_submit(submit);
    let small = |words: &'static str, color| {
        text(words)
            .font(TextStyle::new(11.5, 480.0))
            .color(color)
            .wrap()
    };
    let wrong = wrong.then(|| {
        small(
            tr!("tools.link.type_an_address_that_begins_with"),
            t.danger,
        )
        .role("alert")
    });
    let pages = c.pages().iter().map(|page| {
        let id = page.id as u64;
        menu_item(
            format!("link-page-{id}"),
            page.name.clone(),
            (t.ink, t.icon),
            icons::PAGE,
            t,
        )
        .on_press(move |c: &mut Canvas, tx: &mut Tx| give(c, Some(Link::Page(id)), tx))
    });
    let has = match &linking.objects[..] {
        [] => current(c).is_some(),
        ids => (c.objects().iter()).any(|o| ids.contains(&o.id) && o.link.is_some()),
    };
    let remove = has.then(|| {
        menu_item(
            "link-take",
            tr!("tools.link.remove_link"),
            (t.danger, t.danger),
            icons::UNLINK,
            t,
        )
        .on_press(|c: &mut Canvas, tx: &mut Tx| give(c, None, tx))
    });
    let line = || el().h(1.0).mx(8.0).my(4.0).fill(hairline(t));
    let (typed, paged) = (features::places::has("link-address"), features::places::has("link-pages"));
    let give = pressable("link-give", tr!("tools.link.link"), t, submit)
        .h(32.0)
        .px(12.0)
        .radius(8.0)
        .fill(well(t))
        .child(
            text(tr!("tools.link.link"))
                .font(TextStyle::new(13.0, 520.0))
                .color(t.ink),
        );
    Some(
        menu_surface("link-box", tr!("tools.link.link"), t)
            .role("dialog")
            .w(WIDTH)
            .modal(true, |c: &mut Canvas| c.linking = None)
            .child(
                col()
                    .padding(6.0)
                    .gap(7.0)
                    .children(typed.then(|| row().gap(6.0).child(input).child(give)))
                    .children(wrong)
                    .children(paged.then(|| {
                        small(tr!("tools.link.or_a_page_of_this_board"), t.quiet)
                    })),
            )
            .children(paged.then(|| {
                col()
                    .key("link-pages")
                    .h((c.pages().len() as f32 * 30.0).min(154.0))
                    .scroll(ScrollSpec {
                        stick_bottom: false,
                    })
                    .scroll_edge_fade(12.0)
                    .children(pages)
            }))
            .children(remove.into_iter().flat_map(|item| [line(), item]))
            .anchored_rect_fit([l, top, r - l, b - top], Side::Bottom, Align::Center, GAP),
    )
}

/// Whether a click with the Hand at the pointer opens something.
pub fn under(c: &Canvas) -> bool {
    c.hover.is_some_and(|place| {
        let world = c.world(place);
        // Most of the board leads nowhere, which is quick to tell.
        let may = |o: &Arc<Object>| {
            close(o.bounds(), world, 0.0)
                && (o.link.is_some() || o.parts().is_some_and(|parts| parts.linked()))
        };
        c.near(world, 0.0).any(may) && at(c, world).is_some()
    })
}
