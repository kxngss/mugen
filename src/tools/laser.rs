//! The laser pointer: a dot, a ring or a spotlight, and with the button held, ink that fades after
//! a few seconds. All of it is flat colour, not light. None of it is part of the board. In a shared
//! session the others see it too.

use super::Tool;
use super::field::choices;
use super::tool_options::degrees;
use crate::app_settings::Set;
use crate::canvas::Canvas;
use crate::file::stored;
use crate::object::frame::View;
use crate::together::cursors;
use rune::{Color, Drag, El, LineCap, Phase, Shape, Tx};
use std::f32::consts::{PI, TAU};
use std::time::Duration;

type P = [f64; 2];
type Dot = [f32; 2];

const RED: u32 = 0xff3b30;
/// Seconds the ink takes to fade, a ripple to spread and the light to come on.
const FADES: f64 = 0.9;
const RIPPLE: f64 = 0.55;
const OPENS: f64 = 0.22;
/// Steps and sides of the edge of a spotlight.
const STEPS: usize = 40;
const SIDES: usize = 72;
/// The most places told to the others at once, in how many pieces, and the most a line has.
pub const MOST: usize = 256;
pub const PIECES: usize = 32;
const LONGEST: usize = 6000;
/// The most lines and places of one person, as those of others are not to be trusted.
const MARKS: usize = 200;
const PLACES: usize = 30_000;

choices!(Light { Dot = "Dot", Ring = "Ring", Spotlight = "Spotlight" });
choices!(
    /// What holding the button draws.
    Draws { Freehand = "Freehand", Line = "Line", Arrow = "Arrow", Rectangle = "Rectangle", Ellipse = "Ellipse" }
);

/// How it is set.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub light: Light,
    /// How wide each light is on screen.
    pub size: f64,
    pub ring: f64,
    pub spot: f64,
    pub dark: f64,
    pub soft: f64,
    pub color: Option<u32>,
    pub draws: Draws,
    pub width: f64,
    /// Seconds the ink stays before it fades.
    pub stays: f64,
    /// Nothing fades before the last line is done.
    pub together: bool,
    pub ripple: bool,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            light: Light::Dot,
            size: 10.0,
            ring: 56.0,
            spot: 320.0,
            dark: 65.0,
            soft: 25.0,
            color: Some(RED),
            draws: Draws::Freehand,
            width: 4.5,
            stays: 3.0,
            together: true,
            ripple: true,
        }
    }
}

stored!(Look { light, size, ring, spot, dark, soft, color, draws, width, stays, together, ripple } or Self::default(), Self::tame);

impl Look {
    /// Keeps what somebody else sent to what the panel allows.
    fn tame(&mut self) {
        for (value, least, most) in [
            (&mut self.size, 4.0, 60.0),
            (&mut self.ring, 20.0, 300.0),
            (&mut self.spot, 60.0, 1200.0),
            (&mut self.dark, 10.0, 95.0),
            (&mut self.soft, 0.0, 100.0),
            (&mut self.width, 1.0, 40.0),
            (&mut self.stays, 0.5, 30.0),
        ] {
            *value = if value.is_finite() { value.clamp(least, most) } else { least };
        }
    }
}

/// What the others get to know since the last time.
#[derive(Clone, Debug, PartialEq)]
pub struct Beam {
    /// The line that is being drawn, or 0.
    pub held: u64,
    /// The ink was wiped away before all of this.
    pub wiped: bool,
    pub look: Look,
    pub pieces: Vec<Piece>,
}

/// Places the light went through, as part of a line.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub mark: u64,
    pub draws: Draws,
    pub places: Vec<P>,
}

struct Mark {
    id: u64,
    draws: Draws,
    /// Every place of a line drawn by hand, and the two ends of anything else.
    places: Vec<P>,
    /// It is still being drawn.
    open: bool,
    /// When it began, and since when it waits to fade.
    born: Option<f64>,
    since: Option<f64>,
}

