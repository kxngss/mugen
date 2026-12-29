//! The values of derivatives, limits, integrals and long sums, as numbers. Derivatives and limits
//! come from how a function begins when it is written as a sum of powers, so they are not rounded
//! more than anything else.

use super::node::Kind::*;
use super::node::{Node, Q};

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

/// What a term comes close to when a letter goes to a number.
// shortcut: limits to infinity and those from one side have no value here. Put 1/h in for the
// letter when they are wanted.
pub(super) fn limit(node: &Node, name: &str, to: &Node, of: Of) -> Option<f64> {
    let to = to.value(of).filter(|to| to.is_finite())?;
    let all = powers(node, name, to, TERMS, of)?;
    all.first().copied().filter(|value| value.is_finite())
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
        Slope(inside, letter) if letter == name => {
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
