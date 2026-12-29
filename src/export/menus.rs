//! The lists that hang from the preset and the sheet size.

use super::choices::{Preset, named, remove, restore, saved, starters};
use super::option_cards::{name_buttons, name_field};
use super::{Dialog, Menu, choose, start_naming, tell};
use crate::app::features::owners::Owned;
use crate::canvas::Canvas;
use crate::interface::dialog_controls::{button, icon, icon_button};
use crate::interface::dialog_parts::{SMALL, item};
use crate::interface::panel_controls::{BIN, CHECK, PENCIL, label};
use crate::interface::theme::area::Area;
use crate::pages::page_settings::menus::outline;
use crate::pages::paper::FORMATS;
use rune::{El, ScrollSpec, TextStyle, Tx, col, el, row, text};

const ROW: f32 = 38.0;
const TALL: f32 = 50.0;
const TITLE: f32 = 30.0;
/// Around the lines.
const EDGE: f32 = 5.0;
/// Tallest a list gets before it scrolls.
const LIMIT: f32 = 392.0;

fn title(words: &'static str, a: &Area) -> El {
    row()
        .h(TITLE)
        .px(11.0)
        .items_center()
        .child(label(words, 12.0, a.quiet))
}

fn check(on: bool, a: &Area) -> El {
    let mark = el().size(16.0, 16.0);
    if on {
        mark.child(icon(CHECK, 16.0, a.accent))
    } else {
        mark
    }
}

fn list(width: f32, height: f32, rows: Vec<El>) -> El {
    col()
        .role("listbox")
        .focus_group()
        .key("menu-list")
        .size(width, (height + 2.0 * EDGE).min(LIMIT))
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_edge_fade(24.0)
        .child(col().w(width).padding(EDGE).children(rows))
}

fn done(c: &mut Canvas, menu: Menu, tx: &mut Tx) {
    tell(c, |dialog| dialog.menu = None);
    tx.focus(menu.key(), tx.focus_visible());
}

fn words(name: &str, about: &str, a: &Area) -> El {
    col()
        .grow(1.0)
        .shrink()
        .gap(2.0)
        .child(
            text(name.to_owned())
                .font(TextStyle::new(13.5, 520.0))
                .color(a.ink)
                .truncate(),
        )
        .child(label(about, 12.0, a.quiet).truncate())
}

pub fn sheets(dialog: &Dialog, width: f32, a: &Area) -> El {
    let on = dialog.choices.sheet;
    let line = |i: usize, name: &str, picture: El, detail: String| {
        let pick = move |c: &mut Canvas, tx: &mut Tx| {
            choose(c, |choices| choices.sheet = i);
            done(c, Menu::Sheet, tx);
        };
        item(format!("export-size-{i}"), name, i == on, ROW, a, pick)
            .child(picture)
            .child(
                text(name.to_owned())
                    .font(TextStyle::new(13.5, 520.0))
                    .color(a.ink)
                    .grow(1.0),
            )
            .child(label(detail, 12.0, a.quiet))
            .child(check(i == on, a))
    };
    let blank = || el().size(24.0, 24.0);
    let mut rows = vec![line(
        0,
        tr!("export.groups.as_the_page"),
        blank(),
        String::new(),
    )];
    let mut height = 2.0 * ROW;
    let mut group = "";
    for (i, format) in FORMATS.iter().enumerate() {
        if format.group != group {
            group = format.group;
            rows.push(title(group, a));
            height += TITLE;
        }
        let [w, h] = format.size;
        let detail = format!("{w} × {h} {}", format.unit.name());
        let picture = outline(format.size, i + 1 == on, a);
        rows.push(line(i + 1, format.name, picture, detail));
        height += ROW;
    }
    rows.push(title(tr!("export.menus.your_own"), a));
    rows.push(line(
        FORMATS.len() + 1,
        tr!("settings.custom_size"),
        blank(),
        String::new(),
    ));
    list(width, height + TITLE, rows)
}

