//! Linear differential equations of the second order in which every derivative has a plain number.

use super::area;
use super::branch::put;
use super::check::{found, same};
use super::differential::{integrated, mark, run, unknown};
use super::equation::{LARGE, is, is_equal};
use super::fractions::solved;
use super::node::Kind::*;
use super::node::{Joint, Node, Q};
use super::simplify::{Stuck, anew, simple};
use super::term::{Term, powers, sum};
use super::{Story, Style, Task};
use crate::interface::i18n::label;

const FIRST: &str = "C_{1}";
const SECOND: &str = "C_{2}";

/// `x^n e^{kx}` times a cosine, or a sine if `sine`, of `wx`.
#[derive(Clone, Copy)]
struct Wave {
    count: Q,
    power: usize,
    grows: Q,
    turns: Q,
    sine: bool,
}

/// What is in front of `x^n e^{kx} cos(wx)` and `x^n e^{kx} sin(wx)`, for every `n`.
type Space = Vec<[Q; 2]>;

pub(super) fn solve(story: &mut Story, name: &str, letter: &str) -> Result<Option<String>, Stuck> {
    let style = story.style;
    let (_, left, right) = story.now.sides().ok_or_else(unknown)?;
    let whole = Node::sum(vec![left.clone(), right.clone().minus()]);
    // What is left with one of them being 1 and the others 0 is the number in front of it.
    let with = |one: Option<usize>| {
        let mut own = whole.clone();
        for order in 0..3 {
            let to = Node::whole(i128::from(one == Some(order)));
            own = anew(&put(&own, &Node::var(mark(name, order)).key(), &to));
        }
        simple(&own, style)
    };
    let zero = with(None)?;
    let mut counts = Vec::new();
    for order in 0..3 {
        counts.push(simple(&Node::sum(vec![with(Some(order))?, anew(&zero).minus()]), style)?);
    }
    let rest = simple(&anew(&zero).minus(), style)?;
    let parts = (0..3).rev().map(|order| Node::product(vec![anew(&counts[order]), Node::var(mark(name, order))]));
    let side = simple(&Node::sum(parts.collect()), style)?;
    let straight = Node::sum(vec![anew(&side), anew(&rest).minus()]);
    if same(&whole, &straight) != Some(true) || counts.iter().any(|own| own.has(letter)) {
        return Err(unknown());
    }
    if counts[1].is_zero() && counts[0].is_zero() {
        return twice(story, name, letter, &simple(&Node::over(rest, anew(&counts[2])), style)?);
    }
    let ordered = |order: usize| match counts[order].plain() {
        Some(q) => Term { count: q, decimal: false, bases: vec![(Node::var(mark(name, order)), 1)] }.node(),
        None => Node::product(vec![anew(&counts[order]), Node::var(mark(name, order))]),
    };
    let there = (0..3).rev().filter(|&order| !counts[order].is_zero());
    let written = Node::sum(there.map(ordered).collect());
    story.add(
        is_equal(written, anew(&rest)),
        Vec::new(),
        tr!("solve.differential.put_it_in_order"),
        tr!("solve.differential.this_is_a_linear_equation"),
    );
    let numbers: Option<Vec<Q>> = counts.iter().map(Node::plain).collect();
    let Some(numbers) = numbers else {
        return letters(story, name, letter, &counts, &rest);
    };
    let free = homogeneous(story, name, letter, &numbers, !rest.is_zero())?;
    if rest.is_zero() {
        return Ok(None);
    }
    let mut all = free.terms();
    let groups = grouped(&rest, letter).ok_or_else(unknown)?;
    let many = groups.len();
    for (i, group) in groups.into_iter().enumerate() {
        let name = if many == 1 { format!("{name}_{{p}}") } else { format!("{name}_{{p{}}}", i + 1) };
        all.extend(particular(story, &name, letter, &numbers, &group)?.terms());
    }
    story.add(
        is(name, Node::sum(all.iter().map(anew).collect())),
        Vec::new(),
        tr!("solve.differential.add_both_parts"),
        tr!("solve.differential.why_both_parts"),
    );
    Ok(None)
}

/// `y'' = f(x)`.
fn twice(story: &mut Story, name: &str, letter: &str, rest: &Node) -> Result<Option<String>, Stuck> {
    let style = story.style;
    let own = mark(name, 2);
    story.add(
        is(&own, anew(rest)),
        Vec::new(),
        tr!("solve.complex.get_the_letter_alone"),
        tr!("solve.differential.then_integrate_twice"),
    );
    let mut now = anew(rest);
    for (order, constant) in [(1, FIRST), (0, SECOND)] {
        let own = mark(name, order);
        story.add(
            is(&own, area::of(anew(&now), letter)),
            Vec::new(),
            tr!("solve.differential.integrate_both_sides"),
            tr!("solve.differential.the_integral_undoes_the_slope"),
        );
        let whole = integrated(story, &now, letter, &|after| is(&own, after))?;
        now = Node::sum([simple(&whole, style)?.terms(), vec![Node::var(constant)]].concat());
        if whole.is_zero() {
            now = Node::var(constant);
        }
        story.add(
            is(&own, now.clone()),
            Vec::new(),
            tr!("solve.area.add_a_constant"),
            tr!("solve.area.a_constant_has_no_slope"),
        );
    }
    Ok(None)
}

