//! The bar with the pages: showing, renaming, reordering and deleting them, and the menu of each.

use super::page_thumbnail::thumbnail;
use super::page_tint;
use crate::app::features;
use crate::app_settings::Set;
use crate::canvas::window_view::slide;
use crate::canvas::{Canvas, Page};
use crate::commands::key_bindings::{self, Command};
use crate::interface::icons::line_icon;
use crate::interface::layout::{self, Scale};
use crate::interface::menu_parts::{DELETE, DOTS, PLUS, button, menu_item, menu_surface, tip};
use crate::interface::motion::{CLEAR, DIM, HOVER, LEAVE, Paced, SETTLE, SETTLED, SHIFT};
use crate::interface::pointers::dress;
use crate::interface::surfaces;
use crate::object;
use rune::{
    Align, Anim, Color, Cursor, Drag, DragAutoScroll, El, Key, KeyEvent, MagnifyEvent, Phase,
    PointerButton, PointerPress, ScrollSpec, Shadow, Side, TextEdit, TextStyle, Transition, Tx,
    col, el, memo, row, text, text_input,
};

pub const PANEL: &[&str] = &[
    "M5 3.5h14a2 2 0 0 1 2 2v13a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-13a2 2 0 0 1 2-2Z",
    "M9 4v16",
];
/// Lucide "settings".
const GEAR: &[&str] = &[
    "M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2Z",
    "M15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0Z",
];

/// Four panes, two by two.
const PANES: &[&str] =
    &["M3.5 3.5h6.5v6.5H3.5ZM14 3.5h6.5v6.5H14ZM3.5 14h6.5v6.5H3.5ZM14 14h6.5v6.5H14Z"];
/// Row pitch, and the card inside it.
const ROW: f32 = 68.0;
const CARD: f32 = 62.0;
fn scale(c: &Canvas) -> Scale {
    Scale::now(&c.dock, Set::PagesSize, c.viewport())
}

/// A measure of the pages bar at the size it has.
fn sized(c: &Canvas, measure: f32) -> f32 {
    scale(c).of(measure)
}

fn lettered(c: &Canvas, size: f32) -> f32 {
    scale(c).letters(size)
}

/// Points a press travels before it becomes a reorder drag.
const SLOP: f32 = 4.0;

#[derive(Default)]
pub struct Sidebar {
    open: bool,
    /// Page being renamed, and the text so far.
    rename: Option<usize>,
    draft: TextEdit,
    lift: Option<Lift>,
    /// The list's scroll offset, so a drag keeps its row under the pointer while it scrolls.
    scroll: f32,
    pub(crate) menu: Option<Menu>,
}

/// The open row menu: its page, and the pointer spot it opened at (none: under the row's button).
pub(crate) struct Menu {
    id: usize,
    at: Option<[f32; 2]>,
}

/// A row held by a drag: where it started, how far the pointer is from there, and its landing slot.
struct Lift {
    id: usize,
    from: usize,
    pointer: f32,
    scroll: f32,
    to: usize,
}

impl Lift {
    fn dy(&self, scroll: f32) -> f32 {
        self.pointer + scroll - self.scroll
    }
}

impl Sidebar {
    pub(super) fn shut_menu(&mut self) {
        self.menu = None;
    }

    pub fn new(open: bool) -> Self {
        Self {
            open,
            ..Self::default()
        }
    }

    /// Whether the page list is showing.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Whether a row is held by a reorder drag.
    pub fn lifting(&self) -> bool {
        self.lift.is_some()
    }

    /// Lets go of whatever is being done to a page.
    pub fn forget(&mut self) {
        (self.rename, self.lift, self.menu) = (None, None, None);
    }

    /// Whether a page name is being edited, so typing belongs to its field.
    pub fn renaming(&self) -> bool {
        self.rename.is_some()
    }

    /// Where the row at `index` sits now: others step aside for the lifted one.
    fn slot(&self, index: usize) -> usize {
        match &self.lift {
            Some(l) if index == l.from => l.to,
            Some(l) if l.from < index && index <= l.to => index - 1,
            Some(l) if l.to <= index && index < l.from => index + 1,
            _ => index,
        }
    }
}

