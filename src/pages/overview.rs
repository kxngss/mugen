//! Every page at once, as cards as large as the window has room for, to know one by its looks and
//! go to it. It only shows and switches pages.

use crate::app::titlebar::BAND;
use crate::canvas::{Canvas, Page};
use crate::interface::menu_parts::button;
use crate::interface::motion::{Paced, SETTLED, SHIFT};
use crate::interface::pointers::dress;
use crate::interface::surfaces;
use crate::interface::theme::Theme;
use crate::object;
use crate::object::frame::View;
use crate::pages::paper_shader::{self, Look};
use rune::{
    Cursor, El, GrowthSpec, Key, KeyEvent, Mods, ScrollSpec, TextStyle, Transition, Tx, col, el,
    memo, row, text,
};

const GAP: f32 = 20.0;
/// A card's name over its picture, and the frame around the other sides.
const HEAD: f32 = 34.0;
const FRAME: f32 = 6.0;
/// Below this width pages can no longer be told apart, so the cards scroll instead.
const LEAST: f32 = 220.0;

/// How the cards lie in the window.
#[derive(Debug, PartialEq)]
struct Grid {
    columns: usize,
    card: [f32; 2],
    /// Around all of them.
    edge: f32,
}

impl Grid {
    /// The columns that make `count` cards the largest in a window of this size.
    fn new(count: usize, (w, h): (f32, f32)) -> Self {
        let edge = if w < 560.0 { 12.0 } else { 32.0 };
        let [w, h] = [w - 2.0 * edge, h - BAND - 2.0 * edge].map(|v| v.max(1.0));
        // Shaped like the board they are pictures of.
        let aspect = (w / h).clamp(0.8, 1.9);
        let across = |columns: usize| (w - GAP * (columns - 1) as f32) / columns as f32;
        let width = |columns: usize| {
            let rows = count.div_ceil(columns) as f32;
            let tall = (h - GAP * (rows - 1.0)) / rows - HEAD - FRAME;
            across(columns).min(tall * aspect + 2.0 * FRAME)
        };
        let best = (1..=count.max(1))
            .map(|columns| (columns, width(columns)))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        let (columns, width) = best.filter(|b| b.1 >= LEAST).unwrap_or_else(|| {
            let columns = (((w + GAP) / (LEAST + GAP)) as usize).clamp(1, count.max(1));
            (columns, across(columns))
        });
        Self {
            columns,
            card: [width, (width - 2.0 * FRAME) / aspect + HEAD + FRAME].map(f32::floor),
            edge,
        }
    }

    fn pitch(&self) -> f32 {
        self.card[1] + GAP
    }
}

fn card_key(id: usize) -> String {
    format!("overview-page-{id}")
}

fn row_key(row: usize) -> String {
    format!("overview-row-{row}")
}

/// Puts the keyboard on a page's card, wherever it has scrolled to.
fn focus(c: &Canvas, index: usize, ring: bool, tx: &mut Tx) {
    let grid = Grid::new(c.pages().len(), c.viewport());
    tx.scroll_into_view(row_key(index / grid.columns));
    tx.focus_when_shown(card_key(c.pages()[index].id), ring);
}

fn active(c: &Canvas) -> usize {
    let id = c.active_page_id();
    c.pages().iter().position(|p| p.id == id).unwrap_or(0)
}

pub fn open(c: &mut Canvas, tx: &mut Tx) {
    c.put_down();
    c.overview = true;
    focus(c, active(c), tx.focus_visible(), tx);
}

fn close(c: &mut Canvas, tx: &mut Tx) {
    c.overview = false;
    if tx.focus_visible() {
        tx.focus_when_shown("all-pages", true);
    } else {
        tx.blur();
    }
}

/// Keys while it is open. None reaches the board.
pub fn press(c: &mut Canvas, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.mods != Mods::NONE {
        return false;
    }
    let pages = c.pages();
    let at = pages
        .iter()
        .position(|p| tx.focused() == Some(card_key(p.id).as_str()))
        .unwrap_or_else(|| active(c));
    let last = pages.len() - 1;
    let columns = Grid::new(pages.len(), c.viewport()).columns;
    let to = match ev.key {
        Key::Escape => {
            close(c, tx);
            return true;
        }
        Key::Left => at.saturating_sub(1),
        Key::Right => (at + 1).min(last),
        Key::Up => at.checked_sub(columns).unwrap_or(at),
        // A shorter last row is reached from every column.
        Key::Down if at / columns < last / columns => (at + columns).min(last),
        Key::Down => at,
        _ => return false,
    };
    focus(c, to, true, tx);
    true
}