/// The light of one person.
#[derive(Default)]
pub struct Glow {
    page: u64,
    look: Look,
    marks: Vec<Mark>,
    /// The number of the last line.
    last: u64,
    clock: f64,
    /// When the light came on, if it is.
    lit: Option<f64>,
    /// Whether there is anybody to tell, what has yet to be told, and what they know.
    shared: bool,
    fresh: Vec<Piece>,
    wiped: bool,
    told: Option<(u64, Look)>,
}

impl Glow {
    fn begin(&mut self, id: u64, draws: Draws) {
        self.end();
        if self.look.together {
            // What is not fading yet stays for as long as this does.
            let (clock, stays) = (self.clock, self.look.stays);
            for mark in &mut self.marks {
                mark.since = mark.since.filter(|since| clock - since >= stays);
            }
        }
        self.last = id;
        self.marks.push(Mark {
            id,
            draws,
            places: Vec::new(),
            open: true,
            born: None,
            since: None,
        });
        let mut places: usize = self.marks.iter().map(|mark| mark.places.len()).sum();
        while self.marks.len() > MARKS || places > PLACES {
            places -= self.marks.remove(0).places.len();
        }
    }

    fn end(&mut self) {
        self.marks.iter_mut().for_each(|mark| mark.open = false);
    }

    /// The line that is being drawn, or 0.
    fn held(&self) -> u64 {
        self.marks.last().filter(|mark| mark.open).map_or(0, |mark| mark.id)
    }

    /// Where the light counts as being, when Shift keeps a shape regular.
    fn aim(&self, at: P, regular: bool) -> P {
        let mark = self.marks.last().filter(|mark| mark.open && regular);
        let Some((mark, from)) = mark.and_then(|mark| Some((mark, *mark.places.first()?))) else {
            return at;
        };
        let [x, y] = [at[0] - from[0], at[1] - from[1]];
        match mark.draws {
            Draws::Freehand => at,
            Draws::Line | Draws::Arrow => {
                let angle = ((degrees(y.atan2(x)) / 15.0).round() * 15.0).to_radians();
                let long = x.hypot(y);
                [from[0] + long * angle.cos(), from[1] + long * angle.sin()]
            }
            Draws::Rectangle | Draws::Ellipse => {
                let side = x.abs().max(y.abs());
                [from[0] + side.copysign(x), from[1] + side.copysign(y)]
            }
        }
    }

    /// The light is at a place now, which is part of the line that is being drawn.
    fn go(&mut self, at: P) {
        let Some(mark) = self.marks.last_mut().filter(|mark| mark.open) else {
            return;
        };
        if mark.places.last() == Some(&at) {
            return;
        }
        if mark.draws != Draws::Freehand {
            mark.places.truncate(1);
        }
        if mark.places.len() < LONGEST {
            mark.places.push(at);
        }
        let (id, draws) = (mark.id, mark.draws);
        if !self.shared {
            return;
        }
        // With nobody there to listen, it is not kept for whoever comes.
        let waits: usize = self.fresh.iter().map(|piece| piece.places.len()).sum();
        if waits >= MOST || self.fresh.len() >= PIECES {
            self.fresh.clear();
        }
        match self.fresh.last_mut().filter(|piece| piece.mark == id) {
            Some(piece) => piece.places.push(at),
            None => self.fresh.push(Piece {
                mark: id,
                draws,
                places: vec![at],
            }),
        }
    }