fn row_key(id: usize) -> String {
    format!("row-{id}")
}

fn start_rename(c: &mut Canvas, id: usize, tx: &mut Tx) {
    commit_rename(c);
    c.sidebar.menu = None;
    let Some(page) = c.pages().iter().find(|p| p.id == id) else {
        return;
    };
    c.sidebar.draft = TextEdit::new(page.name.clone());
    c.sidebar.draft.anchor = 0;
    c.sidebar.rename = Some(id);
    tx.focus(format!("name-{id}"), true);
}

/// Saves the draft unless it is empty, which keeps the old name.
fn commit_rename(c: &mut Canvas) -> Option<usize> {
    let id = c.sidebar.rename.take()?;
    c.rename_page(id, &c.sidebar.draft.text.to_owned());
    Some(id)
}

fn leave_rename(c: &mut Canvas, commit: bool, tx: &mut Tx) {
    let id = if commit {
        commit_rename(c)
    } else {
        c.sidebar.rename.take()
    };
    if let Some(id) = id {
        tx.focus(format!("page-{id}"), true);
    }
}

/// Deletes a page at once. A message beside the toolbar offers its Undo.
fn delete(c: &mut Canvas, id: usize, tx: &mut Tx) {
    if c.pages().len() < 2 {
        return;
    }
    commit_rename(c);
    c.sidebar.menu = None;
    // The lifted row may be the one going, and its drag end would never arrive.
    c.sidebar.lift = None;
    c.delete_page(id);
    tx.focus(format!("page-{}", c.active_page_id()), tx.focus_visible());
    tx.scroll_into_view(row_key(c.active_page_id()));
}

/// An action nobody can see must not run from a touch: on an inactive row it selects the page.
fn unseen_tap(
    c: &mut Canvas,
    id: usize,
    active: bool,
    tx: &mut Tx,
    act: fn(&mut Canvas, usize, &mut Tx),
) {
    if tx.touch_tap() && !active {
        c.select_page(id);
    } else {
        act(c, id, tx);
    }
}

/// Opens the row menu at the pointer, or under the row's button, and focuses its first item.
fn open_menu(c: &mut Canvas, id: usize, at: Option<[f32; 2]>, tx: &mut Tx) {
    if c.sidebar.lift.is_some() {
        return;
    }
    commit_rename(c);
    c.sidebar.menu = Some(Menu { id, at });
    tx.focus("menu-rename", tx.focus_visible());
}

/// Opens the menu of the open page at its colors.
pub fn pick_color(c: &mut Canvas, tx: &mut Tx) {
    let id = c.active_page_id();
    c.sidebar.open = true;
    open_menu(c, id, None, tx);
    tx.scroll_into_view(row_key(id));
    tx.focus(page_tint::key(c.page().tint), true);
}

fn open_below(c: &mut Canvas, id: usize, tx: &mut Tx) {
    open_menu(c, id, None, tx);
}

fn step_row(c: &mut Canvas, id: usize, delta: isize, tx: &mut Tx) {
    let at = c.pages().iter().position(|p| p.id == id);
    if let Some(to) = at.and_then(|i| i.checked_add_signed(delta))
        && c.sidebar.lift.is_none()
    {
        move_to(c, id, to, tx);
    }
}

fn move_to(c: &mut Canvas, id: usize, to: usize, tx: &mut Tx) {
    c.move_page(id, to);
    tx.scroll_into_view(row_key(id));
}

/// Saves a name being edited, before history moves pages. The layers' names go by the same rule.
pub fn settle(c: &mut Canvas) {
    commit_rename(c);
    crate::pages::layers::panel::settle(c);
}

/// Scrolls an open list to the active page.
pub fn reveal_active(c: &Canvas, tx: &mut Tx) {
    if c.sidebar.open {
        tx.scroll_into_view(row_key(c.active_page_id()));
    }
}

/// A tooltip in the pages bar, on the side of it that faces the middle of the window.
fn hint(button: El, what: &str, keys: Vec<String>) -> El {
    let side = if layout::Corner::now().bottom() {
        Side::Top
    } else {
        Side::Bottom
    };
    tip(button, what, keys).help_side(side)
}

