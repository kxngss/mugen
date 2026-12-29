//! Finding words on the page, or on every page: a small bar over it, and a mark around the match
//! it is at. It can put other words in the place of those it finds.

use crate::app::features;
use crate::canvas::{Canvas, Page};
use crate::commands::key_bindings::{self, Chord, Command};
use crate::interface::icons::line_icon;
use crate::interface::layout::{self, overlap};
use crate::interface::menu_parts::{button, tip};
use crate::interface::motion::{Paced, SETTLE, SETTLED};
use crate::interface::panel_controls::{CHEVRON, CLOSE, off, pressable, well};
use crate::interface::surfaces::card;
use crate::interface::{auto_hide, icons};
use crate::object::frame::{Frame, View};
use crate::object::text::{self, folded, places};
use crate::object::{Body, Object};
use crate::pages::pages_bar::reveal_active;
use crate::together;
use crate::tools::Region;
use crate::tools::select::handles::{layer, marked};
use rune::{
    El, Key, KeyEvent, LiveRegion, Mods, Shape, TextEdit, TextStyle, Transition, Tx, col, row,
    text_input,
};
use std::f32::consts::PI;
use std::sync::Arc;

/// Named so that the keys typed in it stay its own.
const FIELD: &str = "type-find";
const WITH: &str = "type-replace";
const BAR: &str = "find";
const WIDTH: f32 = 340.0;
const HEIGHT: f32 = 42.0;
/// The same with the row to replace in.
const TALL: f32 = 84.0;
const GAP: f32 = 12.0;

/// The corners of a box on the board.
type Corners = [[f64; 2]; 4];

/// One match.
struct Hit {
    page: usize,
    object: u64,
    /// Which of the matches in the object it is.
    nth: usize,
    /// The boxes around it, one for each line it runs over.
    boxes: Vec<Corners>,
}

/// The open search.
#[derive(Default)]
pub struct Find {
    edit: TextEdit,
    /// Whether it goes through every page instead of the open one.
    all: bool,
    /// What to put in the place of a match, while that row shows.
    with: Option<TextEdit>,
    /// Every match.
    hits: Vec<Hit>,
    at: usize,
    /// Whether the view has been to the match it is at.
    met: bool,
    /// Whether one was just replaced, and the view goes on to the next.
    onward: bool,
    /// The words, the page and the state of the board that `hits` are for.
    seen: (String, usize, (u64, u64)),
}

pub fn open(c: &mut Canvas, tx: &mut Tx) {
    c.find = Some(Find::default());
    tx.focus_when_shown(FIELD, false);
}

/// Opens the search through every page.
pub fn open_all(c: &mut Canvas, tx: &mut Tx) {
    open(c, tx);
    if let Some(find) = &mut c.find {
        find.all = true;
    }
}

/// Opens the search with the row to replace in.
pub fn open_replace(c: &mut Canvas, tx: &mut Tx) {
    if c.find.is_none() {
        open(c, tx);
    } else {
        tx.focus(if c.find.as_ref().is_some_and(|find| find.with.is_some()) {
            WITH
        } else {
            FIELD
        }, true);
    }
    unfold(c);
}

impl Find {
    /// Whether what it goes through can be replaced: a page, or all of them.
    fn replaces(&self) -> bool {
        features::places::has(if self.all { "menu-replace-all" } else { "menu-replace-this" })
    }

    /// Puts the row to replace in away once that is off.
    pub fn settle(&mut self) {
        if !self.replaces() {
            self.with = None;
        }
    }
}

/// Shows the row to replace in.
pub fn unfold(c: &mut Canvas) {
    if let Some(find) = &mut c.find {
        // Its key also works where only the other of the two is on.
        if !find.replaces() {
            find.all = !find.all;
        }
        find.with.get_or_insert_default();
    }
}

pub fn close(c: &mut Canvas, tx: &mut Tx) {
    c.find = None;
    // The keyboard goes back to the board, where the match is.
    tx.blur();
}

