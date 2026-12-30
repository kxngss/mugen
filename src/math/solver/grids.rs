//! Whether answers with matrices are right. Everything is worked out once more with plain numbers, and
//! in other ways than the steps take.

use super::check::{find, places, rank};
use super::matrix::{body, has};
use super::node::Kind::*;
use super::node::{Fence, Node};
use super::{End, Task};

type Table = Vec<Vec<f64>>;
type Of<'a> = &'a dyn Fn(&str) -> Option<f64>;

fn single(table: &Table) -> Option<f64> {
    (table.len() == 1 && table[0].len() == 1).then(|| table[0][0])
}

fn turned(a: &Table) -> Table {
    (0..a[0].len()).map(|j| a.iter().map(|row| row[j]).collect()).collect()
}

fn times(a: &Table, b: &Table) -> Option<Table> {
    let scaled = |by: f64, a: &Table| a.iter().map(|row| row.iter().map(|x| x * by).collect()).collect();
    match (single(a), single(b)) {
        (Some(by), _) => return Some(scaled(by, b)),
        (_, Some(by)) => return Some(scaled(by, a)),
        _ => {}
    }
    if a[0].len() != b.len() {
        return None;
    }
    let cell = |row: &Vec<f64>, j: usize| row.iter().zip(b).map(|(x, other)| x * other[j]).sum();
    Some(a.iter().map(|row| (0..b[0].len()).map(|j| cell(row, j)).collect()).collect())
}

fn one(many: usize) -> Table {
    (0..many).map(|i| (0..many).map(|j| f64::from(i == j)).collect()).collect()
}

/// Brings a square matrix to ones, the same steps being done with another one beside it.
fn solved(mut a: Table, mut b: Table) -> (f64, Table) {
    let mut size = 1.0;
    for i in 0..a.len() {
        let best = (i..a.len()).max_by(|&x, &y| a[x][i].abs().total_cmp(&a[y][i].abs()));
        let best = best.unwrap_or(i);
        if best != i {
            a.swap(i, best);
            b.swap(i, best);
            size = -size;
        }
        let first = a[i][i];
        size *= first;
        if first.abs() < 1e-12 {
            return (0.0, b);
        }
        for table in [&mut a, &mut b] {
            table[i].iter_mut().for_each(|x| *x /= first);
        }
        for row in (0..a.len()).filter(|&row| row != i) {
            let by = a[row][i];
            for table in [&mut a, &mut b] {
                let own = table[i].clone();
                table[row].iter_mut().zip(own).for_each(|(x, own)| *x -= by * own);
            }
        }
    }
    (size, b)
}

fn determinant(a: &Table) -> Option<f64> {
    (a.len() == a[0].len()).then(|| solved(a.clone(), one(a.len())).0)
}