/// A small icon button that is dimmed and inert when `disabled`.
fn step_button(
    c: &Canvas,
    key: impl Into<String>,
    label: impl Into<String>,
    path: &'static [&'static str],
    disabled: bool,
    press: impl Fn(&mut Canvas, &mut Tx) + 'static,
) -> El {
    let t = c.theme();
    let icon = line_icon(
        path,
        sized(c, 17.0),
        t.icon.alpha(if disabled { 0.28 } else { 1.0 }),
    );
    let b = button(key, label, t, press)
        .size(sized(c, 28.0), sized(c, 28.0))
        .child(icon);
    if disabled {
        b.disabled(true)
            .focusable(false)
            .cursor(dress(Cursor::Default))
    } else {
        b
    }
}

/// How tall the list is while it is open.
pub fn list(c: &Canvas, spot: &layout::Pages) -> Option<f32> {
    let all = sized(c, 64.0) + sized(c, ROW) * c.pages().len() as f32;
    c.sidebar.open.then(|| all.min(spot.room))
}

pub fn view(c: &Canvas, (w, h): (f32, f32)) -> El {
    let t = c.theme();
    let open = c.sidebar.open;
    let spot = layout::of(c, (w, h)).pages;
    let (corner, width, closed) = (spot.corner, spot.width, spot.closed);
    let clear = crate::interface::auto_hide::pages(c);
    let height = list(c, &spot).unwrap_or(spot.tall);
    let foot = sized(c, if height < sized(c, 140.0) { 4.0 } else { 8.0 });
    let place = |panel: El| {
        panel
            .animated_width(if open { width } else { closed }, SHIFT)
            .animated_height(height, SHIFT)
            .radius(spot.tall / 2.0)
            .opacity(clear)
            .opacity_motion(if clear < 1.0 { DIM } else { CLEAR })
    };
    // The panel clips what it holds, its own shadow included, so a twin under it casts one.
    let shadow = place(surfaces::floating(el(), 20.0, t).key("pages-shadow")).a11y_hidden();
    // Whatever its size, it stays in its corner, and what it holds stays there with it.
    let cornered = |stack: El| {
        let stack = stack.absolute(0.0, 0.0);
        let stack = if corner.right() {
            stack.items_end()
        } else {
            stack.items_start()
        };
        if corner.bottom() {
            stack.justify_end()
        } else {
            stack
        }
    };
    let placed = |panel: El| {
        cornered(col())
            .size(w, h)
            .px(spot.side)
            .py(spot.end)
            .child(panel)
    };
    let over = |shell: El| {
        el().absolute(0.0, 0.0)
            .size(w, h)
            .child(placed(shadow))
            .child(placed(shell))
    };
    let shell = place(surfaces::rim(el(), t).key("pages"))
        .clip_rounded(spot.tall / 2.0)
        .child(surfaces::glass(0.97, t))
        .hit()
        .cursor(dress(Cursor::Default))
        .pointer_buttons([PointerButton::Middle, PointerButton::Secondary])
        .on_drag(|_: &mut Canvas, _: &mut Drag, _: &mut Tx| {})
        .on_magnify(|_: &mut Canvas, _: MagnifyEvent, _: &mut Tx| true)
        .on_key_preview(|c: &mut Canvas, key, tx| {
            if key.key != Key::Escape {
                return false;
            }
            if c.sidebar.rename.is_none() {
                return false;
            }
            leave_rename(c, false, tx);
            true
        });
    if !open {
        let capsule = capsule(c, closed).w(closed);
        return over(shell.child(cornered(col()).w_full().h_full().child(capsule)));
    }
    // Beside an upright toolbar in a narrow window there is room for the buttons only.
    let tight = width < sized(c, 184.0);
    let side = if tight {
        ((width - 4.0) / 4.0).min(sized(c, 28.0))
    } else {
        sized(c, 32.0)
    };
    let header = row()
        .size(width, sized(c, 56.0))
        .px(if tight { 2.0 } else { sized(c, 12.0) })
        .gap(if tight { 0.0 } else { sized(c, 8.0) })
        .items_center()
        .child(
            hint(
                button("hide-pages", tr!("sidebar.collapse_pages"), t, |c, tx| {
                    c.sidebar = Sidebar::default();
                    tx.focus("show-pages", tx.focus_visible());
                }),
                tr!("sidebar.collapse_pages"),
                Vec::new(),
            )
            .size(side, side)
            .child(line_icon(PANEL, sized(c, 19.0), t.icon)),
        )
        .child(
            text(if width < sized(c, 236.0) {
                ""
            } else {
                tr!("export.pages")
            })
            .font(TextStyle::new(lettered(c, 16.0), 580.0))
            .color(t.ink)
            .grow(1.0),
        )
        .child(settings_button(c, "page-settings", side))
        .child(
            hint(
                button("add-page", tr!("sidebar.add_page"), t, |c, tx| {
                    commit_rename(c);
                    c.add_page();
                    tx.scroll_into_view(row_key(c.active_page_id()));
                }),
                tr!("sidebar.add_page"),
                Vec::new(),
            )
            .size(side, side)
            .radius(side / 2.0)
            .press_scale(0.88)
            .fill(t.selected)
            .hover_fill(t.selected_hover)
            .press_fill(t.selected_press)
            .child(surfaces::chrome(side / 2.0, t))
            .child(line_icon(PLUS, sized(c, 19.0), t.on_selected)),
        )
        .children(features::places::has("all-pages").then(|| {
            hint(
                button(
                    "all-pages",
                    tr!("sidebar.show_all_pages"),
                    t,
                    crate::pages::overview::open,
                ),
                tr!("sidebar.show_all_pages"),
                Vec::new(),
            )
            .size(side, side)
            .child(line_icon(PANES, sized(c, 17.0), t.icon))
        }));
    let rows_w = width - 2.0 * sized(c, 8.0);
    let active_slot = c
        .pages()
        .iter()
        .position(|p| p.id == c.active_page_id())
        .map_or(0, |i| c.sidebar.slot(i));
    let list = col()
        .key("page-list")
        .size(width, height - sized(c, 56.0) - foot)
        .px(sized(c, 8.0))
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_drag_auto_scroll(DragAutoScroll::new(48.0, 900.0).on_pointer_drag(true))
        .on_scroll_offset_state(|c: &mut Canvas, pos, tx: &mut Tx| {
            c.sidebar.scroll = pos.offset[1];
            if c.sidebar.lift.is_none() {
                tx.live_only();
            } else {
                follow(c);
            }
        })
        .child(
            col()
                .w(rows_w)
                .child(
                    // One highlight that glides to the active row, as the toolbar's does.
                    el().key("page-selection")
                        .absolute(0.0, 0.0)
                        .size(rows_w, sized(c, CARD))
                        .radius(sized(c, 15.0))
                        .fill(t.selected.alpha(0.55))
                        .border(1.0, t.rim_light.alpha(0.16))
                        .offset(
                            0.0,
                            (sized(c, ROW) - sized(c, CARD)) / 2.0
                                + sized(c, ROW) * active_slot as f32,
                        )
                        .offset_motion(SHIFT)
                        .pixel_snap_offset(false),
                )
                .children(
                    c.pages()
                        .iter()
                        .enumerate()
                        .map(|(i, p)| page_row(c, p, i, rows_w)),
                ),
        );
    let content = col().size(width, height);
    // The header stays where the closed bar was.
    let content = if corner.bottom() {
        content.pt(foot).child(list).child(header)
    } else {
        content.child(header).child(list)
    };
    over(
        shell.child(
            cornered(col())
                .w_full()
                .h_full()
                .child(content),
        ),
    )
}

