//! Matrices and vectors: what can be done with them, and how sums, products and determinants of them
//! are worked out.

use super::node::Kind::*;
use super::node::{Fence, Id, Joint, Node, Q, Sign};
use super::simplify::{Stuck, anew, simple};
use super::{End, FAILED, Story, Style, Task, UNKNOWN, grids, rows};
use crate::interface::i18n::label;

pub(super) type Cells = Vec<Vec<Node>>;

pub(super) fn unknown() -> Stuck {
    label(UNKNOWN).into()
}

pub(super) fn has(node: &Node) -> bool {
    node.any(&|part| matches!(part.kind, Grid(..)))
}

pub(super) fn grid(cells: Cells) -> Node {
    Node::new(Grid(Fence::Round, None, cells))
}

/// The cells of a matrix that is only written down, and not one with bars for its determinant.
pub(super) fn cells(node: &Node) -> Option<&Cells> {
    match &node.kind {
        Grid(Fence::Bars, ..) => None,
        Grid(_, _, cells) => Some(cells),
        _ => None,
    }
}

/// How many rows and columns there will be. Nothing for a number.
pub(super) fn shape(node: &Node) -> Option<(usize, usize)> {
    match &node.kind {
        Grid(..) => cells(node).map(|all| (all.len(), all[0].len())),
        Neg(a) | Div(a, _) | Pow(a, _) | Cross(a, _) => shape(a),
        Add(all) => shape(&all[0]),
        Mul(all) => {
            let shapes = all.iter().filter_map(shape);
            let whole = shapes.reduce(|(rows, _), (_, columns)| (rows, columns));
            whole.filter(|size| *size != (1, 1))
        }
        Call("transpose", a) => shape(a).map(|(rows, columns)| (columns, rows)),
        _ => None,
    }
}

fn is_vector((rows, columns): (usize, usize)) -> bool {
    (rows == 1) != (columns == 1)
}

/// The dot or cross product of two vectors that stand the same way. Otherwise it is a product of
/// matrices.
pub(super) fn pair(a: &Node, b: &Node, cross: bool) -> Option<Node> {
    let size = shape(b).filter(|size| is_vector(*size))?;
    if let Dot(first, second) = &a.kind
        && cross
        && shape(second) == Some(size)
    {
        // A number cannot be the first part of a cross product, so it comes first in here.
        let inside = Node::new(Cross(second.clone(), Box::new(b.clone())));
        return Some(Node::new(Dot(first.clone(), Box::new(inside))));
    }
    if shape(a) != Some(size) {
        return None;
    }
    let (a, b) = (Box::new(a.clone()), Box::new(b.clone()));
    Some(Node::new(if cross { Cross(a, b) } else { Dot(a, b) }))
}

/// What stands on the right of `A = …`, or all of it.
pub(super) fn body(node: &Node) -> &Node {
    match &node.kind {
        Rel(Sign::Equal, left, right) if matches!(left.kind, Var(_)) => right,
        _ => node,
    }
}

pub(super) fn is_equation(node: &Node) -> bool {
    has(node) && matches!(body(node).kind, Rel(..))
}

pub(super) fn tasks(node: &Node) -> Result<Vec<Task>, String> {
    let body = body(node);
    if body.has("i") || matches!(body.kind, List(..)) {
        return Err(unknown().into());
    }
    Ok(match &body.kind {
        Grid(Fence::Bars, ..) => vec![Task::Matrix],
        Grid(_, Some(_), _) => vec![Task::Reduce],
        Grid(..) => match shape(body) {
            Some(size) if is_vector(size) => vec![Task::Transpose],
            Some((rows, columns)) if rows == columns => {
                let all = [Task::Determinant, Task::Inverse, Task::Eigen, Task::Reduce, Task::Transpose];
                all.into()
            }
            _ => vec![Task::Reduce, Task::Transpose],
        },
        Pow(a, up) if cells(a).is_some() && up.plain() == Some(Q::whole(-1)) => vec![Task::Inverse],
        _ => vec![Task::Matrix],
    })
}

pub(super) struct Turn {
    from: Id,
    to: Node,
    /// The part of it that is new and still has to be worked out.
    fresh: Node,
    what: String,
    why: String,
}

