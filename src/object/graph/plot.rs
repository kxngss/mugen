//! Works out what a formula shows: a range that has in it what matters, and the points of every
//! curve, shape and region, in the numbers of the axes. It can take a while, so it happens on a
//! thread of its own, and what was worked out is kept.

use crate::canvas::WAKE;
use crate::math::solver::Style;
use crate::math::solver::graph::{Part, What, plan};
use crate::object::data::Scale;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

pub type P = [f64; 2];

/// What it depends on. The size on the board is not part of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub source: String,
    pub style: Style,
    pub values: Vec<(String, f64)>,
    /// Left, right, bottom and top, where they are given.
    pub ends: [Option<f64>; 4],
    /// Whether zero has to be in view, for what stands on it.
    pub zero: bool,
    /// About how many single values are wanted, or none, how many there may be, and how far apart
    /// they are if that is given.
    pub count: usize,
    pub most: usize,
    pub step: Option<f64>,
}

/// One curve or shape.
#[derive(Debug)]
pub struct Shown {
    pub name: String,
    pub dashed: bool,
    pub lines: Vec<Vec<P>>,
    /// What lies between a curve and zero.
    pub under: Vec<Vec<P>>,
}

#[derive(Debug, Default)]
pub struct Plot {
    pub axes: [String; 2],
    /// The ends of the axes.
    pub across: P,
    pub up: P,
    pub flat: bool,
    /// Whether there are only curves, and whether there is a region.
    pub curves: bool,
    pub shaded: bool,
    pub shown: Vec<Shown>,
    pub region: Vec<Vec<P>>,
    pub crossings: Vec<P>,
    /// Places along the axis and the value of every curve there.
    pub rows: Vec<(f64, Vec<Option<f64>>)>,
    pub step: f64,
    /// Why there is nothing to see.
    pub wrong: Option<String>,
}

/// Plots that were worked out, and those that are being worked out.
#[derive(Default)]
struct Store {
    ready: HashMap<String, Arc<Plot>>,
    waiting: Vec<String>,
}

/// Plots that are kept at most.
const KEPT: usize = 300;
static MADE: AtomicU64 = AtomicU64::new(0);

fn store() -> MutexGuard<'static, Store> {
    static STORE: OnceLock<Mutex<Store>> = OnceLock::new();
    let store = STORE.get_or_init(Mutex::default);
    store.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How many plots came so far. A drawing made with fewer may be waiting for one.
pub fn made() -> u64 {
    MADE.load(Ordering::Relaxed)
}

/// The plot, if it is there already. If not it is on its way, unless `wait` says to stay for it.
pub fn plot(ask: &Ask, wait: bool) -> Option<Arc<Plot>> {
    let key = format!("{ask:?}");
    let mut kept = store();
    if let Some(plot) = kept.ready.get(&key) {
        return Some(plot.clone());
    }
    if wait {
        drop(kept);
        return Some(keep(key, ask));
    }
    if kept.waiting.contains(&key) {
        return None;
    }
    kept.waiting.push(key.clone());
    drop(kept);
    if worker().is_none_or(|to| to.send((key.clone(), ask.clone())).is_err()) {
        // Without a thread it has to be done here.
        return Some(keep(key, ask));
    }
    None
}

fn worker() -> Option<&'static Sender<(String, Ask)>> {
    static WORKER: OnceLock<Option<Sender<(String, Ask)>>> = OnceLock::new();
    let begin = || {
        let (to, asked) = channel::<(String, Ask)>();
        let work = move || {
            for (key, ask) in asked {
                keep(key, &ask);
                MADE.fetch_add(1, Ordering::Relaxed);
                if let Some(wake) = WAKE.get() {
                    wake();
                }
            }
        };
        let thread = std::thread::Builder::new().name("graphs".into());
        thread.spawn(work).ok().map(|_| to)
    };
    WORKER.get_or_init(begin).as_ref()
}

fn keep(key: String, ask: &Ask) -> Arc<Plot> {
    let failed = |why: String| Plot {
        wrong: Some(why),
        ..Plot::default()
    };
    // One formula that goes wrong must not keep all others from being drawn.
    let made = std::panic::catch_unwind(|| work_out(ask));
    let made = made.unwrap_or_else(|_| {
        Err(tr!("object.graph.plot.something_went_wrong_with_this_one").into())
    });
    let plot = Arc::new(made.unwrap_or_else(failed));
    let mut kept = store();
    kept.waiting.retain(|own| *own != key);
    if kept.ready.len() >= KEPT {
        kept.ready.clear();
    }
    kept.ready.insert(key, plot.clone());
    plot
}

/// The part of the plane that shows.
#[derive(Clone, Copy, Debug)]
struct Area {
    from: P,
    to: P,
}

impl Area {
    fn size(&self) -> P {
        [self.to[0] - self.from[0], self.to[1] - self.from[1]]
    }

    fn has(&self, p: P) -> bool {
        let size = self.size();
        (0..2).all(|i| p[i] >= self.from[i] - 1e-9 * size[i] && p[i] <= self.to[i] + 1e-9 * size[i])
    }

    /// A point by its shares of the width and height.
    fn at(&self, [u, v]: P) -> P {
        let [w, h] = self.size();
        [self.from[0] + u * w, self.from[1] + v * h]
    }

    fn share(&self, [x, y]: P) -> P {
        let [w, h] = self.size();
        [(x - self.from[0]) / w, (y - self.from[1]) / h]
    }
}