    /// Lets go of what has faded. Gives the seconds until it has to be drawn again.
    pub fn age(&mut self, clock: f64) -> Option<f64> {
        self.clock = clock;
        let stays = self.look.stays;
        let waits = self.look.together && self.held() != 0;
        for mark in &mut self.marks {
            mark.born.get_or_insert(clock);
            if !mark.open && !waits {
                mark.since.get_or_insert(clock);
            }
        }
        self.marks
            .retain(|mark| mark.since.is_none_or(|since| clock - since < stays + FADES));
        let young = |since: Option<f64>, lasts: f64| since.is_some_and(|at| clock - at < lasts);
        let ripples = self.look.ripple && self.marks.iter().any(|mark| young(mark.born, RIPPLE));
        if ripples || young(self.lit, OPENS) {
            return Some(0.0);
        }
        let since = self.marks.iter().filter_map(|mark| mark.since);
        since.map(|since| (stays - (clock - since)).max(0.0)).reduce(f64::min)
    }

    fn on(&mut self, page: u64) {
        if self.page != page {
            self.marks.clear();
            self.page = page;
        }
    }

    fn shine(&mut self, on: bool) {
        self.lit = on.then(|| self.lit.unwrap_or(self.clock));
    }

    pub fn on_now(&self) -> bool {
        self.lit.is_some()
    }

    fn wipe(&mut self) {
        self.marks.clear();
        self.fresh.clear();
        self.wiped = true;
    }

    /// Takes over what somebody else told.
    pub fn hear(&mut self, page: u64, beam: Option<Beam>, clock: f64) {
        self.on(page);
        self.clock = clock;
        self.shine(beam.is_some());
        let Some(beam) = beam else {
            return self.end();
        };
        self.look = beam.look;
        if beam.wiped {
            self.marks.clear();
        }
        for piece in beam.pieces {
            if piece.mark == 0 {
                self.end();
            } else if self.held() != piece.mark {
                self.begin(piece.mark, piece.draws);
            }
            piece.places.into_iter().for_each(|at| self.go(at));
        }
        if self.held() != beam.held {
            self.end();
        }
    }

    /// Whether the others have yet to hear of something.
    pub fn news(&self, on: bool) -> bool {
        let same = match &self.told {
            Some((held, look)) => on && *held == self.held() && *look == self.look,
            None => !on,
        };
        !same || on && (self.wiped || !self.fresh.is_empty())
    }

    pub fn tell(&mut self, on: bool) -> Option<Beam> {
        self.told = on.then(|| (self.held(), self.look.clone()));
        let pieces = std::mem::take(&mut self.fresh);
        let (held, look) = self.told.clone()?;
        Some(Beam {
            held,
            wiped: std::mem::take(&mut self.wiped),
            look,
            pieces,
        })
    }

    /// The ink and the ripples.
    fn draw(&self, mut shape: Shape, view: &View, color: Color, moves: bool) -> Shape {
        let look = &self.look;
        let half = look.width as f32 / 2.0;
        for mark in &self.marks {
            let waited = mark.since.map_or(0.0, |since| self.clock - since - look.stays);
            // Slowly at first, as an even pace seems to slow down towards the end.
            let gone =
                if moves { (waited / FADES).clamp(0.0, 1.0).powi(2) as f32 } else { 0.0 };
            let places: Vec<Dot> = mark.places.iter().map(|p| view.point(*p)).collect();
            for (line, tail) in outline(mark.draws, &places, half) {
                let many = (line.len().max(2) - 1) as f32;
                let taper = (3.0 + many / 4.0).min(12.0);
                let line: Vec<_> = (line.into_iter().enumerate())
                    .map(|(i, at)| {
                        let i = i as f32;
                        // It gets thinner until it is gone, from where it began.
                        let along = if tail { 1.0 } else { i / many };
                        let left = 1.0 - ((gone * 1.4 - along) / 0.4).clamp(0.0, 1.0);
                        let end = if mark.open { taper } else { many - i };
                        let thin = if mark.draws == Draws::Freehand && many > 3.0 {
                            0.45 + 0.55 * (i.min(end) / taper).min(1.0)
                        } else {
                            1.0
                        };
                        (at, half * thin * left)
                    })
                    .collect();
                shape = ribbon(shape, &line, color);
            }
            let age = mark.born.map_or(1.0, |born| (self.clock - born) / RIPPLE);
            if let Some(at) = places.first().filter(|_| moves && look.ripple && age < 1.0) {
                let out = 1.0 - (1.0 - age as f32).powi(3);
                let ring = circle(*at, 6.0 + 26.0 * out);
                shape = shape.stroke(ring, 3.0 * (1.0 - out) + 0.5, color.alpha(0.8 * (1.0 - out)));
            }
        }
        shape
    }