fn misfit(a: (usize, usize), b: (usize, usize)) -> Stuck {
    let said = |(rows, columns): (usize, usize)| format!(r"{rows}\times {columns}");
    tr!("solve.matrix.sizes_do_not_fit", first = said(a), second = said(b)).into()
}

pub(super) fn turned(cells: &Cells) -> Cells {
    (0..cells[0].len()).map(|j| cells.iter().map(|row| anew(&row[j])).collect()).collect()
}

/// A vector as one list.
fn flat(cells: &Cells) -> Vec<&Node> {
    cells.iter().flatten().collect()
}

/// The sum of the products of what stands at the same place.
fn dot(a: &[&Node], b: &[&Node]) -> Node {
    let all = a.iter().zip(b).map(|(a, b)| Node::product(vec![anew(a), anew(b)]));
    Node::sum(all.collect())
}

fn each(cells: &Cells, by: &dyn Fn(&Node) -> Node) -> Cells {
    cells.iter().map(|row| row.iter().map(by).collect()).collect()
}

fn less(a: Node, b: Node) -> Node {
    Node::sum(vec![a, Node::new(Neg(Box::new(b)))])
}

pub(super) fn small(cells: &Cells) -> Node {
    let of = |i: usize, j: usize| anew(&cells[i][j]);
    let times = |a: Node, b: Node| Node::product(vec![a, b]);
    less(times(of(0, 0), of(1, 1)), times(of(0, 1), of(1, 0)))
}

/// The six products of a determinant with three rows, without those with a zero.
pub(super) fn sarrus(cells: &Cells) -> Node {
    let mut all = Vec::new();
    for minus in [false, true] {
        for i in 0..3 {
            let column = |row: usize| if minus { (i + 5 - row) % 3 } else { (i + row) % 3 };
            let parts: Vec<Node> = (0..3).map(|row| anew(&cells[row][column(row)])).collect();
            if parts.iter().any(Node::is_zero) {
                continue;
            }
            let one = Node::product(parts);
            all.push(if minus { Node::new(Neg(Box::new(one))) } else { one });
        }
    }
    Node::sum(all)
}

/// The determinants of two rows that are left without the first row and a column.
fn expanded(cells: &Cells) -> Node {
    let mut all = Vec::new();
    for j in 0..3 {
        if cells[0][j].is_zero() {
            continue;
        }
        let rest = cells[1..].iter().map(|row| {
            (0..3).filter(|&own| own != j).map(|own| anew(&row[own])).collect()
        });
        let part = Node::new(Grid(Fence::Bars, None, rest.collect()));
        let one = Node::product(vec![anew(&cells[0][j]), part]);
        all.push(if j == 1 { Node::new(Neg(Box::new(one))) } else { one });
    }
    Node::sum(all)
}

/// `d, -b, -c, a`: what the inverse of two rows is, but for the determinant.
fn swapped(cells: &Cells) -> Cells {
    let of = |i: usize, j: usize| anew(&cells[i][j]);
    vec![vec![of(1, 1), of(0, 1).minus()], vec![of(1, 0).minus(), of(0, 0)]]
}

