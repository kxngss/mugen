//! The values of terms with imaginary numbers, as a real and an imaginary part, and whether answers
//! with them are right.

use super::check::found;
use super::node::{Kind::*, Node};

pub(super) type Pair = (f64, f64);

fn times(a: Pair, b: Pair) -> Pair {
    (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
}

fn over(a: Pair, b: Pair) -> Pair {
    let size = b.0 * b.0 + b.1 * b.1;
    let (x, y) = times(a, (b.0, -b.1));
    (x / size, y / size)
}

fn exp(a: Pair) -> Pair {
    (a.0.exp() * a.1.cos(), a.0.exp() * a.1.sin())
}

/// The value with `i` being the root of -1. Nothing if a part has none, or more than one.
pub(super) fn value(node: &Node, of: &dyn Fn(&str) -> Option<Pair>) -> Option<Pair> {
    let go = |node: &Node| value(node, of);
    let value = match &node.kind {
        Var(name) if name == "i" => (0.0, 1.0),
        Var(name) => of(name)?,
        Add(all) => all.iter().map(go).try_fold((0.0, 0.0), |sum, one| {
            let one = one?;
            Some((sum.0 + one.0, sum.1 + one.1))
        })?,
        Mul(all) => all.iter().map(go).try_fold((1.0, 0.0), |all, one| Some(times(all, one?)))?,
        Neg(a) => times(go(a)?, (-1.0, 0.0)),
        Div(a, b) | Ratio(a, b) => over(go(a)?, go(b)?),
        Pow(a, b) => {
            let (base, up) = (go(a)?, go(b)?);
            if matches!(a.kind, Fixed("e", _)) {
                exp(up)
            } else if up.1 == 0.0 && up.0.fract() == 0.0 && up.0.abs() <= 200.0 {
                let all = (0..up.0.abs() as u32).fold((1.0, 0.0), |all, _| times(all, base));
                if up.0 < 0.0 { over((1.0, 0.0), all) } else { all }
            } else if base.1 == 0.0 && base.0 > 0.0 && up.1 == 0.0 {
                (base.0.powf(up.0), 0.0)
            } else {
                return None;
            }
        }
        Root(a, index) => match go(a)? {
            // Only the square root of a number below zero is written like this.
            (x, 0.0) if x < 0.0 && *index == 2 => (0.0, (-x).sqrt()),
            (x, 0.0) if x >= 0.0 => (x.powf(1.0 / f64::from(*index)), 0.0),
            _ => return None,
        },
        Call("conj", a) => {
            let (x, y) = go(a)?;
            (x, -y)
        }
        Call("abs", a) => {
            let (x, y) = go(a)?;
            (x.hypot(y), 0.0)
        }
        Call(name, a) => match go(a)? {
            (x, 0.0) => {
                let own = Node::new(Call(name, Box::new(Node::var("x"))));
                (own.value(&|_| Some(x))?, 0.0)
            }
            _ => return None,
        },
        Num(_) | Fixed(..) => (node.value(&|_| None)?, 0.0),
        _ => return None,
    };
    (value.0.is_finite() && value.1.is_finite()).then_some(value)
}

fn close(a: Pair, b: Pair) -> bool {
    let size = a.0.hypot(a.1).max(b.0.hypot(b.1)).max(1.0);
    (a.0 - b.0).hypot(a.1 - b.1) <= 1e-7 * size
}

pub(super) fn same(a: &Node, b: &Node) -> Option<bool> {
    let of = |_: &str| None;
    Some(close(value(a, &of)?, value(b, &of)?))
}

/// Whether these are all the numbers that fit an equation of sums of powers, each one put into it.
pub(super) fn are_roots(problem: &Node, name: &str, answer: &Node, degree: usize) -> Option<bool> {
    let (_, left, right) = problem.sides()?;
    let gap = |x: Pair| {
        let of = |own: &str| (own == name).then_some(x);
        let (a, b) = (value(left, &of)?, value(right, &of)?);
        Some((a.0 - b.0, a.1 - b.1))
    };
    let mut roots = Vec::new();
    for root in found(answer)? {
        roots.push(value(&root, &|_| None)?);
    }
    // A root of a sum of powers is there as often as a circle around it makes the value go round.
    let around = |center: Pair, size: f64| {
        const PARTS: u32 = 720;
        let mut turned = 0.0;
        let mut last: Option<Pair> = None;
        for i in 0..=PARTS {
            let angle = std::f64::consts::TAU * f64::from(i) / f64::from(PARTS);
            let next = gap((center.0 + size * angle.cos(), center.1 + size * angle.sin()))?;
            if let Some(last) = last {
                let step = over(next, last);
                turned += step.1.atan2(step.0);
            }
            last = Some(next);
        }
        Some((turned / std::f64::consts::TAU).round() as i64)
    };
    let far = roots.iter().map(|root| root.0.hypot(root.1)).fold(0.0, f64::max);
    let mut apart = 1.0f64;
    for (i, a) in roots.iter().enumerate() {
        for b in &roots[..i] {
            apart = apart.min((a.0 - b.0).hypot(a.1 - b.1));
        }
    }
    if apart < 1e-6 {
        return Some(false);
    }
    let mut many = 0;
    for root in &roots {
        let (x, y) = gap(*root)?;
        let size = gap((root.0 + 1.0, root.1 + 1.0))?;
        if x.hypot(y) > 1e-7 * size.0.hypot(size.1).max(1.0) {
            return Some(false);
        }
        many += around(*root, apart / 3.0)?;
    }
    Some(many == degree as i64 && around((0.0, 0.0), 100.0 * (far + 1.0))? == many)
}
