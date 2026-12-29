//! Building the toolbar: the list of what it can hold, in which each item is dragged to its place,
//! shown or hidden.

use crate::app::features::owners::Owned;
use crate::canvas::Canvas;
use crate::interface::dialog_controls::{button, icon};
use crate::interface::dialog_parts::SMALL;
use crate::interface::motion::{GLIDE, HOVER, LEAVE};
use crate::interface::panel_controls::{BIN, label, pressable};
use crate::interface::pointers::dress;
use crate::interface::surfaces::words;
use crate::interface::theme::area::Area;
use crate::interface::{icons, surfaces};
use crate::toolbar::dock::{Dock, Item, Lift, change};
use rune::{Cursor, Drag, El, Phase, Tx, col, el, row};

const LINE: f32 = 44.0;

/// The places among all items of those that belong to nothing that is off.
fn listed(c: &Canvas) -> Vec<usize> {
    let all = c.dock.items.iter().enumerate();
    all.filter(|(_, (item, _))| item.allowed()).map(|(i, _)| i).collect()
}

/// Everything the bar can hold, in its order.
pub fn list(c: &Canvas, width: f32, t: &Area) -> El {
    let all = listed(c);
    let count = all.len();
    let place = |i: usize| all.iter().position(|one| *one == i).unwrap_or(0);
    let lifted = c.dock.lift.as_ref().map(|lift| lift.from);
    let list = el()
        .key("bar-items")
        .role("list")
        .label(tr!("settings.builder.what_the_bar_shows"))
        .size(width, count as f32 * LINE)
        // The one being dragged comes last, over the others.
        .children(
            (all.iter().copied())
                .filter(|i| lifted != Some(*i))
                .map(|i| line(c, i, place(i), width, t)),
        )
        .children(lifted.map(|i| line(c, i, place(i), width, t)));
    col().w(width).child(list).child(
        row()
            .w(width)
            .pl(12.0)
            .pr(12.0)
            .pt(10.0)
            .pb(8.0)
            .gap(12.0)
            .items_center()
            .child(
                label(
                    tr!("settings.builder.drag_an_item_or_move_it_with"),
                    12.0,
                    t.quiet,
                )
                .grow(1.0)
                .shrink()
                .wrap(),
            )
            .child(button(
                "bar-separator",
                tr!("settings.builder.add_separator"),
                t,
                |c, _| {
                    change(c, Dock::add_gap);
                },
            )),
    )
}

/// One item of the bar, which drags to another place. It is the `place`th in the list.
fn line(c: &Canvas, i: usize, place: usize, width: f32, t: &Area) -> El {
    let (item, shown) = c.dock.items[i];
    let lift = c.dock.lift.as_ref();
    let lifted = lift.is_some_and(|l| l.from == i);
    let slot = match lift {
        Some(l) if l.from < i && i <= l.to => place - 1,
        Some(l) if l.to <= i && i < l.from => place + 1,
        _ => place,
    };
    let y = match lift {
        Some(l) if lifted => place as f32 * LINE + l.by,
        _ => slot as f32 * LINE,
    };
    let id = item.id();
    let sign = match item {
        Item::Tool(tool) => icons::tool(tool),
        Item::Mind => &crate::tools::mind_map::ICON,
        Item::Undo => icons::UNDO,
        Item::Redo => icons::REDO,
        Item::Zoom => icons::ZOOM,
        Item::Gap(_) => icons::SEPARATOR,
    };
    let gap = matches!(item, Item::Gap(_));
    let what = match (gap, shown) {
        (true, _) => tr!("settings.builder.remove_separator").into(),
        (_, true) => tr!("settings.builder.hide_name", name = item.name()),
        (_, false) => tr!("settings.builder.show_name", name = item.name()),
    };
    let show = pressable(format!("bar-show-{id}"), what.clone(), t, move |c, _| {
        change(c, |dock| {
            if gap {
                dock.items.retain(|(other, _)| *other != item);
            } else if let Some((_, shown)) = dock.items.iter_mut().find(|(o, _)| *o == item) {
                *shown = !*shown;
            }
        });
    })
    .size(32.0, 32.0)
    .radius(SMALL)
    .center()
    .help(what)
    .child(icon(
        if gap {
            BIN
        } else if shown {
            icons::EYE
        } else {
            icons::EYE_OFF
        },
        14.0,
        t.icon.alpha(if shown { 0.9 } else { 0.5 }),
    ));
    let dim = if shown { 1.0 } else { 0.45 };
    let row = row()
        .key(format!("bar-item-{id}"))
        .role("listitem")
        .label(item.name())
        .focusable(true)
        .hit()
        .focus_ring(1.5, -1.5, t.focus)
        .cursor(dress(if lifted {
            Cursor::Grabbing
        } else {
            Cursor::Grab
        }))
        .absolute(0.0, 0.0)
        .size(width, LINE)
        .radius(SMALL)
        .pl(12.0)
        .pr(10.0)
        .gap(10.0)
        .items_center()
        .offset(0.0, y)
        .pixel_snap_offset(false)
        .hover_fill(t.control()[0])
        .hover_motion(HOVER, LEAVE)
        .on_drag(move |c: &mut Canvas, d: &mut Drag, _: &mut Tx| drag(c, i, d))
        .on_key(move |c: &mut Canvas, key: &rune::KeyEvent, _: &mut Tx| {
            let next = match key.key {
                rune::Key::Up if key.mods.alt => place.checked_sub(1),
                rune::Key::Down if key.mods.alt => Some(place + 1),
                _ => return false,
            };
            let Some(to) = next.and_then(|next| listed(c).get(next).copied()) else {
                return false;
            };
            change(c, |dock| {
                let item = dock.items.remove(i);
                dock.items.insert(to, item);
            });
            true
        })
        .child(icon(icons::GRIP, 13.0, t.quiet.alpha(0.7)))
        .child(icon(sign, 16.0, t.icon).opacity(dim).opacity_motion(LEAVE))
        .child(
            words(item.name(), 14.0, t.ink)
                .grow(1.0)
                .opacity(dim)
                .opacity_motion(LEAVE),
        )
        .child(show);
    if lifted {
        lifted_look(row, t)
    } else {
        row.offset_motion(GLIDE)
    }
}