    /// The light itself. Only one darkens what is around it, or nothing would be left to see.
    fn shed(&self, shape: Shape, at: Dot, color: Color, moves: bool, spot: bool) -> Shape {
        let look = &self.look;
        let age = self.lit.map_or(1.0, |lit| ((self.clock - lit) / OPENS).clamp(0.0, 1.0));
        let open = if moves { 1.0 - (1.0 - age as f32).powi(3) } else { 1.0 };
        let ring = look.light == Light::Ring || look.light == Light::Spotlight && !spot;
        if ring {
            let half = look.ring as f32 / 2.0 * (1.35 - 0.35 * open);
            let shape = shape.segment(at, at, half * 2.0, LineCap::Round, color.alpha(0.14 * open));
            return shape.stroke(circle(at, half), 3.0, color.alpha(open));
        }
        let width = look.size as f32 * (0.4 + 0.6 * open);
        shape.segment(at, at, width, LineCap::Round, color.alpha(open))
    }

    /// Darkens everything but what is around the light.
    fn dim(&self, shape: Shape, at: Dot, size: P, moves: bool) -> Shape {
        let look = &self.look;
        let age = self.lit.map_or(1.0, |lit| ((self.clock - lit) / OPENS).clamp(0.0, 1.0));
        let open = if moves { 1.0 - (1.0 - age as f32).powi(3) } else { 1.0 };
        let half = look.spot as f32 / 2.0 * (1.5 - 0.5 * open);
        let dark = look.dark as f32 / 100.0 * open;
        let inner = half * (1.0 - look.soft as f32 / 100.0);
        // Past the farthest corner, also in the middle of a side of this many sided circle.
        let [w, h] = size.map(|v| v as f32);
        let far = at[0].abs().max((w - at[0]).abs()) + at[1].abs().max((h - at[1]).abs()) + half;
        let steps = if half - inner < 1.0 { 1 } else { STEPS };
        let mut rings = Vec::with_capacity(steps + 2);
        for i in 0..=steps {
            rings.push(inner + (half - inner) * i as f32 / steps as f32);
        }
        rings.push(far * 1.1);
        let (mut points, mut colors) = (Vec::new(), Vec::new());
        for (i, pair) in rings.windows(2).enumerate() {
            let share = ((i as f32 + 0.5) / steps as f32).min(1.0);
            let color = Color::BLACK.alpha(dark * share * share * (3.0 - 2.0 * share));
            let [near, far] = [pair[0], pair[1]].map(|r| circle(at, r));
            for k in 0..SIDES {
                quad(&mut points, [near[k], near[k + 1], far[k], far[k + 1]]);
                colors.extend([color; 2]);
            }
        }
        shape.triangles(points, colors)
    }
}

/// A closed circle.
fn circle(at: Dot, half: f32) -> Vec<Dot> {
    (0..=SIDES)
        .map(|i| (i % SIDES) as f32 / SIDES as f32 * TAU)
        .map(|a| [at[0] + half * a.cos(), at[1] + half * a.sin()])
        .collect()
}

/// Two triangles between `a` to `b` and `c` to `d`.
fn quad(points: &mut Vec<Dot>, [a, b, c, d]: [Dot; 4]) {
    points.extend([a, b, c, b, d, c]);
}

fn apart(a: Dot, b: Dot) -> f32 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

