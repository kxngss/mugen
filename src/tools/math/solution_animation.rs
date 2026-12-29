//! How one line of a solution turns into the next: which letter becomes which, and where each is on
//! the way. Everything is measured in the size of the letters, from the place that stays still.

use crate::formats::scene::{Matrix, P};
use crate::math::solver::{Group, Id, Line, Step};
use crate::object::frame::join;
use crate::object::math::{Mark, Set, UNITS, cut};
use rune::{Area, Color, Shape};
use std::cell::RefCell;
use std::ops::Range;
use std::sync::Arc;

/// Signs that split a line in two sides. A line with a single one keeps it where it is.
const RELATIONS: &str = "=<>≤≥≠";
/// Signs that mean nothing alone. They go wherever the term they belong to goes.
const FOLLOWERS: &str = "+−±⋅·(),;′√";
/// How high what goes over the equals sign flies, and how far above its place new terms begin.
const ARC: f64 = 0.94;
const DROP: f64 = 0.62;

/// A letter, sign or bar of a line.
#[derive(Clone)]
struct Glyph {
    /// What looks the same has the same one.
    key: String,
    sign: Option<char>,
    /// Its bytes in the line, and the part of the formula that wrote them.
    tex: Range<usize>,
    owner: Option<Id>,
    /// Whether it is a relation on the line itself, and not in an exponent.
    top: bool,
    pose: Pose,
    rect: [f64; 4],
    color: Option<Color>,
    set: Arc<Set>,
    mark: Mark,
}

#[derive(Clone, Copy)]
struct Pose {
    at: P,
    size: P,
}

/// What a glyph does in a step.
struct Actor {
    glyph: Glyph,
    from: Pose,
    to: Pose,
    /// Whether it is there before and after.
    starts: bool,
    ends: bool,
    /// Whether it comes out of others that merged.
    becomes: bool,
    hop: bool,
    /// Which of the colours for a step it has.
    tint: Option<usize>,
}

/// A line of a solution, laid out.
struct Row {
    glyphs: Vec<Glyph>,
    /// Left, top, right and bottom.
    rect: [f64; 4],
}

/// Everything that moves in a solution.
pub struct Show {
    steps: Vec<Vec<Actor>>,
    /// The room all lines take together.
    pub rect: [f64; 4],
    /// The outlines of one step in triangles, for letters of one size.
    cuts: RefCell<Option<(usize, i32, Vec<Area>)>>,
}

/// The place in a formula that stays still: its one relation, or else its middle.
pub fn anchor(set: &Set) -> P {
    let mut signs = set.marks.iter().filter(|mark| relation(mark, set));
    let x = match (signs.next(), signs.next()) {
        (Some(one), None) => (one.rect[0] + one.rect[2]) / 2.0,
        _ => set.size[0] / 2.0,
    };
    [x, set.base]
}

fn relation(mark: &Mark, set: &Set) -> bool {
    mark.sign.is_some_and(|sign| RELATIONS.contains(sign))
        && (mark.origin[1] - set.base).abs() < 0.01
        && (mark.scale - 1.0).abs() < 0.01
}

fn row(line: &Line, set: &Arc<Set>) -> Row {
    let [x, y] = anchor(set);
    let marks = &set.marks;
    let glyph = |(i, mark): (usize, &Mark)| {
        // What a command draws lies somewhere between its neighbours.
        let tex = mark.at.clone().unwrap_or_else(|| {
            let before = marks[..i].iter().rev().find_map(|mark| mark.at.clone());
            let after = marks[i + 1..].iter().find_map(|mark| mark.at.clone());
            let from = before.map_or(0, |at| at.start);
            from..after.map_or(line.tex.len(), |at| at.end).max(from)
        });
        let [l, t, r, b] = mark.rect;
        let (at, size) = match mark.sign {
            Some(_) => (mark.origin, [mark.scale; 2]),
            None => ([l, t], [r - l, b - t].map(|v| v.max(1e-4))),
        };
        let key = match mark.sign {
            // Larger brackets are drawn in another way, and not only larger.
            Some(sign) => {
                let [w, h] = [r - l, b - t].map(|v| (v / mark.scale * 20.0).round());
                format!("{sign} {w} {h}")
            }
            None if b - t < 0.12 => "bar".into(),
            None => "path".into(),
        };
        Glyph {
            key,
            sign: mark.sign,
            owner: line.owner(&tex),
            tex,
            top: relation(mark, set),
            pose: Pose {
                at: [at[0] - x, at[1] - y],
                size,
            },
            rect: [l - x, t - y, r - x, b - y],
            color: mark.color,
            set: set.clone(),
            mark: mark.clone(),
        }
    };
    let mut glyphs: Vec<Glyph> = marks.iter().enumerate().map(glyph).collect();
    numbers(&mut glyphs);
    let [w, h] = set.size;
    Row {
        glyphs,
        rect: [-x, -y, w - x, h - y],
    }
}