/// The closed sidebar: the page's name, and with several pages where it is and a way along them.
fn capsule(c: &Canvas, width: f32) -> El {
    let t = c.theme();
    let n = c.pages().len();
    let at = c
        .pages()
        .iter()
        .position(|p| p.id == c.active_page_id())
        .unwrap_or(0);
    let page = c.page();
    let tall = sized(c, 24.0);
    let name = el()
        .grow(1.0)
        .shrink()
        .h(tall)
        .clip_x()
        .child_exit(slide(-c.dir() * 10.0))
        .child(
            row()
                .key(format!("name-{}", page.id))
                .w_full()
                .h(tall)
                .items_center()
                .transition(slide(c.dir() * 10.0))
                .child(
                    text(page.name.clone())
                        .font(TextStyle::new(lettered(c, 14.0), 520.0))
                        .color(t.ink)
                        .shrink()
                        .truncate(),
                ),
        );
    let show = button(
        "show-pages",
        tr!("sidebar.show_pages_name", name = page.name),
        t,
        |c, tx| {
            c.sidebar.open = true;
            tx.focus("hide-pages", tx.focus_visible());
            tx.scroll_into_view(row_key(c.active_page_id()));
        },
    )
    .expanded(false)
    .grow(1.0)
    .shrink()
    .h(sized(c, 38.0))
    .radius(sized(c, 19.0))
    .px(sized(c, 12.0))
    .gap(sized(c, 11.0))
    .child(line_icon(PANEL, sized(c, 19.0), t.readout))
    .children(page.tint.dot(sized(c, 9.0)))
    .child(name);
    // The last button's circle sits as far from the round end as from the top and bottom.
    let mut bar = row()
        .w_full()
        .h(sized(c, 44.0))
        .pl(sized(c, 3.0))
        .pr(sized(c, 9.0))
        .gap(sized(c, 2.0))
        .items_center()
        .child(show);
    if n > 1 && width >= sized(c, 168.0) {
        // Room goes to the name first on a narrow window.
        if width >= sized(c, 280.0) {
            bar = bar.child(
                el().px(sized(c, 8.0)).child(
                    text(format!("{} / {n}", at + 1))
                        .key("page-position")
                        .role("status")
                        .label(tr!("sidebar.page_current_of_n", current = at + 1, n = n))
                        .font(TextStyle::new(lettered(c, 12.5), 520.0).features("'tnum' 1"))
                        .color(t.readout),
                ),
            );
        }
        bar = bar
            .child(hint(
                step_button(
                    c,
                    "previous-page",
                    tr!("sidebar.previous_page"),
                    &["M15 6l-6 6 6 6"],
                    at == 0,
                    |c, _| c.step_page(-1),
                ),
                tr!("sidebar.previous_page"),
                key_bindings::caps(Command::PreviousPage),
            ))
            .child(hint(
                step_button(
                    c,
                    "next-page",
                    tr!("sidebar.next_page"),
                    &["M9 6l6 6-6 6"],
                    at + 1 == n,
                    |c, _| c.step_page(1),
                ),
                tr!("sidebar.next_page"),
                key_bindings::caps(Command::NextPage),
            ))
            .child(el().w(sized(c, 4.0)));
    }
    // A quiet way to add a page without opening the list.
    bar.children((width >= sized(c, 116.0)).then(|| {
        hint(
            step_button(
                c,
                "add-page-closed",
                tr!("sidebar.add_page"),
                PLUS,
                false,
                |c, _| c.add_page(),
            ),
            tr!("sidebar.add_page"),
            Vec::new(),
        )
    }))
    .child(settings_button(c, "page-settings-closed", sized(c, 28.0)))
}