/// The first thing that can be worked out, from the inside out.
fn next(node: &Node, style: Style) -> Result<Option<Turn>, Stuck> {
    for part in node.parts() {
        // In a sum the minus is part of it, and nothing to work out before.
        let part = match &part.kind {
            Neg(a) if matches!(node.kind, Add(_)) && cells(a).is_some() => a,
            _ => part,
        };
        if has(part)
            && let Some(found) = next(part, style)?
        {
            return Ok(Some(found));
        }
    }
    let turn = |fresh: Node, what: &str, why: &str| {
        let to = fresh.clone();
        Ok(Some(Turn { from: node.id, to, fresh, what: what.into(), why: why.into() }))
    };
    match &node.kind {
        Grid(Fence::Bars, _, own) => match own.len() {
            2 => turn(small(own), tr!("solve.matrix.multiply_crosswise"), tr!("solve.matrix.down_less_up")),
            3 if style == Style::European => {
                turn(sarrus(own), tr!("solve.matrix.rule_of_sarrus"), tr!("solve.matrix.three_down_three_up"))
            }
            3 => turn(
                expanded(own),
                tr!("solve.matrix.expand_along_the_first_row"),
                tr!("solve.matrix.without_its_row_and_column"),
            ),
            _ => {
                let size = rows::determinant(own, style)?;
                turn(size, tr!("solve.matrix.work_out_the_determinant"), tr!("solve.matrix.steps_keep_the_determinant"))
            }
        },
        Add(all) if all.iter().any(|one| shape(one).is_some()) => {
            let mut sum: Option<Cells> = None;
            for one in all {
                let (minus, inside) = match &one.kind {
                    Neg(a) => (true, &**a),
                    _ => (false, one),
                };
                let own = cells(inside).ok_or(tr!("solve.matrix.a_number_and_a_matrix"))?;
                let Some(sum) = &mut sum else {
                    let first = |cell: &Node| if minus { anew(cell).minus() } else { anew(cell) };
                    sum = Some(each(own, &first));
                    continue;
                };
                if (sum.len(), sum[0].len()) != (own.len(), own[0].len()) {
                    return Err(misfit((sum.len(), sum[0].len()), (own.len(), own[0].len())));
                }
                for (row, more) in sum.iter_mut().zip(own) {
                    for (cell, more) in row.iter_mut().zip(more) {
                        let mut terms = cell.terms();
                        let more = anew(more);
                        terms.push(if minus { Node::new(Neg(Box::new(more))) } else { more });
                        *cell = Node::sum(terms);
                    }
                }
            }
            let sum = grid(sum.ok_or_else(unknown)?);
            turn(sum, tr!("solve.matrix.cell_by_cell"), tr!("solve.matrix.same_place_together"))
        }
        Neg(a) if let Some(own) = cells(a) => {
            let own = each(own, &|cell| anew(cell).minus());
            turn(grid(own), tr!("solve.matrix.multiply_every_cell"), tr!("solve.matrix.a_number_goes_everywhere"))
        }
        Mul(all) if all.iter().any(|one| shape(one).is_some()) => {
            let places: Vec<usize> = (0..all.len()).filter(|&i| cells(&all[i]).is_some()).collect();
            let (what, why, fresh, gone) = if let [i, j, ..] = places[..] {
                let (a, b) = (cells(&all[i]).ok_or_else(unknown)?, cells(&all[j]).ok_or_else(unknown)?);
                if a[0].len() != b.len() {
                    return Err(misfit((a.len(), a[0].len()), (b.len(), b[0].len())));
                }
                let mut own: Cells = (a.iter())
                    .map(|row| {
                        let row: Vec<&Node> = row.iter().collect();
                        let column = |j: usize| b.iter().map(|row| &row[j]).collect::<Vec<_>>();
                        (0..b[0].len()).map(|j| dot(&row, &column(j))).collect()
                    })
                    .collect();
                let single = own.len() == 1 && own[0].len() == 1;
                let fresh = if single { own.remove(0).remove(0) } else { grid(own) };
                let what = tr!("solve.matrix.row_times_column");
                (what, tr!("solve.matrix.every_row_meets_every_column"), fresh, vec![i, j])
            } else {
                let own = cells(&all[places[0]]).ok_or_else(unknown)?;
                let rest: Vec<&Node> = all.iter().filter(|one| cells(one).is_none()).collect();
                let scaled = |cell: &Node| {
                    let factors = rest.iter().copied().chain([cell]).map(anew);
                    Node::product(factors.collect())
                };
                let what = tr!("solve.matrix.multiply_every_cell");
                (what, tr!("solve.matrix.a_number_goes_everywhere"), grid(each(own, &scaled)), (0..all.len()).collect())
            };
            let mut left = Vec::new();
            for (i, one) in all.iter().enumerate() {
                if i == gone[0] && gone.len() == 2 {
                    left.push(fresh.clone());
                } else if !gone.contains(&i) {
                    left.push(one.clone());
                }
            }
            let to = if left.is_empty() { fresh.clone() } else { Node::product(left) };
            Ok(Some(Turn { from: node.id, to, fresh, what: what.into(), why: why.into() }))
        }
        Div(a, low) if let Some(own) = cells(a) => {
            if has(low) {
                return Err(unknown());
            }
            let own = each(own, &|cell| Node::over(anew(cell), anew(low)));
            turn(grid(own), tr!("solve.matrix.cell_by_cell"), tr!("solve.matrix.a_number_goes_everywhere"))
        }
        Pow(a, up) if let Some(own) = cells(a) => {
            let times = up.plain().filter(|q| q.is_whole() && q.top.abs() <= 12).ok_or_else(unknown)?;
            if own.len() != own[0].len() {
                return Err(misfit((own.len(), own[0].len()), (own.len(), own[0].len())));
            }
            let own = || Node { id: anew(a).id, kind: Grid(Fence::Round, None, each(own, &anew)) };
            match times.top {
                -1 => {
                    let (what, why) = (tr!("solve.matrix.use_the_inverse"), tr!("solve.matrix.the_inverse_undoes"));
                    let inverse = inverse_of(cells(a).ok_or_else(unknown)?, style)?;
                    turn(inverse, what, why)
                }
                times if times < 0 => {
                    let once = Node::power(own(), Node::whole(-1));
                    let to = Node::power(once, Node::whole(-times));
                    turn(to, tr!("solve.matrix.use_the_inverse"), tr!("solve.matrix.the_inverse_undoes"))
                }
                0 => {
                    let one = |i, j| Node::whole(i128::from(i == j));
                    let many = cells(a).map_or(0, Vec::len);
                    let one = (0..many).map(|i| (0..many).map(|j| one(i, j)).collect()).collect();
                    turn(grid(one), tr!("solve.simplify.a_power_of_0_makes_1"), tr!("solve.matrix.one_for_matrices"))
                }
                1 => turn(own(), tr!("solve.simplify.drop_the_power_of_1"), tr!("solve.simplify.one_copy_of_a_number_is_just")),
                times => {
                    let to = if times <= 3 {
                        Node::product((0..times).map(|_| own()).collect())
                    } else {
                        let square = Node::product(vec![own(), own()]);
                        let mut all = vec![Node::power(square, Node::whole(times / 2))];
                        if times % 2 == 1 {
                            all.push(own());
                        }
                        Node::product(all)
                    };
                    turn(to, tr!("solve.matrix.write_the_power_out"), tr!("solve.matrix.a_power_is_a_product"))
                }
            }
        }
        Call("transpose", a) => {
            let own = cells(a).ok_or_else(unknown)?;
            turn(grid(turned(own)), tr!("solve.matrix.turn_rows_into_columns"), tr!("solve.matrix.the_first_row_is_the_first_column"))
        }
        Call("det", a) => {
            let own = cells(a).filter(|own| own.len() == own[0].len()).ok_or_else(unknown)?;
            let bars = Node::new(Grid(Fence::Bars, None, each(own, &anew)));
            turn(bars, tr!("solve.matrix.write_the_determinant"), tr!("solve.matrix.bars_mean_the_determinant"))
        }
        Call("abs", a) if let Some(own) = cells(a) => {
            if own.len() == own[0].len() {
                let bars = Node::new(Grid(Fence::Bars, None, each(own, &anew)));
                return turn(bars, tr!("solve.matrix.write_the_determinant"), tr!("solve.matrix.bars_mean_the_determinant"));
            }
            if !is_vector((own.len(), own[0].len())) {
                return Err(unknown());
            }
            let all = flat(own).into_iter().map(|one| Node::power(anew(one), Node::whole(2)));
            let root = Node::new(Root(Box::new(Node::sum(all.collect())), 2));
            turn(root, tr!("solve.matrix.the_length_of_a_vector"), tr!("solve.matrix.pythagoras_again"))
        }
        Dot(a, b) => {
            let (a, b) = (cells(a).ok_or_else(unknown)?, cells(b).ok_or_else(unknown)?);
            turn(dot(&flat(a), &flat(b)), tr!("solve.matrix.multiply_and_add"), tr!("solve.matrix.the_dot_product"))
        }
        Cross(a, b) => {
            let own = cells(a).ok_or_else(unknown)?;
            let (a, b) = (flat(own), flat(cells(b).ok_or_else(unknown)?));
            if a.len() != 3 {
                return Err(tr!("solve.matrix.only_with_three").into());
            }
            let all: Vec<Node> = (0..3)
                .map(|i| {
                    let (j, k) = ((i + 1) % 3, (i + 2) % 3);
                    small(&vec![vec![anew(a[j]), anew(a[k])], vec![anew(b[j]), anew(b[k])]])
                })
                .collect();
            let cells = match own.len() {
                1 => vec![all],
                _ => all.into_iter().map(|one| vec![one]).collect(),
            };
            turn(grid(cells), tr!("solve.matrix.multiply_crosswise"), tr!("solve.matrix.the_cross_product"))
        }
        _ => Ok(None),
    }
}