fn work_out(ask: &Ask) -> Result<Plot, String> {
    let plan = plan(&ask.source, ask.style, &ask.values)?;
    if !plan.asks.is_empty() {
        let names: Vec<String> = plan
            .asks
            .iter()
            .map(|name| crate::math::solver::said(name))
            .collect();
        return Err(tr!(
            "object.graph.plot.give_name_a_number_to_see_this",
            name = names.join(", ")
        ));
    }
    let own: Vec<&Part> = plan
        .parts
        .iter()
        .filter(|part| part.what != What::Side)
        .collect();
    let sides: Vec<&Part> = plan
        .parts
        .iter()
        .filter(|part| part.what == What::Side)
        .collect();
    let curves: Vec<Box<dyn Fn(f64) -> f64 + '_>> = (own.iter())
        .filter(|part| part.what == What::Curve)
        .map(|part| Box::new(|x| part.at([x, 0.0])) as Box<dyn Fn(f64) -> f64>)
        .collect();
    let all_curves = curves.len() == own.len();

    // Where to look.
    let ends = [ask.ends[0], ask.ends[1]];
    let mut rough = if all_curves {
        Area {
            from: [across(&curves)[0], 0.0],
            to: [across(&curves)[1], 0.0],
        }
    } else {
        plane(&own)
    };
    let x = Scale::new(rough.from[0], rough.to[0], ends, 8.0);
    let (count, wide) = (ask.count, x.high - x.low);
    let step = match ask.step.filter(|step| *step > 0.0) {
        // So small a step would only make a grey block.
        Some(step) => (0..60)
            .map(|i| step * 2_f64.powi(i))
            .find(|step| wide / step < ask.most as f64),
        None => None,
    };
    let step = step.unwrap_or_else(|| Scale::step(wide, count.max(2) as f64));
    let mut rows = Vec::new();
    if count > 0 && all_curves {
        let from = (x.low / step - 1e-9).ceil() as i64;
        let to = (x.high / step + 1e-9).floor() as i64;
        for i in from..=to {
            let at = i as f64 * step;
            let values = curves.iter().map(|f| Some(f(at)).filter(|v| v.is_finite()));
            rows.push((at, values.collect::<Vec<_>>()));
        }
    }
    if all_curves {
        let values: Vec<f64> = rows
            .iter()
            .flat_map(|(_, all)| all)
            .flatten()
            .copied()
            .collect();
        let [low, high] = if values.is_empty() {
            height(&curves, [x.low, x.high])
        } else {
            // Every one of a few values is to be seen whole.
            values
                .iter()
                .fold([f64::MAX, f64::MIN], |[a, b], v| [a.min(*v), b.max(*v)])
        };
        let [low, high] = padded([low, high], ask.zero);
        (rough.from[1], rough.to[1]) = (low, high);
    }
    let y = Scale::new(rough.from[1], rough.to[1], [ask.ends[2], ask.ends[3]], 6.0);
    let area = Area {
        from: [x.low, y.low],
        to: [x.high, y.high],
    };
    if !area.size().iter().all(|v| v.is_finite() && *v > 0.0) {
        return Err(tr!("object.graph.plot.these_numbers_are_too_large_to_be").into());
    }

    let mut plot = Plot {
        axes: plan.axes.clone(),
        across: [x.low, x.high],
        up: [y.low, y.high],
        flat: plan.flat,
        curves: plan.curves(),
        shaded: plan.shaded(),
        rows,
        step,
        ..Plot::default()
    };
    for part in &own {
        let (lines, under) = if part.what == What::Curve {
            let f = |x: f64| part.at([x, 0.0]);
            let runs = trace(&f, &area);
            let zero = 0.0_f64.clamp(y.low, y.high);
            let under = runs.iter().map(|run| beneath(run, zero, &area));
            let lines = runs.iter().flat_map(|run| clipped(run, &area));
            (lines.collect(), under.filter(|all| all.len() > 2).collect())
        } else {
            (march(&area, 220, &|p| part.at(p), false), Vec::new())
        };
        plot.shown.push(Shown {
            name: part.name.clone(),
            dashed: part.dashed,
            lines,
            under,
        });
    }
    if !sides.is_empty() {
        let least = |p: P| {
            let all = sides.iter().map(|part| part.at(p));
            // `f64::min` would pass over what has no value.
            all.fold(f64::MAX, |a, b| if b.is_nan() || b < a { b } else { a })
        };
        plot.region = march(&area, 220, &least, true);
    } else {
        let lines: Vec<&Vec<Vec<P>>> = plot.shown.iter().map(|one| &one.lines).collect();
        plot.crossings = crossings(&own, &lines, &area);
    }
    let blank = plot.shown.iter().all(|one| one.lines.is_empty()) && plot.region.is_empty();
    if blank && ask.ends == [None; 4] {
        return Err(tr!("object.graph.plot.there_is_no_point_that_fits_this").into());
    }
    Ok(plot)
}

/// What stands out along a function.
#[derive(Default)]
struct Marks {
    zeros: Vec<f64>,
    turns: Vec<f64>,
    /// Where it begins or ends with a value.
    ends: Vec<f64>,
    /// Where it goes beyond all bounds, or jumps.
    poles: Vec<f64>,
}

/// Halves what is between `a`, where something holds, and `b`, where it does not.
fn narrow(mut a: f64, mut b: f64, holds: impl Fn(f64) -> bool) -> [f64; 2] {
    for _ in 0..70 {
        let m = (a + b) / 2.0;
        if m == a || m == b {
            break;
        }
        if holds(m) { a = m } else { b = m }
    }
    [a, b]
}

