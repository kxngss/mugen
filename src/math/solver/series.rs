//! The values of derivatives, limits, integrals and long sums, as numbers. Derivatives and limits
//! come from how a function begins when it is written as a sum of powers, so they are not rounded
//! more than anything else.

use super::node::Kind::*;
use super::node::{Node, Q, Side};

type Of<'a> = &'a dyn Fn(&str) -> Option<f64>;

/// `c₀ + c₁h + c₂h² + …`, close to where the letter is.
type Powers = Vec<f64>;

/// How many terms a limit is worked out with. Every zero that cancels takes one away.
const TERMS: usize = 10;
/// A sum without an end is followed this far.
const LONGEST: i64 = 4_000;

/// The derivative by a letter where it is now.
pub(super) fn slope(node: &Node, name: &str, of: Of) -> Option<f64> {
    let all = powers(node, name, of(name)?, 2, of)?;
    all.get(1).copied().filter(|value| value.is_finite())
}

/// What a term comes close to when a letter goes to a number, or for ever on.
pub(super) fn limit(node: &Node, name: &str, to: &Node, side: Side, of: Of) -> Option<f64> {
    let to = to.value(of).filter(|to| !to.is_nan())?;
    if to.is_finite()
        && let Some(all) = powers(node, name, to, TERMS, of)
        && let Some(value) = all.first().copied().filter(|value| value.is_finite())
    {
        return Some(value);
    }
    let ends: Option<Vec<f64>> =
        ways(to, side).iter().map(|way| end_of(&walk(node, name, to, *way, of))).collect();
    let ends = ends?;
    let same = ends.iter().all(|end| {
        *end == ends[0] || end.is_finite() && (end - ends[0]).abs() <= 1e-5 * end.abs().max(1.0)
    });
    // Nothing is told apart from zero this close to it.
    same.then_some(if ends[0].abs() < 1e-9 { 0.0 } else { ends[0] })
}

/// The ways to a place that count.
fn ways(to: f64, side: Side) -> &'static [f64] {
    match side {
        _ if to.is_infinite() => &[1.0],
        Side::Both => &[1.0, -1.0],
        Side::Above => &[1.0],
        Side::Below => &[-1.0],
    }
}

/// The values on the way to a place, each step half as far from it as the last or twice as far out.
fn walk(node: &Node, name: &str, to: f64, way: f64, of: Of) -> Vec<f64> {
    let at = |k: i32| match to.is_finite() {
        true => to + way * 0.3 * 0.5f64.powi(k),
        false => to.signum() * 3.0 * 2f64.powi(k),
    };
    let value = |k: i32| {
        node.value(&|letter: &str| if letter == name { Some(at(k)) } else { of(letter) })
    };
    // Where it only has no value at first, as in a logarithm, that does not matter.
    let all = (0..25).map(|k| value(k).unwrap_or(f64::NAN));
    all.skip_while(|value| value.is_nan()).take_while(|value| !value.is_nan()).collect()
}

/// Where a row of numbers ends that comes closer and closer to something, or grows for ever.
fn end_of(all: &[f64]) -> Option<f64> {
    if let Some(value) = all.iter().copied().find(|value| value.is_infinite()) {
        let before = all.iter().position(|one| *one == value)?;
        let grows = before >= 2 && all[before - 1] * value.signum() > all[before - 2] * value.signum();
        return (grows && all[before..].iter().all(|one| *one == value)).then_some(value);
    }
    if all.len() < 6 {
        return None;
    }
    let last = &all[all.len() - 6..];
    let steps: Vec<f64> = last.windows(2).map(|pair| pair[1] - pair[0]).collect();
    let out = last.windows(2).all(|pair| pair[1].abs() > pair[0].abs() && pair[0] * pair[1] > 0.0);
    if out && steps.windows(2).all(|pair| pair[1] / pair[0] > 0.95) && last[5].abs() > 3.0 {
        return Some(f64::INFINITY.copysign(last[5]));
    }
    // What is left shrinks by the same share every time, which says where it ends.
    let guesses: Vec<f64> = all
        .windows(3)
        .map(|part| {
            let (a, b) = (part[1] - part[0], part[2] - part[1]);
            if b == 0.0 || (b - a).abs() < 1e-14 * part[2].abs() || b.abs() >= a.abs() {
                if b.abs() <= 1e-12 * part[2].abs().max(1e-300) { part[2] } else { f64::NAN }
            } else {
                part[2] - b * b / (b - a)
            }
        })
        .collect();
    let best = guesses.windows(3).map(|part| {
        let apart = (part[2] - part[1]).abs().max((part[1] - part[0]).abs());
        (apart, part[2])
    });
    let (apart, value) = best.filter(|(apart, _)| !apart.is_nan()).min_by(|a, b| a.0.total_cmp(&b.0))?;
    (apart <= 1e-6 * value.abs().max(1.0)).then_some(value)
}