/// Opens the current page's settings.
fn settings_button(c: &Canvas, key: &'static str, size: f32) -> El {
    let t = c.theme();
    hint(
        button(key, tr!("settings.page_settings"), t, crate::pages::page_settings::open)
            .size(size, size)
            .child(line_icon(GEAR, sized(c, 17.0), t.icon)),
        tr!("settings.page_settings"),
        Vec::new(),
    )
}

fn page_row(c: &Canvas, p: &Page, i: usize, width: f32) -> El {
    let t = c.theme();
    let id = p.id;
    let active = id == c.active_page_id();
    let s = &c.sidebar;
    let lifted = s.lift.as_ref().is_some_and(|l| l.id == id);
    let shift = match &s.lift {
        Some(l) if l.id == id => l.dy(s.scroll).clamp(
            -(l.from as f32) * sized(c, ROW),
            (c.pages().len() - 1 - l.from) as f32 * sized(c, ROW),
        ),
        _ => (s.slot(i) as f32 - i as f32) * sized(c, ROW),
    };
    let thumb = || {
        let compact = width < sized(c, 205.0);
        let size = [if compact { 44.0 } else { 72.0 }, 48.0].map(|v| sized(c, v));
        el().group_scale(1.05).child(memo(
            format!("thumb-{id}"),
            (
                [p.version, object::graph::plot::made()],
                size.map(f32::to_bits),
                p.paper.color,
                p.paper.sheet().map(|s| s.map(f64::to_bits)),
            ),
            || thumbnail(p, size, None, t),
        ))
    };
    // Where the page is in the list by now. As wide as the last one, so the names line up.
    let at = s.slot(i) + 1;
    let digits = c.pages().len().to_string().len();
    let number = |quiet: Color| {
        row().w(digits as f32 * sized(c, 8.0)).justify_end().child(
            text(at.to_string())
                .key(format!("number-{id}"))
                .font(TextStyle::new(lettered(c, 12.0), 500.0).features("'tnum' 1"))
                .color(quiet),
        )
    };
    let mut card = row()
        .size(width, sized(c, CARD))
        .items_center()
        .px(sized(c, 8.0))
        .gap(sized(c, 11.0))
        .radius(sized(c, 15.0))
        .hover_group();
    if let Some(color) = p.tint.color().filter(|_| !lifted) {
        card = card.fill(color.alpha(if active { 0.3 } else { 0.16 }));
        if active {
            card = card.border(1.5, color);
        }
    }
    card = if lifted {
        // Lifted off the list: opaque, so the rows it passes do not show through.
        card.fill(t.surface)
            .border(1.0, t.rim_cool.alpha(0.46))
            .box_shadow(Shadow {
                x: 0.0,
                y: 10.0,
                blur: 24.0,
                spread: 0.0,
                color: t.shadow.alpha(0.6),
                inset: false,
            })
            .scale(1.025)
            .scale_motion(HOVER)
    } else {
        card.hover_fill(t.highlight.alpha(0.045))
            .hover_motion(HOVER, LEAVE)
    };
    if s.rename == Some(id) {
        let empty = s.draft.text.trim().is_empty();
        card = card
            .child(thumb())
            .child(number(t.readout.alpha(0.6)))
            .child(
                text_input(&s.draft, TextStyle::new(lettered(c, 14.0), 450.0))
                    .single_line()
                    .key(format!("name-{id}"))
                    .label(tr!("sidebar.page_name"))
                    .required(true)
                    .invalid(empty)
                    .grow(1.0)
                    .shrink()
                    .h(sized(c, 32.0))
                    .padding(sized(c, 7.0))
                    .radius(sized(c, 8.0))
                    .color(t.ink)
                    .fill(t.canvas)
                    .border(1.0, if empty { t.danger } else { t.focus })
                    .on_edit(|c: &mut Canvas| &mut c.sidebar.draft)
                    .on_submit(|c: &mut Canvas, tx: &mut Tx| leave_rename(c, true, tx))
                    .on_focus_change(move |c: &mut Canvas, focused, _: &mut Tx| {
                        if !focused && c.sidebar.rename == Some(id) {
                            commit_rename(c);
                        }
                    }),
            );
    } else {
        let name = p.name.clone();
        let open_here = s.menu.as_ref().is_some_and(|m| m.id == id);
        let mut label = tr!("sidebar.name_page_at", name = name, at = at);
        if p.tint != page_tint::Tint::None {
            label = format!("{label}, {}", p.tint.name());
        }
        if p.talk.left_out {
            label = format!("{label}, {}", tr!("present.left_out_of_the_presentation"));
        }
        let sel = button(format!("page-{id}"), label, t, move |c, _| {
            commit_rename(c);
            c.select_page(id);
        })
        .checked(active)
        .grow(1.0)
        .shrink()
        .h(sized(c, CARD))
        .radius(sized(c, 15.0))
        .px(0.0)
        .gap(sized(c, 11.0))
        .hover_fill(Color::TRANSPARENT)
        .press_fill(Color::TRANSPARENT)
        .press_scale(0.985)
        .click_slop(SLOP)
        // A finger's vertical swipe scrolls the list; only a mouse or pen reorders.
        .touch_drag_axis(true)
        .child(thumb())
        .child(number(t.readout.alpha(if active { 0.85 } else { 0.6 })))
        .child(
            text(p.name.clone())
                .font(TextStyle::new(
                    lettered(c, 14.0),
                    if active { 560.0 } else { 440.0 },
                ))
                .color(if active { t.ink } else { t.icon })
                .group_color(t.ink)
                .grow(1.0)
                .shrink()
                .truncate(),
        )
        .children(
            (p.talk.left_out)
                .then(|| line_icon(&crate::pages::present::SKIPPED, sized(c, 14.0), t.quiet)),
        )
        .children(p.tint.dot(sized(c, 9.0)))
        .on_secondary_press(move |c: &mut Canvas, p: PointerPress, tx: &mut Tx| {
            open_menu(c, id, Some([p.x, p.y]), tx)
        })
        .on_double_press(move |c: &mut Canvas, tx: &mut Tx| start_rename(c, id, tx))
        .on_drag(move |c: &mut Canvas, d: &mut Drag, tx: &mut Tx| lift(c, id, d, tx))
        .on_key(move |c: &mut Canvas, ev: &KeyEvent, tx: &mut Tx| row_key_press(c, id, ev, tx));
        // Assistive tech has no Alt+arrows: offer the same moves, minus the impossible one.
        let (i, n) = (i, c.pages().len());
        let mut sel = sel;
        for (ok, key, label, delta) in [
            (i > 0, "move-up", tr!("sidebar.move_up"), -1),
            (i + 1 < n, "move-down", tr!("sidebar.move_down"), 1),
        ] {
            if ok {
                sel = sel.a11y_action(key, label, move |c: &mut Canvas, tx: &mut Tx| {
                    step_row(c, id, delta, tx)
                });
            }
        }
        let more = hint(
            step_button(
                c,
                format!("more-{id}"),
                tr!("sidebar.actions_for_name", name = name),
                DOTS,
                false,
                move |c, tx| unseen_tap(c, id, active, tx, open_below),
            ),
            tr!("sidebar.more"),
            Vec::new(),
        )
        .expanded(open_here)
        .group_opacity(if open_here || active { 0.6 } else { 0.0 }, 1.0)
        .on_secondary_press(move |c: &mut Canvas, p: PointerPress, tx: &mut Tx| {
            open_menu(c, id, Some([p.x, p.y]), tx)
        });
        card = card.child(sel).child(more);
    }
    let mut row_el = el()
        .key(row_key(id))
        .size(width, sized(c, ROW))
        .center()
        .offset(0.0, shift)
        .offset_motion(if lifted { Anim::INSTANT } else { SHIFT.into() })
        .pixel_snap_offset(false)
        .transition(
            Transition::offset(0.0, -8.0)
                .combined(Transition::opacity())
                .hold_layout()
                .paced(SETTLE.of(Set::Sidebar), SETTLED),
        )
        .child(card);
    if lifted {
        row_el = row_el.raise();
    }
    row_el
}