fn look(f: &dyn Fn(f64) -> f64, [from, to]: [f64; 2], count: usize) -> Marks {
    let mut marks = Marks::default();
    let step = (to - from) / count as f64;
    // A little to the side, so that what lies on round numbers is between two of them.
    let at = |i: usize| from + (i as f64 - 0.382) * step;
    let all: Vec<P> = (0..=count + 1).map(|i| [at(i), f(at(i))]).collect();
    for pair in all.windows(2) {
        let ([a, fa], [b, fb]) = (pair[0], pair[1]);
        if fa.is_nan() && fb.is_nan() {
            continue;
        }
        if fa.is_nan() || fb.is_nan() {
            let (inner, outer) = if fb.is_nan() { (a, b) } else { (b, a) };
            let [end, _] = narrow(inner, outer, |x| !f(x).is_nan());
            // The closer it gets, the less it has to change, or it goes on forever.
            let near = |by: f64| f(end + (inner - end) * by);
            let [first, then] = [near(1.0) - near(1e-3), near(1e-3) - near(1e-6)].map(f64::abs);
            if then < 0.5 * first || then == 0.0 {
                marks.ends.push(end);
            } else {
                marks.poles.push(end);
            }
        } else if fa * fb < 0.0 {
            let [end, _] = narrow(a, b, |x| f(x) * fa > 0.0);
            let still = f(end).abs() < 1e-3 * fa.abs().max(fb.abs());
            if still {
                &mut marks.zeros
            } else {
                &mut marks.poles
            }
            .push(end);
        }
    }
    for three in all.windows(3) {
        let [a, m, b] = [three[0][1], three[1][1], three[2][1]];
        let sign = if m > a && m > b {
            1.0
        } else if m < a && m < b {
            -1.0
        } else {
            continue;
        };
        let (mut low, mut high) = (three[0][0], three[2][0]);
        for _ in 0..80 {
            let third = (high - low) * 0.382;
            let (p, q) = (low + third, high - third);
            if f(p) * sign > f(q) * sign {
                high = q
            } else {
                low = p
            }
        }
        let turn = (low + high) / 2.0;
        let (value, size) = (f(turn), a.abs().max(b.abs()));
        // Digits that are lost make hills of their own.
        if (m - a).abs().max((m - b).abs()) <= 1e-12 * size {
            continue;
        }
        if value.is_nan() || value.abs() > 1e4 * (size + (m - a).abs()) {
            marks.poles.push(turn);
            continue;
        }
        marks.turns.push(turn);
        if value.abs() < 1e-9 * size && a * b > 0.0 {
            marks.zeros.push(turn);
        }
    }
    marks
}