/// Whether a term comes close to something at all, or nothing if that cannot be told.
pub(super) fn settles(node: &Node, name: &str, to: &Node, side: Side) -> Option<bool> {
    let of = |_: &str| None;
    if limit(node, name, to, side, &of).is_some() {
        return Some(true);
    }
    let to = to.value(&of).filter(|to| !to.is_nan())?;
    let ways = ways(to, side);
    let ends: Vec<_> = ways.iter().map(|way| end_of(&walk(node, name, to, *way, &of))).collect();
    if let [Some(a), Some(b)] = ends[..] {
        return Some(a == b);
    }
    // It goes up and down as far as before, however close it is.
    let wide = |from: f64| {
        let all = (0..400).filter_map(|i| {
            let far = from * (1.0 + f64::from(i) / 40.0);
            let x = if to.is_finite() { to + ways[0] / far } else { to.signum() * far };
            node.value(&|own| (own == name).then_some(x)).filter(|value| value.is_finite())
        });
        let (low, high) = all.fold((f64::MAX, f64::MIN), |(low, high), one| (low.min(one), high.max(one)));
        high - low
    };
    let all = [1e2, 1e3, 1e4].map(wide);
    (all[0] > 0.1 && all[1] > 0.8 * all[0] && all[2] > 0.8 * all[1]).then_some(false)
}

/// Whether a term comes closer to a number all the way, too slowly to tell where it ends.
pub(super) fn nears(node: &Node, name: &str, to: &Node, side: Side, of: Of, said: f64) -> bool {
    let Some(to) = to.value(of).filter(|to| !to.is_nan() && said.is_finite()) else {
        return false;
    };
    ways(to, side).iter().all(|way| {
        let gap = |far: i32| {
            let far = 10f64.powi(far);
            let x = if to.is_finite() { to + way / far } else { to.signum() * far };
            let own = |letter: &str| if letter == name { Some(x) } else { of(letter) };
            node.value(&own).map_or(f64::NAN, |value| (value - said).abs())
        };
        // Close to any other number than zero there is not enough room for more.
        let most = if to.is_finite() && to != 0.0 { 12 } else { 200 };
        let all: Vec<f64> = (1..=8).map(|k| gap(most * k / 8)).collect();
        let closer = all.windows(2).all(|pair| pair[1] < pair[0] || pair[1] == 0.0);
        closer && all[7] < 0.2 * all[0]
    })
}