/// The lines of a mark on screen, and whether each only belongs to the end of another.
fn outline(draws: Draws, places: &[Dot], half: f32) -> Vec<(Vec<Dot>, bool)> {
    let (Some(&a), Some(&b)) = (places.first(), places.last()) else {
        return Vec::new();
    };
    if draws == Draws::Freehand {
        return vec![(smooth(places), false)];
    }
    let long = apart(a, b);
    if long < 3.0 {
        return Vec::new();
    }
    // In pieces, so that it can vanish bit by bit.
    let along = |corners: &[Dot]| {
        let mut all = vec![corners[0]];
        for pair in corners.windows(2) {
            let many = (apart(pair[0], pair[1]) / 8.0).ceil().clamp(1.0, 64.0) as usize;
            let step = |i: usize| {
                let share = i as f32 / many as f32;
                [0, 1].map(|k| pair[0][k] + (pair[1][k] - pair[0][k]) * share)
            };
            all.extend((1..=many).map(step));
        }
        all
    };
    match draws {
        Draws::Arrow => {
            let side = (half * 7.0 + 8.0).min(long * 0.6);
            let back = (a[1] - b[1]).atan2(a[0] - b[0]);
            let [l, r] = [-0.5, 0.5].map(|turn: f32| {
                let (sin, cos) = (back + turn).sin_cos();
                [b[0] + side * cos, b[1] + side * sin]
            });
            vec![(along(&[a, b]), false), (vec![l, b, r], true)]
        }
        Draws::Rectangle => vec![(along(&[a, [b[0], a[1]], b, [a[0], b[1]], a]), false)],
        Draws::Ellipse => {
            let middle = [0, 1].map(|i| (a[i] + b[i]) / 2.0);
            let round = circle([0.0; 2], 1.0).into_iter();
            let place = |p: Dot| [0, 1].map(|i| middle[i] + p[i] * (b[i] - a[i]).abs() / 2.0);
            vec![(round.map(place).collect(), false)]
        }
        _ => vec![(along(&[a, b]), false)],
    }
}

/// A round curve through places on screen.
fn smooth(places: &[Dot]) -> Vec<Dot> {
    let mut kept: Vec<Dot> = Vec::with_capacity(places.len());
    for (i, at) in places.iter().enumerate() {
        let near = kept.last().is_some_and(|last| apart(*last, *at) < 2.0);
        if !near {
            kept.push(*at);
        } else if i + 1 == places.len() && kept.len() > 1 {
            // It ends where the light is.
            kept.pop();
            kept.push(*at);
        }
    }
    let mut all: Vec<Dot> = kept.first().copied().into_iter().collect();
    for i in 1..kept.len() {
        let [b, c] = [kept[i - 1], kept[i]];
        let (a, d) = (kept[i.saturating_sub(2)], kept[(i + 1).min(kept.len() - 1)]);
        let steps = (apart(b, c) / 6.0).ceil().clamp(1.0, 8.0) as usize;
        for step in 1..=steps {
            let t = step as f32 / steps as f32;
            all.push([0, 1].map(|k| {
                let bend = 2.0 * a[k] - 5.0 * b[k] + 4.0 * c[k] - d[k];
                let turn = 3.0 * (b[k] - c[k]) + d[k] - a[k];
                b[k] + 0.5 * t * (c[k] - a[k] + t * (bend + t * turn))
            }));
        }
    }
    all
}

