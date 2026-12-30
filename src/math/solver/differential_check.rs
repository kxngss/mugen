//! Whether the answer to a differential equation is right: it is put back into the equation.

use super::check::{find, found, places};
use super::differential::{mark, order, parts};
use super::node::{Kind::*, Node};

/// The value of a term and of its first two derivatives.
fn values(answer: &Node, letter: &str, of: &dyn Fn(&str) -> Option<f64>) -> Option<[f64; 3]> {
    let slope = |node: &Node| Node::new(Slope(Box::new(node.clone()), letter.into(), false));
    let once = slope(answer);
    let all = [answer.value(of)?, once.value(of)?, slope(&once).value(of)?];
    all.iter().all(|x| x.is_finite()).then_some(all)
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-5 * a.abs().max(b.abs()).max(1.0)
}

pub(super) fn fits(problem: &Node, [name, letter]: [&str; 2], now: &Node) -> Option<bool> {
    let (equation, given) = parts(problem, name)?;
    let (_, left, right) = equation.sides()?;
    let many = order(&equation, name);
    let answers = found(now)?;
    for answer in &answers {
        let letters = answer.letters();
        let constants: Vec<&String> = letters.iter().filter(|own| own.starts_with('C')).collect();
        // As many are free as there are derivatives, unless values are given.
        if constants.len() != if given.is_empty() { many } else { 0 } || answer.has(name) {
            return Some(false);
        }
        let mut names = [letters.clone(), equation.letters(), vec![letter.to_owned()]].concat();
        names.retain(|own| (0..=many).all(|order| *own != mark(name, order)));
        names.sort();
        names.dedup();
        let (mut compared, mut independent) = (0, false);
        for at in places(&names) {
            let of = |own: &str| find(&at, own);
            let Some(own) = values(answer, letter, &of) else { continue };
            let with = |node: &Node| {
                node.value(&|asked: &str| {
                    (0..3).find(|order| asked == mark(name, *order)).map(|order| own[order]).or_else(|| of(asked))
                })
            };
            let (Some(a), Some(b)) = (with(left), with(right)) else { continue };
            if !a.is_finite() || !b.is_finite() {
                continue;
            }
            // What cancels may have been large.
            let size = own.iter().fold(1.0f64, |size, x| size.max(x.abs()));
            if !close(a, b) && (a - b).abs() > 1e-5 * size {
                return Some(false);
            }
            compared += 1;
            // Two constants that always do the same would be only one.
            let change = |constant: &str| {
                let moved = |by: f64| {
                    let of = |own: &str| find(&at, own).map(|x| if own == constant { x + by } else { x });
                    values(answer, letter, &of)
                };
                let (up, down) = (moved(1e-3)?, moved(-1e-3)?);
                Some([(up[0] - down[0]) / 2e-3, (up[1] - down[1]) / 2e-3])
            };
            independent |= match &constants[..] {
                [] => true,
                [one] => change(one).is_some_and(|by| by[0].abs() > 1e-9),
                [one, two, ..] => change(one).zip(change(two)).is_some_and(|(a, b)| {
                    (a[0] * b[1] - a[1] * b[0]).abs() > 1e-9 * (a[0] * b[1]).abs().max(1e-9)
                }),
            };
        }
        if compared == 0 || !independent {
            return Some(false);
        }
        for one in &given {
            let place = one.place.value(&|_| None)?;
            let there = values(answer, letter, &|own| (own == letter).then_some(place))?;
            if !close(*there.get(one.order)?, one.value.value(&|_| None)?) {
                return Some(false);
            }
        }
    }
    Some(!answers.is_empty())
}
