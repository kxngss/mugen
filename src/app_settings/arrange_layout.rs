//! What takes hold of the bars, the layers and the window buttons on the preview's board. While the
//! layout is at hand each is dragged to its place, or moved there with the arrow keys. While the
//! toolbar is, its items are. What is seen moving is the board's own.

use super::preview::{Mode, Sorting};
use super::setting_list::Told;
use super::window::{Dialog, tell};
use super::{Set, pick, put};
use crate::canvas::Canvas;
use crate::interface::layout::{self, Corner, Edge};
use crate::interface::motion::{GLIDE, HOVER, LEAVE, Paced};
use crate::interface::pointers::dress;
use crate::interface::theme::Theme;
use crate::pages::layers::panel;
use crate::toolbar::dock::{Item, Plan, SEPARATOR, change};
use rune::{Anim, Color, Cursor, Drag, El, Key, KeyEvent, Phase, Transition, Tx, el};

/// Points the pointer goes before a piece leaves its place.
const SLOP: f32 = 3.0;
/// Room around a piece that also takes hold of it.
const REACH: f32 = 5.0;
/// What can be moved. Its places are the choices of its setting, in their order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece {
    Toolbar,
    Pages,
    Buttons,
    /// It stays wherever it is dropped. Its choices are the corners.
    Layers,
}

impl Piece {
    pub fn set(self) -> Set {
        match self {
            Self::Toolbar => Set::ToolbarAt,
            Self::Pages => Set::PagesAt,
            Self::Buttons => Set::ButtonsAt,
            Self::Layers => Set::LayersAt,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Toolbar => "arrange-toolbar",
            Self::Pages => "arrange-pages",
            Self::Buttons => "arrange-buttons",
            Self::Layers => "arrange-layers",
        }
    }

    fn places(self) -> &'static [&'static str] {
        match self {
            Self::Toolbar => &["bottom", "top", "left", "right"],
            Self::Pages | Self::Layers => &["top left", "top right", "bottom left", "bottom right"],
            Self::Buttons => &["top right", "top left"],
        }
    }

    /// Where an arrow key takes it from its `now`th place.
    fn toward(self, key: &Key, now: usize) -> Option<usize> {
        let corner = |right, bottom| Corner::at(right, bottom) as usize;
        let (right, bottom) = (Corner::ALL[now].right(), Corner::ALL[now].bottom());
        Some(match (self, key) {
            (Self::Toolbar, Key::Down) => Edge::Bottom as usize,
            (Self::Toolbar, Key::Up) => Edge::Top as usize,
            (Self::Toolbar, Key::Left) => Edge::Left as usize,
            (Self::Toolbar, Key::Right) => Edge::Right as usize,
            (Self::Pages | Self::Layers, Key::Down) => corner(right, true),
            (Self::Pages | Self::Layers, Key::Up) => corner(right, false),
            (Self::Pages | Self::Layers, Key::Left) => corner(false, bottom),
            (Self::Pages | Self::Layers, Key::Right) => corner(true, bottom),
            (Self::Buttons, Key::Right) => 0,
            (Self::Buttons, Key::Left) => 1,
            _ => return None,
        })
    }
}

/// A piece in the hand.
pub struct Held {
    pub piece: Piece,
    /// Where the pointer has it, in shares of its size from its middle.
    grip: [f32; 2],
    /// The pointer, on the board.
    at: [f32; 2],
    /// Whether it has left its place.
    pub lifted: bool,
    /// Whether it has taken another shape since, for another place.
    turned: bool,
    /// The place it would go to.
    pub nearest: usize,
}

impl Held {
    /// How far it is from `place`, whose shape it has. It is held at the same spot whatever that is.
    pub fn away(&self, place: [f32; 4]) -> [f32; 2] {
        let rest = middle(place);
        [0, 1].map(|i| self.at[i] - self.grip[i] * place[i + 2] - rest[i])
    }
}

/// Puts a held piece back. Whether there was one.
pub fn cancel(dialog: &mut Dialog) -> bool {
    dialog.held_piece.take().is_some()
}

fn middle([x, y, w, h]: [f32; 4]) -> [f32; 2] {
    [x + w / 2.0, y + h / 2.0]
}

