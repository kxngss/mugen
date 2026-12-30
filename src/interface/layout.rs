//! Where the toolbar, the pages bar and the window buttons stand in the window, and what that leaves of it. Drawing,
//! hiding, the zones that call a bar back and whatever keeps clear of one all read it from here.
//! The page settings have no place of their own: they open on the side of the pages bar.

use crate::app::titlebar::{BAND, CONTROLS};
use crate::app_settings::{self, Set};
use crate::canvas::Canvas;
use crate::pages::page_settings::WIDTH;
use crate::toolbar::dock::{AUTO, Dock, Plan};
use rune::Side;

/// An edge of the window, in the order its setting names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Bottom,
    Top,
    Left,
    Right,
}

impl Edge {
    pub const ALL: [Self; 4] = [Self::Bottom, Self::Top, Self::Left, Self::Right];

    /// The one the toolbar is on.
    pub fn now() -> Self {
        Self::ALL[app_settings::pick(Set::ToolbarAt)]
    }

    /// Whether a bar on it stands upright.
    pub fn upright(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }

    /// One step over the edge, out of the window.
    pub fn out(self) -> [f32; 2] {
        match self {
            Self::Bottom => [0.0, 1.0],
            Self::Top => [0.0, -1.0],
            Self::Left => [-1.0, 0.0],
            Self::Right => [1.0, 0.0],
        }
    }

    /// The side of the bar that faces the middle of the window, where everything opens.
    pub fn inner(self) -> Side {
        match self {
            Self::Bottom => Side::Top,
            Self::Top => Side::Bottom,
            Self::Left => Side::Right,
            Self::Right => Side::Left,
        }
    }

    /// How far a point is from the edge.
    fn depth(self, [x, y]: [f32; 2], (w, h): (f32, f32)) -> f32 {
        match self {
            Self::Bottom => h - y,
            Self::Top => y,
            Self::Left => x,
            Self::Right => w - x,
        }
    }
}

/// A corner of the window, in the order its setting names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Corner {
    pub const ALL: [Self; 4] = [
        Self::TopLeft,
        Self::TopRight,
        Self::BottomLeft,
        Self::BottomRight,
    ];

    /// The one the pages bar is in.
    pub fn now() -> Self {
        Self::ALL[app_settings::pick(Set::PagesAt)]
    }

    pub fn at(right: bool, bottom: bool) -> Self {
        Self::ALL[usize::from(right) + 2 * usize::from(bottom)]
    }

    pub fn right(self) -> bool {
        matches!(self, Self::TopRight | Self::BottomRight)
    }

    pub fn bottom(self) -> bool {
        matches!(self, Self::BottomLeft | Self::BottomRight)
    }
}

/// Room at the ends of the toolbar, and between it and what is beside it.
const SIDE: f32 = 12.0;
/// Room over the toolbar's inner side, clear of a tool that is raised over it.
pub const OVER: f32 = 16.0;
/// How close to the toolbar the pointer calls it up, and to the pages bar.
const NEAR: f32 = 56.0;
pub const NEAR_PAGES: f32 = 40.0;
/// Under the window buttons.
pub const UNDER: f32 = BAND + 4.0;
/// How large the pages bar or the panel of the layers is, next to medium.
#[derive(Clone, Copy)]
pub struct Scale(pub f32);

impl Scale {
    /// What `set` says, for a window of this size.
    pub fn now(dock: &Dock, set: Set, viewport: (f32, f32)) -> Self {
        Self(match app_settings::pick(set) {
            // In step with the toolbar, whose medium tools are 40 points.
            AUTO => dock.fitting(viewport) / 40.0,
            size => [0.86, 1.0, 1.2][size],
        })
    }

    pub fn of(self, measure: f32) -> f32 {
        (measure * self.0).round()
    }

    /// Letters change less, so that small ones can still be read.
    pub fn letters(self, size: f32) -> f32 {
        size * (1.0 + (self.0 - 1.0) * 0.7)
    }
}

/// Height of the closed pages bar at medium size.
const CLOSED: f32 = 44.0;
/// Room an open list of pages leaves at the foot of the window for the toolbar.
const FOOT: f32 = 84.0;

