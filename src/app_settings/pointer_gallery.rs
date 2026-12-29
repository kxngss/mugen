//! Where pointers are picked by their pictures: what each is for along the top, and shelves of all
//! there are. A picture lends the pointer its look for as long as the pointer is over it.

use super::setting_list::Told;
use super::window::{Dialog, tell};
use super::{ENTRIES, Entry, Kind, Set};
use crate::canvas::Canvas;
use crate::interface::dialog_controls::{button, icon, idle};
use crate::interface::dialog_parts::{PANEL, SMALL, marked};
use crate::interface::motion::HOVER;
use crate::interface::panel_controls::pressable;
use crate::interface::pointers::{self, ALL, Look};
use crate::interface::theme::Theme;
use crate::interface::theme::area::Area;
use crate::interface::theme::pointer::FINISHES;
use crate::tools::Tool;
use rune::{Align, Color, Cursor, El, TextStyle, Tx, col, el, row, text};
use std::f32::consts::PI;

const GAP: f32 = 4.0;
/// Pictures of what a pointer is for, in a line of them.
const ROLES: f32 = 5.0;
/// The least width of a picture on a shelf.
const TILE: f32 = 72.0;

/// What the gallery is showing.
pub struct Gallery {
    /// The setting that is picked for.
    role: Set,
    /// The shelf, or none for all of them.
    shelf: Option<&'static str>,
    /// The finish of the pictures.
    finish: usize,
    /// What the pointer is over and looks like.
    trying: Option<Look>,
}

/// The setting for the pointer of `tool`.
pub fn role(tool: Tool) -> Set {
    match tool {
        Tool::Pencil => Set::PencilCursor,
        Tool::Eraser => Set::EraserCursor,
        Tool::Text => Set::TextCursor,
        Tool::Shapes => Set::ShapesCursor,
        Tool::Image | Tool::Audio => Set::ImageCursor,
        Tool::Data => Set::DataCursor,
        Tool::Math => Set::MathCursor,
        Tool::Hand | Tool::Laser => Set::HandCursor,
        Tool::Select => Set::ArrowCursor,
    }
}

/// The drawing that shows what each pointer is for.
const MATCHES: [(Set, &str); 10] = [
    (Set::ArrowCursor, "Modern"),
    (Set::ButtonCursor, "Pointing"),
    (Set::HandCursor, "Open hand"),
    (Set::PencilCursor, "Pencil"),
    (Set::EraserCursor, "Block"),
    (Set::TextCursor, "I-beam"),
    (Set::ShapesCursor, "Square"),
    (Set::ImageCursor, "Picture"),
    (Set::DataCursor, "Table"),
    (Set::MathCursor, "Formula"),
];

fn matches(finish: usize) -> impl Iterator<Item = (Set, f64)> {
    let look = move |(set, name)| Some((set, Look::named(name, finish)?.value()));
    MATCHES.into_iter().filter_map(look)
}

impl Gallery {
    pub fn role(&self) -> Set {
        self.role
    }

    pub fn of(role: Set) -> Self {
        let look = Look::of(super::get(role));
        let usual = match role {
            Set::ButtonCursor | Set::HandCursor => "Hands",
            Set::PencilCursor => "Pens",
            Set::EraserCursor => "Erasers",
            Set::TextCursor => "Text",
            Set::ShapesCursor | Set::ImageCursor | Set::DataCursor | Set::MathCursor => {
                "Crosshairs"
            }
            _ => "Arrows",
        };
        Self {
            role,
            shelf: Some(look.map_or(usual, |look| look.art().group)),
            // The most colourful one, until something else is picked.
            finish: look.map_or(FINISHES.len() - 1, |look| look.finish),
            trying: None,
        }
    }
}

fn change(c: &mut Canvas, change: impl FnOnce(&mut Gallery)) {
    tell(c, |d| change(&mut d.gallery));
}

/// What a pointer's setting holds, as a picture `side` points large.
pub fn pictured(entry: &Entry, side: f32, t: &Theme) -> El {
    match Look::of(super::get(entry.set)) {
        Some(look) => drawing(look, side),
        None => system(&entry.says(), side, t),
    }
}

fn drawing(look: Look, side: f32) -> El {
    el().size(side, side)
        .pixels(&pointers::picture(look, side))
        .a11y_hidden()
}

/// A pointer that is worn now, `side` points large.
pub fn worn(cursor: Cursor, side: f32, t: &Theme) -> El {
    let name = match cursor {
        Cursor::Hidden => return el(),
        Cursor::Default => "Arrow",
        Cursor::Pointer => "Pointing hand",
        Cursor::Grab | Cursor::Grabbing => "Hand",
        Cursor::Text => "Text cursor",
        _ => "",
    };
    match pointers::drawn(cursor) {
        Some(look) => drawing(look, side),
        None => system(name, side, t),
    }
}