fn nearest(at: [f32; 2], places: &[[f32; 4]]) -> usize {
    let far = |[x, y, w, h]: [f32; 4]| {
        let past = |v: f32, from: f32, long: f32| (from - v).max(v - from - long).max(0.0);
        past(at[0], x, w).hypot(past(at[1], y, h))
    };
    (0..places.len())
        .min_by(|&a, &b| far(places[a]).total_cmp(&far(places[b])))
        .unwrap_or(0)
}

fn drag(
    c: &mut Canvas,
    piece: Piece,
    d: &mut Drag,
    rest: [f32; 4],
    places: &[[f32; 4]],
    scene: Board,
) {
    let Board { size, scale } = scene;
    let from = [d.start_x - d.w / 2.0, d.start_y - d.h / 2.0];
    let gone = [d.dx / scale, d.dy / scale];
    match d.phase {
        Phase::Down => {
            let grip = [0, 1].map(|i| (from[i] / rest[i + 2]).clamp(-0.5, 0.5));
            tell(c, |dialog| {
                dialog.stage.stop();
                dialog.held_piece = Some(Held {
                    piece,
                    grip,
                    at: middle(rest),
                    lifted: false,
                    turned: false,
                    nearest: pick(piece.set()),
                });
            });
        }
        Phase::Move => tell(c, |dialog| {
            let Some(held) = &mut dialog.held_piece else {
                return;
            };
            held.lifted |= d.dx.hypot(d.dy) > SLOP;
            if held.lifted {
                let start = middle(rest);
                held.at = [0, 1].map(|i| (start[i] + from[i] + gone[i]).clamp(0.0, size[i]));
                held.nearest = nearest(held.at, places);
                let shape = places[held.nearest];
                held.turned |= (shape[2] - rest[2]).abs() > 1.0;
            }
        }),
        Phase::Up => {
            let mut held = None;
            tell(c, |dialog| held = dialog.held_piece.take());
            let Some(held) = held.filter(|held| held.lifted && !d.cancelled()) else {
                return;
            };
            if piece != Piece::Layers {
                put(c, piece.set(), held.nearest as f64);
                return;
            }
            // The middle goes to the same place in the window as on the board.
            let window: [f32; 2] = c.viewport().into();
            let Some([_, _, w, h]) = panel::placement::spot(c, c.viewport()).map(|spot| spot.rect) else {
                return;
            };
            let at: [f32; 2] = std::array::from_fn(|i| {
                let middle = held.at[i] - held.grip[i] * rest[i + 2];
                middle / size[i] * window[i]
            });
            panel::placement::put(c, [at[0] - w / 2.0, at[1] - h / 2.0, w, h]);
        }
    }
}

/// What a drag has to know of the board: its size, and how much smaller it is drawn.
#[derive(Clone, Copy)]
struct Board {
    size: [f32; 2],
    scale: f32,
}

/// Where a piece is in a window of this size. Nothing where there is none.
pub fn place(c: &Canvas, piece: Piece, window: (f32, f32)) -> Option<[f32; 4]> {
    Some(match piece {
        Piece::Toolbar => layout::of(c, window).bar.rect(),
        Piece::Pages => layout::of(c, window).pages.closed_rect(window),
        Piece::Buttons => layout::buttons(layout::buttons_left(), window),
        Piece::Layers => panel::placement::spot(c, window)?.rect,
    })
}

/// Every place a piece can go to, in the order of its choices. The layers are wherever they are.
fn places(c: &Canvas, piece: Piece, window: (f32, f32)) -> Option<Vec<[f32; 4]>> {
    let left = layout::buttons_left();
    let at = |edge, corner| layout::place(&c.dock, c.pages().len(), edge, corner, left, window);
    Some(match piece {
        Piece::Toolbar => {
            let bar = |edge| at(edge, Corner::now()).bar.rect();
            Edge::ALL.map(bar).to_vec()
        }
        Piece::Pages => {
            let bar = |corner| at(Edge::now(), corner).pages.closed_rect(window);
            Corner::ALL.map(bar).to_vec()
        }
        Piece::Buttons => [false, true]
            .map(|left| layout::buttons(left, window))
            .to_vec(),
        Piece::Layers => vec![place(c, piece, window)?; 4],
    })
}