/// Held up off the list, right under the pointer.
fn lifted_look(row: El, t: &Area) -> El {
    surfaces::floating(row, 14.0, t)
        .fill(t.raised)
        .border(1.0, t.line())
        .instant_changes()
}

fn drag(c: &mut Canvas, i: usize, d: &mut Drag) {
    let all = listed(c);
    let count = all.len();
    let Some(place) = all.iter().position(|one| *one == i) else {
        return;
    };
    match d.phase {
        Phase::Down => {}
        Phase::Move => {
            if c.dock.lift.is_none() && d.dy.abs() < 3.0 {
                return;
            }
            let top = -(place as f32) * LINE;
            let by = d.dy.clamp(top, top + (count - 1) as f32 * LINE);
            let to = ((place as f32 * LINE + by) / LINE).round().max(0.0) as usize;
            c.dock.lift = Some(Lift {
                from: i,
                to: all[to.min(count - 1)],
                by,
            });
        }
        Phase::Up => {
            let order = c.dock.order();
            if c.dock.lift.take().is_some() && !d.cancelled() {
                change(c, |dock| dock.items = order);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::window;
    use super::*;
    use crate::toolbar::dock::AUTO;
    use rune::{Env, Key, KeyEvent, Mods, Runtime};

    fn run(app: &mut Runtime<Canvas>) {
        for _ in 0..60 {
            app.frame(1.0 / 60.0);
        }
    }

    fn click(app: &mut Runtime<Canvas>, key: &str) {
        app.update(|_, tx| tx.scroll_into_view(key));
        run(app);
        let (x, y) = app.find(key).unwrap_or_else(|| panic!("no {key}"));
        app.pointer_move(x, y);
        app.pointer_down(x, y);
        app.pointer_up(x, y);
        run(app);
    }

    #[test]
    fn the_toolbar_is_built_in_the_settings() {
        for size in [(1200.0, 900.0), (480.0, 600.0)] {
            let mut app = Runtime::new(
                Canvas::default(),
                crate::canvas::window_view::view,
                size,
                Env::new(true, 1.0),
            );
            app.poll = Some(crate::canvas::frame_loop::poll);
            app.update(window::open);
            run(&mut app);
            click(&mut app, "app-tab-Toolbar");
            let first = app.state.dock.items[0];
            app.update(|_, tx| tx.scroll_into_view("bar-item-tool-text"));
            run(&mut app);
            let [x, y, _, h] = app.presented("bar-item-tool-pencil").unwrap().0;
            let from = [x + 60.0, y + h / 2.0];
            app.pointer_move(from[0], from[1]);
            app.pointer_down(from[0], from[1]);
            for i in 1..=8 {
                app.pointer_move(from[0], from[1] + 2.0 * h * i as f32 / 8.0);
                app.frame(1.0 / 60.0);
            }
            app.pointer_up(from[0], from[1] + 2.0 * h);
            run(&mut app);
            assert_eq!(app.state.dock.items[2], first, "{size:?}");
            assert!(app.state.dock.lift.is_none());

            app.update(|_, tx| tx.focus("bar-item-tool-pencil", true));
            run(&mut app);
            let alt = Mods {
                alt: true,
                ..Mods::NONE
            };
            app.key(KeyEvent {
                key: Key::Up,
                mods: alt,
            });
            run(&mut app);
            assert_eq!(app.state.dock.items[1], first);

            // The bar on the board shows it at once.
            assert!(app.presented("stage-tool-eraser").is_some());
            click(&mut app, "bar-show-tool-eraser");
            assert!(app.presented("stage-tool-eraser").is_none());
            let had = app.state.dock.items.len();
            click(&mut app, "bar-separator");
            assert_eq!(app.state.dock.items.len(), had + 1);
            click(&mut app, "bar-labels");
            click(&mut app, "bar-size");
            click(&mut app, "bar-size-2");
            assert!(app.state.dock.labels && app.state.dock.size == 2);
            let again = Dock::read(app.state.presets.prefs());
            assert_eq!(again.items, app.state.dock.items);

            click(&mut app, "app-reset-tab");
            let dock = &app.state.dock;
            assert!(!dock.rearranged() && !dock.labels && dock.size == AUTO);
            assert_eq!(dock.items[0], first);
        }
    }
}
