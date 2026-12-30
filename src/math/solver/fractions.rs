//! Fractions of sums of powers, in the shape in which they can be integrated: as a sum of simpler
//! ones, with the slope of what is below on top, or with a square below.

use super::higher::factored;
use super::node::Kind::*;
use super::node::{Node, Q};
use super::simplify::anew;
use super::term::{Term, powers, sum};

/// The numbers that solve as many equations, or nothing if there is more than one way. Each row ends
/// with what its sum has to be.
pub(super) fn solved(mut rows: Vec<Vec<Q>>) -> Option<Vec<Q>> {
    let many = rows.len();
    for i in 0..many {
        let at = (i..many).find(|&at| rows[at][i] != Q::ZERO)?;
        rows.swap(i, at);
        let by = rows[i][i];
        for q in &mut rows[i] {
            *q = q.over(by)?;
        }
        for j in (0..many).filter(|&j| j != i) {
            let by = rows[j][i];
            for k in 0..=many {
                rows[j][k] = rows[j][k].plus(rows[i][k].times(by)?.minus())?;
            }
        }
    }
    rows.into_iter().map(|mut row| row.pop()).collect()
}

/// A fraction with less above than below, as a sum with one of the factors below each bar.
pub(super) fn apart(top: &[Q], low: &[Q], name: &str) -> Option<Node> {
    let (_, factors) = factored(&sum(low, name, false), name)?;
    if factors.len() < 2 && factors.iter().all(|(_, times)| *times == 1) {
        return None;
    }
    let letter = |times: usize| Node::power(Node::var(name), Node::whole(times as i128));
    let below = |factor: &Node, times: i64| Node::power(factor.clone(), Node::whole(times.into()));
    let many = low.len() - 1;
    // Every part that may be there: what is above it, which factor is below, and how often.
    let mut parts = Vec::new();
    let mut columns = Vec::new();
    for (i, (factor, times)) in factors.iter().enumerate() {
        for power in 1..=*times {
            for up in 0..powers(factor, name)?.len() - 1 {
                // What is above when all of them have the whole product below.
                let mut above = vec![letter(up), below(factor, times - power)];
                let others = factors.iter().enumerate().filter(|(j, _)| *j != i);
                above.extend(others.map(|(_, (factor, times))| below(factor, *times)));
                columns.push(powers(&Node::product(above), name)?);
                parts.push((i, power, up));
            }
        }
    }
    // The factors do not have to begin with the same number as what is below.
    let product = factors.iter().map(|(factor, times)| below(factor, *times));
    let count = low.last()?.over(*powers(&Node::product(product.collect()), name)?.last()?)?;
    let at = |all: &[Q], i: usize| all.get(i).copied().unwrap_or(Q::ZERO);
    let rows = (0..many).map(|i| {
        let row = columns.iter().map(|column| Some(at(column, i)));
        row.chain([at(top, i).over(count)]).collect()
    });
    let found = solved(rows.collect::<Option<Vec<Vec<Q>>>>()?)?;
    let mut terms = Vec::new();
    for (i, (factor, times)) in factors.iter().enumerate() {
        for power in 1..=*times {
            let own = parts.iter().zip(&found).filter(|((j, own, _), _)| *j == i && *own == power);
            let all: Vec<Q> = own.map(|(_, q)| *q).collect();
            if all.iter().any(|q| *q != Q::ZERO) {
                terms.push(over(&all, factor, power, name)?);
            }
        }
    }
    (terms.len() > 1).then(|| Node::sum(terms))
}

fn over(top: &[Q], low: &Node, times: i64, name: &str) -> Option<Node> {
    let below = Term { count: Q::ONE, decimal: false, bases: vec![(anew(low), -times)] };
    Some(Term::of(&sum(top, name, false))?.times(&below)?.node())
}

/// `(4x+7)/(x²+2x+5)` as `2(2x+2)/(…) + 3/(…)`: a number of times the slope of what is below, and the
/// rest. The same with a root around it.
pub(super) fn sloped(top: &[Q], low: &(Node, i64), name: &str) -> Option<Node> {
    let (base, times) = low;
    let inside = match &base.kind {
        Root(inside, 2) => inside,
        _ => base,
    };
    let ([c, b], [_, q, a]) = (top, &powers(inside, name)?[..]) else {
        return None;
    };
    let slope = [*q, a.times(Q::whole(2))?];
    let count = b.over(slope[1])?;
    let rest = c.plus(count.times(slope[0])?.minus())?;
    if rest == Q::ZERO || count == Q::ZERO {
        return None;
    }
    let first = Term { count, decimal: false, bases: vec![(sum(&slope, name, false), 1), (anew(base), *times)] };
    let last = Term { count: rest, decimal: false, bases: vec![(anew(base), *times)] };
    Some(Node::sum(vec![first.node(), last.node()]))
}

/// A sum such as `x²+2x+5` as `(x+1)²+4`, and the number in front of it that has no root.
pub(super) fn squared(node: &Node, name: &str) -> Option<(Q, Node)> {
    let [c, b, a] = powers(node, name)?[..] else {
        return None;
    };
    let size = Q { top: a.top.abs(), low: a.low };
    let (front, root) = match size.root(2) {
        Some(root) => (Q::ONE, root),
        None => (size, Q::ONE),
    };
    let (c, b) = (c.over(front)?, b.over(front)?);
    let minus = a.top < 0;
    let half = b.over(root.times(Q::whole(2))?)?;
    let square = half.times(half)?;
    let line = sum(&[if minus { half.minus() } else { half }, root], name, false);
    let whole = Node::power(line, Node::whole(2));
    let left = c.plus(if minus { square } else { square.minus() })?;
    let left_node = Node::number(left, false);
    let node = match (left == Q::ZERO, minus) {
        (true, _) => return None,
        (_, true) => Node::sum(vec![left_node, whole.minus()]),
        _ => Node::sum(vec![whole, left_node]),
    };
    Some((front, node))
}