/// The area under a term, or nothing where that is not certain.
pub(super) fn area(node: &Node, name: &str, ends: &[Node; 2], of: Of) -> Option<f64> {
    let (low, high) = (ends[0].value(of)?, ends[1].value(of)?);
    if low.is_nan() || high.is_nan() {
        return None;
    }
    if low.is_infinite() || high.is_infinite() {
        return endless(node, name, [low, high], of);
    }
    let with = |parts: i32| -> Option<f64> {
        let step = (high - low) / f64::from(parts);
        let mut sum = 0.0;
        for i in 0..=parts {
            let x = low + step * f64::from(i);
            let own = |letter: &str| if letter == name { Some(x) } else { of(letter) };
            let value = node.value(&own).filter(|value| value.is_finite())?;
            sum += value * if i == 0 || i == parts { 1.0 } else if i % 2 == 1 { 4.0 } else { 2.0 };
        }
        Some(sum * step / 3.0)
    };
    let mut last = with(64)?;
    for parts in [128, 256, 512, 1_024, 2_048] {
        let next = with(parts)?;
        if (next - last).abs() <= 1e-9 * next.abs().max(1.0) {
            return Some(next);
        }
        last = next;
    }
    None
}

/// The area up to an open end, or nothing where that is not certain. It is cut into pieces that get
/// longer and longer on the way out, or shorter and shorter close to an end without a value.
pub(super) fn open_area(node: &Node, name: &str, ends: &[Node; 2], of: Of) -> Option<f64> {
    let (low, high) = (ends[0].value(of)?, ends[1].value(of)?);
    let middle = match (low.is_finite(), high.is_finite()) {
        (true, true) => (low + high) / 2.0,
        (true, false) => low + 1.0,
        (false, true) => high - 1.0,
        _ => 0.0,
    };
    let to = |end: f64| -> Option<f64> {
        let at = |k: i32| match end.is_finite() {
            true => end + (middle - end) * 0.5f64.powi(k),
            false => middle + end.signum() * (2f64.powi(k) - 1.0),
        };
        let number = |x: f64| Node::new(Fixed("e", x));
        let mut all = Vec::new();
        let mut sum = 0.0;
        for k in 0..30 {
            let Some(next) = area(node, name, &[number(at(k)), number(at(k + 1))], of) else {
                break;
            };
            sum += next;
            all.push(sum);
        }
        end_of(&all)
    };
    let whole = to(high)? - to(low)?;
    (!whole.is_nan()).then_some(whole)
}

/// The area under a term that goes on for ever. The steps get longer and longer on the way out, and
/// going further must not change the size, or it has none.
fn endless(node: &Node, name: &str, [low, high]: [f64; 2], of: Of) -> Option<f64> {
    if low > high {
        return endless(node, name, [high, low], of).map(|size| -size);
    }
    let with = |reach: f64, parts: i32| -> Option<f64> {
        let step = reach / f64::from(parts);
        let mut sum = 0.0;
        for i in -parts..=parts {
            let t = step * f64::from(i);
            let (far, rate) = {
                let bend = std::f64::consts::FRAC_PI_2;
                (bend * t.sinh(), bend * t.cosh())
            };
            let (x, wide) = match (low.is_infinite(), high.is_infinite()) {
                (true, true) => (far.sinh(), rate * far.cosh()),
                (false, _) => (low + far.exp(), rate * far.exp()),
                _ => (high - far.exp(), rate * far.exp()),
            };
            let own = |letter: &str| if letter == name { Some(x) } else { of(letter) };
            let value = node.value(&own).filter(|value| value.is_finite())?;
            sum += value * wide;
        }
        Some(sum * step)
    };
    let sizes = [with(3.4, 200)?, with(3.4, 400)?, with(3.8, 400)?];
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-8 * b.abs().max(1.0);
    (near(sizes[0], sizes[1]) && near(sizes[1], sizes[2])).then_some(sizes[2])
}