/// Where along the axis curves show what matters: zeros, turns, crossings, gaps and ends.
fn across(curves: &[Box<dyn Fn(f64) -> f64 + '_>]) -> [f64; 2] {
    /// More than this repeats itself, and then the first few say it all.
    const MOST: usize = 12;
    let mut found: Vec<f64> = Vec::new();
    if curves.iter().any(|f| f(0.0).is_finite()) {
        found.push(0.0);
    }
    for reach in [10.0, 100.0, 1000.0, 10_000.0] {
        let mut now = Vec::new();
        let mut take = |marks: Marks, own: bool| {
            now.extend(marks.zeros);
            if own {
                now.extend(marks.turns);
                now.extend(marks.ends);
                now.extend(marks.poles);
            }
        };
        for (i, f) in curves.iter().enumerate() {
            take(look(f, [-reach, reach], 4000), true);
            for g in &curves[i + 1..] {
                take(look(&|x| f(x) - g(x), [-reach, reach], 4000), false);
            }
        }
        let mut new: Vec<f64> = Vec::new();
        for x in now {
            let near = |own: &f64| (own - x).abs() < 1e-4 * reach.min(1.0 + x.abs());
            if !found.iter().chain(&new).any(near) {
                new.push(x);
            }
        }
        if found.len() + new.len() > MOST {
            if reach == 10.0 {
                found.extend(new);
                found.sort_by(|a, b| a.abs().total_cmp(&b.abs()));
                found.truncate(9);
            }
            break;
        }
        found.extend(new);
    }
    let low = found.iter().copied().fold(f64::INFINITY, f64::min);
    let high = found.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if low > high {
        return [-5.0, 5.0];
    }
    let span = high - low;
    let wide = if found.len() > 2 && span > 0.0 {
        span * 1.8
    } else {
        (span * 2.0).max(10.0)
    };
    let (from, to) = ((low + high - wide) / 2.0, (low + high + wide) / 2.0);

    // Half a graph without anything in it is a waste.
    let there = |i: &usize| {
        let x = from + *i as f64 / 400.0 * wide;
        curves.iter().any(|f| f(x).is_finite())
    };
    let (Some(first), Some(last)) = ((0..=400).find(there), (0..=400).rev().find(there)) else {
        return [from, to];
    };
    let [first, last] = [first, last].map(|i| from + i as f64 / 400.0 * wide);
    match (first > from + 0.1 * wide, last < to - 0.1 * wide) {
        (true, true) => {
            let room = (last - first).max(wide * 0.01) * 0.1;
            [first - room, last + room]
        }
        (true, false) => [first - 0.06 * wide, first + 0.94 * wide],
        (false, true) => [last - 0.94 * wide, last + 0.06 * wide],
        _ => [from, to],
    }
}

/// The values curves have there, without the far ends of those that run off.
fn height(curves: &[Box<dyn Fn(f64) -> f64 + '_>], range: [f64; 2]) -> [f64; 2] {
    let mut values = Vec::new();
    let mut key = Vec::new();
    let mut poles = false;
    let inside = |x: &f64| *x >= range[0] && *x <= range[1];
    for (i, f) in curves.iter().enumerate() {
        let all = (0..=1000).map(|i| f(range[0] + (range[1] - range[0]) * f64::from(i) / 1000.0));
        values.extend(all.filter(|v| v.is_finite()));
        let marks = look(f, range, 2000);
        poles |= marks.poles.iter().any(inside);
        let own = marks
            .zeros
            .iter()
            .chain(&marks.turns)
            .chain(&marks.ends)
            .chain(&[0.0]);
        key.extend(own.filter(|x| inside(x)).map(|x| f(*x)));
        for g in &curves[i + 1..] {
            let marks = look(&|x| f(x) - g(x), range, 2000);
            key.extend(marks.zeros.iter().filter(|x| inside(x)).map(|x| f(*x)));
        }
    }
    values.sort_by(f64::total_cmp);
    key.retain(|v: &f64| v.is_finite());
    let (Some(first), Some(last)) = (values.first(), values.last()) else {
        return [-5.0, 5.0];
    };
    let part = |share: f64| values[((values.len() - 1) as f64 * share) as usize];
    if key.is_empty() {
        key.push(part(0.5));
    }
    let low = key.iter().copied().fold(f64::INFINITY, f64::min);
    let high = key.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let middle = part(0.75) - part(0.25);
    let more = (1.5 * (high.max(0.0) - low.min(0.0))).max(middle * if poles { 4.0 } else { 1.0 });
    [first.max(low - more), last.min(high + more)]
}

/// Some room around values, and zero with them if it has to be there or is not far.
fn padded([mut low, mut high]: [f64; 2], zero: bool) -> [f64; 2] {
    let span = high - low;
    if low > 0.0 && (zero || low <= span * 0.5 || span == 0.0) {
        low = 0.0;
    }
    if high < 0.0 && (zero || -high <= span * 0.5 || span == 0.0) {
        high = 0.0;
    }
    if low == high {
        return [-1.0, 1.0];
    }
    let room = (high - low) * 0.05;
    [
        if low == 0.0 { low } else { low - room },
        if high == 0.0 { high } else { high + room },
    ]
}

/// The part of the plane where shapes are.
fn plane(parts: &[&Part]) -> Area {
    let square = |reach: f64| Area {
        from: [-reach; 2],
        to: [reach; 2],
    };
    let lines = |reach: f64| -> Vec<Vec<Vec<P>>> {
        let area = square(reach);
        let one = |part: &&Part| match part.what {
            What::Curve => {
                let runs = trace(&|x| part.at([x, 0.0]), &area);
                runs.iter().flat_map(|run| clipped(run, &area)).collect()
            }
            _ => march(&area, 120, &|p| part.at(p), false),
        };
        parts.iter().map(one).collect()
    };
    let closed = |line: &[P], reach: f64| {
        let [a, b] = [line[0], line[line.len() - 1]];
        line.len() > 3 && (0..2).all(|i| (a[i] - b[i]).abs() < 1e-5 * reach)
    };
    let mut key: Vec<P> = Vec::new();
    let mut open = false;
    for reach in [10.0, 1.0, 0.1, 100.0, 1000.0, 10_000.0] {
        let all = lines(reach);
        if all.iter().all(Vec::is_empty) {
            continue;
        }
        let own: Vec<&Vec<Vec<P>>> = all.iter().collect();
        let meets = crossings(parts, &own, &square(reach));
        key.extend(&meets);
        for line in all.iter().flatten() {
            if closed(line, reach) {
                key.extend(line);
                continue;
            }
            open = true;
            for pair in line.windows(2) {
                for i in 0..2 {
                    let (a, b) = (pair[0], pair[1]);
                    if a[i] * b[i] <= 0.0 && a[i] != b[i] {
                        let t = a[i] / (a[i] - b[i]);
                        key.push([0, 1].map(|k| a[k] + (b[k] - a[k]) * t));
                    }
                }
            }
        }
        if open {
            // What leaves the view may close further out.
            let far = lines(reach * 10.0);
            let round = far.iter().flatten().filter(|line| {
                closed(line, reach * 10.0) && line.iter().flatten().all(|v| v.abs() < reach * 5.0)
            });
            let before = key.len();
            round.for_each(|line| key.extend(line));
            open =
                key.len() == before || far.iter().flatten().any(|line| !closed(line, reach * 10.0));
        }
        break;
    }
    if key.is_empty() {
        return square(5.0);
    }
    let end =
        |i: usize, by: fn(f64, f64) -> f64, from: f64| key.iter().map(|p| p[i]).fold(from, by);
    let mut low = [0, 1].map(|i| end(i, f64::min, f64::INFINITY));
    let mut high = [0, 1].map(|i| end(i, f64::max, f64::NEG_INFINITY));
    let half = |low: P, high: P| (high[0] - low[0]).max(high[1] - low[1]) / 2.0;
    let reach = half(low, high);
    for i in 0..2 {
        // The axes are in view where that costs little.
        if low[i] > 0.0 && low[i] <= 1.2 * reach {
            low[i] = 0.0;
        }
        if high[i] < 0.0 && -high[i] <= 1.2 * reach {
            high[i] = 0.0;
        }
    }
    let half = half(low, high) * if open { 1.5 } else { 1.2 };
    let half = if open { half.max(5.0) } else { half.max(1e-6) };
    let middle = [0, 1].map(|i| (low[i] + high[i]) / 2.0);
    Area {
        from: middle.map(|v| v - half),
        to: middle.map(|v| v + half),
    }
}

/// Follows a function from side to side. Every run is a part of it without a gap, and may leave the
/// area at the top and bottom.
fn trace(f: &dyn Fn(f64) -> f64, area: &Area) -> Vec<Vec<P>> {
    /// Parts it is looked at in, how often each may be halved, and looks altogether.
    const PARTS: usize = 600;
    const DEEP: u32 = 14;
    const LOOKS: usize = 80_000;
    struct Tracer<'a> {
        f: &'a dyn Fn(f64) -> f64,
        size: P,
        far: [f64; 2],
        looks: usize,
        runs: Vec<Vec<P>>,
    }
    impl Tracer<'_> {
        fn at(&mut self, x: f64) -> P {
            self.looks += 1;
            // Far outside one place is as good as another, and none may be endless.
            let value = (self.f)(x);
            [
                x,
                if value.is_nan() {
                    value
                } else {
                    value.clamp(self.far[0], self.far[1])
                },
            ]
        }

        fn gap(&mut self) {
            if self.runs.last().is_some_and(|run| !run.is_empty()) {
                self.runs.push(Vec::new());
            }
        }

        fn put(&mut self, p: P) {
            match self.runs.last_mut() {
                Some(run) => run.push(p),
                None => self.runs.push(vec![p]),
            }
        }

        /// Whether it leaps between two places, however close they get, and is not only steep there
        /// like a cube root at zero.
        fn jumps(&mut self, mut a: P, mut b: P) -> bool {
            let all = (b[1] - a[1]).abs();
            for _ in 0..40 {
                let m = self.at((a[0] + b[0]) / 2.0);
                if m[1].is_nan() {
                    return true;
                }
                if (m[1] - a[1]).abs() > (b[1] - m[1]).abs() {
                    b = m
                } else {
                    a = m
                }
            }
            (b[1] - a[1]).abs() > all / 2.0
        }

        /// Goes on from `a`, which is there already, to `b`.
        fn go(&mut self, a: P, b: P, deep: u32) {
            if a[1].is_nan() && b[1].is_nan() {
                return;
            }
            if self.looks > 2 * LOOKS {
                // It has gaps without end, and nobody would see them all.
                self.gap();
                if !b[1].is_nan() {
                    self.put(b);
                }
                return;
            }
            if a[1].is_nan() || b[1].is_nan() {
                let (inner, outer) = if b[1].is_nan() { (a, b) } else { (b, a) };
                let [end, _] = narrow(inner[0], outer[0], |x| !(self.f)(x).is_nan());
                let end = self.at(end);
                if b[1].is_nan() {
                    self.go(a, end, deep);
                    self.gap();
                } else {
                    self.gap();
                    self.put(end);
                    self.go(end, b, deep);
                }
                return;
            }
            let m = self.at((a[0] + b[0]) / 2.0);
            if m[1].is_nan() {
                self.go(a, m, deep + 1);
                self.go(m, b, deep + 1);
                return;
            }
            let share = [(b[0] - a[0]) / self.size[0], (b[1] - a[1]) / self.size[1]];
            // How far a point is from the straight line, as a share of the height. What is steep is
            // closer to it than it is above it.
            let steep = (share[1] / share[0].max(1e-300)).hypot(1.0);
            let off =
                |p: P, t: f64| ((a[1] + (b[1] - a[1]) * t - p[1]) / self.size[1]).abs() / steep;
            let mut straight = off(m, 0.5) < 1e-5 && (share[1].abs() < 0.02 || deep > 3);
            if straight {
                let one = self.at(a[0] + (b[0] - a[0]) * 0.27);
                let two = self.at(a[0] + (b[0] - a[0]) * 0.71);
                let off =
                    |p: P, t: f64| ((a[1] + (b[1] - a[1]) * t - p[1]) / self.size[1]).abs() / steep;
                // Without a value it counts as crooked.
                straight = off(one, 0.27) < 2e-5 && off(two, 0.71) < 2e-5;
            }
            if straight {
                self.put(b);
            } else if deep < DEEP && self.looks < LOOKS {
                self.go(a, m, deep + 1);
                self.go(m, b, deep + 1);
            } else if deep >= DEEP && share[1].abs() > 1e-3 && self.jumps(a, b) {
                self.gap();
                self.put(b);
            } else {
                self.put(b);
            }
        }
    }
    let size = area.size();
    let mut tracer = Tracer {
        f,
        size,
        far: [area.from[1] - 1e5 * size[1], area.to[1] + 1e5 * size[1]],
        looks: 0,
        runs: Vec::new(),
    };
    // Narrow gaps and peaks are only met where something is known to be.
    let marks = look(f, [area.from[0], area.to[0]], 4000);
    let mut places: Vec<f64> = (0..=PARTS)
        .map(|i| area.at([i as f64 / PARTS as f64, 0.0])[0])
        .collect();
    let own = marks
        .turns
        .into_iter()
        .chain(marks.poles)
        .chain(marks.zeros);
    places.extend(own.filter(|x| *x > area.from[0] && *x < area.to[0]));
    places.sort_by(f64::total_cmp);
    places.dedup();
    let mut last = tracer.at(places[0]);
    if !last[1].is_nan() {
        tracer.put(last);
    }
    for x in &places[1..] {
        let next = tracer.at(*x);
        tracer.go(last, next, 0);
        last = next;
    }
    tracer.runs.retain(|run| run.len() > 1);
    tracer.runs
}