fn grown(up: &Node, letter: &str) -> Option<Node> {
    if up.is_zero() {
        return None;
    }
    let up = Node::product(vec![anew(up), Node::var(letter)]);
    let up = Term::of(&up).map_or(up, |term| anew(&term.node()));
    Some(Node::power(Node::new(Fixed("e", std::f64::consts::E)), up))
}

fn wave(name: &'static str, turns: &Node, letter: &str) -> Node {
    let inside = Node::product(vec![anew(turns), Node::var(letter)]);
    let inside = Term::of(&inside).map_or(inside, |term| anew(&term.node()));
    Node::new(Call(name, Box::new(inside)))
}

fn both_waves(turns: &Node, letter: &str) -> Node {
    let part = |constant: &str, name| Node::product(vec![Node::var(constant), wave(name, turns, letter)]);
    Node::sum(vec![part(FIRST, "cos"), part(SECOND, "sin")])
}

fn product(all: Vec<Option<Node>>) -> Node {
    Node::product(all.into_iter().flatten().collect())
}

/// What solves the equation with nothing on its right side.
fn homogeneous(
    story: &mut Story,
    name: &str,
    letter: &str,
    numbers: &[Q],
    more: bool,
) -> Result<Node, Stuck> {
    let style = story.style;
    let own = match style {
        Style::European => r"\lambda",
        Style::American => "r",
    };
    let line = is_equal(sum(numbers, own, false), Node::whole(0));
    story.add(
        line.clone(),
        Vec::new(),
        tr!("solve.differential.the_characteristic_equation", letter = own),
        tr!("solve.differential.try_a_power_of_e", name = name, letter = own, variable = letter),
    );
    let four = numbers[0].times(numbers[2]).and_then(|q| q.times(Q::whole(4))).ok_or(label(LARGE))?;
    let size = numbers[1].times(numbers[1]).and_then(|q| q.plus(four.minus())).ok_or(label(LARGE))?;
    let task = if size.top < 0 { Task::Roots(own.into()) } else { Task::Solve(own.into()) };
    run(story, &line, &task)?;
    let values = found(&story.now).ok_or_else(unknown)?;
    let title = if more { format!("{name}_{{h}}") } else { name.into() };
    let (after, why) = if size.top < 0 {
        let value = simple(&values[0], style)?;
        let [real, turns] = super::complex::standard(&value, style).ok_or_else(unknown)?;
        let turns = match turns.value(&|_| None) {
            Some(size) if size < 0.0 => simple(&turns.minus(), style)?,
            _ => turns,
        };
        let after = product(vec![grown(&real, letter), Some(both_waves(&turns, letter))]);
        (after, tr!("solve.differential.waves_from_i"))
    } else if size.top == 0 {
        let value = simple(&values[0], style)?;
        let line = Node::product(vec![Node::var(SECOND), Node::var(letter)]);
        let line = Node::sum(vec![Node::var(FIRST), line]);
        (product(vec![Some(line), grown(&value, letter)]), tr!("solve.differential.a_double_value"))
    } else {
        let mut parts = Vec::new();
        for (constant, value) in [FIRST, SECOND].into_iter().zip(&values) {
            let value = simple(value, style)?;
            parts.push(product(vec![Some(Node::var(constant)), grown(&value, letter)]));
        }
        if parts.len() != 2 {
            return Err(unknown());
        }
        (Node::sum(parts), tr!("solve.differential.one_for_each_value"))
    };
    story.add(is(&title, after.clone()), Vec::new(), tr!("solve.differential.write_the_solution"), why);
    Ok(after)
}

/// `y''+ω²y=0`, the only one with a letter in front whose answer does not depend on its sign.
fn letters(story: &mut Story, name: &str, letter: &str, counts: &[Node], rest: &Node) -> Result<Option<String>, Stuck> {
    let style = story.style;
    let share = simple(&Node::over(anew(&counts[0]), anew(&counts[2])), style)?;
    let term = Term::of(&share).ok_or_else(unknown)?;
    let root = term.count.root(2).filter(|q| q.top > 0);
    let even = term.bases.iter().all(|(_, times)| times % 2 == 0);
    let (Some(root), true, true, true) = (root, even, counts[1].is_zero(), rest.is_zero()) else {
        return Err(unknown());
    };
    let bases = term.bases.iter().map(|(base, times)| (base.clone(), times / 2)).collect();
    let turns = Term { count: root, decimal: false, bases }.node();
    story.add(
        is(name, both_waves(&turns, letter)),
        Vec::new(),
        tr!("solve.differential.write_the_solution"),
        tr!("solve.differential.this_is_a_vibration"),
    );
    Ok(None)
}