pub fn view(c: &Canvas, (w, h): (f32, f32)) -> Option<El> {
    if !c.overview {
        return None;
    }
    let t = c.theme();
    let count = c.pages().len();
    let grid = Grid::new(count, (w, h));
    let rows = count.div_ceil(grid.columns);
    let (columns, card, pitch) = (grid.columns, grid.card, grid.pitch());
    let width = columns as f32 * (card[0] + GAP) - GAP;
    let tall = rows as f32 * pitch - GAP;
    let room = h - BAND;
    let cards = col()
        .key("overview-cards")
        .w(width)
        .growth(GrowthSpec::default())
        .virtual_rows(
            rows,
            pitch,
            |_: &Canvas, i| row_key(i).into(),
            move |c: &Canvas, i| {
                let pages = c.pages().iter().skip(i * columns).take(columns);
                row()
                    .size(width, pitch)
                    .gap(GAP)
                    .items_start()
                    .children(pages.map(|p| page_card(c, p, card)))
            },
        );
    let list = col()
        .key("overview")
        .role("dialog")
        .label(tr!("overview.all_pages"))
        .absolute(0.0, BAND)
        .size(w, room)
        .px(((w - width) / 2.0).max(0.0).floor())
        .pt(((room - tall) / 2.0).max(grid.edge).floor())
        .pb((grid.edge - GAP).max(0.0))
        .hit()
        .cursor(dress(Cursor::Default))
        .on_press(close)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_edge_fade(24.0)
        .modal_trap()
        .child(cards);
    Some(
        el().key("overview-room")
            .absolute(0.0, 0.0)
            .size(w, h)
            // Larger on its way in and out, so it never shows an edge.
            .transition(
                Transition::scale(1.04)
                    .combined(Transition::opacity())
                    .paced(SHIFT, SETTLED),
            )
            // Only paint, so the title bar under it keeps the pointer.
            .child(surfaces::glass(1.0, t))
            .child(list),
    )
}

fn page_card(c: &Canvas, p: &Page, [w, h]: [f32; 2]) -> El {
    let t = c.theme();
    let id = p.id;
    let on = id == c.active_page_id();
    let size = [w - 2.0 * FRAME, h - HEAD - FRAME];
    let picture = kept(c, p, "overview", size, 0.06);
    let (fill, hover) = if on {
        (t.selected, t.selected_hover)
    } else {
        (t.raised, t.selected)
    };
    let card = button(card_key(id), p.name.clone(), t, move |c, tx| {
        c.show_page(id);
        close(c, tx);
    })
    .checked(on)
    .press_on_return()
    .focus_ring(2.0, 3.0, t.focus)
    .size(w, h)
    .radius(14.0)
    .fill(fill)
    .hover_fill(hover)
    .press_fill(t.selected_press)
    .press_scale(0.985)
    .child(
        col()
            .size(w, h)
            .px(FRAME)
            .child(
                row().size(size[0], HEAD).px(8.0).gap(8.0).items_center().children(p.tint.dot(9.0)).child(
                    text(p.name.clone())
                        .font(TextStyle::new(13.5, if on { 600.0 } else { 480.0 }))
                        .color(if on { t.on_selected } else { t.readout })
                        .grow(1.0)
                        .shrink()
                        .truncate(),
                ),
            )
            .child(picture),
    );
    let card = surfaces::floating(card, 16.0, t);
    if on {
        card.border(2.0, t.readout)
    } else {
        surfaces::rim(card, t)
    }
}

/// A page's picture at a `place` in the app, drawn again only once the page changes. `margin` is the
/// share of it to leave around a sheet.
pub fn kept(c: &Canvas, p: &Page, place: &str, size: [f32; 2], margin: f64) -> El {
    let paper = &p.paper;
    let look = (
        // Graphs may still be on their way.
        [p.version, object::graph::plot::made()],
        size.map(f32::to_bits),
        c.viewport().0.to_bits(),
        paper
            .save()
            .into_iter()
            .map(f64::to_bits)
            .collect::<Vec<_>>(),
        paper.center.map(f64::to_bits),
    );
    memo(format!("{place}-picture-{}", p.id), look, || {
        picture(p, size, margin, c.viewport().0, c.theme())
    })
}

/// A page as the board draws it, from far enough away to see all of it.
fn picture(p: &Page, size: [f32; 2], margin: f64, window: f32, t: &Theme) -> El {
    drawn(p, &whole(p, size, margin, window), margin > 0.0, t).clip_rounded(8.0)
}