/// A sum over whole numbers. One without an end has a value if its terms shrink fast enough.
pub(super) fn total(node: &Node, name: &str, ends: &[Node; 2], of: Of) -> Option<f64> {
    let low = ends[0].value(of).filter(|low| low.fract() == 0.0 && low.abs() < 1e6)? as i64;
    let term = |n: i64| {
        let own = |letter: &str| if letter == name { Some(n as f64) } else { of(letter) };
        node.value(&own).filter(|value| value.abs() < 1e12)
    };
    let high = ends[1].value(of)?;
    if high.is_finite() {
        let high = Some(high).filter(|high| high.fract() == 0.0)? as i64;
        if high - low > 100_000 {
            return None;
        }
        return (low..=high).map(term).sum();
    }
    if high < 0.0 {
        return None;
    }
    let mut all: Vec<f64> = Vec::new();
    let (mut sum, mut small) = (0.0f64, 0);
    for n in low..low + LONGEST {
        let next = term(n)?;
        sum += next;
        all.push(next);
        small = if next.abs() <= 1e-16 * (1.0 + sum.abs()) { small + 1 } else { 0 };
        if small == 8 {
            return Some(sum);
        }
    }
    // It goes on, so what is still missing is told by how the last terms shrink.
    let last = *all.last()?;
    let half = all[all.len() / 2 - 1].abs();
    let signs = |turned: bool| {
        let mut pairs = all[all.len() - 8..].windows(2);
        pairs.all(|pair| (pair[0] * pair[1] < 0.0) == turned && pair[0] * pair[1] != 0.0)
    };
    if last.abs() >= half {
        return None;
    }
    if signs(true) {
        return Some(sum - last / 2.0);
    }
    let speed = (half / last.abs()).log2();
    (signs(false) && speed > 1.05)
        .then(|| sum + last * (low + LONGEST - 1) as f64 / (speed - 1.0) - last / 2.0)
}

/// Whether a sum gets larger than any number, by what it is after ever more terms.
pub(super) fn grows(node: &Node, of: Of) -> bool {
    let Sum(inside, name, ends) = &node.kind else {
        return false;
    };
    let Some(low) = ends[0].value(of) else {
        return false;
    };
    let (mut sum, mut all) = (0.0, Vec::new());
    for n in 0..20_000u32 {
        let own = |letter: &str| if letter == name { Some(low + f64::from(n)) } else { of(letter) };
        let Some(term) = inside.value(&own) else {
            return false;
        };
        sum += term;
        if (n + 1).is_power_of_two() {
            all.push(sum);
        }
    }
    end_of(&all).is_some_and(f64::is_infinite)
}

/// Whether the terms of a sum without an end get as small as they have to.
pub(super) fn shrinks(node: &Node, of: Of) -> Option<bool> {
    let Sum(inside, name, ends) = &node.kind else {
        return None;
    };
    if ends[1].value(of)?.is_finite() {
        return None;
    }
    let low = ends[0].value(of)?;
    let term = |n: f64| {
        let own = |letter: &str| if letter == name { Some(low + n) } else { of(letter) };
        inside.value(&own).map(f64::abs)
    };
    let all = [term(20.0)?, term(40.0)?, term(80.0)?, term(160.0)?];
    let least = all.iter().fold(f64::MAX, |least, one| least.min(*one));
    Some(!(least > 0.0 && all.windows(2).all(|pair| pair[1] >= pair[0] * 0.999)))
}

fn times(a: &Powers, b: &Powers) -> Powers {
    let many = a.len().min(b.len());
    (0..many).map(|k| (0..=k).map(|j| a[j] * b[k - j]).sum()).collect()
}

/// Zeros at the start of both cancel, which is what a limit is about.
fn over(a: &Powers, b: &Powers) -> Option<Powers> {
    let size = b.iter().fold(0.0f64, |size, c| size.max(c.abs()));
    let zeros = b.iter().position(|c| c.abs() > 1e-11 * size)?;
    let above = a.iter().fold(0.0f64, |size, c| size.max(c.abs())).max(1.0);
    if a.iter().take(zeros).any(|c| c.abs() > 1e-9 * above) {
        return None;
    }
    let (a, b) = (a.get(zeros..)?, &b[zeros..]);
    let mut all = Powers::new();
    for k in 0..a.len().min(b.len()) {
        let known: f64 = (0..k).map(|j| all[j] * b[k - j]).sum();
        all.push((a[k] - known) / b[0]);
    }
    Some(all)
}

