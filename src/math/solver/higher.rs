//! Equations of the third degree and up: by taking a root, by pulling out one factor after the
//! other, or with a letter for a power. Also finds the factors of what is below a bar.

use super::branch::{each, fresh, substitute};
use super::equation::{LARGE, SQUARE, Unknown, answers, both, either, free, is};
use super::node::Kind::*;
use super::node::{Node, Q, Sign, gcd, lcm};
use super::simplify::{Stuck, simple};
use super::term::{Term, powers, sum};
use super::{End, Story, UNKNOWN};
use crate::interface::i18n::label;

/// Sums of powers of a letter that are multiplied, the number alone first, and how often each.
type Parts = Vec<(Vec<Q>, i64)>;

/// The largest number in a sum whose factors are looked for.
const MOST: i128 = 1_000_000;

/// The same as a number times a sum of whole numbers that share nothing, with the first above zero.
fn whole(all: &[Q]) -> Option<(Q, Vec<Q>)> {
    let low = all.iter().fold(1, |by, q| lcm(by, q.low));
    if low > MOST {
        return None;
    }
    let tops: Vec<i128> = all.iter().map(|q| q.top * (low / q.low)).collect();
    let by = tops.iter().fold(0, |by, top| gcd(by, *top));
    if by == 0 {
        return None;
    }
    let by = if *tops.last()? < 0 { -by } else { by };
    let next: Vec<Q> = tops.iter().map(|top| Q::whole(top / by)).collect();
    let fits = next.iter().all(|q| q.top.abs() <= MOST);
    fits.then_some((Q::new(by, low)?, next))
}

/// A sum of powers without the factor that is zero at `root`, if it has that factor.
pub(super) fn without(all: &[Q], root: Q) -> Option<Vec<Q>> {
    let mut rest = vec![Q::ZERO; all.len() - 1];
    let mut value = Q::ZERO;
    for (i, q) in all.iter().enumerate().rev() {
        value = value.times(root)?.plus(*q)?;
        if i > 0 {
            rest[i - 1] = value;
        }
    }
    (value == Q::ZERO).then_some(rest)
}

/// Splits off a factor that has the letter only once. The numbers in it divide the last and the
/// first of the sum, so there are only so many to try.
fn split(all: &[Q]) -> Option<([Q; 2], Vec<Q>)> {
    if all[0] == Q::ZERO {
        return Some(([Q::ZERO, Q::ONE], all[1..].to_vec()));
    }
    let divisors = |q: Q| -> Vec<i128> {
        let n = q.top.abs();
        (1..=n).filter(|k| n % k == 0).collect()
    };
    let tops = divisors(all[0]);
    for low in divisors(*all.last()?) {
        for size in tops.iter().filter(|top| gcd(**top, low) == 1) {
            for top in [*size, -size] {
                if let Some(rest) = without(all, Q::new(top, low)?) {
                    return Some(([Q::whole(-top), Q::whole(low)], whole(&rest)?.1));
                }
            }
        }
    }
    None
}

fn more(parts: &mut Parts, all: Vec<Q>, times: i64) {
    match parts.iter_mut().find(|(own, _)| *own == all) {
        Some((_, own)) => *own += times,
        None => parts.push((all, times)),
    }
}

/// Splits one of the factors in two, and gives the one that has the letter only once.
fn pull(parts: &mut Parts) -> Option<[Q; 2]> {
    let mut longer = (0..parts.len()).filter(|&i| parts[i].0.len() > 2);
    let (i, (one, rest)) = longer.find_map(|i| Some((i, split(&parts[i].0)?)))?;
    let (_, times) = parts.remove(i);
    more(parts, one.to_vec(), times);
    more(parts, rest, times);
    Some(one)
}

/// A sum as a number times factors that are as short as they get.
pub(super) fn factored(node: &Node, name: &str) -> Option<(Q, Vec<(Node, i64)>)> {
    let (count, all) = whole(&powers(node, name)?)?;
    let mut parts = vec![(all, 1)];
    while pull(&mut parts).is_some() {}
    parts.retain(|(all, _)| all.len() > 1);
    let nodes = parts
        .iter()
        .map(|(all, times)| (sum(all, name, false), *times));
    Some((count, nodes.collect()))
}

/// The factors of a side that is a product already, if the other side is zero.
fn product(line: &Node, name: &str) -> Option<Parts> {
    let (_, left, right) = line.sides()?;
    let near = match (left.is_zero(), right.is_zero()) {
        (false, true) => left,
        (true, false) => right,
        _ => return None,
    };
    if !matches!(near.kind, Mul(_) | Pow(..)) {
        return None;
    }
    let mut parts = Parts::new();
    for (base, times) in Term::of(near)?.bases {
        if base.has(name) {
            more(&mut parts, whole(&powers(&base, name)?)?.1, times);
        }
    }
    Some(parts)
}