pub fn presets(c: &Canvas, dialog: &Dialog, width: f32, a: &Area) -> El {
    let own = saved(c.presets.prefs());
    let on = named(c.presets.prefs(), &dialog.choices).map(|p| p.name);
    let mut rows = Vec::new();
    let mut height = 0.0;
    if !own.is_empty() || dialog.removed.is_some() {
        rows.push(title(tr!("export.menus.yours"), a));
        height += TITLE;
    }
    // One for a kind of file that is off waits for it.
    let usable = |(_, preset): &(usize, &Preset)| preset.choices.format.allowed();
    for (i, preset) in own.iter().enumerate().filter(usable) {
        height += TALL;
        let naming = dialog.naming.as_ref().filter(|n| n.index == Some(i));
        rows.push(match naming {
            Some(naming) => row()
                .key("export-preset-renaming")
                .h(TALL)
                .px(4.0)
                .gap(4.0)
                .items_center()
                .child(name_field(naming, width - 2.0 * EDGE - 8.0 - 72.0, a))
                .children(name_buttons(32.0, a)),
            None => row()
                .hover_group()
                .items_center()
                .h(TALL)
                .child(
                    line(format!("export-preset-{i}"), preset, on.as_ref(), a)
                        .grow(1.0)
                        .shrink(),
                )
                .child(actions(i, &preset.name, a)),
        });
    }
    if let Some((_, preset)) = &dialog.removed {
        height += ROW;
        rows.push(deleted(preset, a));
    }
    rows.push(title(tr!("export.menus.from_mugen"), a));
    height += TITLE;
    for (i, preset) in starters().iter().enumerate().filter(usable) {
        height += TALL;
        // One of the user's with the same name is another one.
        let on = on
            .as_ref()
            .filter(|name| own.iter().all(|p| p.name != **name));
        rows.push(line(format!("export-starter-{i}"), preset, on, a));
    }
    list(width, height, rows)
}

/// A preset's name and what it is for.
fn line(key: String, preset: &Preset, on: Option<&String>, a: &Area) -> El {
    let on = on == Some(&preset.name);
    let choices = preset.choices.clone();
    let take = move |c: &mut Canvas, tx: &mut Tx| {
        tell(c, |dialog| {
            let now = &dialog.choices;
            // Which pages and what the document is about stay as they are.
            dialog.choices = super::Choices {
                which: now.which,
                range: now.range.clone(),
                title: now.title.clone(),
                author: if choices.author.is_empty() {
                    now.author.clone()
                } else {
                    choices.author.clone()
                },
                subject: now.subject.clone(),
                keywords: now.keywords.clone(),
                ..choices.clone()
            };
            let margins = dialog.choices.margins;
            dialog.linked = margins.iter().all(|m| *m == margins[0]);
            dialog.naming = None;
        });
        done(c, Menu::Presets, tx);
    };
    item(key, &preset.name, on, TALL, a, take)
        .child(words(&preset.name, &preset.about, a))
        .child(check(on, a))
}

/// What can be done to one of the user's, clearer while the pointer or keyboard is there.
fn actions(i: usize, name: &str, a: &Area) -> El {
    row()
        .pr(6.0)
        .group_opacity(0.45, 1.0)
        .child(icon_button(
            format!("export-preset-rename-{i}"),
            tr!("export.menus.rename_name", name = name),
            PENCIL,
            [30.0, 16.0],
            a,
            move |c, tx| start_naming(c, Some(i), tx),
        ))
        .child(icon_button(
            format!("export-preset-delete-{i}"),
            tr!("export.menus.delete_name", name = name),
            BIN,
            [30.0, 16.0],
            a,
            move |c, _| {
                let removed = remove(c.presets.prefs_mut(), i);
                tell(c, |dialog| {
                    dialog.naming = None;
                    dialog.removed = removed;
                });
            },
        ))
}

fn deleted(preset: &Preset, a: &Area) -> El {
    let undo = button("export-preset-undo", tr!("edit.undo"), a, |c, _| {
        let removed = c.export.as_mut().and_then(|dialog| dialog.removed.take());
        if let Some(removed) = removed {
            restore(c.presets.prefs_mut(), removed);
        }
    })
    .label(tr!("export.menus.undo_deleting_the_preset"));
    row()
        .key("export-preset-removed")
        .role("status")
        .h(ROW)
        .px(12.0)
        .gap(8.0)
        .items_center()
        .child(
            label(
                tr!("export.menus.deleted_name", name = preset.name),
                12.5,
                a.quiet,
            )
            .grow(1.0)
            .shrink()
            .truncate(),
        )
        .child(undo.h(28.0).px(10.0).radius(SMALL))
}
