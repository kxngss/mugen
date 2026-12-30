//! Puts real numbers into the problem and into the answer. Both have to agree everywhere.

use super::{complex_roots, differential_check, grids, mixed, near, pair, series};
use super::improper::is_improper;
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
        Sign::In => b != 0.0,
        Sign::Near => (a - b).abs() <= 1e-4 * a.abs().max(b.abs()).max(1.0),
    })
}

type Values = Vec<(String, f64)>;

pub(super) fn find(values: &Values, name: &str) -> Option<f64> {
    values.iter().find(|(own, _)| own == name).map(|(_, v)| *v)
}

/// Different numbers for all of these letters, several times.
pub(super) fn places(names: &[String]) -> Vec<Values> {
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
        // Whether it follows is only asked where all before it is true.
        Joint::When => return None,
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
        Task::Complex | Task::Polar => pair::same(problem, &story.now),
        Task::Roots(name) => {
            let degree = complex_roots::degree(problem, name)?;
            matches!(end, End::Done(_)).then(|| pair::are_roots(problem, name, &story.now, degree))?
        }
        Task::Matrix
        | Task::Determinant
        | Task::Inverse
        | Task::Reduce
        | Task::Transpose
        | Task::Eigen => grids::fits(problem, task, &story.now, end),
        Task::Function([name, letter]) => {
            differential_check::fits(problem, [name, letter], &story.now)
        }
        Task::Sum => total(problem, &story.now, end),
        Task::Limit => limit(problem, &story.now, end),
        Task::Area(name) => area(problem, name, &story.now),
        Task::Value => {
            let of = |_: &str| None;
            Some((problem.value(&of)? - story.now.value(&of)?).abs() < 1e-4)
        }
        Task::Both | Task::System => system(problem, story, end),
        Task::Solve(name) => relation(problem, name, story, end),
    }
}