/// The keys of its field. The others are typed.
pub fn press(c: &mut Canvas, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let typing = tx.focused();
    if c.find.is_none() || typing != Some(FIELD) && typing != Some(WITH) {
        return false;
    }
    let with = typing == Some(WITH);
    if Chord::of(ev, tx.physical_key()).and_then(key_bindings::find) == Some(Command::Replace) {
        open_replace(c, tx);
        return true;
    }
    match (&ev.key, ev.mods) {
        (Key::Escape, _) => close(c, tx),
        (Key::Enter, Mods { cmd: true, .. }) if with => replace_all(c, tx),
        (Key::Enter, Mods::NONE) if with => replace(c, tx),
        (Key::Enter, Mods::NONE) => go(c, 1, tx),
        (Key::Enter, Mods::SHIFT) => go(c, -1, tx),
        _ => return false,
    }
    true
}

/// Searches again once the words, the page or what is on it have changed.
pub fn step(c: &mut Canvas, tx: &mut Tx) -> bool {
    let (page, stamp) = (c.active_page_id(), c.stamp());
    let Some(find) = &c.find else {
        return false;
    };
    let words = &find.edit.text;
    if find.seen.0 == *words && (find.seen.1, find.seen.2) == (page, stamp) {
        return false;
    }
    // shortcut: every page is searched again after each change to one, keep the hits of the others
    // by their version if that is felt on a large board.
    let mut hits = Vec::new();
    let mut first = 0;
    for p in c.pages().iter().filter(|p| find.all || p.id == page) {
        let open = p.id == page;
        if open {
            first = hits.len();
        }
        let mut objects = if open { c.seen() } else { p.shown() };
        if !open {
            // Without the markers, which are not on the page.
            objects.retain(|o| p.objects.iter().any(|own| own.id == o.id));
        }
        hits.extend(search(p.id, &objects, words));
    }
    let Some(find) = &mut c.find else {
        return false;
    };
    let typed = find.seen.0 != find.edit.text;
    if typed || find.seen.1 != page && !find.all {
        // From the open page on, and round again.
        find.at = if first < hits.len() { first } else { 0 };
        find.met = false;
    }
    let onward = std::mem::take(&mut find.onward);
    if onward && find.at >= hits.len() {
        find.at = 0;
    }
    find.at = find.at.min(hits.len().saturating_sub(1));
    find.hits = hits;
    find.seen = (find.edit.text.clone(), page, stamp);
    if typed || onward {
        go(c, 1, tx);
    }
    true
}

/// Moves the view to the match `by` further on, or to the current one if it has not been there,
/// and opens its page.
fn go(c: &mut Canvas, by: isize, tx: &mut Tx) {
    let Some(find) = c.find.as_mut().filter(|find| !find.hits.is_empty()) else {
        return;
    };
    let by = if std::mem::replace(&mut find.met, true) {
        by
    } else {
        0
    };
    find.at = (find.at as isize + by).rem_euclid(find.hits.len() as isize) as usize;
    let Hit { page, boxes, .. } = &find.hits[find.at];
    let page = *page;
    let bounds = boxes.iter().flatten().fold(
        [f64::MAX, f64::MAX, f64::MIN, f64::MIN],
        |[l, t, r, b], [x, y]| [l.min(*x), t.min(*y), r.max(*x), b.max(*y)],
    );
    if page != c.active_page_id() {
        c.select_page(page);
        reveal_active(c, tx);
    }
    c.look_at(bounds);
}

/// Puts other words in the place of the match it is at, and goes on to the next. If the view has
/// not been to that match, it goes there first.
fn replace(c: &mut Canvas, tx: &mut Tx) {
    // What was typed a moment ago counts.
    step(c, tx);
    let Some(find) = c.find.as_ref().filter(|find| !find.hits.is_empty()) else {
        return;
    };
    if !find.met {
        return go(c, 1, tx);
    }
    let Some(with) = find.with.as_ref().map(|with| with.text.clone()) else {
        return;
    };
    let hit = &find.hits[find.at];
    let (page, id, nth) = (hit.page, hit.object, hit.nth);
    let words = folded(&find.edit.text);
    if together::barred(c) {
        return;
    }
    c.finish_work();
    let object = (c.pages().iter().find(|p| p.id == page))
        .and_then(|p| p.objects.iter().find(|o| o.id == id).filter(|o| free(c, p, o)));
    let next = object.and_then(|object| swapped(object, &words, &with, Some(nth)));
    let Some((next, _)) = next else {
        c.say(tr!("find.this_match_cannot_be_replaced"));
        return go(c, 1, tx);
    };
    put(c, vec![(page, vec![next])]);
    if let Some(find) = &mut c.find {
        // Words that hold what is looked for are not found again right away.
        find.at += places(&with, &words).len();
        (find.met, find.onward) = (false, true);
    }
}