/// One of the system's own pointers, which only the system can draw: a sign for it.
fn system(name: &str, side: f32, t: &Theme) -> El {
    let sign: &[&str] = match name {
        "Arrow" => &["M5 3l5.5 16 2.7-6.8L20 9.5z"],
        "Pointing hand" => &[
            "M22 14a8 8 0 0 1-8 8h-2c-2.8 0-4.5-.86-5.99-2.34l-3.6-3.6a2 2 0 0 1 2.83-2.82L7 15V4a2 2 0 1 1 4 0v7",
            "M11 11V9.5a1.9 1.9 0 0 1 3.7 0V11",
            "M14.7 11v-.5a1.9 1.9 0 0 1 3.7 0V12",
            "M18.4 12a1.8 1.8 0 0 1 3.6 0v2",
        ],
        "Hand" => &[
            "M18 11V6a2 2 0 0 0-4 0",
            "M14 10V4a2 2 0 0 0-4 0v2",
            "M10 10.5V6a2 2 0 0 0-4 0v8",
            "M18 8a2 2 0 1 1 4 0v6a8 8 0 0 1-8 8h-2c-2.8 0-4.5-.86-5.99-2.34l-3.6-3.6a2 2 0 0 1 2.83-2.82L7 15",
        ],
        "Brush outline" => &["M12 4.5a7.5 7.5 0 1 0 0 15 7.5 7.5 0 1 0 0-15z"],
        "Text cursor" => &[
            "M12 6v12",
            "M8 3.5c2.5 0 4 .8 4 2.5 0-1.7 1.5-2.5 4-2.5",
            "M8 20.5c2.5 0 4-.8 4-2.5 0 1.7 1.5 2.5 4 2.5",
        ],
        _ => &["M12 3v18", "M3 12h18"],
    };
    let drawn = side * 0.62;
    el().size(side, side)
        .center()
        .child(icon(sign, drawn, t.readout))
        .a11y_hidden()
}

/// A picture over its name, lit while it is the picked one.
fn tile(
    key: String,
    name: &'static str,
    picture: El,
    on: bool,
    [w, h]: [f32; 2],
    a: &Area,
    press: impl Fn(&mut Canvas, &mut Tx) + 'static,
) -> El {
    let words = text(name)
        .font(TextStyle::new(11.5, 500.0).tracking(-0.1))
        .color(if on { a.ink } else { a.quiet })
        .motion(HOVER.spring())
        .w(w - 4.0)
        .align(Align::Center)
        .truncate()
        .a11y_hidden();
    let tile = pressable(key, name, a, press)
        .role("radio")
        .checked(on)
        .size(w, h)
        .radius(PANEL)
        .child(
            col()
                .size(w, h)
                .items_center()
                .justify_center()
                .gap(6.0)
                .child(picture)
                .child(words),
        );
    marked(tile, on, a)
}

fn shelf(name: &'static str) -> El {
    row()
        .role("radiogroup")
        .label(name)
        .focus_group()
        .flex_wrap()
        .gap(GAP)
}

/// The gallery, `width` points wide. `stage` is where the pointer is tried.
pub fn view(c: &Canvas, dialog: &Dialog, width: f32, stage: El, a: &Area) -> El {
    let gallery = &dialog.gallery;
    let entry = gallery.role.entry();
    let each = ((width - (ROLES - 1.0) * GAP) / ROLES).floor();
    let roles = ENTRIES
        .iter()
        .filter(|e| matches!(e.kind, Kind::Pointer(_)))
        .map(|e| {
            let set = e.set;
            let picture = pictured(e, 34.0, a);
            let on = set == gallery.role;
            tile(
                e.key.to_owned(),
                crate::interface::i18n::label(e.name),
                picture,
                on,
                [each, 70.0],
                a,
                move |c, _| {
                    tell(c, |d| {
                        d.gallery = Gallery::of(set);
                    });
                    super::window::point(c, Told::Set(set));
                },
            )
        });
    let finish = gallery.finish;
    let every = button(
        "app-pointer-match",
        tr!("settings.gallery.match_every_tool"),
        a,
        move |c, _| {
            for (set, value) in matches(finish) {
                super::put(c, set, value);
            }
        },
    )
    .help(tr!("settings.gallery.a_pencil_for_the_pencil_an_eraser"));
    let matched = matches(finish).all(|(set, value)| super::get(set) == value);
    let role = gallery.role;
    let back = Told::Set(role).changed(c).then(|| {
        button(
            "app-pointer-usual",
            tr!("settings.gallery.back_to_the_usual"),
            a,
            move |c, _| {
                Told::Set(role).reset(c);
                tell(c, |d| d.gallery = Gallery::of(role));
            },
        )
    });
    col()
        .w(width)
        .gap(14.0)
        .child(
            shelf(tr!("settings.gallery.pointer_for"))
                .key("app-pointer-roles")
                .w(width)
                .children(roles),
        )
        .child(stage.radius(PANEL).clip_rounded(PANEL))
        .child(finishes(dialog, width, a))
        .child(
            col()
                .key("app-pointer-shelves")
                .w(width)
                .gap(10.0)
                .child(el().size(width, 1.0).fill(a.line()))
                .child(shelves(gallery, a).w(width))
                .child(tiles(gallery, entry, width, a).w(width)),
        )
        .child(
            row()
                .w(width)
                .gap(8.0)
                .flex_wrap()
                .child(idle(every, matched))
                .children(back),
        )
}