fn inverse_of(own: &Cells, style: Style) -> Result<Node, Stuck> {
    if own.len() == 2 {
        let size = simple(&small(own), style)?;
        if size.is_zero() {
            return Err(tr!("solve.matrix.there_is_no_inverse").into());
        }
        return Ok(Node::product(vec![Node::over(Node::whole(1), size), grid(swapped(own))]));
    }
    rows::inverse_of(own)?.ok_or_else(|| tr!("solve.matrix.there_is_no_inverse").into())
}

/// Works out what a step has left to do in every cell, or in a sum of products.
fn tidy(story: &mut Story, fresh: &Node) -> Result<(), Stuck> {
    let style = story.style;
    let mut now = fresh.clone();
    let mut put = |story: &mut Story, to: Node, what: &str, why: &str| {
        let after = story.now.swapped(now.id, &to, false);
        story.add(after, Vec::new(), what, why);
        now = to;
    };
    if let Some(own) = cells(fresh) {
        let mut all = Vec::new();
        for row in own {
            all.push(row.iter().map(|cell| simple(cell, style)).collect::<Result<_, _>>()?);
        }
        let what = tr!("solve.matrix.work_out_every_cell");
        put(story, grid(all), what, tr!("solve.equation.what_is_left_is_plain_arithmetic"));
        return Ok(());
    }
    if matches!(fresh.kind, Grid(..)) || shape(fresh).is_some() {
        return Ok(());
    }
    // The small determinants of a larger one are all worked out at once.
    let mut own = fresh.clone();
    if has(&own) {
        own = own.with(&mut opened);
        put(story, own.clone(), tr!("solve.matrix.multiply_crosswise"), tr!("solve.matrix.down_less_up"));
    }
    if !matches!(own.kind, Add(_) | Neg(_) | Mul(_)) {
        return Ok(());
    }
    let factor = |part: &Node| match part.kind {
        Add(_) => simple(part, style).unwrap_or_else(|_| part.clone()),
        _ => part.clone(),
    };
    let brackets = |term: &Node| match &term.kind {
        Neg(a) => Node { id: term.id, kind: Neg(Box::new(a.with(&mut |part| factor(part)))) },
        Mul(_) => term.with(&mut |part| factor(part)),
        _ => term.clone(),
    };
    let of = |own: &Node, by: &dyn Fn(&Node) -> Node| match &own.kind {
        Add(_) => own.with(&mut |term| by(term)),
        _ => by(own),
    };
    let why = tr!("solve.equation.what_is_left_is_plain_arithmetic");
    own = of(&own, &brackets);
    put(story, own.clone(), tr!("solve.matrix.work_out_the_brackets"), why);
    own = of(&own, &|term| simple(term, style).unwrap_or_else(|_| term.clone()));
    put(story, own.clone(), tr!("solve.matrix.work_out_the_products"), why);
    put(story, simple(&own, style)?, tr!("solve.matrix.add_them_up"), why);
    Ok(())
}