/// Gives digits a key for their whole number, so the 5 in 15 never turns into a plain 5.
fn numbers(glyphs: &mut [Glyph]) {
    let digit = |glyph: &Glyph| {
        let sign = glyph.sign;
        sign.is_some_and(|sign| sign.is_ascii_digit() || matches!(sign, '.' | ','))
    };
    let mut from = 0;
    while from < glyphs.len() {
        let first = glyphs[from].clone();
        let own = |glyph: &&Glyph| {
            digit(glyph)
                && glyph.owner == first.owner
                && (glyph.pose.at[1] - first.pose.at[1]).abs() < 1e-6
        };
        let long = glyphs[from..].iter().take_while(own).count();
        let word: String = glyphs[from..from + long].iter().filter_map(|g| g.sign).collect();
        for (i, glyph) in glyphs[from..from + long].iter_mut().enumerate() {
            glyph.key = format!("{word}@{i}");
        }
        from += long.max(1);
    }
}

impl Glyph {
    fn follows(&self) -> bool {
        self.sign.is_none_or(|sign| FOLLOWERS.contains(sign))
    }

    /// The point its place is told by: the middle, on the line it stands on.
    fn spot(&self) -> P {
        let [l, t, r, b] = self.rect;
        let y = match self.sign {
            Some(_) => self.pose.at[1],
            None => (t + b) / 2.0,
        };
        [(l + r) / 2.0, y]
    }
}

impl Pose {
    fn moved(self, [x, y]: P) -> Self {
        Self {
            at: [self.at[0] + x, self.at[1] + y],
            ..self
        }
    }
}

fn middle<'a>(all: impl IntoIterator<Item = &'a Glyph>) -> Option<P> {
    let mut count = 0.0;
    let mut y = 0.0;
    let mut sides = [f64::INFINITY, f64::NEG_INFINITY];
    for glyph in all {
        count += 1.0;
        y += glyph.spot()[1];
        sides = [sides[0].min(glyph.rect[0]), sides[1].max(glyph.rect[2])];
    }
    (count > 0.0).then(|| [(sides[0] + sides[1]) / 2.0, y / count])
}

fn less([a, b]: P, [x, y]: P) -> P {
    [a - x, b - y]
}

/// Pairs the glyphs of two lines.
struct Pairs<'a> {
    before: &'a [Glyph],
    after: &'a [Glyph],
    /// Those that have nothing to do yet.
    olds: Vec<bool>,
    news: Vec<bool>,
    actors: Vec<Actor>,
}

