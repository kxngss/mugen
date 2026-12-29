//! Where you are: a search over everything, the areas with their icons, the categories of the open
//! one, and what is changed.

use super::Tab;
use super::area_face::Face;
use super::categories::SEARCH as LENS;
use super::rows::listed;
use super::setting_list::{Cat, Told, changed};
use super::window::{Dialog, SEARCH, Sizes, go, jump, tell};
use crate::canvas::Canvas;
use crate::interface::dialog_controls::icon;
use crate::interface::dialog_parts::{FIELD, PANEL, SMALL, framed, marked};
use crate::interface::motion::{BRANCH, HOVER, LEAVE, MARK};
use crate::interface::panel_controls::{label, pressable};
use crate::interface::theme::area::Area;
use rune::{
    Color, El, Key, KeyEvent, ScrollSpec, TextEdit, TextStyle, Tx, col, el, text, text_input,
};

const AREA: f32 = 36.0;
const TWIG: f32 = 28.0;
/// Room under the last category.
const AFTER: f32 = 8.0;
/// An area's icon, and where it and its name begin. The categories line up with the name.
const SIGN: f32 = 18.0;
const INSET: f32 = 10.0;
const WORDS: f32 = INSET + SIGN + 10.0;

pub fn view(c: &Canvas, dialog: &Dialog, a: &Area, sizes: &Sizes) -> El {
    let slim = sizes.slim;
    let [left, right] = if slim { [7.0; 2] } else { [16.0, 10.0] };
    let inner = sizes.nav - left - right;
    // The search is as high up as the title beside it, and the areas begin where the settings do.
    let top = (sizes.head() - FIELD) / 2.0;
    let count: usize = Tab::ALL.into_iter().map(|tab| changed(c, tab)).sum();
    let tree = col()
        .key("app-tabs")
        .role("tree")
        .label(tr!("settings.title"))
        .w(inner)
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .on_key(|_: &mut Canvas, ev: &KeyEvent, tx: &mut Tx| {
            match ev.key {
                Key::Up => tx.focus_previous_in("app-tabs", true),
                Key::Down => tx.focus_next_in("app-tabs", true),
                _ => return false,
            }
            true
        })
        .children(Tab::shown().flat_map(|tab| {
            let branch = (!slim).then(|| branch(c, dialog, tab, inner, a));
            [area(c, dialog, tab, inner, slim, a)]
                .into_iter()
                .chain(branch)
        }));
    col()
        .key("app-rail")
        .size(sizes.nav, sizes.height)
        .pl(left)
        .pr(right)
        .pt(top)
        .pb(if slim { 12.0 } else { 16.0 })
        .child(if slim {
            // The search itself is drawn over the window.
            el().size(inner, top + FIELD)
        } else {
            col().h(top + FIELD).child(field(dialog, inner, a))
        })
        .child(tree)
        .children((!c.presets.stored()).then(|| {
            label(
                tr!("settings.nav.the_last_change_could_not_be_saved"),
                12.0,
                a.warning,
            )
            .role("status")
            .w(inner)
            .wrap()
            .padding(8.0)
        }))
        .children((count > 0 || dialog.changes).then(|| all_changed(dialog, count, inner, slim, a)))
}

/// The search in a slim window: an icon, which opens over the window while it is typed in.
pub fn search(dialog: &Dialog, a: &Area, sizes: &Sizes) -> El {
    let open = dialog.searching;
    let width = if open { sizes.width - 74.0 } else { 44.0 };
    let field = field(dialog, width, a);
    let field = if open { field.fill(a.raised) } else { field };
    let top = (sizes.head() - FIELD) / 2.0;
    el().absolute(if open { 10.0 } else { 7.0 }, top)
        .child(field)
}

fn field(dialog: &Dialog, width: f32, a: &Area) -> El {
    let closed = width < 60.0;
    let x = if closed { 14.5 } else { 11.0 };
    framed(el().size(width, FIELD), dialog.searching, true, a)
        .motion(HOVER.spring())
        .child(
            icon(LENS, 15.0, a.quiet)
                .absolute(x, (FIELD - 15.0) / 2.0)
                .a11y_hidden(),
        )
        .child(
            text_input(&dialog.search, TextStyle::new(13.5, 500.0))
                .single_line()
                .key(SEARCH)
                .label(tr!("settings.nav.search_settings"))
                .placeholder(tr!("common.search"), a.quiet)
                .absolute(if closed { 0.0 } else { 26.0 }, 0.0)
                .size(if closed { width } else { width - 38.0 }, FIELD)
                .padding(9.0)
                .color(a.ink)
                .opacity(if closed { 0.0 } else { 1.0 })
                .on_focus_change(|c: &mut Canvas, focused, _: &mut Tx| {
                    tell(c, |d| d.searching = focused);
                })
                .on_edit(|c: &mut Canvas| {
                    // Closing takes the focus from the field once the window is gone.
                    match &mut c.app_settings {
                        Some(dialog) => &mut dialog.search,
                        None => c.app_shell.left(|d| &mut d.search),
                    }
                }),
        )
}

fn dot(a: &Area) -> El {
    el().size(6.0, 6.0).radius(3.0).fill(a.accent)
}

fn row_height(title: &str, width: f32, font: f32, min: f32) -> f32 {
    let room = (width - WORDS - 28.0).max(1.0);
    let (_, height) = rune::text::measure(title, &[], TextStyle::new(font, 600.0), Some(room));
    min.max(height.ceil() + 6.0)
}