/// What there is to take hold of on the board, and under it the places for what is held.
pub fn view(dialog: &Dialog, t: &Theme, mode: Mode) -> Vec<El> {
    let stage = &dialog.stage;
    let Some((c, room)) = stage.board().zip(stage.room()) else {
        return Vec::new();
    };
    let window: (f32, f32) = room.size.into();
    let held = dialog.held_piece.as_ref().filter(|held| held.lifted);
    let mut pieces = vec![Piece::Layers, Piece::Pages, Piece::Toolbar, Piece::Buttons];
    // The one in the hand is over the others.
    pieces.sort_by_key(|piece| held.is_some_and(|held| held.piece == *piece));
    let mut all = Vec::new();
    if let Some(held) = held.filter(|held| held.piece != Piece::Layers)
        && let Some(places) = places(c, held.piece, window)
    {
        all.push(slots(&places, held.nearest, t.highlight));
    }
    if mode == Mode::Places {
        let board = Board {
            size: room.size,
            scale: room.scale,
        };
        all.extend(pieces.iter().filter_map(|piece| {
            let mine = held.filter(|held| held.piece == *piece);
            Some(handle(t, *piece, mine, places(c, *piece, window)?, board))
        }));
    }
    if mode == Mode::Items {
        all.extend(items(c, stage.sorting.as_ref(), window, room.scale));
    }
    let pointed = pieces.iter().filter_map(|piece| {
        let shown = stage.flash(*piece);
        let [x, y, w, h] = place(c, *piece, window).filter(|_| shown > 0.0)?;
        Some(
            el().absolute(x - REACH, y - REACH)
                .size(w + 2.0 * REACH, h + 2.0 * REACH)
                .radius(w.min(h).min(60.0) / 2.0 + REACH)
                .border(1.5, t.highlight.alpha(0.7 * shown))
                .a11y_hidden(),
        )
    });
    all.extend(pointed);
    all
}

/// Every place there is for what is held, and the mark on the one it would go to.
fn slots(places: &[[f32; 4]], nearest: usize, mark: Color) -> El {
    let round = |w: f32, h: f32| w.min(h).min(60.0) / 2.0;
    let [x, y, w, h] = places[nearest];
    el().key("arrange-places")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .transition(Transition::opacity().paced(HOVER, LEAVE))
        .a11y_hidden()
        .children(places.iter().map(|&[x, y, w, h]| {
            el().absolute(x, y)
                .size(w, h)
                .radius(round(w, h))
                .fill(mark.alpha(0.05))
                .border(1.0, mark.alpha(0.34))
                .border_dash(4.0, 4.0)
        }))
        .child(
            el().key("arrange-nearest")
                .absolute(0.0, 0.0)
                .animated_width(w, GLIDE)
                .animated_height(h, GLIDE)
                .radius(round(w, h))
                .offset(x, y)
                .offset_motion(GLIDE)
                .pixel_snap_offset(false)
                .fill(mark.alpha(0.16))
                .border(1.5, mark.alpha(0.8)),
        )
}