/// A term as a power times an exponential times a wave.
fn read(node: &Node, letter: &str) -> Option<Wave> {
    let one = Wave { count: Q::ONE, power: 0, grows: Q::ZERO, turns: Q::ZERO, sine: false };
    let slope = |inside: &Node| match powers(inside, letter)?[..] {
        [Q::ZERO, by] => Some(by),
        _ => None,
    };
    let join = |a: Wave, b: Wave| {
        if a.turns != Q::ZERO && b.turns != Q::ZERO {
            return None;
        }
        let (turns, sine) = if a.turns == Q::ZERO { (b.turns, b.sine) } else { (a.turns, a.sine) };
        Some(Wave {
            count: a.count.times(b.count)?,
            power: a.power + b.power,
            grows: a.grows.plus(b.grows)?,
            turns,
            sine,
        })
    };
    if let Some(count) = node.plain() {
        return Some(Wave { count, ..one });
    }
    match &node.kind {
        Neg(a) => {
            let own = read(a, letter)?;
            Some(Wave { count: own.count.minus(), ..own })
        }
        Mul(all) => all.iter().try_fold(one, |all, factor| join(all, read(factor, letter)?)),
        Div(a, b) => {
            let low = read(b, letter).filter(|low| low.power == 0 && low.turns == Q::ZERO)?;
            let count = Q::ONE.over(low.count)?;
            join(read(a, letter)?, Wave { count, grows: low.grows.minus(), ..one })
        }
        Var(own) if own == letter => Some(Wave { power: 1, ..one }),
        Pow(base, up) if matches!(base.kind, Fixed("e", _)) => Some(Wave { grows: slope(up)?, ..one }),
        Pow(base, up) if super::alone(base, letter) => {
            let power = up.plain().filter(|q| q.is_whole() && (0..=6).contains(&q.top))?;
            Some(Wave { power: power.top as usize, ..one })
        }
        Call(name @ ("sin" | "cos"), a) => {
            let turns = slope(a)?;
            let sine = *name == "sin";
            let count = if sine && turns.top < 0 { Q::ONE.minus() } else { Q::ONE };
            let turns = if turns.top < 0 { turns.minus() } else { turns };
            Some(Wave { count, turns, sine, ..one })
        }
        _ => None,
    }
}

/// What grows and turns alike belongs together.
fn grouped(rest: &Node, letter: &str) -> Option<Vec<(Q, Q, Space)>> {
    let mut all: Vec<(Q, Q, Space)> = Vec::new();
    for term in rest.terms() {
        let own = read(&term, letter)?;
        let at = all.iter().position(|(grows, turns, _)| (*grows, *turns) == (own.grows, own.turns));
        let at = at.unwrap_or_else(|| {
            all.push((own.grows, own.turns, Vec::new()));
            all.len() - 1
        });
        let space = &mut all[at].2;
        space.resize(space.len().max(own.power + 1), [Q::ZERO; 2]);
        let cell = &mut space[own.power][usize::from(own.sine)];
        *cell = cell.plus(own.count)?;
    }
    Some(all)
}

fn sloped(space: &Space, grows: Q, turns: Q) -> Option<Space> {
    let mut all = vec![[Q::ZERO; 2]; space.len()];
    for (n, [cos, sin]) in space.iter().enumerate() {
        if n > 0 {
            let by = Q::whole(n as i128);
            all[n - 1][0] = all[n - 1][0].plus(cos.times(by)?)?;
            all[n - 1][1] = all[n - 1][1].plus(sin.times(by)?)?;
        }
        all[n][0] = all[n][0].plus(cos.times(grows)?)?.plus(sin.times(turns)?)?;
        all[n][1] = all[n][1].plus(sin.times(grows)?)?.plus(cos.times(turns)?.minus())?;
    }
    Some(all)
}

/// The left side of the equation with something in it.
fn put_in(space: &Space, numbers: &[Q], grows: Q, turns: Q) -> Option<Space> {
    let once = sloped(space, grows, turns)?;
    let twice = sloped(&once, grows, turns)?;
    let cell = |n: usize, i: usize| {
        let parts = [space[n][i], once[n][i], twice[n][i]];
        parts.iter().zip(numbers).try_fold(Q::ZERO, |sum, (q, by)| sum.plus(q.times(*by)?))
    };
    (0..space.len()).map(|n| Some([cell(n, 0)?, cell(n, 1)?])).collect()
}

