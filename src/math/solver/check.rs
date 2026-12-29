//! Puts real numbers into the problem and into the answer. Both have to agree everywhere.

use super::{mixed, near};
use super::node::{Joint, Kind::*, Node, Sign};
use super::two_equations::plane;
use super::{End, Story, Task, alone};

const SAMPLES: [f64; 8] = [0.37, 1.83, 2.71, 5.19, 11.3, -0.61, -2.47, -7.9];

pub fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * a.abs().max(b.abs()).max(1.0)
}

/// Whether a relation is true for these values. Nothing if it has no value there.
pub fn holds(line: &Node, of: &dyn Fn(&str) -> Option<f64>) -> Option<bool> {
    let (sign, left, right) = line.sides()?;
    let (a, b) = (left.value(of)?, right.value(of)?);
    if !a.is_finite() || !b.is_finite() {
        return None;
    }
    let same = close(a, b);
    Some(match sign {
        Sign::Equal => same,
        Sign::Less => a < b && !same,
        Sign::Most => a < b || same,
        Sign::More => a > b && !same,
        Sign::Least => a > b || same,
        Sign::Near => (a - b).abs() <= 1e-4 * a.abs().max(b.abs()).max(1.0),
    })
}

type Values = Vec<(String, f64)>;

fn find(values: &Values, name: &str) -> Option<f64> {
    values.iter().find(|(own, _)| own == name).map(|(_, v)| *v)
}

/// Different numbers for all of these letters, several times.
fn places(names: &[String]) -> Vec<Values> {
    let at = |i: usize, j: usize| SAMPLES[(i + 3 * j) % SAMPLES.len()];
    (0..SAMPLES.len())
        .map(|i| names.iter().enumerate().map(|(j, name)| (name.clone(), at(i, j))).collect())
        .collect()
}

/// With every ± in it read as one of the two.
pub fn picked(node: &Node, minus: bool) -> Node {
    match &node.kind {
        PlusMinus(a, b) => {
            let b = if minus { (**b).clone().minus() } else { (**b).clone() };
            Node::sum(a.iter().map(|a| (**a).clone()).chain([b]).collect())
        }
        _ => node.with(&mut |part| picked(part, minus)),
    }
}

/// The answers in a line such as `x = 1 or x = 2`, both of them for a ±.
pub fn found(line: &Node) -> Option<Vec<Node>> {
    if let List(_, all) = &line.kind {
        return Some(all.iter().map(found).collect::<Option<Vec<_>>>()?.concat());
    }
    let (_, _, right) = line.sides()?;
    if right.any(&|part| matches!(part.kind, PlusMinus(..))) {
        Some([false, true].map(|minus| picked(right, minus)).into())
    } else {
        Some(vec![right.clone()])
    }
}

/// The same for a line in which the letter may also be on the right, as in `1 < x < 3`.
fn ends(line: &Node, name: &str) -> Option<Vec<Node>> {
    match &line.kind {
        List(_, all) => {
            let all = all.iter().map(|one| ends(one, name));
            Some(all.collect::<Option<Vec<_>>>()?.concat())
        }
        Rel(_, left, right) if alone(right, name) => Some(vec![(**left).clone()]),
        _ => found(line),
    }
}

/// Whether an answer says that these values are right.
fn says(line: &Node, of: &dyn Fn(&str) -> Option<f64>) -> Option<bool> {
    let List(joint, all) = &line.kind else {
        return holds(line, of);
    };
    let all: Vec<bool> = all.iter().map(|one| says(one, of)).collect::<Option<_>>()?;
    Some(match joint {
        Joint::Between => all.into_iter().all(|one| one),
        _ => all.into_iter().any(|one| one),
    })
}

/// Whether anything in it is divided by zero, or so close to it that only rounding is in between.
pub fn poles(line: &Node, of: &dyn Fn(&str) -> Option<f64>) -> bool {
    let near = |node: &Node| node.value(of).is_some_and(|value| value.abs() < 1e-9);
    line.any(&|node| match &node.kind {
        Div(_, low) | Ratio(_, low) => near(low),
        Pow(base, times) => times.plain().is_some_and(|q| q.top < 0) && near(base),
        _ => false,
    })
}

/// Whether the answer is right, or nothing if that cannot be told.
pub fn fits(problem: &Node, task: &Task, story: &Story, end: &End) -> Option<bool> {
    match task {
        Task::Simplify | Task::Factor => same(problem, &story.now),
        Task::Slope(name) => slope(problem, name, &story.now),
        Task::Area(name) => area(problem, name, &story.now),
        Task::Value => {
            let of = |_: &str| None;
            Some((problem.value(&of)? - story.now.value(&of)?).abs() < 1e-4)
        }
        Task::Both | Task::System => system(problem, story, end),
        Task::Solve(name) => relation(problem, name, story, end),
    }
}