fn area(c: &Canvas, dialog: &Dialog, tab: Tab, width: f32, slim: bool, a: &Area) -> El {
    let open = dialog.face() == Face::Area(tab);
    let count = changed(c, tab);
    // While something is looked for, areas without any of it stand back.
    let none = !matches!(dialog.face(), Face::Area(_))
        && !listed(c, dialog).iter().any(|((one, _), _)| *one == tab);
    let title = crate::interface::i18n::label(tab.name());
    let words = if count > 0 {
        tr!(
            "settings.nav.name_count_changed",
            name = title,
            count = count
        )
    } else {
        title.into()
    };
    let sign = icon(
        Face::Area(tab).icon(),
        SIGN,
        if open { a.accent } else { a.icon },
    );
    let button = pressable(format!("app-tab-{}", tab.name()), words, a, move |c, _| {
        go(c, tab);
    })
    .role("treeitem")
    .expanded(open)
    .hover_group()
    .size(
        width,
        if slim {
            AREA
        } else {
            row_height(title, width, 14.0, AREA)
        },
    )
    .radius(PANEL)
    .opacity(if none { 0.35 } else { 1.0 })
    .opacity_motion(HOVER);
    let button = marked(button, open, a);
    let mark = (count > 0 && !open).then(|| dot(a));
    if slim {
        let button = button.help(title).center().child(sign);
        return button.children(mark.map(|dot| dot.absolute(width - 11.0, 5.0)));
    }
    button
        .pl(INSET)
        .pr(12.0)
        .gap(WORDS - INSET - SIGN)
        .child(sign)
        .child(
            text(title)
                .font(TextStyle::new(14.0, if open { 600.0 } else { 500.0 }))
                .color(if open { a.ink } else { a.readout })
                .group_color(a.ink)
                .group_motion(HOVER, LEAVE)
                .grow(1.0)
                .shrink()
                .wrap(),
        )
        .children(mark)
}

/// The categories of an area on a stem, with a marker at the one at hand. They unfold as it opens.
fn branch(c: &Canvas, dialog: &Dialog, tab: Tab, width: f32, a: &Area) -> El {
    let open = dialog.face() == Face::Area(tab);
    let mut cats: Vec<&'static str> = Told::of(tab).map(|told| told.cat().1).collect();
    cats.dedup();
    let heights: Vec<_> = cats
        .iter()
        .map(|cat| row_height(crate::interface::i18n::label(cat), width, 13.0, TWIG))
        .collect();
    let high: f32 = heights.iter().sum();
    let at = cats.iter().position(|one| dialog.cat == Some((tab, *one)));
    let twigs = cats.iter().zip(&heights).map(|(&name, &height)| {
        let cat: Cat = (tab, name);
        let here = open && dialog.cat == Some(cat);
        let new = Told::of(tab).any(|told| told.cat() == cat && told.changed(c));
        pressable(
            format!("app-cat-{}-{name}", tab.name()),
            crate::interface::i18n::label(name),
            a,
            move |c, tx| {
                jump(c, cat, tx);
            },
        )
        .checked(here)
        .hover_group()
        .size(width, height)
        .radius(SMALL)
        .pl(WORDS)
        .pr(12.0)
        .gap(8.0)
        .hover_fill(Color::TRANSPARENT)
        .press_fill(Color::TRANSPARENT)
        .child(
            text(crate::interface::i18n::label(name))
                .font(TextStyle::new(13.0, if here { 600.0 } else { 480.0 }))
                .color(if here { a.ink } else { a.quiet })
                .group_color(a.ink)
                .group_motion(HOVER, LEAVE)
                .grow(1.0)
                .shrink()
                .wrap(),
        )
        .children(new.then(|| dot(a)))
    });
    let stem = el()
        .absolute(INSET + SIGN / 2.0, 6.0)
        .size(1.0, high - 12.0)
        .fill(a.track());
    let mark = el()
        .key("app-mark")
        .absolute(INSET + SIGN / 2.0 - 0.5, 6.0)
        .size(2.0, at.map_or(TWIG, |i| heights[i]) - 12.0)
        .radius(1.0)
        .fill(a.accent)
        .offset(0.0, heights[..at.unwrap_or(0)].iter().sum())
        .offset_motion(MARK)
        .pixel_snap_offset(false)
        .opacity(if at.is_some() { 1.0 } else { 0.0 });
    let all = col()
        .size(width, high + AFTER)
        .child(stem)
        .child(mark)
        .children(twigs);
    let whole = el()
        .key(format!("app-branch-{}", tab.name()))
        .w(width)
        .animated_height_auto(open, BRANCH)
        .child(all);
    if open {
        whole
    } else {
        whole.inert().a11y_hidden()
    }
}

/// Lists what is changed in all areas, or goes back.
fn all_changed(dialog: &Dialog, count: usize, width: f32, slim: bool, a: &Area) -> El {
    let on = dialog.changes;
    let button = pressable(
        "app-changed",
        tr!("settings.nav.count_changed", count = count),
        a,
        |c, _| {
            tell(c, |d| {
                d.changes = !d.changes;
                d.search = TextEdit::default();
            });
        },
    )
    .checked(on)
    .size(width, 34.0)
    .radius(PANEL);
    let button = marked(button, on, a);
    if slim {
        return button
            .center()
            .help(tr!("settings.nav.count_changed", count = count))
            .child(dot(a));
    }
    button.px(12.0).gap(11.0).child(dot(a)).child(label(
        tr!("settings.nav.count_changed", count = count),
        13.0,
        a.readout,
    ))
}