// Pencil at 45° (tip down-left, band near the end) over a short baseline.
const RENAME: [&str; 3] = ["M7 15.5l1-4 7-7 3 3-7 7Z", "M13 6.5l3 3", "M6 19.5h12"];

/// The row menu, drawn at the window root so the list's clip and scroll leave it whole.
pub fn menu(c: &Canvas) -> Option<El> {
    let t = c.theme();
    let m = c.sidebar.menu.as_ref().filter(|_| c.sidebar.open)?;
    let id = m.id;
    let page = c.pages().iter().find(|p| p.id == id)?;
    let item = |key: &'static str,
                label: &'static str,
                hint: &'static str,
                colors: (Color, Color),
                icon: &'static [&'static str],
                act: fn(&mut Canvas, usize, &mut Tx)| {
        debug_assert!(features::places::placed(key), "{key} has no place in src/app/features/places.rs");
        menu_item(key, label, colors, icon, t)
            .on_press(move |c: &mut Canvas, tx: &mut Tx| {
                c.sidebar.menu = None;
                act(c, id, tx);
            })
            .child(
                text(hint)
                    .font(TextStyle::new(12.0, 450.0))
                    .color(t.readout.alpha(0.5)),
            )
    };
    let surface = menu_surface("page-menu", tr!("sidebar.page_actions"), t)
        .focus_return(format!("page-{id}"))
        .modal(true, |c: &mut Canvas| c.sidebar.menu = None)
        .child(item(
            "menu-rename",
            tr!("sidebar.rename"),
            "F2",
            (t.ink, t.icon),
            &RENAME,
            start_rename,
        ))
        .children(features::places::has("menu-notes").then(|| {
            item(
                "menu-notes",
                tr!("settings.keys.presenter_notes"),
                "",
                (t.ink, t.icon),
                &crate::pages::present::NOTES,
                |c, id, tx| {
                    c.select_page(id);
                    crate::pages::present::write(c, tx);
                },
            )
        }))
        .children(features::places::has("menu-leave-out").then(|| item(
            "menu-leave-out",
            if page.talk.left_out {
                tr!("present.include_in_the_presentation")
            } else {
                tr!("settings.keys.leave_out_of_the_presentation")
            },
            "",
            (t.ink, t.icon),
            &crate::pages::present::SKIPPED,
            |c, id, _| crate::pages::present::leave_out(c, id),
        )))
        .children(features::places::has("page-tint").then(|| page_tint::swatches(id, page.tint, t)))
        .children((c.pages().len() > 1).then(|| {
            item(
                "menu-delete",
                tr!("common.delete"),
                "Del",
                (t.danger, t.danger),
                &DELETE,
                delete,
            )
        }));
    Some(match m.at {
        Some([x, y]) => {
            surface.anchored_rect_fit([x, y, 0.0, 0.0], Side::Bottom, Align::Start, 2.0)
        }
        None => surface.anchored_fit(format!("more-{id}"), Side::Bottom, Align::End, 4.0),
    })
}