/// What takes hold of a piece, at its place or in the hand. It turns around its middle, so whatever
/// shape the piece is taking, it stays where it is held.
fn handle(t: &Theme, piece: Piece, held: Option<&Held>, places: Vec<[f32; 4]>, board: Board) -> El {
    let place = pick(piece.set());
    let rest = places[place];
    let [_, _, w, h] = places[held.map_or(place, |held| held.nearest)];
    let at = held.map_or(middle(rest), |held| held.at);
    let grip = held.map_or([0.0; 2], |held| [-held.grip[0] * w, -held.grip[1] * h]);
    let follow = |settled: bool| if settled { GLIDE.into() } else { Anim::INSTANT };
    let what = match piece {
        Piece::Toolbar => tr!("settings.toolbar"),
        Piece::Pages => tr!("settings.layout.pages"),
        Piece::Buttons => tr!("settings.titlebar.buttons"),
        Piece::Layers => tr!("settings.layers_panel"),
    };
    let now = piece.places()[place];
    // The buttons have no surface, so one shows where they are held.
    let ground = held.is_some_and(|held| held.piece == Piece::Buttons);
    let mut handle = el()
        .key(piece.key())
        .animated_width(w + 2.0 * REACH, GLIDE)
        .animated_height(h + 2.0 * REACH, GLIDE)
        .radius(w.min(h).min(60.0) / 2.0 + REACH)
        .offset(grip[0], grip[1])
        .offset_motion(follow(held.is_none_or(|held| held.turned)))
        .pixel_snap_offset(false)
        .hit()
        .role("button")
        .label(tr!(
            "settings.arrange.what_now_drag_it_or_use_the",
            what = what,
            now = crate::interface::i18n::label(now)
        ))
        .focusable(true)
        .focus_ring(
            1.5,
            if piece == Piece::Buttons { -REACH } else { 0.0 },
            t.focus,
        )
        .cursor(dress(Cursor::Grab))
        .fill(t.highlight.alpha(if ground { 0.12 } else { 0.0 }))
        .hover_fill(t.highlight.alpha(if ground { 0.12 } else { 0.07 }))
        .border(1.0, t.highlight.alpha(0.0))
        .hover_border(t.highlight.alpha(0.3))
        .hover_motion(HOVER, LEAVE)
        .on_focus_change(move |c: &mut Canvas, focused, _: &mut Tx| {
            if focused {
                super::window::point(c, Told::Set(piece.set()));
            }
        })
        .on_hover_change(move |c: &mut Canvas, over, tx: &mut Tx| {
            super::window::hover(c, Told::Set(piece.set()), over, tx);
        })
        .on_drag(move |c: &mut Canvas, d: &mut Drag, _: &mut Tx| {
            drag(c, piece, d, rest, &places, board);
        })
        .on_key(move |c: &mut Canvas, ev: &KeyEvent, _: &mut Tx| {
            let to = piece.toward(&ev.key, pick(piece.set()));
            if let Some(to) = to {
                tell(c, |dialog| {
                    cancel(dialog);
                });
                put(c, piece.set(), to as f64);
            }
            to.is_some()
        });
    for (i, name) in piece.places().iter().enumerate() {
        if i != place {
            let words = tr!(
                "settings.arrange.move_to_the_name",
                name = crate::interface::i18n::label(name)
            );
            handle = handle.a11y_action(*name, words, move |c: &mut Canvas, _: &mut Tx| {
                put(c, piece.set(), i as f64);
            });
        }
    }
    let whole = el()
        .key(format!("{}-place", piece.key()))
        .absolute(0.0, 0.0)
        .size(0.0, 0.0)
        .center()
        .offset(at[0], at[1])
        .offset_motion(follow(held.is_none()))
        .pixel_snap_offset(false)
        .child(handle);
    el().absolute(0.0, 0.0).size(0.0, 0.0).child(whole)
}

/// The size of an item in the bar.
fn item_size(plan: &Plan, item: Item) -> [f32; 2] {
    let upright = plan.edge.upright();
    match item {
        Item::Gap(_) if upright => [plan.tool[0], SEPARATOR],
        Item::Gap(_) => [SEPARATOR, plan.tool[1]],
        Item::Zoom => {
            let ([w, h], step) = (plan.readout, plan.step);
            let steps = if plan.steps { 2.0 } else { 0.0 };
            if upright {
                [w, h + steps * step[1]]
            } else {
                [w + steps * step[0], h]
            }
        }
        _ => plan.tool,
    }
}