fn same(a: &Node, b: &Node) -> Option<bool> {
    let mut compared = 0;
    for values in places(&a.letters()) {
        let of = |name: &str| find(&values, name);
        let (a, b) = (a.value(&of)?, b.value(&of)?);
        if a.is_finite() && b.is_finite() {
            if !close(a, b) {
                return Some(false);
            }
            compared += 1;
        }
    }
    // Where neither has a value, nothing is shown.
    Some(compared > 0)
}

fn relation(problem: &Node, name: &str, story: &Story, end: &End) -> Option<bool> {
    if mixed::is_imaginary(problem) {
        // `mixed` has put every number it tells into the real part, and checked the other one here.
        return Some(true);
    }
    let mut others = problem.letters();
    others.retain(|own| own != name);
    if others.is_empty()
        && matches!((end, problem.sides()?.0), (End::Done(_), Sign::Equal))
    {
        if near::is_rough(&story.now) {
            return near::right(problem, name, &story.now);
        }
        let values = found(&story.now)?;
        if values.iter().any(|value| !value.letters().is_empty()) {
            return again(problem, name, &values);
        }
    }
    let mut compared = 0;
    for free in places(&others) {
        let mut roots = Vec::new();
        if matches!(end, End::Done(_)) {
            for end in ends(&story.now, name)? {
                roots.push(end.value(&|name| find(&free, name))?);
            }
            // With numbers for the other letters there may be none.
            roots.retain(|root| root.is_finite());
            if roots.is_empty() {
                continue;
            }
        }
        let sign = problem.sides()?.0;
        let points = SAMPLES.into_iter().chain(roots.iter().copied());
        // Close to the end of an inequality both sides have to be right too.
        let near = roots.iter().flat_map(|root| [root - 0.5, root + 0.5]);
        for x in points.chain(near) {
            let of = |own: &str| if own == name { Some(x) } else { find(&free, own) };
            if poles(problem, &of) {
                continue;
            }
            let Some(real) = holds(problem, &of) else {
                continue;
            };
            let said = match end {
                End::Never(_) => false,
                End::Always(_) => true,
                End::Done(_) if sign == Sign::Equal => roots.iter().any(|root| close(*root, x)),
                End::Done(_) => says(&story.now, &of)?,
            };
            if real != said {
                return Some(false);
            }
            compared += 1;
        }
        // Every root has to be tried, and not only to have no value. An inequality may well end where
        // there is none.
        let tried = |root: &f64| {
            let of = |own: &str| if own == name { Some(*root) } else { find(&free, own) };
            holds(problem, &of).is_some()
        };
        if sign == Sign::Equal && !roots.iter().all(tried) {
            return None;
        }
    }
    Some(compared > 0)
}

/// The same for angles that come again after every round: all of them have to be right, and none may
/// be missing.
fn again(problem: &Node, name: &str, values: &[Node]) -> Option<bool> {
    const ROUNDS: i32 = 60;
    let mut said = Vec::new();
    // As far as the rounds go for every one of them.
    let mut reach = 10.0f64;
    for value in values {
        let at = |round: i32| value.value(&|_| Some(f64::from(round)));
        if !value.letters().is_empty() {
            reach = reach.min(at(ROUNDS)?.abs()).min(at(-ROUNDS)?.abs());
        }
        for round in -ROUNDS..=ROUNDS {
            said.push(at(round)?);
        }
    }
    let mut compared = 0;
    for x in said.iter().filter(|x| x.abs() <= reach) {
        if !holds(problem, &|own| (own == name).then_some(*x))? {
            return Some(false);
        }
        compared += 1;
    }
    let all = near::roots(problem, name, reach, 2_000)?;
    let there = |x: &f64| said.iter().any(|own| (own - x).abs() < 1e-3);
    Some(compared > 0 && all.iter().all(there))
}

/// Whether some of these rows add up to nothing, so that they do not lead to one point.
fn flat(mut rows: Vec<Vec<f64>>) -> bool {
    let many = rows.len();
    for i in 0..many {
        let best = (i..many).max_by(|a, b| rows[*a][i].abs().total_cmp(&rows[*b][i].abs()));
        rows.swap(i, best.unwrap_or(i));
        if rows[i][i].abs() < 1e-9 {
            return true;
        }
        for j in i + 1..many {
            let by = rows[j][i] / rows[i][i];
            for k in i..many {
                rows[j][k] -= by * rows[i][k];
            }
        }
    }
    false
}