fn opened(node: &Node) -> Node {
    match &node.kind {
        Grid(Fence::Bars, _, own) if own.len() == 2 => small(own),
        _ => node.with(&mut opened),
    }
}

/// Works out everything with a matrix in it.
pub(super) fn work(story: &mut Story) -> Result<(), Stuck> {
    for _ in 0..40 {
        let Some(turn) = next(&story.now, story.style)? else { break };
        let after = story.now.swapped(turn.from, &turn.to, false);
        story.add(after, Vec::new(), turn.what, turn.why);
        tidy(story, &turn.fresh)?;
        if story.now.count() > 600 {
            return Err(unknown());
        }
    }
    if !has(&story.now) {
        story.simplify()?;
    } else if !matches!(story.now.kind, Grid(..) | Rel(..)) {
        return Err(unknown());
    }
    Ok(())
}

pub(super) fn run(story: &mut Story, task: &Task) -> Result<End, Stuck> {
    // What a matrix is called has nothing to do with what comes out.
    story.now = body(&story.now).clone();
    let own = match &story.now.kind {
        Pow(a, _) => cells(a),
        _ => cells(&story.now),
    };
    let own = own.cloned();
    match task {
        Task::Matrix => {
            if let Grid(Fence::Bars, _, own) = &story.now.kind
                && own.len() > 3
            {
                return rows::triangle(story, &own.clone());
            }
            work(story)?;
        }
        Task::Transpose => {
            let after = grid(turned(&own.ok_or_else(unknown)?));
            let what = tr!("solve.matrix.turn_rows_into_columns");
            story.add(after, Vec::new(), what, tr!("solve.matrix.the_first_row_is_the_first_column"));
        }
        Task::Determinant => {
            let own = own.ok_or_else(unknown)?;
            let bars = Node::new(Grid(Fence::Bars, None, own.clone()));
            let what = tr!("solve.matrix.write_the_determinant");
            story.add(bars, Vec::new(), what, tr!("solve.matrix.bars_mean_the_determinant"));
            if own.len() > 3 {
                return rows::triangle(story, &own);
            }
            work(story)?;
        }
        Task::Inverse => {
            let own = own.filter(|own| own.len() == own[0].len()).ok_or_else(unknown)?;
            let plain = rows::numbers(&own).is_some();
            if own.len() > 2 || plain && story.style == Style::European {
                return rows::inverse(story, &own);
            }
            let size = simple(&small(&own), story.style)?;
            if size.is_zero() {
                let bars = Node::new(Grid(Fence::Bars, None, own));
                let what = tr!("solve.matrix.write_the_determinant");
                story.add(bars, Vec::new(), what, tr!("solve.matrix.bars_mean_the_determinant"));
                work(story)?;
                return Ok(End::Never(tr!("solve.matrix.there_is_no_inverse").into()));
            }
            let share = |low: Node| Node::over(Node::whole(1), low);
            let turned = grid(swapped(&own));
            story.add(
                Node::product(vec![share(small(&own)), turned.clone()]),
                Vec::new(),
                tr!("solve.matrix.formula_for_the_inverse"),
                tr!("solve.matrix.swap_and_turn"),
            );
            story.add(
                Node::product(vec![share(size.clone()), turned]),
                Vec::new(),
                tr!("solve.matrix.work_out_the_determinant"),
                tr!("solve.matrix.down_less_up"),
            );
            work(story)?;
            if size.plain().is_none() {
                let note = tr!("solve.matrix.as_long_as_not_zero", term = story.tex(&size));
                return Ok(End::Done(Some(note)));
            }
        }
        Task::Reduce => return rows::reduce(story, &own.ok_or_else(unknown)?),
        Task::Eigen => return super::eigen::values(story, &own.ok_or_else(unknown)?),
        _ => return Err(unknown()),
    }
    Ok(End::Done(None))
}