/// A line that has its own width at each place, with round ends and sharp corners.
fn ribbon(shape: Shape, line: &[(Dot, f32)], color: Color) -> Shape {
    let mut all: Vec<(Dot, f32)> = Vec::with_capacity(line.len());
    for one in line {
        if all.last().is_none_or(|last| apart(last.0, one.0) > 0.01) {
            all.push(*one);
        }
    }
    if let [(at, half)] = all[..] {
        return shape.segment(at, at, half * 2.0, LineCap::Round, color);
    }
    let way = |i: usize| {
        let ([ax, ay], [bx, by]) = (all[i].0, all[i + 1].0);
        let long = apart(all[i].0, all[i + 1].0);
        [(bx - ax) / long, (by - ay) / long]
    };
    let bends = |a: Dot, b: Dot| a[0] * b[0] + a[1] * b[1] >= 0.3;
    let end = all.len() - 1;
    let mut points = Vec::new();
    let mut from = 0;
    for to in 1..all.len() {
        if to < end && bends(way(to - 1), way(to)) {
            continue;
        }
        // The two sides at each place of the piece without corners.
        let sides: Vec<[Dot; 2]> = (from..=to)
            .map(|i| {
                let a = way(if i > from { i - 1 } else { i });
                let b = way(if i < to { i } else { i - 1 });
                let sum = [a[0] + b[0], a[1] + b[1]];
                let long = sum[0].hypot(sum[1]).max(0.01);
                // Longer in a bend, so that the line keeps its width.
                let out = all[i].1 * 2.0 / long;
                let [x, y] = [-sum[1] / long * out, sum[0] / long * out];
                let [px, py] = all[i].0;
                [[px + x, py + y], [px - x, py - y]]
            })
            .collect();
        for pair in sides.windows(2) {
            quad(&mut points, [pair[0][0], pair[0][1], pair[1][0], pair[1][1]]);
        }
        for (i, sides, back) in [(from, sides[0], -1.0), (to, sides[to - from], 1.0)] {
            let ((at, half), [dx, dy]) = (all[i], way(if back < 0.0 { i } else { i - 1 }));
            let rim = |k: usize| {
                let (sin, cos) = (k as f32 / 10.0 * PI).sin_cos();
                let (along, out) = (sin * half * back, cos * half);
                [at[0] + dx * along - dy * out, at[1] + dy * along + dx * out]
            };
            let mut last = rim(1);
            for k in 2..=10 {
                let next = if k == 10 { sides[1] } else { rim(k) };
                points.extend([sides[0], last, next]);
                last = next;
            }
        }
        from = to;
    }
    let colors = vec![color; points.len() / 3];
    shape.triangles(points, colors)
}

/// Whether the light is on here.
pub fn shines(c: &Canvas) -> bool {
    c.tool() == Tool::Laser && c.hover.is_some() && !c.overview
}

pub fn drag(c: &mut Canvas, d: &Drag, tx: &Tx) {
    let (at, shift) = (c.world([d.x, d.y]), tx.mods().shift);
    if !at.iter().all(|v| v.is_finite()) {
        return;
    }
    let draws = match c.kit.now.laser.draws {
        Draws::Freehand if shift => Draws::Line,
        draws => draws,
    };
    let glow = &mut c.laser;
    match d.phase {
        Phase::Down => glow.begin(glow.last + 1, draws),
        // Escape may have wiped it away.
        _ if glow.held() == 0 => return,
        _ => {}
    }
    glow.go(glow.aim(at, shift));
    if d.phase == Phase::Up {
        glow.end();
    }
}

/// Wipes away the ink here. Gives whether there was any.
pub fn wipe(c: &mut Canvas) -> bool {
    let any = c.tool() == Tool::Laser && !c.laser.marks.is_empty();
    if any {
        c.laser.wipe();
    }
    any
}

/// Runs each frame: the light follows the pointer and fades behind it.
pub fn step(c: &mut Canvas, clock: f64, tx: &mut Tx) -> bool {
    let shines = shines(c);
    let at = c.hover.filter(|_| shines).map(|at| c.world(at));
    let page = c.active_page_id() as u64;
    let shared = c.session.as_ref().is_some_and(|session| session.live());
    let glow = &mut c.laser;
    let was = !glow.marks.is_empty();
    let other = glow.look != c.kit.now.laser;
    if other {
        glow.look = c.kit.now.laser.clone();
    }
    glow.on(page);
    glow.clock = clock;
    glow.shared = shared;
    glow.shine(shines);
    if let Some(at) = at.filter(|at| at.iter().all(|v| v.is_finite())) {
        glow.go(glow.aim(at, tx.mods().shift));
    } else {
        glow.end();
    }
    let mut next = glow.age(clock);
    if let Some(session) = &mut c.session {
        let others = session.glows();
        next = others.filter_map(|glow| glow.age(clock)).chain(next).reduce(f64::min);
    }
    if let Some(left) = next {
        tx.wake_after(Duration::from_secs_f64(left));
    }
    was || other || next.is_some()
}