pub(super) fn same(a: &Node, b: &Node) -> Option<bool> {
    let mut compared = 0;
    // Only whole numbers have a factorial.
    let whole = a.any(&|node| matches!(node.kind, Call("fact", _) | Choose(..)));
    for mut values in places(&a.letters()) {
        if whole {
            values.iter_mut().for_each(|(_, value)| *value = value.abs().ceil() + 2.0);
        }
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
    if matches!(problem.kind, List(..)) {
        return conditions(problem, name, story, end);
    }
    if let (List(Joint::Stack, rows), End::Done(_)) = (&story.now.kind, end) {
        return cases(problem, name, rows);
    }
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

/// Whether an answer says the same as several conditions at once, close to where it begins and ends
/// and at many places in between.
fn conditions(problem: &Node, name: &str, story: &Story, end: &End) -> Option<bool> {
    let List(_, lines) = &problem.kind else {
        return None;
    };
    // The lines of a chain are a list of their own.
    let lines: Vec<&Node> = lines.iter().flat_map(|line| match &line.kind {
        List(_, all) => all.iter().collect(),
        _ => vec![line],
    }).collect();
    let mut points: Vec<f64> = (-1000..=1000).map(|i| f64::from(i) * 0.0517).collect();
    if matches!(end, End::Done(_)) {
        for end in ends(&story.now, name)? {
            let x = end.value(&|_| None).filter(|x| x.is_finite())?;
            points.extend([x, x - 1e-3, x + 1e-3, x - 0.4, x + 0.4]);
        }
    }
    // Where a line has equal sides, something changes, wherever the answer says it does.
    for line in &lines {
        points.extend(near::roots(line, name, 60.0, 100).unwrap_or_default());
    }
    let mut compared = 0;
    for x in points {
        let of = |own: &str| (own == name).then_some(x);
        if lines.iter().any(|line| poles(line, &of)) {
            continue;
        }
        let real = lines.iter().all(|line| holds(line, &of) == Some(true));
        let said = match end {
            End::Never(_) => false,
            End::Always(_) => true,
            End::Done(_) => says(&story.now, &of)?,
        };
        if real != said {
            return Some(false);
        }
        compared += 1;
    }
    Some(compared > 0)
}

/// Whether for any other letters exactly one of the cases is there, and says what is true.
fn cases(problem: &Node, name: &str, rows: &[Node]) -> Option<bool> {
    const PLACES: [f64; 9] = [0.0, 1.0, -1.0, 0.37, -0.61, 1.83, -2.47, 5.19, -7.9];
    let mut others = problem.letters();
    others.retain(|own| own != name);
    if others.is_empty() || others.len() > 3 {
        return None;
    }
    let mut compared = 0;
    for i in 0..PLACES.len().pow(others.len() as u32) {
        let at = |j: usize| PLACES[i / PLACES.len().pow(j as u32) % PLACES.len()];
        let free: Values = others.iter().enumerate().map(|(j, own)| (own.clone(), at(j))).collect();
        let mut true_rows = Vec::new();
        for row in rows {
            let List(Joint::When, parts) = &row.kind else {
                return None;
            };
            let (last, first) = parts.split_last()?;
            let holds = first.iter().map(|one| says(one, &|own| find(&free, own)));
            // A condition without a value there is not true.
            if holds.into_iter().all(|one| one == Some(true)) {
                true_rows.push(last);
            }
        }
        let mut points = SAMPLES.to_vec();
        for row in &true_rows {
            let edge = ends(row, name)?.first()?.value(&|own| find(&free, own));
            if let Some(x) = edge.filter(|x| x.is_finite()) {
                points.extend([x, x - 1e-3, x + 1e-3, x - 1.0, x + 1.0]);
            }
        }
        for x in points {
            let of = |own: &str| if own == name { Some(x) } else { find(&free, own) };
            let Some(real) = holds(problem, &of) else {
                continue;
            };
            let [row] = &true_rows[..] else {
                return Some(false);
            };
            if says(row, &of)? != real {
                return Some(false);
            }
            compared += 1;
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

/// How many of these rows say something the others do not.
pub(super) fn rank(mut rows: Vec<Vec<f64>>) -> usize {
    let mut done = 0;
    for i in 0..rows.first().map_or(0, Vec::len) {
        let best = (done..rows.len()).max_by(|a, b| rows[*a][i].abs().total_cmp(&rows[*b][i].abs()));
        let Some(best) = best.filter(|best| rows[*best][i].abs() > 1e-9) else {
            continue;
        };
        rows.swap(done, best);
        for j in done + 1..rows.len() {
            let by = rows[j][i] / rows[done][i];
            for k in i..rows[j].len() {
                rows[j][k] -= by * rows[done][k];
            }
        }
        done += 1;
    }
    done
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
    // What every letter is multiplied with, and the number that is left.
    let slopes = || -> Option<Vec<Vec<f64>>> {
        equations
            .iter()
            .map(|line| {
                let (_, left, right) = line.sides()?;
                // With one of the letters being 1, or none of them.
                let at = |one: Option<&String>| {
                    let of = |own: &str| Some(f64::from(one.is_some_and(|one| one == own)));
                    Some(left.value(&of)? - right.value(&of)?)
                };
                let zero = at(None)?;
                let own = names.iter().map(|name| Some(at(Some(name))? - zero));
                own.chain([Some(zero)]).collect()
            })
            .collect()
    };
    // Without the number, and with it.
    let ranks = || -> Option<[usize; 2]> {
        let all = slopes()?;
        let less = all.iter().map(|row| row[..names.len()].to_vec()).collect();
        Some([rank(less), rank(all)])
    };
    if !matches!(end, End::Done(_)) {
        let [less, all] = ranks()?;
        return Some(match end {
            End::Never(_) => less < all,
            _ => less == all && less < names.len(),
        });
    }
    let List(_, parts) = &story.now.kind else {
        return None;
    };
    // Several points have a row each, and all of them have to fit.
    if parts.iter().all(|part| matches!(part.kind, List(..))) {
        let rows = parts.iter().map(|row| match &row.kind {
            List(_, parts) => point(equations, parts, &Vec::new()),
            _ => None,
        });
        return Some(rows.collect::<Option<Vec<bool>>>()?.into_iter().all(|fits| fits));
    }
    // Letters that stand for any number: as many as the equations leave open, and all of them fit.
    let values = parts.iter().filter_map(|part| Some(part.sides()?.2));
    let mut free: Vec<String> = values.clone().flat_map(Node::letters).collect();
    free.sort();
    free.dedup();
    if !free.is_empty() {
        let alone = |own: &String| values.clone().any(|value| alone(value, own));
        let [less, all] = ranks()?;
        if free.iter().any(|own| names.contains(own) || !alone(own))
            || less != all
            || names.len() - less != free.len()
            || parts.len() != names.len()
        {
            return Some(false);
        }
    }
    let fits = places(&free).into_iter().map(|free| point(equations, parts, &free));
    Some(fits.collect::<Option<Vec<bool>>>()?.into_iter().all(|fits| fits))
}

/// Whether what the letters are in one answer fits every equation.
fn point(equations: &[Node], parts: &[Node], free: &Values) -> Option<bool> {
    let mut found: Values = Vec::new();
    for part in parts {
        let (_, left, right) = part.sides()?;
        let Var(name) = &left.kind else { return None };
        // Which of the answers it belongs to is no part of the letter.
        let cut = name.split_once('_').filter(|_| !equations.iter().any(|line| line.has(name)));
        let name = cut.map_or(&**name, |(name, _)| name);
        found.push((name.into(), right.value(&|own| find(free, own))?));
    }
    let all = equations.iter();
    let all = all.map(|line| holds(line, &|name| find(&found, name)));
    Some(all.collect::<Option<Vec<bool>>>()?.into_iter().all(|fits| fits))
}

/// Whether long sums have a value, adding up every term of them.
fn total(problem: &Node, answer: &Node, end: &End) -> Option<bool> {
    fn sums<'a>(node: &'a Node, all: &mut Vec<&'a Node>) {
        if matches!(node.kind, Sum(..)) {
            all.push(node);
        }
        node.parts().into_iter().for_each(|part| sums(part, all));
    }
    let mut all = Vec::new();
    sums(problem, &mut all);
    let grows = |node: &&Node| series::shrinks(node, &|_| None) == Some(false);
    if !matches!(end, End::Done(_)) {
        return Some(matches!(end, End::Never(_)) && all.iter().any(grows));
    }
    // A letter that says how far a sum goes is a whole number.
    let far = |name: &str| all.iter().any(|node| match &node.kind {
        Sum(_, _, ends) => ends.iter().any(|end| end.has(name)),
        _ => false,
    });
    let mut compared = 0;
    for mut values in places(&problem.letters()) {
        for (i, (name, value)) in values.iter_mut().enumerate() {
            if far(name) {
                *value = value.abs().ceil() + 4.0 + i as f64;
            }
        }
        let of = |name: &str| find(&values, name);
        let (Some(real), Some(said)) = (problem.value(&of), answer.value(&of)) else {
            continue;
        };
        if real.is_finite() && said.is_finite() {
            // What is still missing from a sum without an end is only estimated.
            if (real - said).abs() > 1e-5 * real.abs().max(1.0) {
                return Some(false);
            }
            compared += 1;
        }
    }
    let endless = matches!(answer.kind, Fixed(_, size) if size > 0.0 && size.is_infinite());
    Some(compared > 0 || endless && all.len() == 1 && series::grows(all[0], &|_| None))
}

/// Whether limits come close to an answer, or have none where that is said.
fn limit(problem: &Node, answer: &Node, end: &End) -> Option<bool> {
    if !matches!(end, End::Done(_)) {
        return Some(!matches!(end, End::Always(_)) && problem.any(&|node| match &node.kind {
            Limit(a, name, to, side) => series::settles(a, name, to, *side) == Some(false),
            _ => false,
        }));
    }
    let mut compared = 0;
    for values in places(&problem.letters()) {
        let of = |name: &str| find(&values, name);
        let said = answer.value(&of)?;
        let Some(real) = problem.value(&of) else {
            // What changes ever more slowly cannot be told, but only what it comes closer to.
            if let Limit(a, name, to, side) = &problem.kind
                && series::nears(a, name, to, *side, &of, said)
            {
                compared += 1;
            }
            continue;
        };
        if said.is_nan() || real.is_nan() {
            continue;
        }
        let same = match real.is_finite() && said.is_finite() {
            true => (real - said).abs() <= 1e-5 * real.abs().max(1.0),
            false => real == said,
        };
        if !same {
            return Some(false);
        }
        compared += 1;
    }
    Some(compared > 0)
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
            if is_improper(inside, name, ends) {
                let of = |own: &str| find(&values, own);
                let real = series::open_area(inside, name, ends, &of)?;
                let said = answer.value(&of)?;
                if real != said && !((real - said).abs() <= 1e-4 * real.abs().max(1.0)) {
                    return Some(false);
                }
                compared += 1;
                continue;
            }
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
        Slope(inside, ..) => inside,
        List(..) => return None,
        // With more around it, its own value is what there is to compare with.
        _ => return same(problem, answer),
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