fn exp(a: &Powers) -> Powers {
    let mut all = Powers::new();
    for k in 0..a.len() {
        let sum: f64 = (1..=k).map(|j| j as f64 * a[j] * all[k - j]).sum();
        all.push(if k == 0 { a[0].exp() } else { sum / k as f64 });
    }
    all
}

fn ln(a: &Powers) -> Option<Powers> {
    if *a.first()? <= 0.0 {
        return None;
    }
    let mut all = vec![a[0].ln()];
    for k in 1..a.len() {
        let sum: f64 = (1..k).map(|j| j as f64 * all[j] * a[k - j]).sum();
        all.push((a[k] - sum / k as f64) / a[0]);
    }
    Some(all)
}

/// Any power, `first` being that of the first number alone.
fn raised(a: &Powers, by: f64, first: f64) -> Option<Powers> {
    if *a.first()? == 0.0 || !first.is_finite() {
        return None;
    }
    let mut all = vec![first];
    for k in 1..a.len() {
        let sum: f64 = (1..=k)
            .map(|j| (by * j as f64 - (k - j) as f64) * a[j] * all[k - j])
            .sum();
        all.push(sum / (k as f64 * a[0]));
    }
    Some(all)
}

fn sin_cos(a: &Powers) -> (Powers, Powers) {
    let (mut sin, mut cos) = (Powers::new(), Powers::new());
    for k in 0..a.len() {
        if k == 0 {
            sin.push(a[0].sin());
            cos.push(a[0].cos());
            continue;
        }
        let sum = |other: &Powers| -> f64 {
            let all = (1..=k).map(|j| j as f64 * a[j] * other[k - j]);
            all.sum::<f64>() / k as f64
        };
        let (s, c) = (sum(&cos), -sum(&sin));
        sin.push(s);
        cos.push(c);
    }
    (sin, cos)
}

/// What has the slope `slope` times that of `a`, beginning with `first`.
fn grown(a: &Powers, slope: &Powers, first: f64) -> Powers {
    let mut own: Powers = (1..a.len()).map(|k| k as f64 * a[k]).collect();
    own = times(&own, slope);
    let rest = own.iter().enumerate().map(|(k, c)| c / (k + 1) as f64);
    [first].into_iter().chain(rest).collect()
}