/// Does so for every match, as one step to undo, and tells how many there were.
fn replace_all(c: &mut Canvas, tx: &mut Tx) {
    step(c, tx);
    let Some(find) = c.find.as_ref().filter(|find| !find.hits.is_empty()) else {
        return;
    };
    let Some(with) = find.with.as_ref().map(|with| with.text.clone()) else {
        return;
    };
    let words = folded(&find.edit.text);
    if together::barred(c) {
        return;
    }
    c.finish_work();
    let Some(find) = &c.find else {
        return;
    };
    let mut ids: Vec<(usize, u64)> = find.hits.iter().map(|hit| (hit.page, hit.object)).collect();
    ids.dedup();
    let (all, mut done, mut changed) = (find.hits.len(), 0, Vec::new());
    for page in c.pages() {
        let own = |o: &&Arc<Object>| ids.contains(&(page.id, o.id)) && free(c, page, o);
        let next: Vec<_> = (page.objects.iter().filter(own))
            .filter_map(|o| swapped(o, &words, &with, None))
            .map(|(next, times)| {
                done += times;
                next
            })
            .collect();
        if !next.is_empty() {
            changed.push((page.id, next));
        }
    }
    put(c, changed);
    c.say(match all.saturating_sub(done) {
        0 => tr!("find.replaced_count", count = done),
        left => tr!("find.replaced_count_left_stay", count = done, left = left),
    });
}

/// Whether an object may be changed from here. On the open page that is what is within reach.
fn free(c: &Canvas, page: &Page, object: &Object) -> bool {
    let layer = page.stack.get(object.layer);
    !object.locked
        && if page.id == c.active_page_id() {
            c.reaches(object)
        } else {
            layer.is_none_or(|layer| !layer.hidden && !layer.locked)
        }
}

/// Puts changed objects in the place of what they were, on all pages at once.
fn put(c: &mut Canvas, changed: Vec<(usize, Vec<Arc<Object>>)>) {
    let others = changed.into_iter().filter_map(|(id, next)| {
        let page = c.pages().iter().find(|p| p.id == id)?;
        let list = page.objects.iter().map(|o| {
            let next = next.iter().find(|next| next.id == o.id);
            next.unwrap_or(o).clone()
        });
        Some((id, list.collect()))
    });
    let others = others.collect();
    c.commit_pages(others);
}

/// An object with other words in the place of `folded`, and how often. None if it says so nowhere,
/// or if other words would make it something else: a formula, a graph and the name of a sound.
fn swapped(
    object: &Object,
    folded: &[char],
    with: &str,
    only: Option<usize>,
) -> Option<(Arc<Object>, usize)> {
    let (mut met, mut done) = (0, 0);
    let next = object.with(|o| match &mut o.body {
        Body::Text(body) => {
            let parts = Some(&mut body.parts);
            done = text::swapped(&mut body.words, parts, folded, with, &mut met, only);
            o.frame = body.fit(&o.frame);
        }
        Body::Shape(body) => {
            let parts = Some(&mut body.parts);
            done = text::swapped(&mut body.words, parts, folded, with, &mut met, only);
        }
        Body::Data(body) => {
            done = body.replace(folded, with, only);
            o.frame = body.fit(&o.frame);
        }
        Body::Math(_) | Body::Graph(_) | Body::Audio(_) | Body::Ink { .. } | Body::Image(_) => {}
    });
    (done > 0).then_some((next, done))
}