/// What takes hold of the items of the toolbar.
fn items(c: &Canvas, sorting: Option<&Sorting>, window: (f32, f32), scale: f32) -> Vec<El> {
    // Where they are goes by the order that is kept, not by the one that is tried.
    let mut dock = c.dock.clone();
    if let Some(sorting) = sorting {
        dock.items.clone_from(&sorting.had);
    }
    let left = layout::buttons_left();
    let (edge, corner) = (Edge::now(), Corner::now());
    let plan = layout::place(&dock, c.pages().len(), edge, corner, left, window).bar;
    let [left, top, ..] = plan.rect();
    let rest = plan.places.iter().map(|&(item, [x, y])| {
        let [w, h] = item_size(&plan, item);
        (item, [x, y, w, h])
    });
    let rest: Vec<_> = rest.collect();
    let one = |&(item, [x, y, w, h]): &(Item, [f32; 4])| {
        let hand = sorting.filter(|s| s.item == item && s.lifted);
        let [x, y] = hand.map_or([x, y], |s| s.at);
        let rest = rest.clone();
        el().key(format!("stage-{}", item.id()))
            .absolute(left + x, top + y)
            .size(w, h)
            .hit()
            .a11y_hidden()
            .cursor(dress(Cursor::Grab))
            .on_drag(move |c: &mut Canvas, d: &mut Drag, _: &mut Tx| {
                sort(c, item, d, &rest, scale);
            })
    };
    rest.iter().map(one).collect()
}