fn system(problem: &Node, story: &Story, end: &End) -> Option<bool> {
    let List(_, equations) = &problem.kind else {
        return None;
    };
    let names = problem.letters();
    let curved = equations.iter().any(|line| plane(line, &names, story.style).is_none());
    if curved && !matches!(end, End::Done(_)) {
        // `curves` has looked for points itself before it says that there are none.
        return Some(matches!(end, End::Never(_)));
    }
    if !matches!(end, End::Done(_)) {
        // Lines that never meet, or are the same, run side by side.
        let slopes: Vec<Vec<f64>> = equations
            .iter()
            .map(|line| {
                let (_, left, right) = line.sides()?;
                // With one of the letters being 1, or none of them.
                let at = |one: Option<&String>| {
                    let of = |own: &str| Some(f64::from(one.is_some_and(|one| one == own)));
                    Some(left.value(&of)? - right.value(&of)?)
                };
                let zero = at(None)?;
                names.iter().map(|name| Some(at(Some(name))? - zero)).collect()
            })
            .collect::<Option<_>>()?;
        return (slopes.len() == names.len()).then(|| flat(slopes));
    }
    let List(_, parts) = &story.now.kind else {
        return None;
    };
    // Several points have a row each, and all of them have to fit.
    if parts.iter().all(|part| matches!(part.kind, List(..))) {
        let rows = parts.iter().map(|row| match &row.kind {
            List(_, parts) => point(equations, parts),
            _ => None,
        });
        return Some(rows.collect::<Option<Vec<bool>>>()?.into_iter().all(|fits| fits));
    }
    point(equations, parts)
}

/// Whether what the letters are in one answer fits every equation.
fn point(equations: &[Node], parts: &[Node]) -> Option<bool> {
    let mut found: Values = Vec::new();
    for part in parts {
        let (_, left, right) = part.sides()?;
        let Var(name) = &left.kind else { return None };
        // Which of the answers it belongs to is no part of the letter.
        let name = name.split_once('_').map_or(&**name, |(name, _)| name);
        found.push((name.into(), right.value(&|_| None)?));
    }
    let all = equations.iter();
    let all = all.map(|line| holds(line, &|name| find(&found, name)));
    Some(all.collect::<Option<Vec<bool>>>()?.into_iter().all(|fits| fits))
}

/// Whether an integral has the right slope, or with limits the right size.
fn area(problem: &Node, name: &str, answer: &Node) -> Option<bool> {
    let Area(inside, _, ends) = &problem.kind else {
        return None;
    };
    let mut names = problem.letters();
    if !names.iter().any(|own| own == name) {
        names.push(name.into());
    }
    let mut compared = 0;
    for values in places(&names) {
        let (real, said) = if let Some(ends) = ends {
            const PARTS: i32 = 2_000;
            let [low, high] = ends.each_ref().map(|end| end.value(&|own| find(&values, own)));
            let (low, high) = (low?, high?);
            let step = (high - low) / f64::from(PARTS);
            let mut sum = 0.0;
            for i in 0..=PARTS {
                let x = low + step * f64::from(i);
                let of = |own: &str| if own == name { Some(x) } else { find(&values, own) };
                sum += inside.value(&of)? * match i {
                    0 | PARTS => 1.0,
                    _ if i % 2 == 1 => 4.0,
                    _ => 2.0,
                };
            }
            (sum * step / 3.0, answer.value(&|own| find(&values, own))?)
        } else {
            let x = find(&values, name)?;
            let at = |x: f64| {
                let of = |own: &str| match own {
                    _ if own == name => Some(x),
                    // Any constant will do.
                    "C" => Some(0.0),
                    _ => find(&values, own),
                };
                Some((answer.value(&of)?, inside.value(&of)?))
            };
            let h = 1e-5;
            ((at(x + h)?.0 - at(x - h)?.0) / (2.0 * h), at(x)?.1)
        };
        if real.is_finite() && said.is_finite() {
            if (real - said).abs() > 1e-3 * real.abs().max(1.0) {
                return Some(false);
            }
            compared += 1;
        }
    }
    Some(compared > 0)
}

fn slope(problem: &Node, name: &str, answer: &Node) -> Option<bool> {
    let given = match &problem.kind {
        Rel(_, _, right) => right,
        Slope(inside, _) => inside,
        _ => return None,
    };
    let answer = answer.sides().map_or(answer, |(_, _, right)| right);
    let mut names = given.letters();
    names.push(name.into());
    names.sort();
    names.dedup();
    let mut compared = 0;
    for values in places(&names) {
        let x = find(&values, name)?;
        let at = |x: f64| {
            let of = |own: &str| if own == name { Some(x) } else { find(&values, own) };
            given.value(&of)
        };
        let h = 1e-5;
        let said = answer.value(&|own| find(&values, own));
        let (Some(high), Some(low), Some(said)) = (at(x + h), at(x - h), said) else {
            continue;
        };
        let real = (high - low) / (2.0 * h);
        if real.is_finite() && said.is_finite() {
            if (real - said).abs() > 1e-3 * real.abs().max(1.0) {
                return Some(false);
            }
            compared += 1;
        }
    }
    Some(compared > 0)
}