impl Pairs<'_> {
    fn meet(&mut self, a: usize, b: usize, tint: Option<usize>, hop: bool) {
        (self.olds[a], self.news[b]) = (false, false);
        self.actors.push(Actor {
            glyph: self.after[b].clone(),
            from: self.before[a].pose,
            to: self.after[b].pose,
            starts: true,
            ends: true,
            becomes: false,
            hop,
            tint,
        });
    }

    fn match_all(
        &mut self,
        olds: &[usize],
        news: &[usize],
        tint: Option<usize>,
        hop: bool,
        owned: bool,
    ) {
        for &a in olds.iter().filter(|a| self.olds[**a]).collect::<Vec<_>>() {
            let old = &self.before[a];
            let same = |b: &&usize| {
                let new = &self.after[**b];
                self.news[**b]
                    && new.key == old.key
                    && (!owned || old.owner.is_some() && old.owner == new.owner)
            };
            if let Some(&b) = news.iter().find(same) {
                self.meet(a, b, tint, hop);
            }
        }
    }

    fn leave(&mut self, a: usize, to: Pose, tint: Option<usize>) {
        self.olds[a] = false;
        let glyph = self.before[a].clone();
        self.actors.push(Actor {
            from: glyph.pose,
            to,
            glyph,
            starts: true,
            ends: false,
            becomes: false,
            hop: false,
            tint,
        });
    }

    fn come(&mut self, b: usize, from: Pose, becomes: bool, tint: Option<usize>) {
        self.news[b] = false;
        let glyph = self.after[b].clone();
        self.actors.push(Actor {
            from,
            to: glyph.pose,
            glyph,
            starts: false,
            ends: true,
            becomes,
            hop: false,
            tint,
        });
    }

    fn free(all: &[bool]) -> Vec<usize> {
        (0..all.len()).filter(|i| all[*i]).collect()
    }

    /// The term a sign, bracket or bar belongs to: the closest one on the side it works on.
    fn leader(&self, glyph: &Glyph, leaders: usize, before: bool) -> Option<usize> {
        let far = |actor: &Actor| {
            let pose = if before { actor.from } else { actor.to };
            // Where its middle is in that line.
            let own = &actor.glyph;
            let grown = pose.size[0] / own.pose.size[0];
            let x = pose.at[0] + (own.spot()[0] - own.pose.at[0]) * grown;
            let [l, _, r, _] = glyph.rect;
            let y = glyph.spot()[1];
            let (dx, dy) = (x - l, (pose.at[1] - y).abs());
            match glyph.sign {
                None if glyph.key == "bar" => (x > l && x < r).then_some(dy),
                Some(')' | '′') => (dx < 0.0).then(|| dy - dx),
                _ => (dx > 0.0).then(|| dx + dy),
            }
        };
        (self.actors[..leaders].iter().enumerate())
            .filter(|(_, actor)| if before { actor.starts } else { actor.ends })
            .filter_map(|(i, actor)| Some((i, far(actor)?)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }
}

fn pair(old: (&Line, &Row), new: (&Line, &Row), groups: &[Group], hop: bool) -> Vec<Actor> {
    let (before, after) = (&old.1.glyphs[..], &new.1.glyphs[..]);
    let mut all = Pairs {
        before,
        after,
        olds: vec![true; before.len()],
        news: vec![true; after.len()],
        actors: Vec::new(),
    };
    let of = |line: &Line, glyphs: &[Glyph], ids: &[Id]| -> Vec<usize> {
        let own = |i: &usize| line.within(&glyphs[*i].tex, ids);
        (0..glyphs.len()).filter(own).collect()
    };
    let cancelled: Vec<usize> = (groups.iter())
        .filter(|group| group.after.is_empty())
        .flat_map(|group| of(old.0, before, &group.before))
        .collect();
    // Then the sign splits the line in two sides.
    let sided = before.iter().any(|glyph| glyph.top);

    for (index, group) in groups.iter().enumerate() {
        // Terms that cancel each other share a colour.
        let tint = Some(if group.after.is_empty() { 3 } else { index % 3 });
        let mut olds = of(old.0, before, &group.before);
        let mut news = of(new.0, after, &group.after);
        olds.retain(|a| all.olds[*a]);
        news.retain(|b| all.news[*b]);
        all.match_all(&olds, &news, tint, hop, true);
        all.match_all(&olds, &news, tint, hop, false);
        // What is left changes shape: the old ones merge into one spot, where the new ones appear.
        let goal = middle(news.iter().map(|b| &after[*b]));
        let source = middle(olds.iter().map(|a| &before[*a]));
        for a in olds.into_iter().filter(|a| all.olds[*a]).collect::<Vec<_>>() {
            let glyph = &before[a];
            let own = glyph.spot();
            let to = match (source, goal) {
                (Some(source), Some(_)) => less(source, own),
                // With nothing to turn into, they meet the others and vanish.
                _ => {
                    let side = |x: f64| x.is_sign_positive();
                    let near = |b: &&usize| !sided || side(before[**b].spot()[0]) == side(own[0]);
                    let others = cancelled.iter().filter(near).map(|b| &before[*b]);
                    let x = middle(others.chain([glyph])).map_or(own[0], |spot| spot[0]);
                    [x - own[0], 0.0]
                }
            };
            all.leave(a, glyph.pose.moved(to), tint);
        }
        for b in news.into_iter().filter(|b| all.news[*b]).collect::<Vec<_>>() {
            let from = match (source, goal) {
                (Some(source), Some(goal)) => less(source, goal),
                _ => [0.0, -DROP],
            };
            all.come(b, after[b].pose.moved(from), source.is_some(), tint);
        }
    }

    // Everything the step didn't touch is still the same, or looks it at least.
    let terms = |free: &[bool], glyphs: &[Glyph]| -> Vec<usize> {
        let free = Pairs::free(free).into_iter();
        free.filter(|i| !glyphs[*i].follows()).collect()
    };
    for owned in [true, false] {
        let (olds, news) = (terms(&all.olds, before), terms(&all.news, after));
        all.match_all(&olds, &news, None, false, owned);
    }
    for a in terms(&all.olds, before) {
        all.leave(a, before[a].pose, None);
    }
    for b in terms(&all.news, after) {
        all.come(b, after[b].pose, false, None);
    }

    let leaders = all.actors.len();
    for a in Pairs::free(&all.olds) {
        let glyph = &before[a];
        let leader = all.leader(glyph, leaders, true).map(|i| &all.actors[i]);
        let by = leader.map_or([0.0; 2], |own| less(own.to.at, own.from.at));
        let (stays, tint) = leader.map_or((true, None), |own| (own.ends, own.tint));
        let there = glyph.pose.moved(by).at;
        let far = |b: &usize| {
            let [x, y] = less(after[*b].pose.at, there);
            x.hypot(y)
        };
        let next = Pairs::free(&all.news).into_iter();
        let next = next
            .filter(|b| stays && after[*b].key == glyph.key && far(b) < DROP)
            .min_by(|a, b| far(a).total_cmp(&far(b)));
        match next {
            Some(b) => all.meet(a, b, None, false),
            None if stays => all.leave(a, glyph.pose, None),
            None => all.leave(a, glyph.pose.moved([by[0], 0.0]), tint),
        }
    }
    for b in Pairs::free(&all.news) {
        let leader = all.leader(&after[b], leaders, false).map(|i| &all.actors[i]);
        let pose = after[b].pose;
        match leader.filter(|own| !own.starts) {
            Some(own) => {
                let from = pose.moved(less(own.from.at, own.to.at));
                let (becomes, tint) = (own.becomes, own.tint);
                all.come(b, from, becomes, tint);
            }
            None => all.come(b, pose, false, None),
        }
    }
    all.actors
}

/// How far something that lasts from `start` to `end` is, slow at both ends.
fn during(t: f64, start: f64, end: f64) -> f64 {
    let t = ((t - start) / (end - start)).clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t.powi(3)
    } else {
        1.0 - (2.0 - 2.0 * t).powi(3) / 2.0
    }
}