/// Takes an item along in the bar, past the others. `rest` is where all of them are without that.
fn sort(c: &mut Canvas, item: Item, d: &mut Drag, rest: &[(Item, [f32; 4])], scale: f32) {
    let Some(at) = rest.iter().position(|(other, _)| *other == item) else {
        return;
    };
    match d.phase {
        Phase::Down => tell(c, |dialog| {
            dialog.stage.stop();
            let [x, y, ..] = rest[at].1;
            let had = dialog.stage.board().map(|c| c.dock.items.clone());
            dialog.stage.sorting = Some(Sorting {
                item,
                had: had.unwrap_or_default(),
                at: [x, y],
                to: item,
                lifted: false,
            });
        }),
        Phase::Move => tell(c, |dialog| {
            let Some(sorting) = &mut dialog.stage.sorting else {
                return;
            };
            sorting.lifted |= d.dx.hypot(d.dy) > SLOP;
            if !sorting.lifted {
                return;
            }
            // It stays in the bar.
            let reach = |i: usize| {
                let ends = rest.iter().map(|(_, r)| (r[i], r[i] + r[i + 2]));
                ends.fold((f32::MAX, f32::MIN), |a, b| (a.0.min(b.0), a.1.max(b.1)))
            };
            let r = rest[at].1;
            let by = [d.dx, d.dy].map(|v| v / scale);
            sorting.at = [0, 1].map(|i| {
                let (from, to) = reach(i);
                (r[i] + by[i]).clamp(from, (to - r[i + 2]).max(from))
            });
            let mine = [0, 1].map(|i| sorting.at[i] + r[i + 2] / 2.0);
            let far = |r: [f32; 4]| {
                let at = middle(r);
                (at[0] - mine[0]).hypot(at[1] - mine[1])
            };
            let near = rest.iter().min_by(|a, b| far(a.1).total_cmp(&far(b.1)));
            sorting.to = near.map_or(item, |(other, _)| *other);
        }),
        Phase::Up => {
            let mut held = None;
            tell(c, |dialog| held = dialog.stage.sorting.take());
            let Some(sorting) = held else { return };
            if sorting.lifted && !d.cancelled() {
                change(c, |dock| dock.items = sorting.order(&dock.items));
            } else if let (false, Item::Tool(tool)) = (sorting.lifted, item) {
                tell(c, |dialog| dialog.stage.pick(tool));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::window;
    use super::*;
    use rune::{Env, Mods, Runtime};

    fn run(app: &mut Runtime<Canvas>, frames: usize) {
        for _ in 0..frames {
            app.frame(1.0 / 60.0);
        }
    }

    fn opened(size: (f32, f32)) -> Runtime<Canvas> {
        let mut app = Runtime::new(
            Canvas::default(),
            crate::canvas::window_view::view,
            size,
            Env::new(true, 1.0),
        );
        app.poll = Some(crate::canvas::frame_loop::poll);
        app.hooks.on_key_capture = Some(crate::commands::shortcuts::press);
        app.update(window::open);
        run(&mut app, 60);
        let (x, y) = app.find("app-tab-Layout").unwrap();
        app.pointer_down(x, y);
        app.pointer_up(x, y);
        run(&mut app, 60);
        app
    }

    fn rect(app: &Runtime<Canvas>, key: &str) -> [f32; 4] {
        app.presented(key).unwrap_or_else(|| panic!("no {key}")).0
    }

    /// Takes a piece to a place in the picture, given in shares of it, and keeps hold of it.
    fn carry(app: &mut Runtime<Canvas>, key: &str, [x, y]: [f32; 2]) -> [f32; 2] {
        let from = middle(rect(app, key));
        let picture = rect(app, "arrange-window");
        let to = [picture[0] + picture[2] * x, picture[1] + picture[3] * y];
        app.pointer_move(from[0], from[1]);
        app.pointer_down(from[0], from[1]);
        for i in 1..=8 {
            let at = [0, 1].map(|k| from[k] + (to[k] - from[k]) * i as f32 / 8.0);
            app.pointer_move(at[0], at[1]);
            app.frame(1.0 / 60.0);
        }
        run(app, 30);
        to
    }

    fn now() -> [usize; 2] {
        [pick(Set::ToolbarAt), pick(Set::PagesAt)]
    }

    #[test]
    fn a_piece_goes_where_it_is_dropped_and_the_window_with_it() {
        for size in [(1200.0, 800.0), (640.0, 480.0)] {
            let mut app = opened(size);
            let spots = [[0.5, 0.97], [0.5, 0.03], [0.02, 0.5], [0.98, 0.5]];
            for (i, spot) in spots.into_iter().enumerate().rev() {
                let had = now()[0];
                let to = carry(&mut app, "arrange-toolbar", spot);
                assert_eq!(now()[0], had, "nothing moves until it is dropped");
                assert!(app.presented("arrange-nearest").is_some());
                let held = middle(rect(&app, "arrange-toolbar"));
                assert!(
                    (held[0] - to[0]).hypot(held[1] - to[1]) < 2.0,
                    "{held:?} {to:?}"
                );
                app.pointer_up(to[0], to[1]);
                run(&mut app, 60);
                assert_eq!(now()[0], i, "{size:?}");
                assert!(app.find("arrange-nearest").is_none());
            }
            let spots = [[0.1, 0.1], [0.9, 0.2], [0.1, 0.9], [0.9, 0.9]];
            for (i, spot) in spots.into_iter().enumerate().rev() {
                let to = carry(&mut app, "arrange-pages", spot);
                app.pointer_up(to[0], to[1]);
                run(&mut app, 60);
                assert_eq!(now()[1], i, "{size:?}");
            }
        }
    }

    #[test]
    fn the_window_buttons_go_to_the_side_they_are_dropped_on() {
        for size in [(1200.0, 800.0), (640.0, 480.0)] {
            let mut app = opened(size);
            for (left, spot) in [(true, [0.1, 0.3]), (false, [0.9, 0.3])] {
                let to = carry(&mut app, "arrange-buttons", spot);
                app.pointer_up(to[0], to[1]);
                run(&mut app, 60);
                assert_eq!(layout::buttons_left(), left, "{size:?}");
                let drawn = rect(&app, "window-controls");
                assert_eq!(drawn, layout::buttons(left, size));
                let close = rect(&app, "window-close");
                let outer = if left { 0.0 } else { size.0 - close[2] };
                assert_eq!(close[0], outer, "close is in the corner");
            }
        }
        let mut app = opened((1200.0, 800.0));
        app.update(|_, tx| tx.focus("arrange-buttons", true));
        for (key, left) in [(Key::Left, true), (Key::Right, false)] {
            app.key(KeyEvent {
                key,
                mods: Mods::NONE,
            });
            run(&mut app, 40);
            assert_eq!(layout::buttons_left(), left);
        }
    }

    #[test]
    fn the_layers_go_anywhere_and_into_the_corners() {
        for size in [(1200.0, 800.0), (900.0, 620.0)] {
            let mut app = opened(size);
            let spot = |app: &Runtime<Canvas>| panel::placement::spot(&app.state, size).unwrap().rect;
            let had = spot(&app);
            let to = carry(&mut app, "arrange-layers", [0.4, 0.45]);
            assert_eq!(spot(&app), had, "nothing moves until it is dropped");
            app.pointer_up(to[0], to[1]);
            run(&mut app, 60);
            let at = middle(spot(&app));
            let near = |a: f32, b: f32| (a - b).abs() < 4.0;
            assert!(
                near(at[0], size.0 * 0.4) && near(at[1], size.1 * 0.45),
                "{at:?}"
            );
            let drawn = middle(rect(&app, "arrange-layers"));
            assert!(near(drawn[0], to[0]) && near(drawn[1], to[1]));
            assert!(app.state.layers.moved());

            // Dropped on the toolbar it goes beside it.
            let to = carry(&mut app, "arrange-layers", [0.5, 0.95]);
            app.pointer_up(to[0], to[1]);
            run(&mut app, 60);
            let bar = layout::of(&app.state, size).bar.rect();
            assert!(!layout::overlap(spot(&app), bar));

            app.update(|_, tx| tx.focus("arrange-layers", true));
            for (key, corner) in [
                (Key::Left, None),
                (Key::Up, Some(Corner::TopLeft)),
                (Key::Right, Some(Corner::TopRight)),
                (Key::Down, Some(Corner::BottomRight)),
            ] {
                app.key(KeyEvent {
                    key,
                    mods: Mods::NONE,
                });
                run(&mut app, 40);
                if let Some(corner) = corner {
                    assert_eq!(pick(Set::LayersAt), corner as usize);
                }
            }
            assert!(!app.state.layers.moved());
            assert_eq!(spot(&app), had);
        }
    }

    #[test]
    fn resetting_the_tab_puts_the_layers_back() {
        let mut app = opened((1200.0, 800.0));
        // The same corner, only further in.
        let to = carry(&mut app, "arrange-layers", [0.7, 0.55]);
        app.pointer_up(to[0], to[1]);
        run(&mut app, 60);
        assert!(app.state.layers.moved());
        let (x, y) = app.find("app-reset-tab").unwrap();
        app.pointer_down(x, y);
        app.pointer_up(x, y);
        run(&mut app, 40);
        assert!(!app.state.layers.moved());
        assert!(!panel::Panel::read(app.state.presets.prefs()).moved());
        // Without the panel there is nothing to arrange.
        app.update(|c, _| put(c, Set::LayersPanel, 0.0));
        run(&mut app, 40);
        assert!(app.presented("arrange-layers").is_none());
    }

    #[test]
    fn escape_and_a_plain_click_leave_everything_as_it_was() {
        let mut app = opened((1200.0, 800.0));
        let to = carry(&mut app, "arrange-toolbar", [0.02, 0.5]);
        app.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::NONE,
        });
        run(&mut app, 30);
        app.pointer_up(to[0], to[1]);
        run(&mut app, 30);
        assert_eq!(now(), [0, 0]);
        assert!(app.state.app_settings.is_some(), "only the piece went back");
        let [x, y] = middle(rect(&app, "arrange-pages"));
        app.pointer_down(x, y);
        app.pointer_up(x, y);
        assert_eq!(now(), [0, 0]);
    }

    #[test]
    fn the_arrow_keys_move_a_piece_and_it_is_kept_until_it_is_reset() {
        let mut app = opened((1200.0, 800.0));
        let press = |app: &mut Runtime<Canvas>, key| {
            app.key(KeyEvent {
                key,
                mods: Mods::NONE,
            });
            run(app, 40);
        };
        app.update(|_, tx| tx.focus("arrange-toolbar", true));
        press(&mut app, Key::Left);
        assert_eq!(now(), [Edge::Left as usize, 0]);
        app.update(|_, tx| tx.focus("arrange-pages", true));
        press(&mut app, Key::Down);
        press(&mut app, Key::Right);
        assert_eq!(now()[1], Corner::BottomRight as usize);
        assert_eq!(app.presented_focus_key(), Some("arrange-pages"));

        // As after a restart.
        super::super::load(app.state.presets.prefs_mut());
        assert_eq!(now(), [2, 3]);
        let (x, y) = app.find("app-reset-tab").unwrap();
        app.pointer_down(x, y);
        app.pointer_up(x, y);
        run(&mut app, 40);
        super::super::load(app.state.presets.prefs_mut());
        assert_eq!(now(), [0, 0]);
    }
}