/// The parts of a line that are in the area.
fn clipped(line: &[P], area: &Area) -> Vec<Vec<P>> {
    let mut all: Vec<Vec<P>> = Vec::new();
    let mut whole = false;
    for pair in line.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let by = [b[0] - a[0], b[1] - a[1]];
        let (mut from, mut to) = (0.0_f64, 1.0_f64);
        for i in 0..2 {
            let ends = [area.from[i] - a[i], area.to[i] - a[i]];
            if by[i] == 0.0 {
                if ends[0] > 0.0 || ends[1] < 0.0 {
                    to = -1.0;
                }
                continue;
            }
            let [p, q] = ends.map(|v| v / by[i]);
            from = from.max(p.min(q));
            to = to.min(p.max(q));
        }
        if from > to {
            whole = false;
            continue;
        }
        let at = |t: f64| [0, 1].map(|i| a[i] + by[i] * t);
        if !whole || from > 0.0 {
            all.push(vec![at(from)]);
        }
        if let Some(line) = all.last_mut() {
            line.push(if to < 1.0 { at(to) } else { b });
        }
        whole = to >= 1.0;
    }
    all
}

/// What is between a line and a height, cut off at the top and bottom of the area.
fn beneath(line: &[P], zero: f64, area: &Area) -> Vec<P> {
    let mut round = line.to_vec();
    round.extend([[line[line.len() - 1][0], zero], [line[0][0], zero]]);
    for (edge, sign) in [(area.from[1], 1.0), (area.to[1], -1.0)] {
        let inside = |p: &P| (p[1] - edge) * sign >= 0.0;
        let mut next = Vec::with_capacity(round.len());
        for (i, b) in round.iter().enumerate() {
            let a = &round[(i + round.len() - 1) % round.len()];
            if inside(a) != inside(b) {
                let t = (edge - a[1]) / (b[1] - a[1]);
                next.push([a[0] + (b[0] - a[0]) * t, edge]);
            }
            if inside(b) {
                next.push(*b);
            }
        }
        round = next;
    }
    round
}