/// The light here and that of the others, over everything on the page.
pub fn view(c: &Canvas, view: &View) -> Option<El> {
    let moves = c.plays(Set::Feedback);
    let own = c.hover.filter(|_| shines(c));
    let any = own.is_some() || !c.laser.marks.is_empty();
    let others = cursors::lights(c);
    if !any && others.is_empty() {
        return None;
    }
    let ink = c.paper().ink(c.theme());
    let color = c.laser.look.color.map_or(ink, Color::srgb);
    // Whoever may only watch does not get to darken the board of the others.
    let mut lights: Vec<_> = own.map(|at| (&c.laser, at, color, true)).into_iter().collect();
    for (glow, color, at, may) in &others {
        lights.extend(at.map(|at| (*glow, view.point(at), *color, *may)));
    }
    let spot = lights
        .iter()
        .position(|(glow, .., may)| *may && glow.look.light == Light::Spotlight);
    let mut shape = Shape::new();
    if let Some((glow, at, ..)) = spot.map(|i| lights[i]) {
        shape = glow.dim(shape, at, view.size, moves);
    }
    for (glow, color, ..) in &others {
        shape = glow.draw(shape, view, *color, moves);
    }
    shape = c.laser.draw(shape, view, color, moves);
    for (i, (glow, at, color, _)) in lights.into_iter().enumerate().rev() {
        shape = glow.shed(shape, at, color, moves, spot == Some(i));
    }
    Some(super::select::handles::layer(shape).key("laser").a11y_hidden())
}