/// The pages bar: how far from the sides of its corner, and how large.
#[derive(Clone, Debug, PartialEq)]
pub struct Pages {
    pub corner: Corner,
    pub side: f32,
    pub end: f32,
    /// Its width open and closed.
    pub width: f32,
    pub closed: f32,
    /// How tall it is closed.
    pub tall: f32,
    /// How tall the open list may get.
    pub room: f32,
}

impl Pages {
    /// Its box in the window, `height` tall.
    fn rect(&self, width: f32, height: f32, (w, h): (f32, f32)) -> [f32; 4] {
        let x = if self.corner.right() {
            w - self.side - width
        } else {
            self.side
        };
        let y = if self.corner.bottom() {
            h - self.end - height
        } else {
            self.end
        };
        [x, y, width, height]
    }

    pub fn closed_rect(&self, viewport: (f32, f32)) -> [f32; 4] {
        self.rect(self.closed, self.tall, viewport)
    }

    /// Whether the pointer is close enough to the closed bar to want it.
    pub fn near(&self, [x, y]: [f32; 2], (w, h): (f32, f32)) -> bool {
        let across = if self.corner.right() { w - x } else { x };
        let down = if self.corner.bottom() { h - y } else { y };
        across < self.side + self.closed + NEAR_PAGES && down < self.end + self.tall + NEAR_PAGES
    }
}

/// Where both bars are.
pub struct Places {
    pub bar: Plan,
    pub pages: Pages,
}

pub fn overlap(a: [f32; 4], b: [f32; 4]) -> bool {
    (0..2).all(|i| a[i] < b[i] + b[i + 2] && b[i] < a[i] + a[i + 2])
}

/// Whether the window buttons are at the top left instead of the top right.
pub fn buttons_left() -> bool {
    app_settings::pick(Set::ButtonsAt) == 1
}

/// The window buttons, in their top corner.
pub fn buttons(left: bool, viewport: (f32, f32)) -> [f32; 4] {
    let x = if left { 0.0 } else { viewport.0 - CONTROLS };
    [x, 0.0, CONTROLS, BAND]
}

/// Where the bars are now.
pub fn of(c: &Canvas, viewport: (f32, f32)) -> Places {
    let pages = c.pages().len();
    place(
        &c.dock,
        pages,
        Edge::now(),
        Corner::now(),
        buttons_left(),
        viewport,
    )
}