/// From where that is.
pub fn whole(p: &Page, [w, h]: [f32; 2], margin: f64, window: f32) -> View {
    let size = [w, h].map(f64::from);
    let sheet = p.paper.sheet();
    let fit = |[l, t, r, b]: [f64; 4], margin: f64, most: f64| {
        let pad = size[0].min(size[1]) * margin;
        let zoom = ((size[0] - 2.0 * pad) / (r - l).max(1.0))
            .min((size[1] - 2.0 * pad) / (b - t).max(1.0))
            .min(most);
        let middle = [(l + r) / 2.0, (t + b) / 2.0];
        ([0, 1].map(|i| size[i] / 2.0 - middle[i] * zoom), zoom)
    };
    let (origin, zoom) = match (sheet, object::extent(&p.shown())) {
        (Some(sheet), _) => fit(sheet, margin, f64::INFINITY),
        (None, Some(ink)) => fit(ink, 0.06, 1.0),
        // Bare paper as the window shows it.
        (None, None) => ([0.0; 2], size[0] / f64::from(window.max(1.0))),
    };
    View { origin, zoom, size }
}

/// The part of a page that `view` shows, with its paper, as the board draws it: with the line around
/// a sheet, or without the `edge`.
pub fn drawn(p: &Page, view: &View, edge: bool, t: &Theme) -> El {
    laid(p, &p.objects, view, edge, t)
}