/// What it looks like as it is set, in a box of a size.
pub fn sample(shape: Shape, look: &Look, view: &View, ink: Color) -> Shape {
    let [w, h] = view.size;
    let mut glow = Glow {
        look: look.clone(),
        ..Glow::default()
    };
    // The real ones may be larger than the whole box.
    glow.look.ring = look.ring.min(h * 0.7);
    glow.look.spot = look.spot.min(h * 0.9);
    glow.begin(1, look.draws);
    for i in 0..=24 {
        let u = f64::from(i) / 24.0;
        let y = if look.draws == Draws::Freehand {
            0.5 + 0.22 * (u * std::f64::consts::TAU).sin()
        } else {
            0.72 - 0.44 * u
        };
        glow.go([w * (0.1 + 0.42 * u), h * y]);
    }
    glow.end();
    let (at, color) = (view.point([w * 0.78, h * 0.5]), look.color.map_or(ink, Color::srgb));
    let shape = if look.light == Light::Spotlight {
        glow.dim(shape, at, view.size, false)
    } else {
        shape
    };
    let shape = glow.draw(shape, view, color, false);
    glow.shed(shape, at, color, false, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::Stored;

    #[test]
    fn ink_fades_after_the_last_line_and_goes() {
        let mut glow = Glow::default();
        let stays = glow.look.stays;
        glow.go([0.0, 0.0]);
        glow.begin(1, Draws::Freehand);
        glow.go([1.0, 1.0]);
        glow.age(100.0);
        assert_eq!(glow.age(110.0), None, "ink that is held stays");
        glow.end();
        assert!(glow.age(120.0) == Some(stays));
        // Another line keeps the first.
        glow.age(121.0);
        glow.begin(2, Draws::Freehand);
        glow.go([5.0, 5.0]);
        glow.age(122.0);
        assert_eq!((glow.age(130.0), glow.marks.len()), (None, 2));
        glow.end();
        assert_eq!(glow.age(131.0), Some(stays));
        assert_eq!(glow.age(131.0 + stays + FADES), None);
        assert!(glow.marks.is_empty());
    }

    #[test]
    fn the_others_see_the_same_lines() {
        let (mut here, mut there) = (Glow::default(), Glow::default());
        here.shared = true;
        assert!(!here.news(false) && here.news(true));
        here.go([0.0, 0.0]);
        // A quick one is over before anybody is told.
        here.begin(1, Draws::Freehand);
        here.go([1.0, 0.0]);
        here.go([2.0, 0.0]);
        here.end();
        here.begin(2, Draws::Arrow);
        for x in [3.0, 4.0, 9.0] {
            here.go([x, 0.0]);
        }
        there.hear(1, here.tell(true), 5.0);
        assert!(there.held() == 2 && !here.news(true));
        let places: Vec<_> = there.marks.iter().map(|mark| mark.places.clone()).collect();
        assert_eq!(places, [[[1.0, 0.0], [2.0, 0.0]], [[3.0, 0.0], [9.0, 0.0]]]);
        here.end();
        assert!(here.news(true));
        there.hear(1, here.tell(true), 6.0);
        assert!(there.held() == 0 && there.marks.len() == 2);
        here.wipe();
        there.hear(1, here.tell(true), 6.0);
        assert!(there.marks.is_empty() && there.lit.is_some());
        there.hear(2, None, 6.0);
        assert!(there.lit.is_none());
    }

    #[test]
    fn shift_keeps_shapes_regular() {
        let mut glow = Glow::default();
        glow.begin(1, Draws::Rectangle);
        glow.go([10.0, 10.0]);
        assert_eq!(glow.aim([30.0, 5.0], true), [30.0, -10.0]);
        assert_eq!(glow.aim([30.0, 5.0], false), [30.0, 5.0]);
        glow.begin(2, Draws::Arrow);
        glow.go([0.0, 0.0]);
        let [x, y] = glow.aim([100.0, 4.0], true);
        assert!(x > 100.0 && y.abs() < 1e-9);
    }

    #[test]
    fn what_others_send_is_kept_within_bounds() {
        let wild = Look {
            spot: 1e9,
            stays: -4.0,
            ..Look::default()
        };
        let tame = Look::restore(&wild.store()).unwrap();
        assert_eq!((tame.spot, tame.stays), (1200.0, 0.5));
        let mut glow = Glow::default();
        for id in 1..=1000 {
            glow.begin(id, Draws::Freehand);
            (0..100).for_each(|x| glow.go([f64::from(x), 0.0]));
        }
        let places: usize = glow.marks.iter().map(|mark| mark.places.len()).sum();
        assert!(glow.marks.len() <= MARKS && places <= PLACES + LONGEST);
    }

    #[test]
    fn everything_can_be_drawn() {
        let view = View {
            origin: [0.0; 2],
            zoom: 1.0,
            size: [300.0, 100.0],
        };
        for light in Light::ALL {
            for draws in Draws::ALL {
                let look = Look {
                    light: *light,
                    draws: *draws,
                    ..Look::default()
                };
                assert!(!sample(Shape::new(), &look, &view, Color::BLACK).is_empty());
            }
        }
        // There and back again is a corner, and staying put is a dot.
        let line = [[0.0, 0.0], [20.0, 0.0], [20.0, 0.0], [0.0, 0.0]].map(|at| (at, 2.0));
        assert!(!ribbon(Shape::new(), &line, Color::BLACK).is_empty());
        assert!(!ribbon(Shape::new(), &line[1..3], Color::BLACK).is_empty());
        assert_eq!(smooth(&[[3.0, 3.0]]), [[3.0, 3.0]]);
        let ends = smooth(&[[0.0, 0.0], [10.0, 5.0], [30.0, 0.0]]);
        assert_eq!((ends[0], ends[ends.len() - 1]), ([0.0, 0.0], [30.0, 0.0]));
    }
}