/// Keys on a focused row: F2 renames, Delete deletes, Alt+Up and Alt+Down reorder.
fn row_key_press(c: &mut Canvas, id: usize, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if c.sidebar.lift.is_some() {
        return true;
    }
    match ev.key {
        Key::Function(2) => start_rename(c, id, tx),
        Key::Delete => delete(c, id, tx),
        Key::Up if ev.mods.alt => step_row(c, id, -1, tx),
        Key::Down if ev.mods.alt => step_row(c, id, 1, tx),
        _ => return false,
    }
    true
}

/// Recomputes where the lifted row would land from the pointer and the scroll.
fn follow(c: &mut Canvas) {
    let scroll = c.sidebar.scroll;
    let last = c.pages().len() - 1;
    let row = sized(c, ROW);
    if let Some(l) = &mut c.sidebar.lift {
        let steps = (l.dy(scroll) / row).round();
        l.to = (l.from as f32 + steps).clamp(0.0, last as f32) as usize;
    }
}

/// A row's drag: still a press inside the slop, then a lift that lands where it is dropped.
fn lift(c: &mut Canvas, id: usize, d: &mut Drag, tx: &mut Tx) {
    let Some(from) = c.pages().iter().position(|p| p.id == id) else {
        return;
    };
    if d.touch() {
        return;
    }
    match d.phase {
        Phase::Down => c.sidebar.lift = None,
        Phase::Move => {
            if c.sidebar.lift.is_none() && d.dy.abs() <= SLOP {
                return;
            }
            let (scroll, to) = (c.sidebar.scroll, from);
            let l = c.sidebar.lift.get_or_insert(Lift {
                id,
                from,
                pointer: 0.0,
                scroll,
                to,
            });
            l.pointer = d.dy;
            follow(c);
            tx.animated();
        }
        Phase::Up => {
            if !d.cancelled()
                && let Some(l) = &mut c.sidebar.lift
            {
                l.pointer = d.dy;
                follow(c);
            }
            if let Some(l) = c.sidebar.lift.take()
                && !d.cancelled()
            {
                move_to(c, l.id, l.to, tx);
            }
        }
    }
}

#[cfg(test)]
mod tests;