/// The equations that an equation of matrices stands for, one for each cell.
pub(super) fn equations(node: &Node, style: Style) -> Result<(Story, Node), Stuck> {
    let mut story = Story::new(node, style);
    work(&mut story)?;
    let (Sign::Equal, left, right) = story.now.sides().ok_or_else(unknown)? else {
        return Err(unknown());
    };
    let (a, b) = (cells(left).ok_or_else(unknown)?, cells(right).ok_or_else(unknown)?);
    if (a.len(), a[0].len()) != (b.len(), b[0].len()) {
        return Err(misfit((a.len(), a[0].len()), (b.len(), b[0].len())));
    }
    let mut lines: Vec<Node> = (flat(a).into_iter().zip(flat(b)))
        .filter(|(a, b)| a.key() != b.key())
        .map(|(a, b)| Node::rel(Sign::Equal, a.clone(), b.clone()))
        .collect();
    let system = match lines.len() {
        0 => return Err(unknown()),
        1 => lines.remove(0),
        _ => Node::new(List(Joint::Stack, lines)),
    };
    if grids::same_equations(node, &system) != Some(true) {
        return Err(label(FAILED).into());
    }
    story.add(
        system.clone(),
        Vec::new(),
        tr!("solve.matrix.one_equation_for_each_row"),
        tr!("solve.matrix.equal_in_every_cell"),
    );
    Ok((story, system))
}
