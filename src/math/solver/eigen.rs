//! Eigenvalues of small matrices, and the vectors that belong to them.

use super::check::found;
use super::equation::{LARGE, is, is_equal};
use super::matrix::{Cells, grid, sarrus, small, unknown};
use super::node::Kind::*;
use super::node::{Fence, Joint, Node, Q};
use super::simplify::{Stuck, anew, simple};
use super::term::sum;
use super::{End, Story, Style, Task, by_rules, near, read, rows};
use crate::interface::i18n::label;

const NAME: &str = r"\lambda";

/// The matrix with something taken from each number on its diagonal.
fn less(all: &[Vec<Q>], by: &Node) -> Cells {
    let cell = |i: usize, j: usize, q: Q| match (i == j, q == Q::ZERO) {
        (false, _) => Node::number(q, false),
        (true, true) => anew(by).minus(),
        (true, false) => Node::sum(vec![Node::number(q, false), anew(by).minus()]),
    };
    let row = |(i, row): (usize, &Vec<Q>)| {
        row.iter().enumerate().map(|(j, q)| cell(i, j, *q)).collect()
    };
    all.iter().enumerate().map(row).collect()
}

/// The numbers in front of the powers of the letter, the highest being one.
fn polynomial(all: &[Vec<Q>]) -> Option<Vec<Q>> {
    let times = |a: (usize, usize), b: (usize, usize)| all[a.0][a.1].times(all[b.0][b.1]);
    let minor = |i: usize, j: usize| times((i, i), (j, j))?.plus(times((i, j), (j, i))?.minus());
    let trace = (0..all.len()).try_fold(Q::ZERO, |sum, i| sum.plus(all[i][i]))?;
    if all.len() == 2 {
        return Some(vec![minor(0, 1)?, trace.minus(), Q::ONE]);
    }
    let pairs = minor(0, 1)?.plus(minor(0, 2)?)?.plus(minor(1, 2)?)?;
    let whole = (0..3).try_fold(Q::ZERO, |sum, i| {
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        let part = times((1, j), (2, k))?.plus(times((1, k), (2, j))?.minus())?;
        sum.plus(all[0][i].times(part)?)
    })?;
    Some(vec![whole.minus(), pairs, trace.minus(), Q::ONE])
}

pub(super) fn values(story: &mut Story, cells: &Cells) -> Result<End, Stuck> {
    let style = story.style;
    let all = rows::numbers(cells).filter(|all| (2..=3).contains(&all.len())).ok_or_else(unknown)?;
    let shifted = less(&all, &Node::var(NAME));
    story.add(
        is_equal(Node::new(Grid(Fence::Bars, None, shifted.clone())), Node::whole(0)),
        Vec::new(),
        tr!("solve.eigen.set_the_determinant_to_zero"),
        tr!("solve.eigen.only_then_is_there_a_vector"),
    );
    let (open, what, why) = if all.len() == 2 {
        (small(&shifted), tr!("solve.matrix.multiply_crosswise"), tr!("solve.matrix.down_less_up"))
    } else {
        (sarrus(&shifted), tr!("solve.matrix.rule_of_sarrus"), tr!("solve.matrix.three_down_three_up"))
    };
    story.add(is_equal(open, Node::whole(0)), Vec::new(), what, why);
    let powers = polynomial(&all).ok_or(label(LARGE))?;
    let equation = is_equal(sum(&powers, NAME, false), Node::whole(0));
    story.add(
        equation.clone(),
        Vec::new(),
        tr!("solve.equation.tidy_up"),
        tr!("solve.eigen.the_characteristic_equation"),
    );
    let (own, end) = by_rules(&read::Given::of(equation), &Task::Solve(NAME.into()), style)?;
    let last = own.now.clone();
    for change in own.all {
        story.push(change);
    }
    if let End::Never(_) = end {
        return Ok(End::Never(tr!("solve.eigen.no_real_ones").into()));
    }
    if near::is_rough(&last) {
        return Err(unknown());
    }
    let mut parts = Vec::new();
    let mut vectors = 0;
    let mut degree = 0;
    for (i, value) in found(&last).ok_or_else(unknown)?.iter().enumerate() {
        let value = simple(value, style)?;
        let own = less(&all, &value);
        let mut found = Vec::new();
        if let Some(plain) = value.plain() {
            let mut rows = rows::numbers(&own).ok_or_else(unknown)?;
            story.add(
                rows::written(&rows, Fence::Round, None),
                Vec::new(),
                tr!("solve.eigen.take_it_from_the_diagonal", value = story.tex(&value)),
                tr!("solve.eigen.what_becomes_nothing"),
            );
            let many = rows.len();
            let steps = rows::shown(story, &mut rows, many, None)?;
            for one in rows::kernel(&rows, &steps).ok_or(label(LARGE))? {
                found.push(one.into_iter().map(|q| Node::number(q, false)).collect::<Vec<_>>());
            }
            // How often the value solves the equation, which tells whether there are others.
            let mut rest = powers.clone();
            while let Some(next) = super::higher::without(&rest, plain) {
                (rest, degree) = (next, degree + 1);
                if rest.len() == 1 {
                    break;
                }
            }
        } else {
            found.push(across(&own, style)?);
            degree += 1;
        }
        parts.push(is(&format!("{NAME}_{{{}}}", i + 1), value));
        for one in found {
            vectors += 1;
            let column = one.into_iter().map(|cell| vec![cell]).collect();
            parts.push(is(&format!("v_{{{vectors}}}"), grid(column)));
        }
        story.add(
            Node::new(List(Joint::Items, parts.clone())),
            Vec::new(),
            tr!("solve.eigen.read_off_the_vectors"),
            tr!("solve.eigen.any_multiple_too"),
        );
    }
    let more = degree < all.len();
    Ok(End::Done(more.then(|| tr!("solve.eigen.the_others_are_not_real").into())))
}

/// A vector at a right angle to all rows, for a value with a root in it. There is only one direction.
fn across(own: &Cells, style: Style) -> Result<Vec<Node>, Stuck> {
    let far = |node: &Node| node.value(&|_| None).is_some_and(|value| value.abs() > 1e-9);
    let tidy = |all: Vec<Node>| all.iter().map(|one| simple(one, style)).collect::<Result<Vec<_>, _>>();
    if own.len() == 2 {
        let row = own.iter().find(|row| row.iter().any(far)).ok_or_else(unknown)?;
        return tidy(vec![anew(&row[1]), anew(&row[0]).minus()]);
    }
    for (a, b) in [(0, 1), (0, 2), (1, 2)] {
        let part = |i: usize| {
            let (j, k) = ((i + 1) % 3, (i + 2) % 3);
            let two = |row: usize| vec![anew(&own[row][j]), anew(&own[row][k])];
            small(&vec![two(a), two(b)])
        };
        let all: Vec<Node> = (0..3).map(part).collect();
        if all.iter().any(far) {
            return tidy(all);
        }
    }
    Err(unknown())
}