/// Where `words` are on a page, from the topmost object down.
fn search(page: usize, objects: &[Arc<Object>], words: &str) -> Vec<Hit> {
    if words.trim().is_empty() {
        return Vec::new();
    }
    let words = folded(words);
    let mut order: Vec<_> = objects.iter().map(|o| (o.frame.bounds(0.0), o)).collect();
    order.sort_by(|(a, _), (b, _)| a[1].total_cmp(&b[1]).then(a[0].total_cmp(&b[0])));
    let mut hits = Vec::new();
    for (_, object) in order {
        let mut frame = object.frame;
        let found = match &object.body {
            Body::Text(body) => body
                .look
                .found(&body.words, &body.parts, frame.size, &words),
            Body::Shape(body) => {
                frame = body.text_frame(&frame);
                let look = &body.look.text;
                look.found(&body.words, &body.parts, frame.size, &words)
            }
            Body::Data(body) => body.found(frame.size, &words),
            Body::Math(body) => body.found(frame.size, &words),
            Body::Graph(body) => body.found(frame.size, &words),
            Body::Audio(body) => body.found(frame.size, &words),
            Body::Ink { .. } | Body::Image(_) => continue,
        };
        // Words are never mirrored.
        let frame = Frame {
            flip: [false; 2],
            ..frame
        };
        let corners = |[x, y, w, h]: [f64; 4]| {
            [[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
                .map(|p| frame.to_world([0, 1].map(|i| p[i] - frame.size[i] / 2.0)))
        };
        hits.extend(found.into_iter().enumerate().map(|(nth, boxes)| Hit {
            page,
            object: object.id,
            nth,
            boxes: boxes.into_iter().map(corners).collect(),
        }));
    }
    hits
}

/// The mark around the current match.
pub fn mark(c: &Canvas, view: &View) -> Option<El> {
    let find = c.find.as_ref()?;
    let color = c.theme().accent;
    let Hit { page, boxes, .. } = find.hits.get(find.at)?;
    if *page != c.active_page_id() {
        return None;
    }
    let shape = boxes.iter().fold(Shape::new(), |s, b| {
        // Twice, for a mark that stands out from a selection.
        let once = marked(s, b, Region::Rect, view, color);
        marked(once, b, Region::Rect, view, color)
    });
    Some(
        layer(shape)
            .key("find-mark")
            .transition(Transition::none())
            .a11y_hidden(),
    )
}

pub fn view(c: &Canvas, viewport: (f32, f32)) -> Option<El> {
    let find = c.find.as_ref()?;
    let t = c.theme();
    let [left, top, right, _] = layout::over_page(c, GAP, viewport);
    let width = WIDTH.min(right - left).max(0.0);
    // Across from the pages bar, or past it where there is no room for both.
    let pages = layout::of(c, viewport).pages;
    let x = if pages.corner.right() {
        left
    } else {
        right - width
    };
    let mut y = top + 8.0;
    let taken = if c.calm.focus {
        auto_hide::exit_rect()
    } else {
        pages.closed_rect(viewport)
    };
    let height = if find.with.is_some() { TALL } else { HEIGHT };
    if overlap([x, y, width, height], taken) {
        y = taken[1] + taken[3] + 8.0;
    }
    let count = match (find.edit.text.trim().is_empty(), find.hits.len()) {
        (true, _) => String::new(),
        (_, 0) => tr!("find.no_matches").into(),
        (_, all) => tr!("find.current_of_all", current = find.at + 1, all = all),
    };
    let arrow = |key, label, keys: &[&str], by, turn| {
        let keys = keys.iter().map(|key| (*key).to_owned()).collect();
        let icon = line_icon(CHEVRON, 16.0, t.icon).rotate(turn);
        let button = button(key, label, t, move |c, tx| go(c, by, tx))
            .size(28.0, 28.0)
            .press_on_return()
            .child(icon);
        off(tip(button, label, keys), find.hits.is_empty())
    };
    let shut = button("find-close", tr!("find.close_search"), t, close)
        .size(28.0, 28.0)
        .press_on_return()
        .child(line_icon(CLOSE, 14.0, t.icon));
    let name = if find.all {
        tr!("find.find_on_all_canvases")
    } else {
        tr!("find.find_on_this_canvas")
    };
    let unfolded = find.with.is_some();
    let more = button("find-more", tr!("settings.keys.find_and_replace"), t, move |c, tx| {
        if unfolded {
            if let Some(find) = &mut c.find {
                find.with = None;
            }
            tx.focus(FIELD, false);
        } else {
            unfold(c);
            tx.focus_when_shown(WITH, false);
        }
    })
    .size(24.0, 28.0)
    .press_on_return()
    .expanded(unfolded)
    .child(line_icon(CHEVRON, 14.0, t.icon).rotate(if unfolded { 0.0 } else { -PI / 2.0 }));
    let more = tip(
        more,
        tr!("settings.keys.find_and_replace"),
        key_bindings::caps(Command::Replace),
    );
    let first = row()
        .w_full()
        .h(HEIGHT)
        .gap(2.0)
        .items_center()
        .children(find.replaces().then_some(more))
        .child(line_icon(icons::SEARCH, 15.0, t.quiet))
        .child(
            text_input(&find.edit, TextStyle::new(13.0, 480.0))
                .single_line()
                .key(FIELD)
                .label(name)
                .placeholder(name, t.quiet)
                .color(t.ink)
                .ml(7.0)
                .grow(1.0)
                .on_edit_opt(|c: &mut Canvas| c.find.as_mut().map(|find| &mut find.edit)),
        )
        .child(
            rune::text(count)
                .key("find-count")
                .role("status")
                .live_region(LiveRegion::Polite)
                .font(TextStyle::new(12.0, 480.0).features("'tnum' 1"))
                .color(t.quiet)
                .mx(6.0),
        )
        .child(arrow(
            "find-previous",
            tr!("find.previous_match"),
            &["Shift", "Enter"],
            -1,
            PI,
        ))
        .child(arrow(
            "find-next",
            tr!("find.next_match"),
            &["Enter"],
            1,
            0.0,
        ))
        .child(tip(shut, tr!("common.close"), vec!["Esc".into()]));
    let second = find.with.as_ref().map(|with| {
        let act = |key, name: &'static str, keys: &[&str], press: fn(&mut Canvas, &mut Tx)| {
            let keys = keys.iter().map(|key| (*key).to_owned()).collect();
            let act = pressable(key, name, t, press)
                .h(28.0)
                .px(9.0)
                .radius(8.0)
                .fill(well(t))
                .press_on_return()
                .child(
                    rune::text(name)
                        .font(TextStyle::new(12.5, 500.0))
                        .color(t.ink),
                );
            off(tip(act, name, keys), find.hits.is_empty())
        };
        row()
            .w_full()
            .h(TALL - HEIGHT)
            .pb(7.0)
            .pl(10.0)
            .gap(6.0)
            .items_center()
            .child(
                text_input(with, TextStyle::new(13.0, 480.0))
                    .single_line()
                    .key(WITH)
                    .label(tr!("find.replace_with"))
                    .placeholder(tr!("find.replace_with"), t.quiet)
                    .color(t.ink)
                    .grow(1.0)
                    .on_edit_opt(|c: &mut Canvas| c.find.as_mut()?.with.as_mut()),
            )
            .child(act(
                "find-replace",
                tr!("file.view.replace"),
                &["Enter"],
                replace,
            ))
            .child(act(
                "find-replace-all",
                tr!("find.replace_all"),
                &["Ctrl", "Enter"],
                replace_all,
            ))
    });
    Some(
        card(BAR, [width, height], 14.0, t)
            .role("search")
            .label(name)
            .absolute(x, y)
            .transition(
                Transition::offset(0.0, -8.0)
                    .combined(Transition::opacity())
                    .paced(SETTLE, SETTLED),
            )
            .child(
                col()
                    .w_full()
                    .pl(7.0)
                    .pr(7.0)
                    .child(first)
                    .children(second),
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::data::DataBody;
    use crate::object::math::MathBody;
    use crate::object::shape::{self, ShapeBody, entry};
    use crate::object::text::{self, TextBody};
    use rune::{Env, Runtime};

    fn app() -> Runtime<Canvas> {
        let mut app = Runtime::new(
            Canvas::default(),
            crate::canvas::window_view::view,
            (1200.0, 800.0),
            Env::new(true, 1.0),
        );
        app.poll = Some(crate::canvas::frame_loop::poll);
        app.hooks.on_key_capture = Some(crate::commands::shortcuts::press);
        run(&mut app);
        app
    }

    fn run(app: &mut Runtime<Canvas>) {
        for _ in 0..30 {
            app.frame(1.0 / 30.0);
        }
    }

    fn key(app: &mut Runtime<Canvas>, key: Key, mods: Mods) {
        app.key(KeyEvent { key, mods });
        run(app);
    }

    fn words(words: &str, at: [f64; 2]) -> Arc<Object> {
        let mut body = TextBody::new(words.into(), text::Look::default());
        let frame = body.fit(&Frame::around([at[0], at[1], at[0] + 10.0, at[1] + 10.0]));
        Arc::new(Object::new(frame, Body::Text(body)))
    }

    /// One "plan" each in a text, a shape, a table's cell, a chart's title and a formula, from the
    /// top down.
    fn full() -> Vec<Arc<Object>> {
        let mut star = ShapeBody::new(entry("star"), shape::Look::default());
        star.words = "a plan".into();
        let star = Object::new(Frame::around([0.0, 200.0, 200.0, 400.0]), Body::Shape(star));
        let data = |top: f64, change: &dyn Fn(&mut DataBody)| {
            let mut body = DataBody::starter(Default::default());
            change(&mut body);
            let frame = body.fit(&Frame::around([0.0, top, 300.0, top + 200.0]));
            Arc::new(Object::new(frame, Body::Data(body)))
        };
        let formula = MathBody::new(r"x_{\text{Plan}} = 1", &[], Default::default());
        let place = formula.fit(&Frame::around([0.0, 1200.0, 100.0, 1240.0]));
        vec![
            Arc::new(Object::new(place, Body::Math(formula))),
            data(900.0, &|body| {
                body.look.form = crate::object::data::Form::Columns;
                body.look.title = "Plans".into();
            }),
            words("The PLAN", [0.0, 0.0]),
            Arc::new(star),
            data(600.0, &|body| {
                body.cell_mut([1, 1]).unwrap().words = "plan".into();
            }),
        ]
    }

    #[test]
    fn it_finds_words_in_every_kind_of_object_and_goes_to_each() {
        let mut app = app();
        app.update(|c, tx| {
            c.commit_objects(full());
            open(c, tx);
        });
        run(&mut app);
        let stamp = app.state.stamp();
        for letter in ["p", "L", "a", "n"] {
            key(&mut app, Key::Text(letter.into()), Mods::NONE);
        }
        let mut seen = Vec::new();
        for i in 0..5 {
            let c = &app.state;
            let find = c.find.as_ref().unwrap();
            assert_eq!((find.at, find.hits.len()), (i, 5));
            let [a, _, b, _] = find.hits[i].boxes[0];
            let [x, y] = c.board_view().point([0, 1].map(|i| (a[i] + b[i]) / 2.0));
            assert!((x - 600.0).abs() < 1.0 && y > 200.0 && y < 500.0, "{x} {y}");
            seen.push(a[1]);
            key(&mut app, Key::Enter, Mods::NONE);
        }
        assert!(seen.windows(2).all(|w| w[0] < w[1]), "{seen:?}");
        assert_eq!(app.state.find.as_ref().unwrap().at, 0, "round again");
        key(&mut app, Key::Enter, Mods::SHIFT);
        assert_eq!(app.state.find.as_ref().unwrap().at, 4);
        assert_eq!(app.state.stamp(), stamp, "the board is as it was");

        // What is found follows the board.
        app.update(|c, _| c.clear_page());
        run(&mut app);
        assert!(app.state.find.as_ref().unwrap().hits.is_empty());
        key(&mut app, Key::Escape, Mods::NONE);
        assert!(app.state.find.is_none() && app.find(BAR).is_none());
    }

    #[test]
    fn replacing_all_is_one_step_and_keeps_the_styles() {
        let mut app = app();
        app.update(|c, tx| {
            let mut all = full();
            all[2] = all[2].with(|o| {
                if let Body::Text(body) = &mut o.body {
                    body.parts.restyle(4, 8, |style| style.bold = true);
                }
            });
            c.commit_objects(all);
            c.add_page();
            c.commit_objects(vec![words("a plan, a plan", [0.0, 0.0])]);
            open_all(c, tx);
            unfold(c);
            let find = c.find.as_mut().unwrap();
            find.edit = TextEdit::new("plan");
            find.with = Some(TextEdit::new("idea"));
        });
        run(&mut app);
        let revs = |p: &Page| p.objects.iter().map(|o| o.rev).collect::<Vec<_>>();
        let before: Vec<_> = app.state.pages().iter().map(revs).collect();
        app.update(replace_all);
        run(&mut app);
        let c = &app.state;
        // The formula stays as it is.
        assert_eq!(c.find.as_ref().unwrap().hits.len(), 1);
        let Body::Text(body) = &c.pages()[1].objects[0].body else {
            panic!("a text");
        };
        assert_eq!(body.words, "a idea, a idea");
        let Body::Text(body) = &c.pages()[0].objects[2].body else {
            panic!("a text");
        };
        assert_eq!(body.words, "The idea");
        assert!(body.parts.common(4, 8).bold && !body.parts.common(0, 4).bold);
        app.update(|c, _| c.undo());
        let after: Vec<_> = app.state.pages().iter().map(revs).collect();
        assert_eq!(before, after);
    }

    #[test]
    fn every_page_is_searched_and_a_match_opens_its_own() {
        let mut app = app();
        app.update(|c, tx| {
            c.commit_objects(vec![words("plan one", [0.0, 0.0])]);
            c.add_page();
            c.add_page();
            c.commit_objects(vec![
                words("plan two", [0.0, 0.0]),
                words("plan three", [0.0, 900.0]),
            ]);
            c.add_page();
            c.select_page(2);
            open_all(c, tx);
        });
        run(&mut app);
        let stamp = app.state.stamp();
        for letter in ["p", "l", "a", "n"] {
            key(&mut app, Key::Text(letter.into()), Mods::NONE);
        }
        let now = |app: &Runtime<Canvas>| {
            let c = &app.state;
            let find = c.find.as_ref().unwrap();
            assert_eq!(find.hits.len(), 3);
            // The mark is on the open page, in the middle of what is free.
            assert!(mark(c, &c.board_view()).is_some());
            let [a, _, b, _] = find.hits[find.at].boxes[0];
            let [x, _] = c.board_view().point([0, 1].map(|i| (a[i] + b[i]) / 2.0));
            assert!((x - 600.0).abs() < 1.0, "{x}");
            (find.at, c.active_page_id())
        };
        // From the open page on, which has none.
        assert_eq!(now(&app), (1, 3));
        for expected in [(2, 3), (0, 1), (1, 3)] {
            key(&mut app, Key::Enter, Mods::NONE);
            assert_eq!(now(&app), expected);
        }
        key(&mut app, Key::Enter, Mods::SHIFT);
        assert_eq!(now(&app), (0, 1));

        // Another page is opened by hand: the search stays where it is, without a mark there.
        app.update(|c, _| c.select_page(4));
        run(&mut app);
        assert!(mark(&app.state, &app.state.board_view()).is_none());
        key(&mut app, Key::Enter, Mods::NONE);
        assert_eq!(now(&app), (1, 3));
        assert_eq!(app.state.stamp(), stamp, "the board is as it was");
    }

    #[test]
    fn a_box_is_around_the_words_themselves() {
        let look = text::Look {
            padding: 0.0,
            ..Default::default()
        };
        let size = look.measure("one two one", &Default::default(), None);
        let hits = look.found("one two one", &Default::default(), size, &folded("ONE"));
        let [first, last] = &hits[..] else {
            panic!("{hits:?}");
        };
        assert!(first[0][0].abs() < 0.5, "{hits:?}");
        // The box has a point to spare.
        assert!((last[0][0] + last[0][2] - size[0]).abs() < 2.5, "{hits:?}");
        assert!((first[0][2] - last[0][2]).abs() < 0.5);
        // Over the end of a line there is one for each.
        let wrapped = text::Look {
            sizing: text::Sizing::Height,
            ..look
        };
        let narrow = [size[0] * 0.5, size[1] * 4.0];
        let hits = wrapped.found(
            "one two one",
            &Default::default(),
            narrow,
            &folded("two one"),
        );
        assert!(hits.len() == 1 && hits[0].len() == 2, "{hits:?}");
        assert!(hits[0][1][1] > hits[0][0][1]);
    }

    #[test]
    fn letters_are_the_same_in_either_case() {
        let places = |line: &str, words: &str| text::places(line, &folded(words));
        assert_eq!(places("Grüße, GRÜSSE", "grü"), [(0, 4), (9, 13)]);
        assert_eq!(places("aaaa", "AA"), [(0, 2), (2, 4)]);
        // It takes three bytes in lower case and two in upper case.
        assert_eq!(places("xİy", "i"), [(1, 3)]);
        assert_eq!(places("abc", "abcd"), []);
    }
}
