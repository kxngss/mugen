//! Factorials, and how many ways there are to choose some out of many.

use super::equation::LARGE;
use super::node::{Kind::*, Node, Q};
use super::simplify::{Move, Stuck, simple};
use super::{Style, group};
use crate::interface::i18n::label;

type Found = Result<Option<Vec<Move>>, Stuck>;

/// The largest number whose factorial is written out.
const MOST: i128 = 17;
/// The most factors that are left when one factorial goes into another.
const LONGEST: i128 = 20;

fn call(inside: Node) -> Node {
    Node::new(Call("fact", Box::new(inside)))
}

/// The value of a factorial, which only whole numbers from zero on have.
pub(super) fn factorial(of: f64) -> f64 {
    if of < 0.0 || of.fract() != 0.0 || of > 170.0 {
        return f64::NAN;
    }
    (1..=of as u32).map(f64::from).product()
}

/// How many ways there are to choose `few` out of `many`.
pub(super) fn chosen(many: f64, few: f64) -> f64 {
    if [many, few].iter().any(|n| *n < 0.0 || n.fract() != 0.0 || *n > 1000.0) {
        return f64::NAN;
    }
    (0..few as u32).map(f64::from).map(|i| (many - i) / (few - i)).product()
}

/// `whole` less `by`, tidied up.
fn less(whole: &Node, by: Node, style: Style) -> Result<Node, Stuck> {
    simple(&Node::sum([whole.terms(), vec![by.minus()]].concat()), style)
}

/// Writes out a factorial of a number, and a binomial coefficient with factorials.
pub(super) fn count(node: &Node, style: Style) -> Found {
    let whole = |node: &Node| match node.plain() {
        Some(q) if q.top < 0 || !q.is_whole() => Err(tr!("solve.count.only_whole_numbers").into()),
        q => Ok::<_, Stuck>(q.map(|q| q.top)),
    };
    match &node.kind {
        Call("fact", inside) => {
            let Some(n) = whole(inside)? else {
                return Ok(None);
            };
            if n > MOST {
                return Err(label(LARGE).into());
            }
            let to = Node::product((1..=n).rev().map(Node::whole).collect());
            Ok(Some(vec![Move::whole(
                node,
                to,
                tr!("solve.count.write_the_factorial_out"),
                tr!("solve.count.every_whole_number_down_to_1"),
            )]))
        }
        Choose(many, few) => {
            let numbers = whole(many)?.zip(whole(few)?);
            if numbers.is_some_and(|(many, few)| few > many) {
                return Ok(Some(vec![Move::whole(
                    node,
                    Node::whole(0),
                    tr!("solve.mixed.work_out_the_value"),
                    tr!("solve.count.no_more_than_there_are"),
                )]));
            }
            let rest = less(many, (**few).clone(), style)?;
            let low = Node::product(vec![call((**few).clone()), call(rest)]);
            Ok(Some(vec![Move::whole(
                node,
                Node::over(call((**many).clone()), low),
                tr!("solve.count.write_it_with_factorials"),
                tr!("solve.count.ways_to_choose"),
            )]))
        }
        _ => Ok(None),
    }
}

/// Cancels a factorial below a bar with one above, before either is worked out.
pub(super) fn cancel(node: &Node, style: Style) -> Found {
    let Div(top, low) = &node.kind else {
        return Ok(None);
    };
    let factors = |node: &Node| match &node.kind {
        Mul(all) => all.clone(),
        _ => vec![node.clone()],
    };
    let mut sides = [factors(top), factors(low)];
    let inside = |node: &Node| match &node.kind {
        Call("fact", inside) => Some((**inside).clone()),
        _ => None,
    };
    // Which one above goes with which one below, and how much larger the first is.
    let mut best: Option<(i128, usize, usize)> = None;
    for (i, above) in sides[0].iter().enumerate() {
        for (j, below) in sides[1].iter().enumerate() {
            let (Some(above), Some(below)) = (inside(above), inside(below)) else {
                continue;
            };
            let wrong = |node: &Node| node.plain().is_some_and(|q| q.top < 0 || !q.is_whole());
            let Some(q) = less(&above, below.clone(), style)?.plain().filter(|q| q.is_whole())
            else {
                continue;
            };
            let near = best.is_none_or(|(gap, ..)| q.top.abs() < gap.abs());
            if near && q.top.abs() <= LONGEST && !wrong(&above) && !wrong(&below) {
                best = Some((q.top, i, j));
            }
        }
    }
    let Some((gap, i, j)) = best else {
        return Ok(None);
    };
    // The longer one ends with the shorter one, so only what comes before that is left.
    let (longer, at) = if gap < 0 { (1, j) } else { (0, i) };
    let whole = inside(&sides[longer][at]).ok_or_else(|| label(LARGE))?;
    let rest = (0..gap.abs()).map(|less_by| less(&whole, Node::whole(less_by), style));
    let rest = rest.collect::<Result<Vec<_>, _>>()?;
    let mut groups = vec![
        group([sides[0][i].id], []),
        group([sides[1][j].id], []),
    ];
    groups[longer].after = rest.iter().map(|one| one.id).collect();
    sides[0].remove(i);
    sides[1].remove(j);
    let place = at.min(sides[longer].len());
    sides[longer].splice(place..place, rest);
    let [top, low] = sides.map(Node::product);
    let to = if low.plain() == Some(Q::ONE) { top } else { Node::over(top, low) };
    Ok(Some(vec![Move::new(
        to,
        groups,
        tr!("solve.count.cancel_the_factorials"),
        tr!("solve.count.the_longer_holds_the_shorter"),
    )]))
}