fn powers(node: &Node, name: &str, x: f64, many: usize, of: Of) -> Option<Powers> {
    let own = |letter: &str| if letter == name { Some(x) } else { of(letter) };
    let still = |value: f64| {
        let mut all = vec![0.0; many];
        all[0] = value;
        all
    };
    if !node.has(name) {
        return node.value(&own).filter(|value| value.is_finite()).map(still);
    }
    let go = |node: &Node| powers(node, name, x, many, of);
    let scaled = |all: Powers, by: f64| all.into_iter().map(|c| c * by).collect::<Powers>();
    Some(match &node.kind {
        Var(_) => {
            let mut all = still(x);
            if let Some(one) = all.get_mut(1) {
                *one = 1.0;
            }
            all
        }
        Add(terms) => {
            let mut sum = still(0.0);
            for term in terms {
                let term = go(term)?;
                sum.truncate(term.len());
                sum.iter_mut().zip(term).for_each(|(own, more)| *own += more);
            }
            sum
        }
        Neg(a) => scaled(go(a)?, -1.0),
        Mul(all) => all.iter().try_fold(still(1.0), |all, one| Some(times(&all, &go(one)?)))?,
        Div(a, b) | Ratio(a, b) => over(&go(a)?, &go(b)?)?,
        Pow(a, b) if !b.has(name) => {
            let (base, by) = (go(a)?, b.value(&own)?);
            if by.fract() == 0.0 && by.abs() <= 60.0 {
                let up = (0..by.abs() as u32).fold(still(1.0), |all, _| times(&all, &base));
                if by < 0.0 { over(&still(1.0), &up)? } else { up }
            } else {
                let first = base.first()?.powf(by);
                raised(&base, by, first)?
            }
        }
        Pow(a, b) => exp(&times(&go(b)?, &ln(&go(a)?)?)),
        Root(a, index) => {
            let base = go(a)?;
            let own = Node::new(Root(Box::new(Node::var(name)), *index));
            let first = own.value(&|_| base.first().copied())?;
            raised(&base, 1.0 / f64::from(*index), first)?
        }
        Log(a, b) => over(&ln(&go(b)?)?, &ln(&go(a)?)?)?,
        Call(function, inside) => {
            let a = go(inside)?;
            let first = Node::new(Call(function, Box::new(Node::var(name))));
            let first = first.value(&|_| a.first().copied()).filter(|value| value.is_finite());
            let with = |c: f64| {
                let mut all = scaled(times(&a, &a), c);
                all[0] += 1.0;
                all
            };
            let one = still(1.0);
            match *function {
                "sin" => sin_cos(&a).0,
                "cos" => sin_cos(&a).1,
                "tan" | "cot" | "sec" | "csc" => {
                    let (sin, cos) = sin_cos(&a);
                    match *function {
                        "tan" => over(&sin, &cos)?,
                        "cot" => over(&cos, &sin)?,
                        "sec" => over(&one, &cos)?,
                        _ => over(&one, &sin)?,
                    }
                }
                "ln" => ln(&a)?,
                "log" => scaled(ln(&a)?, 1.0 / std::f64::consts::LN_10),
                "sinh" | "cosh" | "tanh" => {
                    let (up, down) = (exp(&a), exp(&scaled(a.clone(), -1.0)));
                    let both = |sign: f64| -> Powers {
                        up.iter().zip(&down).map(|(a, b)| (a + sign * b) / 2.0).collect()
                    };
                    match *function {
                        "sinh" => both(-1.0),
                        "cosh" => both(1.0),
                        _ => over(&both(-1.0), &both(1.0))?,
                    }
                }
                "arctan" => grown(&a, &over(&one, &with(1.0))?, first?),
                "arccot" => grown(&a, &over(&still(-1.0), &with(1.0))?, first?),
                "arcsin" | "arccos" => {
                    let under = with(-1.0);
                    let slope = raised(&under, -0.5, under.first()?.powf(-0.5))?;
                    let sign = if *function == "arcsin" { 1.0 } else { -1.0 };
                    grown(&a, &scaled(slope, sign), first?)
                }
                "abs" => {
                    let start = a.iter().position(|c| *c != 0.0)?;
                    if start > 0 {
                        return None;
                    }
                    let sign = a[0].signum();
                    scaled(a, sign)
                }
                _ => return None,
            }
        }
        Slope(inside, letter, _) if letter == name => {
            let all = powers(inside, name, x, many + 1, of)?;
            (1..all.len()).map(|k| k as f64 * all[k]).collect()
        }
        // The slope of an area by its end is what stands there.
        Area(inside, letter, Some(ends)) if letter == name || !inside.has(name) => {
            let first = node.value(&own)?;
            let edge = |end: &Node| -> Option<Powers> {
                let place = go(end)?;
                let at = *place.first()?;
                let here = powers(inside, letter, at, place.len(), of)?;
                // What stands there, with the way the end moves put in.
                let mut moved = place.clone();
                moved[0] = 0.0;
                let mut all = vec![0.0; place.len()];
                for c in here.iter().rev() {
                    all = times(&all, &moved);
                    all[0] += c;
                }
                Some(grown(&place, &all, 0.0))
            };
            let (low, high) = (edge(&ends[0])?, edge(&ends[1])?);
            let mut all: Powers = high.iter().zip(&low).map(|(high, low)| high - low).collect();
            *all.first_mut()? = first;
            all
        }
        _ => return None,
    })
}

/// A value with at most four decimals.
pub(super) fn rounded(value: f64) -> Option<Q> {
    (value.abs() < 1e10).then(|| Q::new((value * 10_000.0).round() as i128, 10_000))?
}