/// Follows the edge between where a rule is above zero and where it is not, on a grid. As a `fill`
/// the edge of the area counts too, so that every line closes, and so does having no value.
fn march(area: &Area, count: usize, f: &dyn Fn(P) -> f64, fill: bool) -> Vec<Vec<P>> {
    let value = |uv: P| -> f64 {
        let beyond = fill && uv.iter().any(|v| *v <= 0.0 || *v >= 1.0);
        let value = if beyond { -1.0 } else { f(area.at(uv)) };
        if fill && value.is_nan() { -1.0 } else { value }
    };
    // Where the edge is between two corners, if it is one and no gap.
    let meets = |a: (P, f64), b: (P, f64)| -> Option<P> {
        let ((mut p, fp), (mut q, fq)) = if a.1 > 0.0 { (a, b) } else { (b, a) };
        for _ in 0..42 {
            let m = [0, 1].map(|i| (p[i] + q[i]) / 2.0);
            let at = value(m);
            if at.is_nan() {
                return None;
            }
            if at > 0.0 { p = m } else { q = m }
        }
        let still = value(p).abs().max(value(q).abs()) <= 1e-3 * fp.abs().max(fq.abs());
        (fill || still).then_some(p)
    };
    let mut pieces: Vec<[P; 2]> = Vec::new();
    let mut cell = |corners: [(P, f64); 4]| {
        let edge = |i: usize| {
            let (a, b) = (corners[i], corners[(i + 1) % 4]);
            ((a.1 > 0.0) != (b.1 > 0.0)).then(|| meets(a, b))
        };
        let edges = [0, 1, 2, 3].map(edge);
        let crossed: Vec<usize> = (0..4).filter(|i| edges[*i].is_some()).collect();
        let pairs: Vec<[usize; 2]> = match crossed[..] {
            [a, b] => vec![[a, b]],
            [_, _, _, _] => {
                let middle = [0, 1].map(|i| (corners[0].0[i] + corners[2].0[i]) / 2.0);
                if (value(middle) > 0.0) == (corners[0].1 > 0.0) {
                    vec![[0, 1], [2, 3]]
                } else {
                    vec![[3, 0], [1, 2]]
                }
            }
            _ => Vec::new(),
        };
        for [a, b] in pairs {
            if let (Some(Some(a)), Some(Some(b))) = (edges[a], edges[b]) {
                pieces.push([a, b]);
            }
        }
    };
    let grid = |from: P, size: f64, count: usize| -> Vec<Vec<(P, f64)>> {
        let at = |i: usize| i as f64 / count as f64 * size;
        let column = |i: usize| {
            let node = |j: usize| [from[0] + at(i), from[1] + at(j)];
            (0..=count).map(|j| (node(j), value(node(j)))).collect()
        };
        (0..=count).map(column).collect()
    };
    let corners = |all: &[Vec<(P, f64)>], i: usize, j: usize| {
        [all[i][j], all[i + 1][j], all[i + 1][j + 1], all[i][j + 1]]
    };
    let all = grid([0.0; 2], 1.0, count);
    for i in 0..count {
        for j in 0..count {
            let own = corners(&all, i, j);
            let without = own.iter().filter(|(_, v)| v.is_nan()).count();
            if without == 0 {
                cell(own);
            } else if without < 4 {
                // It ends somewhere in here, so this is looked at more closely.
                const FINE: usize = 16;
                let all = grid(own[0].0, 1.0 / count as f64, FINE);
                for i in 0..FINE {
                    for j in 0..FINE {
                        let own = corners(&all, i, j);
                        if own.iter().all(|(_, v)| !v.is_nan()) {
                            cell(own);
                        }
                    }
                }
            }
        }
    }
    let bent = joined(&pieces).into_iter().map(|line| {
        let mut out = vec![line[0]];
        line.windows(2)
            .for_each(|pair| bend(pair[0], pair[1], &value, 0, &mut out));
        out.into_iter().map(|uv| area.at(uv)).collect()
    });
    bent.collect()
}