/// What the pointers can be made of.
fn finishes(dialog: &Dialog, width: f32, a: &Area) -> El {
    const MOST: f32 = 27.0;
    const BETWEEN: f32 = 2.0;
    let count = FINISHES.len() as f32;
    let side = ((width - (count - 1.0) * BETWEEN) / count).floor();
    let side = if side < 18.0 { MOST } else { side.min(MOST) };
    let swatches = FINISHES.iter().enumerate().map(|(i, (name, tones))| {
        let on = i == dialog.gallery.finish;
        let [light, body, deep, _] = tones.map(Color::srgb);
        let inner = side * 0.78;
        pressable(
            format!("app-finish-{i}"),
            crate::interface::i18n::label(name),
            a,
            move |c, _| {
                change(c, |g| g.finish = i);
                let role = c.app_settings.as_ref().map(|d| d.gallery.role);
                let worn = role.and_then(|set| Some((set, Look::of(super::get(set))?)));
                if let Some((set, look)) = worn {
                    super::put(c, set, Look { finish: i, ..look }.value());
                }
            },
        )
        .role("radio")
        .checked(on)
        .help(crate::interface::i18n::label(name))
        .size(side, side)
        .radius(side / 2.0)
        .center()
        .border(1.5, if on { a.ink } else { Color::TRANSPARENT })
        .child(
            el().size(inner, inner)
                .radius(inner / 2.0)
                .linear_gradient(PI * 0.75, [(0.0, light), (0.5, body), (1.0, deep)])
                .a11y_hidden(),
        )
    });
    shelf(tr!("settings.gallery.finish"))
        .key("app-finishes")
        .w(width)
        .gap(BETWEEN)
        .justify_between()
        .children(swatches)
}

/// The names of the shelves, in the order the drawings come in.
fn names() -> Vec<&'static str> {
    let mut names: Vec<&str> = ALL.iter().map(|art| art.group).collect();
    names.dedup();
    names
}

fn shelves(gallery: &Gallery, a: &Area) -> El {
    let all = [None].into_iter().chain(names().into_iter().map(Some));
    let all = shelf(tr!("settings.gallery.shelf"))
        .key("app-shelves")
        .children(all.map(|name| {
            let id = name.unwrap_or("All");
            let words = crate::interface::i18n::label(id);
            let on = name == gallery.shelf;
            let shelf = pressable(format!("app-shelf-{id}"), words, a, move |c, _| {
                change(c, |g| g.shelf = name);
            })
            .role("radio")
            .checked(on)
            .h(27.0)
            .px(9.0)
            .radius(SMALL)
            .child(
                text(words)
                    .font(TextStyle::new(12.5, 500.0))
                    .color(if on { a.ink } else { a.quiet })
                    .motion(HOVER.spring()),
            );
            marked(shelf, on, a)
        }));
    all.gap(2.0)
}