/// Where the bars go for a choice of places, with the window buttons on the `left` or the right. Both stay where they are wanted: where they would meet,
/// the toolbar moves along its edge if that is enough, and otherwise the pages bar moves in past it.
pub fn place(
    dock: &Dock,
    pages: usize,
    edge: Edge,
    corner: Corner,
    left: bool,
    viewport: (f32, f32),
) -> Places {
    let (vw, vh) = viewport;
    let inset = if vw < 500.0 || vh < 400.0 { 10.0 } else { 20.0 };
    let margin = if vw < 320.0 || vh < 320.0 { 12.0 } else { 20.0 };
    let along = [SIDE, vw - SIDE];

    let mut bar = match edge {
        Edge::Bottom => {
            let mut bar = Plan::new(dock, edge, along, viewport);
            bar.y = (vh - bar.height - margin).max(0.0);
            bar
        }
        Edge::Top => {
            // Beside the window buttons as long as one row fits there, or else under them.
            let beside = if left {
                [CONTROLS + SIDE, vw - SIDE]
            } else {
                [SIDE, vw - CONTROLS - SIDE]
            };
            let bar = Plan::new(dock, edge, beside, viewport);
            if bar.lines == 1 && bar.width <= beside[1] - beside[0] {
                bar.against_edge()
            } else {
                let mut bar = Plan::new(dock, edge, along, viewport);
                bar.y = UNDER;
                bar
            }
        }
        Edge::Left | Edge::Right => {
            let mut bar = Plan::new(dock, edge, [BAND + 8.0, vh - SIDE], viewport);
            bar.x = if edge == Edge::Left {
                margin
            } else {
                vw - bar.width - margin
            };
            bar
        }
    };
    bar.settle(viewport);

    // An open list is tall, so beside an upright toolbar the pages bar is always past it.
    let past = if edge.upright() {
        margin + bar.width + OVER
    } else {
        inset
    };
    let same_side = edge.upright() && corner.right() == (edge == Edge::Right);
    let side = if same_side { past } else { inset };
    let room = (vw - inset - past).max(0.0);
    let scale = Scale::now(dock, Set::PagesSize, viewport);
    let least = if edge.upright() { 88.0 } else { 168.0 };
    let width = room.clamp(least, scale.of(258.0));
    // Closed it also holds Settings, so it runs a little wider than the open list.
    let widest = (width + scale.of(72.0)).min(room);
    let closed = if pages > 1 {
        widest
    } else {
        width.min(scale.of(236.0))
    };
    let mut spot = Pages {
        corner,
        side,
        end: inset,
        width,
        closed,
        tall: scale.of(CLOSED),
        room: 0.0,
    };
    let level = spot.clone();
    let span = |width: f32| {
        let [x, _, w, _] = level.rect(width, 0.0, viewport);
        [x, x + w]
    };
    let [from, to] = span(width.max(closed));
    let under_buttons = if left {
        from < CONTROLS
    } else {
        to > vw - CONTROLS
    };
    let head = if under_buttons { UNDER } else { inset };
    if !corner.bottom() {
        spot.end = head;
    }

    // Both along one edge. The room is kept for several pages, so a second one moves nothing.
    if !edge.upright() && corner.bottom() == (edge == Edge::Bottom) {
        let mine = span(widest.max(width));
        let mut free = bar.span;
        if corner.right() {
            free[1] = free[1].min(mine[0] - SIDE);
        } else {
            free[0] = free[0].max(mine[1] + SIDE);
        }
        // Under the window buttons the pages bar is lower anyway, so there it just goes below.
        let clear = free[0] <= bar.x && bar.x + bar.width <= free[1];
        let moves = edge == Edge::Bottom || corner.right() == left || clear;
        if moves && bar.width <= free[1] - free[0] {
            bar.span = free;
            bar.settle(viewport);
        } else if corner.bottom() {
            spot.end = vh - bar.y + OVER;
        } else {
            spot.end = spot.end.max(bar.y + bar.height + OVER);
        }
    }

    let meets = {
        let [from, to] = span(width);
        !edge.upright() && from < bar.x + bar.width && bar.x < to
    };
    let far = match (corner.bottom(), edge) {
        (false, Edge::Bottom) if meets => FOOT.max(vh - bar.y + 4.0),
        (false, Edge::Bottom) => FOOT,
        (true, Edge::Top) if meets => bar.y + bar.height + OVER,
        (true, _) => head,
        _ => inset,
    };
    spot.room = vh - spot.end - far;
    Places { bar, pages: spot }
}

impl Places {
    /// Whether the pointer is close enough to the toolbar to want it: around it, or at its edge of
    /// the window.
    pub fn near_bar(&self, at: [f32; 2], viewport: (f32, f32)) -> bool {
        let bar = &self.bar;
        let (at_along, from, long) = if bar.edge.upright() {
            (at[1], bar.y, bar.height)
        } else {
            (at[0], bar.x, bar.width)
        };
        let beside = (from - NEAR..=from + long + NEAR).contains(&at_along);
        let depth = bar.edge.depth(at, viewport);
        depth < 8.0 || beside && depth < self.reach(viewport) + NEAR
    }

    /// How far the toolbar reaches in from its edge of the window.
    pub fn reach(&self, viewport: (f32, f32)) -> f32 {
        let [x, y, w, h] = self.bar.rect();
        let inner = match self.bar.edge {
            Edge::Bottom | Edge::Right => [x, y],
            Edge::Top | Edge::Left => [x + w, y + h],
        };
        self.bar.edge.depth(inner, viewport)
    }

    /// Whether the toolbar's open settings need the place of the pages bar, which then makes way.
    /// `list` is how tall that is while its list is open.
    pub fn crowded(&self, grown: [f32; 4], list: Option<f32>, viewport: (f32, f32)) -> bool {
        let pages = &self.pages;
        overlap(
            grown,
            match list {
                Some(height) => pages.rect(pages.width, height, viewport),
                None => pages.closed_rect(viewport),
            },
        )
    }

    /// The left, top, right and bottom of the window without what the toolbar takes.
    fn beside_bar(&self, viewport: (f32, f32)) -> [f32; 4] {
        let (w, h) = viewport;
        let reach = self.reach(viewport);
        match self.bar.edge {
            Edge::Bottom => [0.0, 0.0, w, h - reach],
            Edge::Top => [0.0, reach, w, h],
            Edge::Left => [reach, 0.0, w, h],
            Edge::Right => [0.0, 0.0, w - reach, h],
        }
    }
}