/// The value of a term with matrices in it, a number being a matrix with one cell.
fn value(node: &Node, of: Of) -> Option<Table> {
    let number = |x: f64| Some(vec![vec![x]]);
    if !has(node) {
        return number(node.value(of)?);
    }
    let go = |node: &Node| value(node, of);
    match &node.kind {
        Grid(fence, _, cells) => {
            let row = |row: &Vec<Node>| row.iter().map(|cell| cell.value(of)).collect();
            let all: Table = cells.iter().map(row).collect::<Option<_>>()?;
            if *fence == Fence::Bars { number(determinant(&all)?) } else { Some(all) }
        }
        Add(all) => {
            let mut all = all.iter().map(go);
            let mut sum = all.next()??;
            for more in all {
                let more = more?;
                if (sum.len(), sum[0].len()) != (more.len(), more[0].len()) {
                    return None;
                }
                let cells = sum.iter_mut().flatten().zip(more.into_iter().flatten());
                cells.for_each(|(x, more)| *x += more);
            }
            Some(sum)
        }
        Mul(all) => {
            let mut all = all.iter().map(go);
            let first = all.next()??;
            all.try_fold(first, |all, next| times(&all, &next?))
        }
        Neg(a) => times(&vec![vec![-1.0]], &go(a)?),
        Div(a, low) => times(&go(a)?, &vec![vec![1.0 / single(&go(low)?)?]]),
        Pow(a, up) => {
            let (base, up) = (go(a)?, single(&go(up)?)?);
            if let Some(base) = single(&base) {
                return number(base.powf(up));
            }
            if base.len() != base[0].len() || up.fract() != 0.0 || up.abs() > 20.0 {
                return None;
            }
            let many = base.len();
            let base = if up < 0.0 {
                let (size, own) = solved(base, one(many));
                (size != 0.0).then_some(own)?
            } else {
                base
            };
            (0..up.abs() as u32).try_fold(one(many), |all, _| times(&all, &base))
        }
        Call("transpose", a) => Some(turned(&go(a)?)),
        Call("det", a) => number(determinant(&go(a)?)?),
        Call("abs", a) => {
            let own = go(a)?;
            if own.len() == own[0].len() {
                return number(single(&own).map_or_else(|| determinant(&own), |x| Some(x.abs()))?);
            }
            number(own.iter().flatten().map(|x| x * x).sum::<f64>().sqrt())
        }
        Dot(a, b) => {
            let (a, b) = (go(a)?, go(b)?);
            number(a.iter().flatten().zip(b.iter().flatten()).map(|(x, y)| x * y).sum())
        }
        Cross(a, b) => {
            let (own, b) = (go(a)?, go(b)?.concat());
            let a = own.concat();
            let part = |i: usize| a[(i + 1) % 3] * b[(i + 2) % 3] - a[(i + 2) % 3] * b[(i + 1) % 3];
            let all = vec![(a.len() == 3 && b.len() == 3).then(|| (0..3).map(part).collect())?];
            Some(if own.len() == 1 { all } else { turned(&all) })
        }
        Root(a, index) => number(single(&go(a)?)?.powf(1.0 / f64::from(*index))),
        _ => None,
    }
}

fn close(a: &Table, b: &Table) -> bool {
    let size = a.iter().chain(b).flatten().fold(1.0f64, |size, x| size.max(x.abs()));
    (a.len(), a[0].len()) == (b.len(), b[0].len())
        && a.iter().flatten().zip(b.iter().flatten()).all(|(x, y)| (x - y).abs() <= 1e-7 * size)
}

/// Whether something holds for many values of the letters, where there are any at all.
fn always(node: &Node, holds: &dyn Fn(Of) -> Option<bool>) -> Option<bool> {
    let mut compared = 0;
    for values in places(&node.letters()) {
        match holds(&|name| find(&values, name)) {
            Some(true) => compared += 1,
            Some(false) => return Some(false),
            None => {}
        }
    }
    Some(compared > 0)
}

pub(super) fn fits(problem: &Node, task: &Task, now: &Node, end: &End) -> Option<bool> {
    let problem = body(problem);
    let done = matches!(end, End::Done(_));
    match task {
        Task::Inverse => always(problem, &|of| {
            let own = match &problem.kind {
                Pow(a, _) => value(a, of)?,
                _ => value(problem, of)?,
            };
            if !done {
                return Some(determinant(&own)?.abs() < 1e-9);
            }
            let product = times(&own, &value(now, of)?)?;
            Some(close(&product, &one(own.len())))
        }),
        _ if !done && *task != Task::Eigen => None,
        Task::Matrix => always(problem, &|of| Some(close(&value(problem, of)?, &value(now, of)?))),
        Task::Determinant => always(problem, &|of| {
            let size = determinant(&value(problem, of)?)?;
            Some(close(&vec![vec![size]], &value(now, of)?))
        }),
        Task::Transpose => always(problem, &|of| {
            Some(close(&value(problem, of)?, &turned(&value(now, of)?)))
        }),
        Task::Reduce => {
            let bar = |node: &Node| match &node.kind {
                Grid(_, bar, _) => *bar,
                _ => None,
            };
            let of = |_: &str| None;
            reduced(&value(problem, &of)?, &value(now, &of)?, bar(problem))
        }
        Task::Eigen => eigen(&value(problem, &|_| None)?, now, done),
        _ => None,
    }
}

/// Whether the rows go down in steps that begin with a one, and say the same as those before.
fn reduced(own: &Table, now: &Table, bar: Option<usize>) -> Option<bool> {
    let columns = bar.unwrap_or(own[0].len());
    let mut last = None;
    for (i, row) in now.iter().enumerate() {
        let Some(at) = row[..columns].iter().position(|x| x.abs() > 1e-9) else {
            // Below this only the far side of the bar may have anything left.
            if now[i..].iter().any(|row| row[..columns].iter().any(|x| x.abs() > 1e-9)) {
                return Some(false);
            }
            break;
        };
        let alone = now.iter().enumerate().all(|(j, row)| row[at] == f64::from(i == j));
        if last.is_some_and(|last| at <= last) || !alone {
            return Some(false);
        }
        last = Some(at);
    }
    let both: Table = own.iter().chain(now).cloned().collect();
    let many = rank(both);
    Some(rank(own.clone()) == many && rank(now.clone()) == many)
}