/// Puts pieces that touch together to lines.
fn joined(pieces: &[[P; 2]]) -> Vec<Vec<P>> {
    let key = |p: P| p.map(|v| (v * 1e7).round() as i64);
    let mut there: HashMap<[i64; 2], Vec<usize>> = HashMap::new();
    for (i, piece) in pieces.iter().enumerate() {
        piece
            .iter()
            .for_each(|p| there.entry(key(*p)).or_default().push(i));
    }
    let mut used = vec![false; pieces.len()];
    let mut all = Vec::new();
    for i in 0..pieces.len() {
        if std::mem::replace(&mut used[i], true) {
            continue;
        }
        let mut line = pieces[i].to_vec();
        for _ in 0..2 {
            // One way, and then the other.
            while let Some(end) = line.last().copied()
                && let Some(next) = there[&key(end)].iter().find(|next| !used[**next]).copied()
            {
                used[next] = true;
                let [a, b] = pieces[next];
                line.push(if key(a) == key(end) { b } else { a });
            }
            line.reverse();
        }
        all.push(line);
    }
    all
}

/// Puts points between two where the edge is not straight there.
fn bend(a: P, b: P, value: &dyn Fn(P) -> f64, deep: u32, out: &mut Vec<P>) {
    let m = [0, 1].map(|i| (a[i] + b[i]) / 2.0);
    // Half as far to either side as the points are from each other.
    let side = [(a[1] - b[1]) / 2.0, (b[0] - a[0]) / 2.0];
    let at = |t: f64| [m[0] + side[0] * t, m[1] + side[1] * t];
    let (one, two) = (value(at(1.0)), value(at(-1.0)));
    let turns = !one.is_nan() && !two.is_nan() && (one > 0.0) != (two > 0.0);
    if deep < 6 && turns {
        let (from, to) = if one > 0.0 { (1.0, -1.0) } else { (-1.0, 1.0) };
        let (mut p, mut q) = (from, to);
        for _ in 0..24 {
            let t = (p + q) / 2.0;
            if value(at(t)) > 0.0 { p = t } else { q = t }
        }
        let t = (p + q) / 2.0;
        if t.abs() * side[0].hypot(side[1]) > 1.5e-5 {
            bend(a, at(t), value, deep + 1, out);
            bend(at(t), b, value, deep + 1, out);
            return;
        }
    }
    out.push(b);
}