/// `rect` moved into the window, `gap` clear of its edges and below the window's buttons.
pub fn inside([x, y, w, h]: [f32; 4], gap: f32, viewport: (f32, f32)) -> [f32; 2] {
    let x = x.min(viewport.0 - w - gap).max(gap);
    [x, y.min(viewport.1 - h - gap).max(UNDER)]
}

/// Where a card lies closest to the place it is wanted at without covering the bars or the layers. Where the
/// window has no room for that, it only stays inside.
pub fn clear(c: &Canvas, want: [f32; 4], gap: f32, viewport: (f32, f32)) -> [f32; 2] {
    clear_of(c, want, None, gap, viewport)
}

/// The same for a card that must not cover something else either.
pub fn clear_of(
    c: &Canvas,
    want: [f32; 4],
    other: Option<[f32; 4]>,
    gap: f32,
    viewport: (f32, f32),
) -> [f32; 2] {
    let mut taken = bars(c, viewport).to_vec();
    taken.extend(other);
    taken.extend(crate::pages::layers::panel::placement::spot(c, viewport).map(|spot| spot.rect));
    beside_all(want, &taken, gap, viewport).unwrap_or_else(|| inside(want, gap, viewport))
}

/// Like `clear`, for the panel of the layers itself, and `None` where the window has no room.
pub fn beside_bars(c: &Canvas, want: [f32; 4], gap: f32, viewport: (f32, f32)) -> Option<[f32; 2]> {
    beside_all(want, &bars(c, viewport), gap, viewport)
}

/// What the toolbar and the pages bar take of the window.
pub fn bars(c: &Canvas, viewport: (f32, f32)) -> [[f32; 4]; 2] {
    let places = of(c, viewport);
    let pages = &places.pages;
    [
        places.bar.rect(),
        match crate::pages::pages_bar::list(c, pages) {
            Some(height) => pages.rect(pages.width, height, viewport),
            None => pages.closed_rect(viewport),
        },
    ]
}

/// The place for `want` that is clear of everything `taken` and the least way off.
pub fn beside_all(
    want: [f32; 4],
    taken: &[[f32; 4]],
    gap: f32,
    viewport: (f32, f32),
) -> Option<[f32; 2]> {
    let [_, _, w, h] = want;
    let home = inside(want, gap, viewport);
    // The nearest free place is level with where it is wanted or right beside something.
    let (mut across, mut down) = (vec![home[0]], vec![home[1]]);
    for [x, y, wide, high] in taken {
        across.extend([x - gap - w, x + wide + gap]);
        down.extend([y - gap - h, y + high + gap]);
    }
    let way = |[x, y]: [f32; 2]| (x - home[0]).hypot(y - home[1]);
    across
        .iter()
        .flat_map(|&x| down.iter().map(move |&y| [x, y]))
        .filter(|&[x, y]| inside([x, y, w, h], gap, viewport) == [x, y])
        .filter(|&[x, y]| !taken.iter().any(|other| overlap([x, y, w, h], *other)))
        .min_by(|a, b| way(*a).total_cmp(&way(*b)))
}

/// The page settings, over the whole height of their side.
pub fn settings(viewport: (f32, f32)) -> [f32; 4] {
    settings_beside(Corner::now(), viewport)
}

/// The page settings with the pages bar in `corner`.
pub fn settings_beside(corner: Corner, viewport: (f32, f32)) -> [f32; 4] {
    let width = viewport.0.min(WIDTH);
    let x = if corner.right() {
        viewport.0 - width
    } else {
        0.0
    };
    [x, 0.0, width, viewport.1]
}

/// The least of a view that is worth keeping clear of the controls.
const ROOM: f32 = 120.0;

/// The left, top, right and bottom of what the controls leave of the view in use for the page.
pub fn free(c: &Canvas, viewport: (f32, f32)) -> [f32; 4] {
    let (pane, left) = (c.pane(viewport), uncovered(c, viewport));
    let both = [
        pane[0].max(left[0]),
        pane[1].max(left[1]),
        pane[2].min(left[2]),
        pane[3].min(left[3]),
    ];
    let narrow = both[2] - both[0] < ROOM || both[3] - both[1] < ROOM;
    if narrow && pane != [0.0, 0.0, viewport.0, viewport.1] {
        pane
    } else {
        both
    }
}