fn tiles(gallery: &Gallery, entry: &'static Entry, width: f32, a: &Area) -> El {
    let (set, now) = (entry.set, super::get(entry.set));
    let Kind::Pointer(plain) = entry.kind else {
        return el();
    };
    let across = ((width + GAP) / (TILE + GAP)).floor().max(1.0);
    let size = [((width - (across - 1.0) * GAP) / across).floor(), 74.0];
    let plain = plain.iter().enumerate().map(|(i, &name)| {
        let value = i as f64;
        let picture = system(name, 38.0, a);
        let key = format!("app-pointer-plain-{i}");
        tile(
            key,
            crate::interface::i18n::label(name),
            picture,
            now == value,
            size,
            a,
            move |c, _| {
                super::put(c, set, value);
            },
        )
        .help(tr!("settings.gallery.the_system_s_own"))
    });
    let drawn = ALL
        .iter()
        .enumerate()
        .filter(|(_, art)| gallery.shelf.is_none_or(|shelf| shelf == art.group))
        .map(|(i, art)| {
            let look = Look {
                art: i,
                finish: gallery.finish,
            };
            let key = format!("app-pointer-{i}");
            let picture = drawing(look, 38.0);
            let on = now == look.value();
            let tile = tile(
                key,
                crate::interface::i18n::label(art.name),
                picture,
                on,
                size,
                a,
                move |c, _| {
                    super::put(c, set, look.value());
                },
            )
            .on_hover_change(move |c: &mut Canvas, over, _: &mut Tx| {
                change(c, |g| {
                    if over {
                        g.trying = Some(look);
                    } else if g.trying == Some(look) {
                        g.trying = None;
                    }
                });
            });
            // Only the one under the pointer: the system keeps few pointers at a time.
            let tried = gallery.trying.filter(|trying| *trying == look);
            match tried.and_then(pointers::cursor) {
                Some(cursor) => tile.cursor(cursor),
                None => tile,
            }
        });
    shelf(tr!("settings.gallery.pointer"))
        .key("app-pointers")
        .children(plain.chain(drawn))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Cursor, Env, Runtime};

    #[test]
    fn a_picture_is_tried_picked_and_worn() {
        let size = (1200.0, 900.0);
        let mut app = Runtime::new(
            Canvas::default(),
            crate::canvas::window_view::view,
            size,
            Env::new(true, 1.0),
        );
        super::super::system_pointers();
        app.poll = Some(crate::canvas::frame_loop::poll);
        app.update(|c, tx| {
            super::super::window::open_at(c, super::super::Tab::Cursor, None, tx);
        });
        for _ in 0..60 {
            app.frame(1.0 / 60.0);
        }
        // It opens on the pencil, which is in hand.
        let (x, y) = app.find("app.cursor.arrow").unwrap();
        app.pointer_down(x, y);
        app.pointer_up(x, y);
        app.frame(1.0);
        // The first drawing, in the finish the shelves open with.
        let look = Look {
            art: 0,
            finish: FINISHES.len() - 1,
        };
        let (x, y) = app.find("app-pointer-0").unwrap();
        app.pointer_move(x, y);
        app.frame(1.0);
        app.pointer_move(x + 1.0, y);
        let tried = app.cursor();
        assert!(matches!(tried, Cursor::Image(_)), "{tried:?}");
        assert_eq!(super::super::get(Set::ArrowCursor), 0.0, "only tried");

        app.pointer_down(x, y);
        app.pointer_up(x, y);
        app.frame(1.0);
        assert_eq!(super::super::get(Set::ArrowCursor), look.value());

        // Another finish recolours it, and another size makes another picture of it.
        let (x, y) = app.find("app-finish-4").unwrap();
        app.pointer_down(x, y);
        app.pointer_up(x, y);
        app.frame(1.0);
        let gold = Look { finish: 4, ..look };
        assert_eq!(super::super::get(Set::ArrowCursor), gold.value());
        assert_eq!(app.cursor(), Cursor::Pointer, "buttons keep theirs");
        let worn = pointers::dress(Cursor::Default);
        assert!(matches!(worn, Cursor::Image(_)) && worn != tried);
    }

    #[test]
    fn every_tool_wears_its_match_on_the_board() {
        let mut app = Runtime::new(
            Canvas::default(),
            crate::canvas::window_view::view,
            (1200.0, 900.0),
            Env::new(true, 1.0),
        );
        super::super::system_pointers();
        app.poll = Some(crate::canvas::frame_loop::poll);
        app.update(|c, tx| {
            super::super::window::open_at(c, super::super::Tab::Cursor, None, tx);
        });
        for _ in 0..60 {
            app.frame(1.0 / 60.0);
        }
        let (x, y) = app.find("app-pointer-match").unwrap();
        app.pointer_down(x, y);
        app.pointer_up(x, y);
        app.update(super::super::window::close);
        for _ in 0..60 {
            app.frame(1.0 / 60.0);
        }
        // The laser's dot is its pointer.
        for tool in Tool::ALL.into_iter().filter(|tool| *tool != Tool::Laser) {
            app.update(|c, _| c.set_tool(tool));
            app.frame(1.0);
            app.pointer_move(600.0, 400.0);
            app.frame(1.0);
            app.pointer_move(601.0, 400.0);
            let (_, name) = MATCHES.into_iter().find(|m| m.0 == role(tool)).unwrap();
            let look = Look::named(name, FINISHES.len() - 1).unwrap();
            assert_eq!(Some(app.cursor()), pointers::cursor(look), "{name}");
        }
        assert_ne!(pointers::dress(Cursor::Move), Cursor::Move);
    }
}