/// The same with another list of objects on it.
pub fn laid(p: &Page, objects: &[std::sync::Arc<object::Object>], view: &View, edge: bool, t: &Theme) -> El {
    // The colours this page has when it is open, whichever is open now.
    let t = Theme::on(p.paper.fill(t), p.paper.infinite);
    let (w, h) = (view.size[0] as f32, view.size[1] as f32);
    let sheet = p.paper.sheet();
    let clip = sheet.map_or([0.0, 0.0, view.size[0], view.size[1]], |s| view.rect(s));
    let look = Look::new(&p.paper, &t, (view.origin, view.zoom), (w, h));
    let look = if edge { look } else { look.bare() };
    el().size(w, h)
        .child(paper_shader::view(&look, None, &t))
        .children(p.stack.drawn(objects, view, |list, bare| {
            object::layers(list, view, clip, p.paper.ink(&t), bare)
        }))
        .a11y_hidden()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::Tool;
    use rune::{Env, Runtime};

    fn app(size: (f32, f32), pages: usize) -> Runtime<Canvas> {
        let mut app = Runtime::new(
            Canvas::default(),
            crate::canvas::window_view::view,
            size,
            Env::new(true, 1.0),
        );
        app.hooks.on_key_capture = Some(crate::commands::shortcuts::press);
        app.poll = Some(crate::canvas::frame_loop::poll);
        app.update(|c, _| {
            c.sidebar = crate::pages::pages_bar::Sidebar::new(true);
            c.set_tool(Tool::Pencil);
            (1..pages).for_each(|_| c.add_page());
            c.select_page(1);
        });
        settle(&mut app);
        app
    }

    fn settle(app: &mut Runtime<Canvas>) {
        for _ in 0..20 {
            app.frame(0.05);
        }
    }

    fn rect(app: &Runtime<Canvas>, key: &str) -> Option<[f32; 4]> {
        let all = app.elements();
        let found = all.iter().find(|e| e.key.as_deref() == Some(key));
        found.filter(|e| !e.exiting).map(|e| e.rect)
    }

    fn click(app: &mut Runtime<Canvas>, key: &str) {
        let [x, y, w, h] = rect(app, key).unwrap_or_else(|| panic!("missing {key}"));
        press_at(app, x + w / 2.0, y + h / 2.0);
    }

    fn press_at(app: &mut Runtime<Canvas>, x: f32, y: f32) {
        app.pointer_down(x, y);
        app.pointer_up(x, y);
        settle(app);
    }

    fn key(app: &mut Runtime<Canvas>, key: Key) {
        let mods = Mods::NONE;
        app.key(KeyEvent { key, mods });
        settle(app);
    }

    #[test]
    fn cards_fill_the_window_until_they_would_be_too_small() {
        for size in [
            (240.0, 320.0),
            (800.0, 600.0),
            (1200.0, 800.0),
            (2560.0, 1440.0),
        ] {
            let mut last = f32::INFINITY;
            for count in 1..=80 {
                let grid = Grid::new(count, size);
                let rows = count.div_ceil(grid.columns) as f32;
                let [w, h] = [
                    grid.columns as f32 * (grid.card[0] + GAP) - GAP,
                    rows * grid.pitch() - GAP,
                ];
                assert!(
                    w <= size.0 - 2.0 * grid.edge + 0.5,
                    "{size:?} {count} {grid:?}"
                );
                let fits = h <= size.1 - BAND - 2.0 * grid.edge + 0.5;
                let small = LEAST.min(size.0 - 2.0 * grid.edge);
                assert!(fits || grid.card[0] >= small, "{size:?} {count} {grid:?}");
                // More pages never get larger cards, while all of them fit.
                assert!(!fits || grid.card[0] <= last, "{size:?} {count} {grid:?}");
                last = grid.card[0];
            }
        }
        assert!(Grid::new(1, (1200.0, 800.0)).card[0] > 1000.0);
    }

    #[test]
    fn a_card_opens_its_page_and_everything_else_stays_on_this_one() {
        let mut a = app((1200.0, 800.0), 5);
        click(&mut a, "all-pages");
        assert!(a.state.overview && rect(&a, "toolbar").is_none());
        click(&mut a, "overview-page-4");
        assert!(!a.state.overview && rect(&a, "overview").is_none());
        assert_eq!(a.state.active_page_id(), 4);

        click(&mut a, "all-pages");
        key(&mut a, Key::Escape);
        assert!(!a.state.overview);
        click(&mut a, "all-pages");
        press_at(&mut a, 8.0, 700.0);
        assert!(!a.state.overview);
        assert_eq!(a.state.active_page_id(), 4);

        // The board gets nothing meanwhile, and is itself again afterwards.
        click(&mut a, "all-pages");
        let zoom = a.state.zoom();
        a.wheel_event(rune::WheelEvent::new(0.0, 240.0).at(600.0, 400.0));
        key(&mut a, Key::Text("e".into()));
        key(&mut a, Key::Delete);
        assert_eq!((a.state.zoom(), a.state.tool()), (zoom, Tool::Pencil));
        key(&mut a, Key::Escape);
        a.pointer_down(600.0, 300.0);
        a.pointer_move(650.0, 330.0);
        a.pointer_up(650.0, 330.0);
        settle(&mut a);
        assert_eq!(a.state.page().strokes().len(), 1);
    }

    #[test]
    fn arrows_go_from_card_to_card_and_enter_opens_one() {
        let mut a = app((1200.0, 800.0), 5);
        click(&mut a, "all-pages");
        assert_eq!(Grid::new(5, (1200.0, 800.0)).columns, 3);
        for (press, to) in [
            (Key::Left, 1),
            (Key::Right, 2),
            (Key::Right, 3),
            // Under the third column there is no card, so the last one is next.
            (Key::Down, 5),
            (Key::Down, 5),
            (Key::Right, 5),
            (Key::Up, 2),
            (Key::Down, 5),
        ] {
            key(&mut a, press);
            let at = format!("overview-page-{to}");
            assert_eq!(a.presented_focus_key(), Some(at.as_str()));
        }
        assert_eq!(a.state.active_page_id(), 1);
        key(&mut a, Key::Enter);
        assert!(!a.state.overview);
        assert_eq!(a.state.active_page_id(), 5);
        assert_eq!(a.presented_focus_key(), Some("all-pages"));
        // By keys alone.
        key(&mut a, Key::Text(" ".into()));
        assert_eq!(a.presented_focus_key(), Some("overview-page-5"));
    }

    #[test]
    fn the_title_bar_works_over_it() {
        let mut a = app((1200.0, 800.0), 3);
        click(&mut a, "all-pages");
        click(&mut a, "window-maximize");
        assert!(a.take_toggle_maximized() && a.state.overview);
    }

    #[test]
    fn many_pages_scroll_and_start_at_the_current_one() {
        let mut a = app((800.0, 600.0), 30);
        a.update(|c, _| c.select_page(19));
        settle(&mut a);
        click(&mut a, "all-pages");
        let seen = |a: &Runtime<Canvas>, id: usize| {
            rect(a, &card_key(id)).is_some_and(|[_, y, _, h]| y >= BAND && y + h <= 600.0)
        };
        assert!(seen(&a, 19) && !seen(&a, 1));
        for _ in 0..5 {
            key(&mut a, Key::Down);
        }
        assert!(seen(&a, 28));
        assert_eq!(a.presented_focus_key(), Some("overview-page-28"));
        for _ in 0..10 {
            key(&mut a, Key::Up);
        }
        assert_eq!(a.presented_focus_key(), Some("overview-page-1"));
        assert!(seen(&a, 1));
    }

    #[test]
    fn the_header_holds_its_buttons_at_every_width() {
        for size in [
            (240.0, 320.0),
            (260.0, 480.0),
            (420.0, 500.0),
            (800.0, 600.0),
        ] {
            for edge in [0.0, 1.0, 2.0, 3.0] {
                let mut a = app(size, 2);
                a.update(|c, _| {
                    crate::app_settings::put(c, crate::app_settings::Set::ToolbarAt, edge)
                });
                settle(&mut a);
                let Some([x, _, w, _]) = rect(&a, "pages") else {
                    continue;
                };
                let mut from = x;
                for button in ["hide-pages", "page-settings", "add-page", "all-pages"] {
                    let [bx, _, bw, _] = rect(&a, button).unwrap();
                    assert!(bx >= from - 0.5 && bw >= 20.0, "{size:?} {edge} {button}");
                    from = bx + bw;
                }
                assert!(from <= x + w + 0.5, "{size:?} {edge}");
            }
        }
    }
}