/// Where parts meet each other. `lines` are what was traced of each.
fn crossings(parts: &[&Part], lines: &[&Vec<Vec<P>>], area: &Area) -> Vec<P> {
    /// More than this is one curve on top of another.
    const MOST: usize = 40;
    let mut all: Vec<P> = Vec::new();
    for (i, a) in parts.iter().enumerate() {
        for (j, b) in parts.iter().enumerate().skip(i + 1) {
            // Of a curve and a shape, the curve says where to look.
            let (a, b, own) = if b.what == What::Curve {
                (b, a, j)
            } else {
                (a, b, i)
            };
            let mut found = Vec::new();
            if a.what == What::Curve {
                let f = |x: f64| a.at([x, 0.0]);
                let apart = |x: f64| match b.what {
                    What::Curve => f(x) - b.at([x, 0.0]),
                    _ => b.at([x, f(x)]),
                };
                let marks = look(&apart, [area.from[0], area.to[0]], 4000);
                found.extend(marks.zeros.into_iter().map(|x| [x, f(x)]));
            } else {
                for line in lines[own] {
                    let values: Vec<f64> = line.iter().map(|p| b.at(*p)).collect();
                    for k in 0..line.len() {
                        let next = values.get(k + 1).copied().unwrap_or(f64::NAN);
                        let before = k.checked_sub(1).map_or(f64::INFINITY, |k| values[k].abs());
                        let turns = values[k].abs() <= before && !(next.abs() < values[k].abs());
                        if values[k] * next <= 0.0 || turns {
                            found.extend(meet(a, b, line[k], area));
                        }
                    }
                }
            }
            found.retain(|p| area.has(*p));
            let mut single: Vec<P> = Vec::new();
            let near = |p: &P, q: &P| {
                let [p, q] = [area.share(*p), area.share(*q)];
                (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-5
            };
            for p in found {
                if !single.iter().any(|own| near(own, &p)) {
                    single.push(p);
                }
            }
            if single.len() <= MOST {
                single.retain(|p| !all.iter().any(|own| near(own, p)));
                all.extend(single);
            }
        }
    }
    all.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    all
}

/// The point close to `from` where two rules are both zero, if there is one.
fn meet(a: &Part, b: &Part, from: P, area: &Area) -> Option<P> {
    const TINY: f64 = 1e-6;
    let start = area.share(from);
    let both = |uv: P| [a, b].map(|part| part.at(area.at(uv)));
    let mut uv = start;
    for _ in 0..80 {
        let now = both(uv);
        let slope = [0, 1].map(|i| {
            let side = |by: f64| both([uv[0] + by * (1 - i) as f64, uv[1] + by * i as f64]);
            let (p, q) = (side(TINY), side(-TINY));
            [0, 1].map(|k| (p[k] - q[k]) / (2.0 * TINY))
        });
        // Each rule by its own steepness, so that both count the same.
        let size = [0, 1].map(|k| slope[0][k].hypot(slope[1][k]));
        if !size.iter().all(|v| v.is_finite() && *v > 0.0) {
            return None;
        }
        let r = [0, 1].map(|k| now[k] / size[k]);
        let [p, q] = [0, 1].map(|k| [slope[0][k] / size[k], slope[1][k] / size[k]]);
        if r[0].hypot(r[1]) < 1e-12 {
            break;
        }
        // Least squares, held back a little where the two run the same way.
        let (m, n, o) = (
            p[0] * p[0] + q[0] * q[0] + 1e-12,
            p[0] * p[1] + q[0] * q[1],
            p[1] * p[1] + q[1] * q[1] + 1e-12,
        );
        let g = [p[0] * r[0] + q[0] * r[1], p[1] * r[0] + q[1] * r[1]];
        let whole = m * o - n * n;
        let by = [(o * g[0] - n * g[1]) / whole, (m * g[1] - n * g[0]) / whole];
        let far = by[0].hypot(by[1]);
        let by = by.map(|v| v * (0.02 / far.max(0.02)));
        uv = [uv[0] - by[0], uv[1] - by[1]];
        if !uv.iter().all(|v| v.is_finite()) {
            return None;
        }
        if far < 1e-13 {
            break;
        }
    }
    let left = [a, b].map(|part| {
        let near = |by: P| part.at(area.at([uv[0] + by[0], uv[1] + by[1]]));
        let steep =
            [[TINY, 0.0], [0.0, TINY]].map(|by| (near(by) - near([-by[0], -by[1]])) / (2.0 * TINY));
        near([0.0; 2]).abs() / steep[0].hypot(steep[1])
    });
    let close = (uv[0] - start[0]).hypot(uv[1] - start[1]) < 0.03;
    (close && left.iter().all(|v| *v < 1e-7)).then(|| area.at(uv))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made(source: &str) -> Plot {
        let ask = Ask {
            source: source.into(),
            style: Style::American,
            values: Vec::new(),
            ends: [None; 4],
            zero: false,
            count: 0,
            most: 200,
            step: None,
        };
        work_out(&ask).unwrap_or_else(|why| panic!("{source}: {why}"))
    }

    #[test]
    fn a_curve_never_goes_across_a_gap() {
        for (source, gaps) in [
            (r"y = \frac{1}{x}", vec![0.0]),
            (
                r"y = \tan x",
                vec![-std::f64::consts::FRAC_PI_2, std::f64::consts::FRAC_PI_2],
            ),
            (r"y = \frac{1}{(x-1)^2}", vec![1.0]),
            (r"y = \frac{|x|}{x}", vec![0.0]),
        ] {
            let plot = made(source);
            for gap in gaps {
                assert!(
                    plot.across[0] < gap && gap < plot.across[1],
                    "{source} shows {gap}"
                );
                let over = |line: &Vec<P>| line[0][0] < gap && line[line.len() - 1][0] > gap;
                assert!(!plot.shown[0].lines.iter().any(over), "{source} at {gap}");
            }
        }
        let root = made(r"y = \sqrt{x}");
        let first = root.shown[0].lines[0][0];
        assert!(first[0].abs() < 1e-9 && first[1].abs() < 1e-3);
        assert_eq!(made(r"y = \sqrt{x}").shown[0].lines.len(), 1);
        for steep in ["y = x^3", r"y = \sqrt[3]{x}"] {
            assert_eq!(made(steep).shown[0].lines.len(), 1, "{steep} has no gap");
        }
    }

    #[test]
    fn a_range_shows_zeros_turns_and_crossings() {
        let shows = |source: &str, points: &[P]| {
            let plot = made(source);
            for [x, y] in points {
                let inside = |[a, b]: P, v: &f64| *v > a && *v < b;
                assert!(
                    inside(plot.across, x) && inside(plot.up, y),
                    "{source}: {x}, {y}"
                );
            }
            assert!(plot.across[1] - plot.across[0] < 400.0, "{source}");
        };
        shows("y = x^2 - 3", &[[3_f64.sqrt(), 0.0], [0.0, -3.0]]);
        shows("y = x^2 - 100x", &[[100.0, 0.0], [50.0, -2500.0]]);
        shows(r"y = \sin x", &[[3.14, 0.0], [1.57, 1.0]]);
        shows("x^2 + y^2 = 400", &[[20.0, 0.0], [0.0, -20.0]]);
        shows("x^2 = x + 2", &[[2.0, 4.0], [-1.0, 1.0]]);
    }

    #[test]
    fn shapes_and_crossings_are_where_they_belong() {
        let circle = made("x^2 + y^2 = 9");
        assert!(circle.flat && circle.shown[0].lines.len() == 1);
        for [x, y] in circle.shown[0].lines.iter().flatten() {
            assert!((x.hypot(*y) - 3.0).abs() < 1e-3);
        }
        let near = |source: &str, points: &[P]| {
            let all = made(source).crossings;
            assert_eq!(all.len(), points.len(), "{source}: {all:?}");
            for (a, b) in all.iter().zip(points) {
                assert!((a[0] - b[0]).hypot(a[1] - b[1]) < 1e-5, "{source}: {a:?}");
            }
        };
        near("x^2 = x + 2", &[[-1.0, 1.0], [2.0, 4.0]]);
        near(r"x^2 + y^2 = 25 \\ y = x + 1", &[[-4.0, -3.0], [3.0, 4.0]]);
        near(r"x^2 + y^2 = 25 \\ x + y = 7", &[[3.0, 4.0], [4.0, 3.0]]);
        near(r"y = x^2 \\ y = 2x - 1", &[[1.0, 1.0]]);
        assert!(!made("x + y < 2").region.is_empty());
    }
}
