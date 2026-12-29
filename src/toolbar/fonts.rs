//! The font setting: the picked font in its own letters, and under it a list to search.

use super::controls::{RADIUS, ROW, TYPING, change};
use super::panel;
use crate::canvas::Canvas;
use crate::interface::icons;
use crate::interface::icons::line_icon;
use crate::interface::motion::{FOLD, HOVER, LEAVE, Paced};
use crate::interface::panel_controls::{
    CHECK, CHEVRON, hairline, open_line, picked_fill, pressable, well,
};
use crate::interface::surfaces::words;
use crate::interface::theme::Theme;
use crate::object::text;
use crate::tools::{Field, Value};
use rune::{
    Color, El, Family, GrowthSpec, Key, KeyEvent, ScrollSpec, TextEdit, TextStyle, Transition, Tx,
    col, row, text_input,
};
use std::f32::consts::PI;
use std::rc::Rc;

/// Height of a row in the list, and the most the list takes.
const LINE: f32 = 30.0;
const LIST_H: f32 = 248.0;
const PAD: f32 = 4.0;
/// Rows Page Up and Page Down move by.
const PAGE: isize = 7;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Row {
    Title(&'static str),
    Font { name: &'static str, recent: bool },
}

impl Row {
    fn font(self) -> Option<&'static str> {
        match self {
            Self::Title(_) => None,
            Self::Font { name, .. } => Some(name),
        }
    }

    fn key(self) -> String {
        match self {
            Self::Title(title) => format!("fonts-title-{title}"),
            Self::Font { name, recent: true } => format!("font-recent-{name}"),
            Self::Font { name, .. } => format!("font-{name}"),
        }
    }
}

/// What the list shows: the fonts a search finds, or the recent ones and then all.
fn rows(all: &[&'static str], recent: &[String], query: &str) -> Vec<Row> {
    let font = |recent| move |name| Row::Font { name, recent };
    if !query.is_empty() {
        return text::found(all, query)
            .into_iter()
            .map(font(false))
            .collect();
    }
    let recent: Vec<_> = recent
        .iter()
        .filter_map(|name| all.iter().copied().find(|font| font == name))
        .map(font(true))
        .collect();
    let every = all.iter().copied().map(font(false));
    if recent.is_empty() {
        return every.collect();
    }
    std::iter::once(Row::Title("Recent"))
        .chain(recent)
        .chain([Row::Title("All fonts")])
        .chain(every)
        .collect()
}

fn listed(c: &Canvas) -> Vec<Row> {
    let query = c.dock.font_search.text.trim();
    rows(text::fonts(), &c.kit.recent_fonts, query)
}

/// The row Enter picks: where the arrow keys went, else the best match, else the font in use.
fn at(c: &Canvas, rows: &[Row], now: &str) -> Option<usize> {
    let query = c.dock.font_search.text.trim();
    let moved = c.dock.font_at.as_ref().filter(|(of, _)| of == query);
    moved
        .map(|(_, i)| *i)
        .or_else(|| {
            let used = |row: &Row| row.font() == Some(now);
            query.is_empty().then(|| rows.iter().position(used))?
        })
        .or_else(|| rows.iter().position(|row| row.font().is_some()))
}

fn current(c: &Canvas, field: &Field) -> String {
    match (field.get)(&c.shown()) {
        Value::Text(name) => name,
        _ => String::new(),
    }
}

fn step(c: &mut Canvas, field: &Field, by: isize, tx: &mut Tx) {
    let rows = listed(c);
    let fonts: Vec<usize> = (0..rows.len())
        .filter(|&i| rows[i].font().is_some())
        .collect();
    let Some(from) = at(c, &rows, &current(c, field)) else {
        return;
    };
    let from = fonts.iter().position(|&i| i == from).unwrap_or(0);
    let to = fonts[from.saturating_add_signed(by).min(fonts.len() - 1)];
    c.dock.font_at = Some((c.dock.font_search.text.trim().to_owned(), to));
    tx.scroll_into_view_in(format!("fonts-{}", field.id), rows[to].key());
}

fn pick(c: &mut Canvas, field: &Field, name: &str, tx: &mut Tx) {
    c.kit.used_font(name);
    change(c, field, &Value::Text(name.to_owned()));
    c.dock.fonts = None;
    tx.focus(format!("set-{}", field.id), false);
}

fn sample(name: &str, family: Family, color: Color) -> El {
    rune::text(name)
        .font(TextStyle::new(13.5, 500.0).family(family))
        .color(color)
        .grow(1.0)
        .shrink()
        .truncate()
}

pub fn view(c: &Canvas, field: &'static Field, name: &str, width: f32) -> El {
    let t = c.theme();
    let open = c.dock.fonts == Some(field.id);
    let label = format!("{}: {name}", crate::interface::i18n::label(field.label));
    let head = pressable(format!("set-{}", field.id), label, t, move |c, tx| {
        c.dock.fonts = (!open).then_some(field.id);
        c.dock.font_search = TextEdit::default();
        c.dock.font_at = None;
        if !open {
            tx.focus_when_shown(format!("{TYPING}font"), false);
        }
    })
    .role("combobox")
    .expanded(open)
    .size(width, ROW)
    .px(10.0)
    .gap(8.0)
    .radius(RADIUS)
    .fill(well(t))
    .border(1.0, if open { open_line(t) } else { hairline(t) })
    .motion(HOVER.spring())
    .child(sample(name, text::family(name), t.ink))
    .child(
        line_icon(CHEVRON, 13.0, t.quiet)
            .rotate(if open { PI } else { 0.0 })
            .rotate_motion(FOLD),
    );
    col().child(head).child(
        col()
            .key(format!("fonts-fold-{}", field.id))
            .w(width)
            .pt(if open { 6.0 } else { 0.0 })
            .animated_height_auto(open, FOLD)
            .children(open.then(|| list(c, field, name, width))),
    )
}

fn list(c: &Canvas, field: &'static Field, name: &str, width: f32) -> El {
    let t = c.theme();
    let query = c.dock.font_search.text.trim();
    let rows: Rc<[Row]> = listed(c).into();
    let at = at(c, &rows, name);
    let search = row()
        .size(width, ROW)
        .px(10.0)
        .gap(7.0)
        .items_center()
        .child(line_icon(icons::SEARCH, 13.0, t.quiet))
        .child(
            text_input(&c.dock.font_search, TextStyle::new(12.5, 480.0))
                .single_line()
                .key(format!("{TYPING}font"))
                .label(tr!("toolbar.fonts.search_fonts"))
                .placeholder(
                    tr!(
                        "toolbar.fonts.search_count_fonts",
                        count = text::fonts().len()
                    ),
                    t.quiet,
                )
                .active_descendant(at.map(|i| rows[i].key()).unwrap_or_default())
                .color(t.ink)
                .grow(1.0)
                .on_edit(|c: &mut Canvas| &mut c.dock.font_search)
                .on_submit(move |c: &mut Canvas, tx: &mut Tx| {
                    let rows = listed(c);
                    let at = self::at(c, &rows, &current(c, field));
                    if let Some(name) = at.and_then(|i| rows[i].font()) {
                        pick(c, field, name, tx);
                    }
                })
                .on_key_preview(move |c: &mut Canvas, key: &KeyEvent, tx: &mut Tx| {
                    match key.key {
                        Key::Escape => panel::escape(c, tx),
                        Key::Up => step(c, field, -1, tx),
                        Key::Down => step(c, field, 1, tx),
                        Key::PageUp => step(c, field, -PAGE, tx),
                        Key::PageDown => step(c, field, PAGE, tx),
                        _ => return false,
                    }
                    true
                }),
        );
    let body = if rows.is_empty() {
        words(
            tr!("toolbar.fonts.no_font_matches_query", query = query),
            12.5,
            t.quiet,
        )
        .key("no-font")
        .px(10.0)
        .pb(10.0)
    } else {
        let height = (rows.len() as f32 * LINE + 2.0 * PAD).min(LIST_H);
        // It opens with the font in use in the middle, and each search at its best match.
        let above = at.unwrap_or(0) as f32 * LINE + PAD - (height - LINE) / 2.0;
        let key = format!("fonts-list-{query}");
        let (keys, now) = (rows.clone(), name.to_owned());
        col()
            .key(key.clone())
            .on_mount(move |_: &mut Canvas, tx: &mut Tx| {
                tx.scroll_to_y(key.clone(), above.max(0.0));
            })
            .role("listbox")
            .label(crate::interface::i18n::label(field.label))
            .size(width, height)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .scroll_edge_fade(12.0)
            .child(
                // Only the rows in sight are made, so only their fonts are loaded.
                col()
                    .key("fonts-rows")
                    .w(width)
                    .padding(PAD)
                    .growth(GrowthSpec::default())
                    .virtual_rows(
                        rows.len(),
                        LINE,
                        move |_: &Canvas, i| keys[i].key().into(),
                        move |c: &Canvas, i| {
                            line(c.theme(), field, rows[i], &now, at == Some(i), width)
                        },
                    ),
            )
    };
    let setting = format!("row-{}", field.id);
    col()
        .key(format!("fonts-{}", field.id))
        // The panel glides along as the list folds out, until all of it shows.
        .on_mount(move |_: &mut Canvas, tx: &mut Tx| tx.scroll_center(setting.clone()))
        .w(width)
        .radius(RADIUS)
        .fill(well(t))
        .border(1.0, hairline(t))
        .transition(Transition::opacity().paced(FOLD, LEAVE))
        .child(search)
        .child(body)
}

fn line(t: &Theme, field: &'static Field, line: Row, now: &str, at: bool, width: f32) -> El {
    let size = [width - 2.0 * PAD, LINE];
    let name = match line {
        Row::Title(title) => {
            return row()
                .size(size[0], size[1])
                .px(8.0)
                .items_center()
                .child(words(crate::interface::i18n::label(title), 11.5, t.quiet).role("heading"));
        }
        Row::Font { name, .. } => name,
    };
    let picked = name == now;
    let item = pressable(line.key(), name, t, move |c, tx| pick(c, field, name, tx))
        .role("option")
        // The search field keeps the keyboard, and its arrow keys walk the list.
        .focusable(false)
        .checked(picked)
        .size(size[0], size[1])
        .px(8.0)
        .gap(8.0)
        .radius(RADIUS - 3.0)
        .child(sample(
            name,
            text::listed(name),
            if picked || at { t.ink } else { t.icon },
        ))
        .children(picked.then(|| line_icon(CHECK, 13.0, t.ink)));
    if at {
        item.fill(picked_fill(t)[0])
    } else {
        item
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_fonts_come_first_and_a_search_ranks_names() {
        let all = ["Inter", "Arial", "Noto Sans", "PT Sans", "Sansita"];
        let recent = ["PT Sans".to_owned(), "Removed".to_owned()];
        let shown = rows(&all, &recent, "");
        assert_eq!(shown[0], Row::Title("Recent"));
        assert_eq!(shown[1].font(), Some("PT Sans"));
        assert_eq!(shown[2], Row::Title("All fonts"));
        assert_eq!(shown.len(), 3 + all.len());
        assert_eq!(rows(&all, &[], "").len(), all.len());

        let names = |query| -> Vec<_> {
            let rows = rows(&all, &recent, query);
            rows.into_iter().filter_map(Row::font).collect()
        };
        assert_eq!(names("sans"), ["Sansita", "Noto Sans", "PT Sans"]);
        assert_eq!(names("sans no"), ["Noto Sans"]);
        assert_eq!(names("RIAL"), ["Arial"]);
        assert!(names("zzz").is_empty());
    }
}