pub(super) fn higher(story: &mut Story, name: &str, all: &[Q]) -> Result<End, Stuck> {
    let style = story.style;
    if all[1..all.len() - 1].iter().all(|q| *q == Q::ZERO) {
        return pure(story, name, all.len() - 1);
    }
    let line = |parts: &Parts| {
        let factors = parts.iter().map(|(all, times)| match times {
            1 => sum(all, name, false),
            _ => Node::power(sum(all, name, false), Node::whole((*times).into())),
        });
        Node::rel(Sign::Equal, Node::product(factors.collect()), Node::whole(0))
    };
    let mut parts = match product(&story.now, name) {
        Some(parts) => parts,
        None => {
            let parts = vec![(whole(all).ok_or(label(LARGE))?.1, 1)];
            story.add(
                line(&parts),
                Vec::new(),
                tr!("solve.equation.tidy_up_so_one_side_is_0"),
                tr!("solve.higher.with_0_on_one_side"),
            );
            parts
        }
    };
    while let Some(one) = pull(&mut parts) {
        let root = one[0].minus().over(one[1]).ok_or(label(LARGE))?;
        let factor = story.tex(&sum(&one, name, false));
        let why = tr!(
            "solve.higher.small_numbers_show",
            name = name,
            value = story.tex(&Node::number(root, false)),
            factor = factor
        );
        let what = tr!("solve.higher.pull_out_factor", factor = factor);
        story.add(line(&parts), Vec::new(), what, why);
    }
    let lines = parts
        .iter()
        .map(|(all, _)| Node::rel(Sign::Equal, sum(all, name, false), Node::whole(0)));
    let lines = either(lines.collect(), style);
    let zero = (
        tr!("solve.equation.set_each_factor_to_zero"),
        tr!("solve.higher.a_product_is_0"),
    );
    if parts.iter().any(|(all, _)| all.len() > 3) {
        let [(all, _)] = &parts[..] else {
            story.add(lines, Vec::new(), zero.0, zero.1);
            return each(story, name);
        };
        // Only every second power, or every third: that is an equation in this power.
        let there = (0..all.len()).filter(|&i| all[i] != Q::ZERO);
        let step = there.fold(0, |by, i| gcd(by, i as i128)) as usize;
        if step < 2 {
            return Err(label(UNKNOWN).into());
        }
        let unit = Node::power(Node::var(name), Node::whole(step as i128));
        let own = fresh(&story.now);
        let short: Vec<Q> = all.iter().copied().step_by(step).collect();
        let next = Node::rel(Sign::Equal, sum(&short, &own, false), Node::whole(0));
        return substitute(story, name, &unit, &own, next);
    }
    let mut values = Vec::new();
    let mut note = None;
    for (all, _) in &parts {
        match all[..] {
            [c, b] => {
                let root = c.minus().over(b).ok_or(label(LARGE))?;
                values.push(Node::number(root, false));
            }
            [c, b, a] => {
                let d = b.top * b.top - 4 * a.top * c.top;
                if d < 0 {
                    let factor = story.tex(&sum(all, name, false));
                    note = Some(tr!("solve.higher.factor_is_never_0", factor = factor));
                    continue;
                }
                for minus in [false, true] {
                    let root = Node::new(Root(Box::new(Node::whole(d)), 2));
                    let root = if minus { root.minus() } else { root };
                    let top = Node::sum(vec![Node::number(b.minus(), false), root]);
                    let value = Node::over(top, Node::whole(2 * a.top));
                    values.push(simple(&value, style)?);
                }
            }
            _ => return Err(label(UNKNOWN).into()),
        }
    }
    story.add(lines, Vec::new(), zero.0, zero.1);
    if values.is_empty() {
        return Ok(End::Never(label(SQUARE).into()));
    }
    story.add(
        answers(name, values, style),
        Vec::new(),
        tr!("solve.higher.solve_the_small_equations"),
        tr!("solve.higher.each_can_be_solved_alone"),
    );
    Ok(End::Done(note))
}

/// Undoes a power that is all there is of the letter: `x³ = 8`.
fn pure(story: &mut Story, name: &str, times: usize) -> Result<End, Stuck> {
    let style = story.style;
    let unknown = Unknown {
        node: Node::power(Node::var(name), Node::whole(times as i128)),
        name: name.into(),
        times: times as i64,
    };
    match free(story, &unknown)? {
        End::Done(_) => {}
        other => return Ok(other),
    }
    let (_, _, far) = story.now.sides().ok_or(label(UNKNOWN))?;
    let value = far.plain().ok_or(label(UNKNOWN))?;
    let root = Node::new(Root(Box::new(far.clone()), times as u32));
    let what = tr!("solve.equation.take_the_root");
    if times % 2 == 1 || value == Q::ZERO {
        let why = tr!("solve.equation.the_root_asks_which_number_multiplied_by");
        story.add(is(name, root), Vec::new(), what, why);
        story.simplify()?;
        return Ok(End::Done(None));
    }
    if value.top < 0 {
        return Ok(End::Never(label(SQUARE).into()));
    }
    let why = tr!("solve.equation.the_pm_means_once_with_plus_once");
    let sides = Node::new(PlusMinus(None, Box::new(root)));
    story.add(is(&both(name, style), sides), Vec::new(), what, why);
    story.simplify()?;
    let clean = story.now.sides().and_then(|(_, _, right)| match &right.kind {
        PlusMinus(None, size) => size.plain(),
        _ => None,
    });
    if let Some(size) = clean {
        let decimal = story.now.decimal();
        let values = [size, size.minus()].map(|q| Node::number(q, decimal));
        story.add(
            answers(name, values, style),
            Vec::new(),
            tr!("solve.equation.split_pm_into_two_answers"),
            why,
        );
    }
    Ok(End::Done(None))
}