/// One solution of the whole equation, by writing it like its right side with numbers still to find.
fn particular(
    story: &mut Story,
    name: &str,
    letter: &str,
    numbers: &[Q],
    (grows, turns, rest): &(Q, Q, Space),
) -> Result<Node, Stuck> {
    let style = story.style;
    let large = || -> Stuck { label(LARGE).into() };
    let (grows, turns) = (*grows, *turns);
    let waves = if turns == Q::ZERO { 1 } else { 2 };
    let single = |n: usize, i: usize, many: usize| {
        let mut space = vec![[Q::ZERO; 2]; many];
        space[n][i] = Q::ONE;
        space
    };
    // What the equation turns into nothing needs one more power of the letter.
    let mut more = 0;
    while more < 2 {
        let own = put_in(&single(more, 0, more + 1), numbers, grows, turns).ok_or_else(large)?;
        if own.iter().flatten().any(|q| *q != Q::ZERO) {
            break;
        }
        more += 1;
    }
    let many = rest.len() + more;
    let places: Vec<(usize, usize)> = (0..waves)
        .flat_map(|i| (more..many).rev().map(move |n| (n, i)))
        .collect();
    let names = ["A", "B", "D", "F", "G", "H", "K", "L", "M", "N", "P", "Q", "R", "S"];
    if places.len() > names.len() {
        return Err(unknown());
    }
    let mut columns = Vec::new();
    for (n, i) in &places {
        columns.push(put_in(&single(*n, *i, many), numbers, grows, turns).ok_or_else(large)?);
    }
    let mut rows = Vec::new();
    for i in 0..waves {
        for n in (0..many).rev() {
            let mut row: Vec<Q> = columns.iter().map(|own| own[n][i]).collect();
            row.push(rest.get(n).map_or(Q::ZERO, |own| own[i]));
            if row.iter().any(|q| *q != Q::ZERO) {
                rows.push(row);
            }
        }
    }
    if rows.len() != places.len() {
        return Err(unknown());
    }
    // One sum of powers for each wave, with these numbers in front.
    let shaped = |values: &[Node], more: usize| {
        let power = |n: usize| match n {
            0 => None,
            1 => Some(Node::var(letter)),
            _ => Some(Node::power(Node::var(letter), Node::whole(n as i128))),
        };
        let line = |i: usize| {
            let own = places.iter().zip(values).filter(|((_, wave), _)| *wave == i);
            let terms = own.map(|((n, _), value)| product(vec![Some(anew(value)), power(n - more)]));
            Node::sum(terms.collect())
        };
        let turns = Node::number(turns, false);
        let inside = if waves == 1 {
            line(0)
        } else {
            let part = |i, name| Node::product(vec![line(i), wave(name, &turns, letter)]);
            Node::sum(vec![part(0, "cos"), part(1, "sin")])
        };
        if let ([(n, _)], [value], 1) = (&places[..], values, waves)
            && more > 0
        {
            return product(vec![Some(anew(value)), power(*n), grown(&Node::number(grows, false), letter)]);
        }
        product(vec![power(more), Some(inside), grown(&Node::number(grows, false), letter)])
    };
    let open: Vec<Node> = names[..places.len()].iter().map(|name| Node::var(*name)).collect();
    let why = if more == 0 {
        tr!("solve.differential.like_the_right_side")
    } else {
        tr!("solve.differential.like_it_but_one_power_more")
    };
    story.add(
        is(name, shaped(&open, more)),
        Vec::new(),
        tr!("solve.differential.guess_the_shape"),
        why,
    );
    let lines: Vec<Node> = rows
        .iter()
        .map(|row| {
            let terms = row.iter().zip(&open).filter(|(q, _)| **q != Q::ZERO).map(|(q, own)| {
                Term { count: *q, decimal: false, bases: vec![(own.clone(), 1)] }.node()
            });
            is_equal(anew(&Node::sum(terms.collect())), Node::number(row[places.len()], false))
        })
        .collect();
    let lines = match &lines[..] {
        [one] => one.clone(),
        _ => Node::new(List(Joint::Stack, lines)),
    };
    story.add(
        lines,
        Vec::new(),
        tr!("solve.differential.put_it_into_the_equation"),
        tr!("solve.differential.compare_what_is_in_front"),
    );
    let values = solved(rows).ok_or_else(unknown)?;
    let values: Vec<Node> = values.into_iter().map(|q| Node::number(q, false)).collect();
    let after = simple(&shaped(&values, more), style)?;
    story.add(
        is(name, after.clone()),
        Vec::new(),
        tr!("solve.differential.solve_for_the_numbers"),
        tr!("solve.differential.one_solution_is_enough"),
    );
    Ok(after)
}