/// Whether these are all real values, with as many vectors as there are directions.
fn eigen(own: &Table, now: &Node, done: bool) -> Option<bool> {
    let trace = |a: &Table| (0..a.len()).map(|i| a[i][i]).sum::<f64>();
    let square = times(own, own)?;
    let sums = [own.len() as f64, trace(own), trace(&square), trace(&times(&square, own)?)];
    // Two values that are not real have a sum and a sum of squares that no real ones can have.
    let unreal = |sums: &[f64]| sums[0] == 2.0 && 2.0 * sums[2] - sums[1] * sums[1] < -1e-9;
    if !done {
        return Some(unreal(&sums));
    }
    let List(_, parts) = &now.kind else { return None };
    let mut values: Vec<(f64, Table)> = Vec::new();
    for part in parts {
        let (_, _, right) = part.sides()?;
        let right = value(right, &|_| None)?;
        match single(&right) {
            Some(value) => values.push((value, Vec::new())),
            None => values.last_mut()?.1.push(right.concat()),
        }
    }
    for (i, (value, vectors)) in values.iter().enumerate() {
        if values[..i].iter().any(|(other, _)| (other - value).abs() < 1e-9) {
            return Some(false);
        }
        for vector in vectors {
            let vector = turned(&vec![vector.clone()]);
            if !close(&times(own, &vector)?, &times(&vec![vec![*value]], &vector)?) {
                return Some(false);
            }
        }
        let mut less = own.clone();
        (0..own.len()).for_each(|i| less[i][i] -= value);
        // A row that is nothing but rounding is none.
        less.iter_mut().flatten().filter(|x| x.abs() < 1e-9).for_each(|x| *x = 0.0);
        if vectors.is_empty() || rank(vectors.clone()) != vectors.len() || rank(less) + vectors.len() != own.len() {
            return Some(false);
        }
    }
    // Counted as often as they are there, they have the sums of the matrix and its powers.
    let many = values.len();
    let fits = |times: &[usize]| {
        let left: Vec<f64> = (0..4)
            .map(|power| {
                let taken = values.iter().zip(times).map(|((x, _), n)| *n as f64 * x.powi(power));
                sums[power as usize] - taken.sum::<f64>()
            })
            .collect();
        let size = sums.iter().fold(1.0f64, |size, x| size.max(x.abs()));
        left.iter().all(|x| x.abs() < 1e-7 * size) || unreal(&left)
    };
    let mut counts = vec![vec![]];
    for _ in 0..many {
        counts = counts.into_iter().flat_map(|all: Vec<usize>| {
            (1..=own.len()).map(move |n| [all.clone(), vec![n]].concat())
        }).collect();
    }
    Some(counts.iter().any(|times| fits(times)))
}

/// Whether the lines of a system say cell by cell what an equation of matrices says.
pub(super) fn same_equations(problem: &Node, system: &Node) -> Option<bool> {
    let (_, left, right) = problem.sides()?;
    let lines = match &system.kind {
        List(_, all) => all.iter().collect(),
        _ => vec![system],
    };
    always(problem, &|of| {
        let (a, b) = (value(left, of)?, value(right, of)?);
        let gaps = |a: Vec<f64>, b: Vec<f64>| a.into_iter().zip(b).map(|(a, b)| a - b).collect::<Vec<_>>();
        if (a.len(), a[0].len()) != (b.len(), b[0].len()) {
            return Some(false);
        }
        // Cells that are the same on both sides have no line.
        let mut whole = gaps(a.concat(), b.concat()).into_iter();
        for line in &lines {
            let (_, a, b) = line.sides()?;
            let gap = a.value(of)? - b.value(of)?;
            if !whole.by_ref().any(|x| (x - gap).abs() < 1e-7 * gap.abs().max(1.0)) {
                return Some(false);
            }
        }
        Some(true)
    })
}
