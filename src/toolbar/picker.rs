//! Picking a shape: all of them by category, with a search.

use super::controls::{RADIUS, TYPING};
use crate::app::features;
use crate::app::features::owners::Owned;
use crate::app_settings::Set;
use crate::canvas::Canvas;
use crate::interface::icons;
use crate::interface::icons::line_icon;
use crate::interface::motion::{self, GLIDE, HOVER, LEAVE, PRESS, Paced, RELEASE, STAGGER};
use crate::interface::panel_controls::{hairline, picked_fill, pressable, well};
use crate::interface::pointers::dress;
use crate::interface::surfaces::words;
use crate::object::shape::{CATALOG, Category, Entry, found, known, picture};
use crate::tools::{Value, field};
use rune::{
    Cursor, El, Key, KeyEvent, ScrollSpec, TextStyle, Transition, Tx, col, el, memo, row,
    text_input,
};

const CELL: [f32; 2] = [42.0, 38.0];
const GAP: f32 = 4.0;
fn pick(c: &mut Canvas, id: &str) {
    if let Some(field) = field("shapes.kind") {
        c.set_tool_value(field, &Value::Text(id.to_owned()));
        c.settle_tools();
    }
}

/// The shapes a search finds, of the kinds that are on.
fn hits(query: &str) -> Vec<&'static Entry> {
    let all = found(query).into_iter();
    all.filter(|entry| entry.category.allowed()).collect()
}

fn favor(c: &mut Canvas, id: &str) {
    c.kit.favor(id);
    c.settle_tools();
}

fn cell(c: &Canvas, group: &str, entry: &'static Entry, picked: bool, order: usize) -> El {
    let t = c.theme();
    let loved = c.kit.favorites.iter().any(|id| id == entry.id);
    let color = if picked { t.ink } else { t.icon };
    let key = format!("shape-{group}-{}", entry.id);
    let picture = memo(format!("{key}-picture"), picked, move || {
        el().size(26.0, 22.0)
            .shape(picture(entry, [26.0, 22.0], color, 1.4))
            .a11y_hidden()
    });
    let love = if loved {
        tr!("toolbar.picker.remove_from_favourites")
    } else {
        tr!("toolbar.picker.add_to_favourites")
    };
    let favors = features::places::has("shape-favorite");
    let button = pressable(
        key.clone(),
        crate::interface::i18n::label(entry.name),
        t,
        move |c, _| pick(c, entry.id),
    )
    .role("option")
    .checked(picked)
    .size(CELL[0], CELL[1])
    .center()
    .radius(RADIUS)
    .fill(if picked {
        picked_fill(t)[0]
    } else {
        well(t).alpha(0.0)
    })
    .motion(HOVER.spring())
    .hover_group()
    .press_scale(0.92)
    .press_motion(PRESS, RELEASE)
    .help(crate::interface::i18n::label(entry.name))
    .transition(
        Transition::offset(0.0, 6.0)
            .combined(Transition::opacity())
            .paced(GLIDE, LEAVE),
    )
    .enter_delay(motion::delay(
        Set::Tray,
        STAGGER * 0.5 * order.min(14) as f32,
    ))
    .child(picture);
    if !favors {
        return button;
    }
    button
        .help_row(tr!("toolbar.picker.f_to_keep_as_a_favourite"))
        .on_key(move |c: &mut Canvas, key: &KeyEvent, _: &mut Tx| {
            let love = matches!(&key.key, Key::Text(text) if text.eq_ignore_ascii_case("f"));
            if love {
                favor(c, entry.id);
            }
            love
        })
        .child(
            el().key(format!("{key}-love"))
            .role("button")
            .label(love)
            .absolute(CELL[0] - 16.0, 0.0)
            .size(16.0, 16.0)
            .center()
            .hit()
            .cursor(dress(Cursor::Pointer))
            .group_opacity(if loved { 0.9 } else { 0.0 }, if loved { 1.0 } else { 0.5 })
            .group_motion(HOVER, LEAVE)
            .press_scale(0.7)
            .press_motion(PRESS, RELEASE)
            .on_press(move |c: &mut Canvas| favor(c, entry.id))
            .child(line_icon(icons::STAR, 10.0, t.ink)),
    )
}

fn grid(c: &Canvas, title: &'static str, entries: Vec<&'static Entry>, on: &str, width: f32) -> El {
    let t = c.theme();
    col()
        .key(format!("shapes-{title}"))
        .gap(5.0)
        .child(words(crate::interface::i18n::label(title), 11.5, t.quiet).role("heading"))
        .child(
            row()
                .role("listbox")
                .label(crate::interface::i18n::label(title))
                .focus_group()
                .w(width)
                .flex_wrap()
                .gap(GAP)
                .children(
                    entries
                        .into_iter()
                        .enumerate()
                        .map(|(i, entry)| cell(c, title, entry, entry.id == on, i)),
                ),
        )
}

pub fn view(c: &Canvas, on: &str, width: f32) -> El {
    let t = c.theme();
    let query = c.dock.shape_search.text.trim();
    let search = row()
        .size(width, 32.0)
        .px(9.0)
        .gap(7.0)
        .items_center()
        .radius(RADIUS)
        .fill(well(t))
        .border(1.0, hairline(t))
        .child(line_icon(icons::SEARCH, 14.0, t.quiet))
        .child(
            text_input(&c.dock.shape_search, TextStyle::new(12.5, 480.0))
                .single_line()
                .key(format!("{TYPING}shape"))
                .label(tr!("toolbar.picker.search_shapes"))
                .placeholder(tr!("toolbar.picker.search_shapes"), t.quiet)
                .color(t.ink)
                .grow(1.0)
                .on_edit(|c: &mut Canvas| &mut c.dock.shape_search)
                .on_submit(|c: &mut Canvas, _: &mut Tx| {
                    if let Some(first) = hits(c.dock.shape_search.text.trim()).first() {
                        pick(c, first.id);
                    }
                }),
        );
    let inner = width - 10.0;
    let mut groups = Vec::new();
    if query.is_empty() {
        let kept = |ids: &[String]| {
            let all = ids.iter().filter_map(|id| known(id));
            all.filter(|entry| entry.category.allowed()).collect::<Vec<_>>()
        };
        let favors = features::places::has("shape-favorite");
        for (title, ids, shows) in [
            ("Recent", &c.kit.recent, true),
            ("Favourites", &c.kit.favorites, favors),
        ] {
            let entries = kept(ids);
            if shows && !entries.is_empty() {
                groups.push(grid(c, title, entries, on, inner));
            }
        }
        for category in Category::ALL.into_iter().filter(Owned::allowed) {
            let entries = CATALOG.iter().filter(|e| e.category == category).collect();
            groups.push(grid(c, category.name(), entries, on, inner));
        }
    } else {
        let entries = hits(query);
        groups.push(if entries.is_empty() {
            words(
                tr!("toolbar.picker.no_shape_matches_query", query = query),
                12.5,
                t.quiet,
            )
            .key("no-shape")
        } else {
            grid(c, "Found", entries, on, inner)
        });
    }
    col().w(width).gap(8.0).child(search).child(
        col()
            .key("shape-list")
            .size(width, 236.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .scroll_edge_fade(20.0)
            .child(col().py(4.0).gap(12.0).children(groups)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picked_shape_is_drawn_next() {
        let mut c = Canvas::default();
        pick(&mut c, "ellipse");
        assert_eq!(c.kit.now.shapes.kind, "ellipse");
        pick(&mut c, "no such shape");
        assert_eq!(c.kit.now.shapes.kind, "ellipse");
    }
}