/// The same of the whole window.
fn uncovered(c: &Canvas, viewport: (f32, f32)) -> [f32; 4] {
    if c.calm.focus {
        return [0.0, 0.0, viewport.0, viewport.1];
    }
    if c.settings.is_none() && !c.stock.is_open() {
        return of(c, viewport).beside_bar(viewport);
    }
    let [x, _, width, _] = settings(viewport);
    if x > 0.0 {
        [0.0, 0.0, x, viewport.1]
    } else {
        [width, 0.0, viewport.0, viewport.1]
    }
}

/// Where a bar over the page may lie, `gap` clear of the window's edges: left, top, right, bottom.
pub fn over_page(c: &Canvas, gap: f32, viewport: (f32, f32)) -> [f32; 4] {
    let (w, h) = viewport;
    if c.calm.focus {
        return [gap, BAND, w - gap, h - gap];
    }
    let places = of(c, viewport);
    let [l, t, r, b] = places.beside_bar(viewport);
    match places.bar.edge {
        Edge::Bottom => [gap, BAND, w - gap, (h - 96.0).min(b - OVER)],
        Edge::Top => [gap, BAND.max(t + OVER), w - gap, h - gap],
        Edge::Left => [l + OVER, BAND, w - gap, h - gap],
        Edge::Right => [gap, BAND, r - OVER, h - gap],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::Tool;
    use rune::prefs::Prefs;
    use rune::{Env, PointerButton, Runtime};

    const SIZES: [(f32, f32); 10] = [
        (240.0, 320.0),
        (260.0, 480.0),
        (420.0, 500.0),
        (500.0, 900.0),
        (640.0, 480.0),
        (800.0, 360.0),
        (800.0, 600.0),
        (1000.0, 700.0),
        (1200.0, 800.0),
        (2560.0, 1440.0),
    ];

    #[test]
    fn nothing_covers_anything_wherever_the_bars_are() {
        let mut dock = Dock::read(&Prefs::memory());
        for (size, labels) in [(0, false), (1, false), (1, true), (2, true), (3, false)] {
            (dock.size, dock.labels) = (size, labels);
            app_settings::show(Set::PagesSize, size as f64);
            for viewport in SIZES {
                for edge in Edge::ALL {
                    for corner in Corner::ALL {
                        for (count, left) in
                            [1, 2, 9].into_iter().flat_map(|n| [(n, false), (n, true)])
                        {
                            let what = format!(
                                "{edge:?} {corner:?} {left} {viewport:?} {count} {size} {labels}"
                            );
                            let at = place(&dock, count, edge, corner, left, viewport);
                            let buttons = buttons(left, viewport);
                            let bar = at.bar.rect();
                            let pages = &at.pages;
                            assert!(pages.room >= 100.0, "a list to use: {} {what}", pages.room);
                            let open = pages.rect(pages.width, pages.room, viewport);
                            let closed = pages.closed_rect(viewport);
                            for (a, b) in [
                                (bar, buttons),
                                (bar, open),
                                (bar, closed),
                                (open, buttons),
                                (closed, buttons),
                            ] {
                                assert!(!overlap(a, b), "{a:?} {b:?} {what}");
                            }
                            for [x, y, w, h] in [bar, open, closed] {
                                assert!(x >= 0.0 && y >= 0.0, "{what}");
                                assert!(
                                    x + w <= viewport.0 && y + h <= viewport.1,
                                    "{:?} {what}",
                                    [x, y, w, h]
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_usual_places_are_where_they_always_were() {
        let dock = Dock::read(&Prefs::memory());
        let at = |viewport| place(&dock, 1, Edge::Bottom, Corner::TopLeft, false, viewport);
        let places = at((1200.0, 800.0));
        assert_eq!(places.bar.y + places.bar.height, 780.0);
        assert_eq!(places.bar.x * 2.0 + places.bar.width, 1200.0);
        assert_eq!(
            places.pages.closed_rect((1200.0, 800.0)),
            [20.0, 20.0, 236.0, 44.0]
        );
        assert_eq!(places.pages.room, 800.0 - 20.0 - 84.0);
        // Under the window buttons where it would reach them.
        assert_eq!(at((400.0, 500.0)).pages.end, 40.0);
    }

    #[test]
    fn a_bar_at_the_top_is_against_it_while_it_fits_beside_the_buttons() {
        let dock = Dock::read(&Prefs::memory());
        let top = |vw| place(&dock, 1, Edge::Top, Corner::BottomLeft, false, (vw, 700.0)).bar;
        assert_eq!((top(1200.0).y, top(1200.0).corners[0]), (0.0, 0.0));
        assert_eq!(top(800.0).y, 0.0);
        assert_eq!(top(420.0).y, UNDER);
        assert!(top(420.0).corners[0] > 0.0);
        let bar = place(
            &dock,
            1,
            Edge::Top,
            Corner::BottomLeft,
            true,
            (800.0, 700.0),
        )
        .bar;
        assert!(
            bar.y == 0.0 && bar.x >= CONTROLS,
            "beside them on the left too"
        );
    }

    #[test]
    fn the_zones_follow_the_bars() {
        let dock = Dock::read(&Prefs::memory());
        let viewport = (1200.0, 800.0);
        let spots = [[600.0, 795.0], [600.0, 5.0], [5.0, 400.0], [1195.0, 400.0]];
        for (i, edge) in Edge::ALL.into_iter().enumerate() {
            let at = place(&dock, 1, edge, Corner::TopLeft, false, viewport);
            for (k, spot) in spots.into_iter().enumerate() {
                assert_eq!(at.near_bar(spot, viewport), i == k, "{edge:?} {spot:?}");
            }
        }
        let spots = [[30.0, 60.0], [1170.0, 60.0], [30.0, 740.0], [1170.0, 740.0]];
        for (i, corner) in Corner::ALL.into_iter().enumerate() {
            let at = place(&dock, 1, Edge::Bottom, corner, false, viewport);
            for (k, spot) in spots.into_iter().enumerate() {
                assert_eq!(at.pages.near(spot, viewport), i == k, "{corner:?} {spot:?}");
            }
        }
    }

    fn app(size: (f32, f32), edge: Edge, corner: Corner) -> Runtime<Canvas> {
        let mut app = Runtime::new(
            Canvas::default(),
            crate::canvas::window_view::view,
            size,
            Env::new(true, 1.0),
        );
        app.poll = Some(crate::canvas::frame_loop::poll);
        app.update(|c, _| {
            app_settings::put(c, Set::ToolbarAt, edge as usize as f64);
            app_settings::put(c, Set::PagesAt, corner as usize as f64);
        });
        run(&mut app, 1.0);
        app
    }

    fn run(app: &mut Runtime<Canvas>, seconds: f64) {
        for _ in 0..(seconds * 30.0).round() as usize {
            app.frame(1.0 / 30.0);
        }
    }

    fn rect(app: &Runtime<Canvas>, key: &str) -> [f32; 4] {
        app.presented(key).unwrap_or_else(|| panic!("no {key}")).0
    }

    fn click(app: &mut Runtime<Canvas>, key: &str) {
        let (x, y) = app.find(key).unwrap_or_else(|| panic!("no {key}"));
        app.pointer_move(x, y);
        app.pointer_down(x, y);
        app.pointer_up(x, y);
        run(app, 0.8);
    }

    fn same(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1.0)
    }

    fn inside([x, y, w, h]: [f32; 4], (vw, vh): (f32, f32)) -> bool {
        x > -0.6 && y > -0.6 && x + w < vw + 0.6 && y + h < vh + 0.6
    }

    #[test]
    fn bars_are_where_they_are_laid_out_in_every_language() {
        let size = (1200.0, 800.0);
        let mut app = app(size, Edge::Bottom, Corner::TopLeft);
        for i in 0..crate::interface::i18n::NAMES.len() {
            app_settings::show(Set::Language, i as f64);
            app.update(|_, _| {});
            run(&mut app, 1.0);
            let tag = crate::interface::i18n::language();
            let pages = of(&app.state, size).pages.closed_rect(size);
            assert!(same(rect(&app, "pages"), pages), "{tag}");
            let layers = crate::pages::layers::panel::placement::spot(&app.state, size).unwrap().rect;
            assert!(same(rect(&app, "layers"), layers), "{tag}");
        }
        app_settings::show(Set::Language, 0.0);
    }

    fn everywhere(sizes: &[(f32, f32)], check: impl Fn(Edge, Corner, (f32, f32), &str)) {
        for &size in sizes {
            for edge in Edge::ALL {
                for corner in Corner::ALL {
                    check(edge, corner, size, &format!("{edge:?} {corner:?} {size:?}"));
                }
            }
        }
    }

    #[test]
    fn the_bars_are_drawn_where_the_layout_says_and_pages_can_be_used_there() {
        everywhere(
            &[(1200.0, 800.0), (420.0, 480.0)],
            |edge, corner, size, what| {
                let mut app = app(size, edge, corner);
                let at = of(&app.state, size);
                assert!(same(rect(&app, "toolbar-surface"), at.bar.rect()), "{what}");
                assert!(
                    same(rect(&app, "pages"), at.pages.closed_rect(size)),
                    "{what}"
                );
                let mut last = [0.0; 4];
                for key in ["pencil", "undo", crate::file::prompts::BUTTON] {
                    let key = if key == "pencil" {
                        Tool::Pencil.key()
                    } else {
                        key
                    };
                    last = rect(&app, key);
                    assert!(
                        inside(last, size) && overlap(last, at.bar.rect()),
                        "{key} {what}"
                    );
                }
                assert!(last[2] > 0.0);

                click(&mut app, "show-pages");
                click(&mut app, "add-page");
                let at = of(&app.state, size);
                let list = rect(&app, "pages");
                let closed = at.pages.closed_rect(size);
                assert!(
                    inside(list, size) && !overlap(list, at.bar.rect()),
                    "{what}"
                );
                // It opens away from its corner.
                let near = |i: usize, far: bool| {
                    let end = |r: [f32; 4]| r[i] + if far { r[i + 2] } else { 0.0 };
                    (end(list) - end(closed)).abs() < 1.0
                };
                assert!(
                    near(0, corner.right()) && near(1, corner.bottom()),
                    "{what}"
                );
                assert!(list[3] > closed[3] + 40.0, "{what}");
                if size.1 < 500.0 {
                    return;
                }
                let (x, y) = app.find("page-1").unwrap();
                app.pointer_move(x, y);
                app.pointer_down(x, y);
                for i in 1..=8 {
                    app.pointer_move(x, y + 9.0 * i as f32);
                    app.frame(0.03);
                }
                app.pointer_up(x, y + 72.0);
                run(&mut app, 0.5);
                let order: Vec<usize> = app.state.pages().iter().map(|p| p.id).collect();
                assert_eq!(order, [2, 1], "{what}");
                click(&mut app, "more-1");
                assert!(inside(rect(&app, "page-menu"), size), "{what}");
            },
        );
    }

    #[test]
    fn the_settings_and_the_menu_open_inwards_and_cover_no_window_button() {
        everywhere(
            &[(1100.0, 760.0), (420.0, 480.0)],
            |edge, corner, size, what| {
                let mut app = app(size, edge, corner);
                let bar = rect(&app, "toolbar-surface");
                let (x, y) = app.find(Tool::Pencil.key()).unwrap();
                app.pointer_move(x, y);
                app.button_down(x, y, PointerButton::Secondary);
                app.button_up(x, y, PointerButton::Secondary);
                run(&mut app, 1.5);
                let grown = rect(&app, "toolbar-surface");
                let buttons = [size.0 - CONTROLS, 0.0, CONTROLS, BAND];
                assert!(inside(grown, size) && !overlap(grown, buttons), "{what}");
                let [out_x, out_y] = edge.out();
                let i = usize::from(!edge.upright());
                let outer = |r: [f32; 4]| r[i] + if out_x + out_y > 0.0 { r[i + 2] } else { 0.0 };
                assert!((outer(grown) - outer(bar)).abs() < 1.0, "{what}");
                assert!(grown[i + 2] > bar[i + 2] + 90.0, "{what}");
                let tray = rect(&app, "tray");
                assert!(!overlap(tray, bar), "{tray:?} {bar:?} {what}");
                if let Some((pages, seen)) = app.presented("pages") {
                    assert!(seen == 0.0 || !overlap(pages, grown), "{what}");
                }
                app.update(crate::toolbar::panel::close);
                run(&mut app, 1.0);
                click(&mut app, crate::file::prompts::BUTTON);
                let menu = rect(&app, "app-menu");
                assert!(inside(menu, size) && !overlap(menu, bar), "{menu:?} {what}");
                let mut entries = menu;
                for key in ["menu-file", "menu-canvas"] {
                    // At the end that the entries of the one before leave free.
                    let [x, y, w, h] = rect(&app, key);
                    let x = if entries[0] < menu[0] {
                        x + w - 10.0
                    } else {
                        x + 10.0
                    };
                    app.pointer_move(x, y + h / 2.0);
                    app.pointer_down(x, y + h / 2.0);
                    app.pointer_up(x, y + h / 2.0);
                    run(&mut app, 0.8);
                    entries = rect(&app, &format!("{key}-entries"));
                    assert!(inside(entries, size), "{entries:?} {what}");
                    // Only a narrow window has no room beside the menu.
                    assert!(!overlap(entries, menu) || size.0 < 700.0, "{what}");
                }
                for key in ["menu-find", "menu-clear"] {
                    app.update(|c, tx| crate::commands::cog_menu::toggle(c, tx));
                    app.update(|c, tx| crate::commands::cog_menu::toggle(c, tx));
                    run(&mut app, 0.5);
                    click(&mut app, "menu-canvas");
                    click(&mut app, key);
                    let row = rect(&app, key);
                    let inner = rect(&app, &format!("{key}-entries"));
                    assert!(inside(inner, size), "{inner:?} {what}");
                    let covered = inner[0] <= row[0] && inner[0] + inner[2] >= row[0] + row[2];
                    assert!(!overlap(inner, row) || !covered, "{inner:?} {row:?} {what}");
                }
            },
        );
    }

    #[test]
    fn a_message_stays_clear_of_both_bars() {
        everywhere(
            &[(1200.0, 800.0), (420.0, 480.0)],
            |edge, corner, size, what| {
                let mut app = app(size, edge, corner);
                app.update(|c, _| {
                    c.add_page();
                    c.delete_page(1);
                });
                run(&mut app, 0.7);
                let said = rect(&app, crate::canvas::notices::DELETED);
                assert!(inside(said, size), "{said:?} {what}");
                for key in ["toolbar-surface", "pages"] {
                    assert!(!overlap(said, rect(&app, key)), "{said:?} {key} {what}");
                }
            },
        );
    }

    #[test]
    fn the_toolbar_leaves_over_its_own_edge_and_comes_back() {
        let size = (1200.0, 800.0);
        for edge in Edge::ALL {
            let mut app = app(size, edge, Corner::TopLeft);
            app.update(|c, _| app_settings::put(c, Set::HideTools, 1.0));
            let rest = rect(&app, "toolbar-surface");
            app.pointer_move(600.0, 400.0);
            run(&mut app, 6.0);
            let away = rect(&app, "toolbar-surface");
            assert!(
                !overlap(away, [0.0, 0.0, size.0, size.1]),
                "{edge:?} {away:?}"
            );
            let i = usize::from(edge.upright());
            assert!((away[i] - rest[i]).abs() < 1.0, "straight out: {edge:?}");
            let [out_x, out_y] = edge.out();
            app.pointer_move(600.0 + 598.0 * out_x, 400.0 + 398.0 * out_y);
            run(&mut app, 1.5);
            assert!(same(rect(&app, "toolbar-surface"), rest), "{edge:?}");
        }
    }

    #[test]
    fn page_settings_open_beside_the_pages_bar_and_the_page_keeps_clear() {
        let size = (1200.0, 800.0);
        for corner in Corner::ALL {
            let mut app = app(size, Edge::Left, corner);
            assert!(free(&app.state, size)[0] > 60.0, "the toolbar's side");
            click(&mut app, "page-settings-closed");
            let panel = rect(&app, "settings");
            let [left, _, right, _] = free(&app.state, size);
            if corner.right() {
                assert_eq!((panel[0].round(), left, right), (860.0, 0.0, 860.0));
                assert!(rect(&app, "settings-done")[1] >= BAND);
            } else {
                app.update(|c, _| app_settings::put(c, Set::ButtonsAt, 1.0));
                run(&mut app, 1.0);
                assert!(rect(&app, "settings-done")[1] >= BAND, "under the buttons");
                assert_eq!((panel[0].abs().round(), left, right), (0.0, 340.0, 1200.0));
            }
        }
    }
}