impl Show {
    /// `sets` are the lines of the steps, one more than there are steps.
    pub fn new(steps: &[Step], sets: &[Arc<Set>]) -> Self {
        let lines = steps.iter().map(|step| &step.after);
        let lines: Vec<&Line> = (steps.first().map(|step| &step.before).into_iter())
            .chain(lines)
            .collect();
        let rows: Vec<Row> = (lines.iter().zip(sets))
            .map(|(line, set)| row(line, set))
            .collect();
        let moves = steps.iter().enumerate().map(|(i, step)| {
            let (old, new) = ((lines[i], &rows[i]), (lines[i + 1], &rows[i + 1]));
            pair(old, new, &step.groups, step.hop)
        });
        Self {
            steps: moves.collect(),
            rect: rows.iter().map(|row| row.rect).reduce(join).unwrap_or_default(),
            cuts: RefCell::default(),
        }
    }

    /// Adds a step to `shape`, `t` of the way from its first line to the next. `place` takes it from
    /// the size of its letters to pixels.
    pub fn paint(
        &self,
        mut shape: Shape,
        step: usize,
        t: f64,
        place: &Matrix,
        ink: Color,
        tints: [Color; 4],
    ) -> Shape {
        let Some(actors) = self.steps.get(step) else {
            return shape;
        };
        let tall = place.scale();
        let level = tall.clamp(4.0, 1e6).log2().ceil() as i32;
        let mut cuts = self.cuts.borrow_mut();
        if !matches!(&*cuts, Some((own, at, _)) if (*own, *at) == (step, level)) {
            let areas = actors.iter().map(|actor| {
                let glyph = &actor.glyph;
                cut(&glyph.set.outline(&glyph.mark), tall)
            });
            *cuts = Some((step, level, areas.collect()));
        }
        let areas = cuts.iter().flat_map(|(_, _, areas)| areas);

        // One thing at a time: old terms meet, the rest closes up, new terms settle in.
        let [meet, slide, settle] =
            [(0.05, 0.4), (0.4, 0.8), (0.7, 1.0)].map(|(from, to)| during(t, from, to));
        for (actor, area) in actors.iter().zip(areas) {
            let (share, shown) = match (actor.starts, actor.ends) {
                (_, false) => (meet, 1.0 - during(t, 0.3, 0.45)),
                (true, _) => (slide, 1.0),
                (false, _) if actor.becomes => (slide, during(t, 0.35, 0.5)),
                _ => (settle, settle),
            };
            if shown <= 0.0 {
                continue;
            }
            let mix = |a: P, b: P| [0, 1].map(|i| a[i] + (b[i] - a[i]) * share);
            let [x, y] = mix(actor.from.at, actor.to.at);
            let up = if actor.hop {
                ARC * (std::f64::consts::PI * share).sin()
            } else {
                0.0
            };
            let size = mix(actor.from.size, actor.to.size);
            let glyph = &actor.glyph;
            let own = match glyph.mark.sign {
                Some(_) => glyph.mark.origin,
                None => [glyph.mark.rect[0], glyph.mark.rect[1]],
            };
            let grown = [0, 1].map(|i| size[i] / glyph.pose.size[i] / UNITS);
            let to = place
                .after(&Matrix::moved([x, y - up]))
                .after(&Matrix::scaled(grown))
                .after(&Matrix::moved(own.map(|v| -v * UNITS)));
            // A letter with a colour of its own keeps it.
            let color = glyph.color.or(actor.tint.map(|i| tints[i])).unwrap_or(ink);
            let color = color.alpha(color.a * shown as f32);
            shape = shape.fill_area(&area.transformed(to.0.map(|v| v as f32)), color);
        }
        shape
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::math::{Look, set};
    use crate::math::solver::{Style, Task, solve};

    fn show(source: &str, style: Style) -> (Vec<Step>, Show) {
        let steps = solve(source, &Task::Solve("x".into()), style).unwrap().steps;
        let lines = steps.iter().map(|step| step.after.tex.clone());
        let lines: Vec<String> = [source.to_owned()].into_iter().chain(lines).collect();
        let set = |tex: &String| set(tex, &[], &Look::default()).unwrap();
        let sets: Vec<Arc<Set>> = lines.iter().map(set).collect();
        let show = Show::new(&steps, &sets);
        (steps, show)
    }

    fn actors(step: &[Actor], sign: char) -> Vec<&Actor> {
        let own = |actor: &&Actor| actor.glyph.sign == Some(sign);
        step.iter().filter(own).collect()
    }

    #[test]
    fn a_term_hops_over_the_sign_and_the_sign_stays() {
        let (steps, show) = show("3x+5=20", Style::European);
        assert_eq!(show.steps.len(), steps.len());
        let first = &show.steps[0];
        let [equal] = actors(first, '=')[..] else { panic!() };
        assert!((equal.from.at[0] - equal.to.at[0]).abs() < 1e-6);
        assert!(equal.starts && equal.ends && !equal.hop);
        let [five] = actors(first, '5')[..] else { panic!() };
        assert!(five.hop && five.from.at[0] < 0.0 && five.to.at[0] > 0.0);
        let [x] = actors(first, 'x')[..] else { panic!() };
        assert!(x.starts && x.ends && x.tint.is_none());
    }

    #[test]
    fn both_sides_get_the_same_and_it_cancels() {
        let (_, show) = show("3x+5=20", Style::American);
        let fives = actors(&show.steps[0], '5');
        assert_eq!(fives.iter().filter(|five| !five.starts).count(), 2);
        let gone = actors(&show.steps[1], '5');
        assert!(gone.iter().any(|five| !five.ends && five.tint == Some(3)));
    }

    #[test]
    fn every_glyph_of_both_lines_has_one_part() {
        for style in [Style::European, Style::American] {
            for source in ["3x+5=20", r"\frac{x}{2}+\frac{1}{3}=1", "x^2+5x+6=0"] {
                let (steps, show) = show(source, style);
                for (step, actors) in steps.iter().zip(&show.steps) {
                    let count = |tex: &str| set(tex, &[], &Look::default()).unwrap().marks.len();
                    let starts = actors.iter().filter(|actor| actor.starts).count();
                    let ends = actors.iter().filter(|actor| actor.ends).count();
                    assert_eq!(starts, count(&step.before.tex), "{}", step.before.tex);
                    assert_eq!(ends, count(&step.after.tex), "{}", step.after.tex);
                }
            }
        }
    }
}
