//! Differential equations: what is asked, those of the first order, and the constants from values that
//! are given.

use super::area;
use super::branch::put;
use super::check::{found, same};
use super::equation::{is, is_equal};
use super::exponents::logged;
use super::node::Kind::*;
use super::node::{Joint, Node, Q, Sign};
use super::simplify::{Stuck, anew, simple};
use super::term::{Term, powers};
use super::{Change, End, Story, Style, Task, UNKNOWN, alone, by_rules, read, second_order, slope};
use crate::interface::i18n::label;

pub(super) fn unknown() -> Stuck {
    label(UNKNOWN).into()
}

/// A value the function or one of its derivatives has at some place.
pub(super) struct Given {
    pub(super) order: usize,
    pub(super) place: Node,
    pub(super) value: Node,
}

/// The function with so many marks.
pub(super) fn mark(name: &str, order: usize) -> String {
    format!("{name}{}", "'".repeat(order))
}

/// The equation, and the values that are given with it.
pub(super) fn parts(problem: &Node, name: &str) -> Option<(Node, Vec<Given>)> {
    let lines = match &problem.kind {
        List(_, all) => all.iter().collect(),
        _ => vec![problem],
    };
    let mut equation = None;
    let mut given = Vec::new();
    for line in lines {
        let (Sign::Equal, left, right) = line.sides()? else { return None };
        let at = match &left.kind {
            Var(own) => own.strip_prefix(name).and_then(|rest| {
                let order = rest.chars().take_while(|c| *c == '\'').count();
                let place = rest[order..].strip_prefix('(')?.strip_suffix(')')?;
                Some((order, read::read(place, Style::American).ok()?.node))
            }),
            _ => None,
        };
        match at {
            Some((order, place)) => given.push(Given { order, place, value: right.clone() }),
            None if equation.is_none() => equation = Some(line.clone()),
            None => return None,
        }
    }
    Some((equation?, given))
}

pub(super) fn order(equation: &Node, name: &str) -> usize {
    (0..=6).rev().find(|order| equation.has(&mark(name, *order))).unwrap_or(0)
}

/// Solves a line of its own on the way, with all its steps.
pub(super) fn run(story: &mut Story, line: &Node, task: &Task) -> Result<End, Stuck> {
    let (own, end) = by_rules(&read::Given::of(line.clone()), task, story.style)?;
    for change in own.all {
        story.push(change);
    }
    Ok(end)
}

/// Whether a line only says what a letter is.
fn is_done(line: &Node, name: &str) -> bool {
    line.sides().is_some_and(|(_, left, right)| alone(left, name) && !right.has(name))
}

/// Integrates, with every step as a part of some line.
pub(super) fn integrated(
    story: &mut Story,
    inside: &Node,
    letter: &str,
    line: &dyn Fn(Node) -> Node,
) -> Result<Node, Stuck> {
    let mut own = Story::new(&area::of(anew(inside), letter), story.style);
    area::whole(&mut own, letter)?;
    for change in own.all {
        story.push(Change { after: line(change.after), ..change });
    }
    Ok(own.now)
}

/// The same without showing how.
fn integral(inside: &Node, letter: &str, style: Style) -> Result<Node, Stuck> {
    let mut own = Story::new(&area::of(anew(inside), letter), style);
    area::whole(&mut own, letter)?;
    Ok(own.now)
}

fn times(a: &Node, b: &Node) -> Node {
    Node::product(vec![anew(a), anew(b)])
}

/// `e` to the power of something, where a logarithm in it becomes a power. The sign inside of it is
/// left to the constant.
fn raised(up: &Node, style: Style) -> Result<Node, Stuck> {
    let mut rest = Vec::new();
    let mut all = Vec::new();
    for term in up.terms() {
        let own = Term::of(&term).filter(|own| own.bases.len() == 1 && own.bases[0].1 == 1);
        let log = own.as_ref().and_then(|own| {
            let (base, inside) = logged(&own.bases[0].0)?;
            matches!(base.kind, Fixed("e", _)).then_some((own.count, inside))
        });
        let Some((count, inside)) = log else {
            rest.push(anew(&term));
            continue;
        };
        let inside = match &inside.kind {
            Call("abs", a) => a,
            _ => inside,
        };
        all.push(match count {
            Q::ONE => anew(inside),
            _ => Node::power(anew(inside), Node::number(count, false)),
        });
    }
    if !rest.is_empty() {
        let e = Node::new(Fixed("e", std::f64::consts::E));
        all.push(Node::power(e, Node::sum(rest)));
    }
    simple(&Node::product(all), style)
}

/// The powers of `e` in every term put together into one.
fn together(node: &Node, style: Style) -> Result<Node, Stuck> {
    fn pull(node: &Node, below: bool, ups: &mut Vec<Node>) -> Node {
        match &node.kind {
            Pow(base, up) if matches!(base.kind, Fixed("e", _)) => {
                ups.push(if below { anew(up).minus() } else { anew(up) });
                Node::whole(1)
            }
            Mul(_) | Neg(_) => node.with(&mut |part| pull(part, below, ups)),
            Div(a, b) => Node::over(pull(a, below, ups), pull(b, !below, ups)),
            _ => node.clone(),
        }
    }
    let open = simple(node, style)?;
    let mut all = Vec::new();
    for term in open.terms() {
        let mut ups = Vec::new();
        let rest = pull(&term, false, &mut ups);
        let mut own = vec![simple(&rest, style)?];
        let up = simple(&Node::sum(ups), style)?;
        if !up.is_zero() {
            own.push(Node::power(Node::new(Fixed("e", std::f64::consts::E)), up));
        }
        all.push(simple(&Node::product(own), style)?);
    }
    Ok(Node::sum(all))
}

/// What a line is with something in the place of a letter.
fn at(node: &Node, name: &str, value: &Node) -> Node {
    anew(&put(node, &Node::var(name).key(), value))
}

/// `a` and `b` if something is `a·y+b`.
fn straight(node: &Node, name: &str, style: Style) -> Option<[Node; 2]> {
    let of = |i: i128| simple(&at(node, name, &Node::whole(i)), style).ok();
    let zero = of(0)?;
    let slope = simple(&Node::sum(vec![of(1)?, anew(&zero).minus()]), style).ok()?;
    let mut own = Story::new(&Node::new(Slope(Box::new(anew(node)), name.into(), false)), style);
    let shorter = slope::differentiate(&mut own, name).ok().and_then(|_| simple(&own.now, style).ok());
    let slope = match shorter {
        Some(own) if !own.has(name) && own.count() < slope.count() => own,
        _ => slope,
    };
    let line = Node::sum(vec![times(&slope, &Node::var(name)), anew(&zero)]);
    (same(node, &line) == Some(true)).then_some([slope, zero])
}

/// A part with only the letter and one with only the function, if something is a product of them.
fn apart(node: &Node, name: &str, letter: &str, style: Style) -> Option<[Node; 2]> {
    if !node.has(letter) {
        return Some([Node::whole(1), node.clone()]);
    }
    let mut best: Option<[Node; 2]> = None;
    for x in 0..3 {
        for y in 0..3 {
            let (x, y) = (Node::whole(x), Node::whole(y));
            let own = || {
                let first = simple(&at(node, name, &y), style).ok()?;
                let scale = simple(&at(&first, letter, &x), style).ok()?;
                if scale.is_zero() {
                    return None;
                }
                let second = Node::over(at(node, letter, &x), scale);
                Some([first, simple(&second, style).ok()?])
            };
            let Some(own) = own() else { continue };
            let size = |all: &[Node; 2]| all[0].count() + all[1].count();
            if same(node, &times(&own[0], &own[1])) == Some(true)
                && best.as_ref().is_none_or(|best| size(&own) < size(best))
            {
                best = Some(own);
            }
        }
    }
    best
}

pub(super) fn solve(story: &mut Story, name: &str, letter: &str) -> Result<End, Stuck> {
    let (equation, given) = parts(&story.now, name).ok_or_else(unknown)?;
    // These are the names of what is still free in the answer.
    if equation.letters().iter().any(|own| own.starts_with('C')) {
        return Err(unknown());
    }
    let many = order(&equation, name);
    if !given.is_empty() {
        if given.len() != many || given.iter().any(|one| one.order >= many) {
            return Err(tr!("solve.differential.as_many_values_as_the_order").into());
        }
        story.add(
            equation,
            Vec::new(),
            tr!("solve.differential.solve_it_in_general_first"),
            tr!("solve.differential.the_values_come_last"),
        );
    }
    let mut note = match many {
        1 => first(story, name, letter)?,
        2 => second_order::solve(story, name, letter)?,
        _ => return Err(unknown()),
    };
    if !given.is_empty() {
        settle(story, name, letter, &given)?;
        note = None;
    }
    Ok(End::Done(note))
}

fn plus_constant(node: &Node) -> Node {
    let mut all = node.terms();
    all.retain(|term| !term.is_zero());
    all.push(Node::var("C"));
    Node::sum(all)
}

fn first(story: &mut Story, name: &str, letter: &str) -> Result<Option<String>, Stuck> {
    let style = story.style;
    let own = mark(name, 1);
    if let Some([slope, rest]) = standard(&story.now, name, style) {
        return linear(story, name, letter, &slope, &rest).map(|()| None);
    }
    if !is_done(&story.now, &own) {
        let line = story.now.clone();
        run(story, &line, &Task::Solve(own.clone()))?;
    }
    if !is_done(&story.now, &own) {
        return Err(unknown());
    }
    let (_, _, right) = story.now.sides().ok_or_else(unknown)?;
    let right = right.clone();
    if !right.has(name) {
        story.add(
            is(name, area::of(anew(&right), letter)),
            Vec::new(),
            tr!("solve.differential.integrate_both_sides"),
            tr!("solve.differential.the_integral_undoes_the_slope"),
        );
        let whole = integrated(story, &right, letter, &|after| is(name, after))?;
        story.add(
            is(name, plus_constant(&whole)),
            Vec::new(),
            tr!("solve.area.add_a_constant"),
            tr!("solve.area.a_constant_has_no_slope"),
        );
        return Ok(None);
    }
    separated(story, name, letter, &right)
}

/// `a` and `b` if an equation says that `y'` is `a·y+b`, with neither of them being nothing.
fn standard(line: &Node, name: &str, style: Style) -> Option<[Node; 2]> {
    let (_, left, right) = line.sides()?;
    let own = mark(name, 1);
    let whole = Node::sum(vec![left.clone(), right.clone().minus()]);
    let [count, others] = straight(&whole, &own, style)?;
    if count.has(name) {
        return None;
    }
    let share = Node::over(others.minus(), anew(&count));
    let [slope, rest] = straight(&simple(&share, style).ok()?, name, style)?;
    (!slope.is_zero() && !rest.is_zero()).then_some([slope, rest])
}

/// `y' = g(x)·h(y)`: everything with `y` goes to one side.
fn separated(story: &mut Story, name: &str, letter: &str, right: &Node) -> Result<Option<String>, Stuck> {
    let style = story.style;
    let [ours, theirs] = match straight(right, name, style) {
        Some([slope, _]) if !slope.has(name) => [slope, Node::var(name)],
        _ => apart(right, name, letter, style).ok_or_else(unknown)?,
    };
    let below = together(&Node::over(Node::whole(1), anew(&theirs)), style)?;
    let side = area::of(anew(&ours), letter);
    story.add(
        is_equal(area::of(anew(&below), name), anew(&side)),
        Vec::new(),
        tr!("solve.differential.separate_the_letters", name = name, letter = letter),
        tr!("solve.differential.the_slope_is_a_fraction", name = name, letter = letter),
    );
    let left = integrated(story, &below, name, &|after| is_equal(after, anew(&side)))?;
    let whole = integrated(story, &ours, letter, &|after| is_equal(anew(&left), after))?;
    story.add(
        is_equal(anew(&left), plus_constant(&whole)),
        Vec::new(),
        tr!("solve.area.add_a_constant"),
        tr!("solve.differential.one_constant_is_enough"),
    );
    let logs: Option<Vec<(Q, Vec<Q>)>> = (left.terms().iter())
        .map(|term| {
            let own = Term::of(term).filter(|own| own.bases.len() == 1 && own.bases[0].1 == 1)?;
            let (_, inside) = logged(&own.bases[0].0)?;
            let inside = match &inside.kind {
                Call("abs", a) => a,
                _ => inside,
            };
            Some((own.count, powers(inside, name).filter(|all| all.len() == 2)?))
        })
        .collect();
    let grown = |count: Q| -> Result<Node, Stuck> {
        let up = simple(&Node::over(anew(&whole), Node::number(count, false)), style)?;
        Ok(times(&Node::var("C"), &raised(&up, style)?))
    };
    let number = |q: Q| Node::number(q, false);
    let (what, why) = (
        tr!("solve.differential.undo_the_logarithm"),
        tr!("solve.differential.the_constant_becomes_a_factor"),
    );
    let after = match logs.as_deref() {
        Some([(count, one)]) => {
            let grown = grown(*count)?;
            let top = Node::sum(vec![grown.clone(), number(one[0].minus())]);
            story.add(is_equal(super::term::sum(one, name, false), grown), Vec::new(), what, why);
            Node::over(top, number(one[1]))
        }
        Some([(count, one), (other, two)]) if *other == count.minus() => {
            let grown = grown(*count)?;
            let line = |all: &[Q]| super::term::sum(all, name, false);
            story.add(is_equal(Node::over(line(one), line(two)), grown.clone()), Vec::new(), what, why);
            // Whichever side it is taken to, what is above should not begin with a minus.
            let sign = if two[0].top > 0 { Q::ONE } else { Q::ONE.minus() };
            let own = |q: Q| number(q.times(sign).unwrap_or(q));
            let part = |q: Q| Node::product(vec![own(q), anew(&grown)]);
            let top = Node::sum(vec![part(two[0]), own(one[0].minus())]);
            let mut low = vec![part(two[1].minus()), own(one[1])];
            if two[1].minus().times(sign).is_some_and(|q| q.top < 0) {
                low.reverse();
            }
            Node::over(top, Node::sum(low))
        }
        _ => {
            let line = story.now.clone();
            if !undone(story, &left, &whole, name)? && !is_done(&line, name) {
                run(story, &line, &Task::Solve(name.into()))?;
            }
            return Ok(resting(&theirs, name, story));
        }
    };
    story.add(
        is(name, simple(&after, style)?),
        Vec::new(),
        tr!("solve.complex.get_the_letter_alone"),
        tr!("solve.equation.what_is_left_is_plain_arithmetic"),
    );
    Ok(if alone(&theirs, name) { None } else { resting(&theirs, name, story) })
}

/// Gets the function out of a power, an arctangent or an exponent, if it is only in there.
fn undone(story: &mut Story, left: &Node, whole: &Node, name: &str) -> Result<bool, Stuck> {
    let style = story.style;
    let Some(own) = Term::of(left).filter(|own| own.bases.len() == 1) else { return Ok(false) };
    let (base, times) = &own.bases[0];
    let straight = |inside: &Node| powers(inside, name).filter(|all| all.len() == 2);
    let size = u32::try_from(times.unsigned_abs()).unwrap_or(0);
    let (inside, back): (_, Box<dyn Fn(Node) -> Node>) = match (&base.kind, *times) {
        (Var(_), 2.. | ..=-2) if alone(base, name) => {
            let up = *times > 0;
            (vec![Q::ZERO, Q::ONE], Box::new(move |right| {
                let root = Node::new(Root(Box::new(right), size));
                let root = if up { root } else { Node::over(Node::whole(1), root) };
                if size % 2 == 0 { Node::new(PlusMinus(None, Box::new(root))) } else { root }
            }))
        }
        // A root and an arcsine end somewhere, and so would an answer from them.
        (Call("arctan", inside), 1) => {
            let Some(inside) = straight(inside) else { return Ok(false) };
            (inside, Box::new(|right| Node::new(Call("tan", Box::new(right)))))
        }
        (Pow(e, up), 1) if matches!(e.kind, Fixed("e", _)) => {
            let Some(up) = straight(up) else { return Ok(false) };
            (up, Box::new(|right| Node::new(Call("ln", Box::new(right)))))
        }
        _ => return Ok(false),
    };
    let right = simple(&Node::over(anew(whole), Node::number(own.count, false)), style)?;
    let right = plus_constant(&right);
    if own.count != Q::ONE {
        story.add(
            is_equal(own.with(Q::ONE).node(), right.clone()),
            Vec::new(),
            tr!("solve.differential.divide_by_the_number", number = story.tex(&Node::number(own.count, false))),
            tr!("solve.differential.the_constant_stays_any_number"),
        );
    }
    let right = back(anew(&right));
    story.add(
        is_equal(super::term::sum(&inside, name, false), right.clone()),
        Vec::new(),
        tr!("solve.differential.undo_what_is_around", name = name),
        tr!("solve.differential.with_its_inverse"),
    );
    if inside[..] != [Q::ZERO, Q::ONE] {
        let top = Node::sum(vec![right, Node::number(inside[0].minus(), false)]);
        let after = simple(&Node::over(top, Node::number(inside[1], false)), style)?;
        story.add(
            is(name, after),
            Vec::new(),
            tr!("solve.complex.get_the_letter_alone"),
            tr!("solve.equation.what_is_left_is_plain_arithmetic"),
        );
    }
    Ok(true)
}

/// A fraction without the minus in front of every term above and below.
fn upright(node: Node) -> Node {
    let (sign, inside) = match &node.kind {
        Neg(inside) => (true, &**inside),
        _ => (false, &node),
    };
    let Div(top, low) = &inside.kind else { return node };
    let turned = |part: &Node| -> Option<Node> {
        let turn = |term: &Node| {
            let own = Term::of(term).filter(|own| own.count.top < 0)?;
            Some(own.with(own.count.minus()).node())
        };
        Some(Node::sum(part.terms().iter().map(turn).collect::<Option<_>>()?))
    };
    match (turned(top), turned(low)) {
        (Some(top), Some(low)) if !sign => Node::over(top, low),
        (None, Some(low)) if sign => Node::over((**top).clone(), low),
        _ => node,
    }
}

/// Where the function is divided by nothing, it may also just stay there.
fn resting(theirs: &Node, name: &str, story: &Story) -> Option<String> {
    let all: Vec<String> = (-20..=20)
        .filter(|i| theirs.value(&|own| (own == name).then_some(f64::from(*i))) == Some(0.0))
        .map(|i| story.tex(&is(name, Node::whole(i.into()))))
        .collect();
    let all = all.join(r",\; ");
    (!all.is_empty()).then(|| tr!("solve.differential.it_may_also_stay", values = all))
}

/// `y' = a(x)·y + b(x)`.
fn linear(story: &mut Story, name: &str, letter: &str, slope: &Node, rest: &Node) -> Result<(), Stuck> {
    let style = story.style;
    let up = integral(slope, letter, style)?;
    let back = simple(&anew(&up).minus(), style)?;
    // The function without the rest, and what takes it away again.
    let (own, factor) = (raised(&up, style)?, raised(&back, style)?);
    let inside = simple(&together(&times(rest, &factor), style)?, style)?;
    let side = simple(&times(slope, &Node::var(name)), style)?;
    let side = match Term::of(&side) {
        Some(own) if own.count.top < 0 => own.with(own.count.minus()).node(),
        _ => side.minus(),
    };
    story.add(
        is_equal(Node::sum([vec![Node::var(mark(name, 1))], side.terms()].concat()), anew(rest)),
        Vec::new(),
        tr!("solve.differential.bring_it_to_the_left", term = story.tex(&Node::var(name))),
        tr!("solve.differential.this_is_a_linear_equation"),
    );
    let short = |name: &str| format!("{name}({letter})");
    let whole = match style {
        Style::American => {
            let both = Node::product(vec![anew(&factor), Node::var(name)]);
            story.add(
                is_equal(Node::new(Slope(Box::new(both.clone()), letter.into(), false)), anew(&inside)),
                Vec::new(),
                tr!("solve.differential.multiply_by_the_factor", factor = story.tex(&factor)),
                tr!("solve.differential.then_the_left_is_one_derivative"),
            );
            story.add(
                is_equal(both.clone(), area::of(anew(&inside), letter)),
                Vec::new(),
                tr!("solve.differential.integrate_both_sides"),
                tr!("solve.differential.the_integral_undoes_the_slope"),
            );
            let whole = integrated(story, &inside, letter, &|after| is_equal(anew(&both), after))?;
            story.add(
                is_equal(both, plus_constant(&whole)),
                Vec::new(),
                tr!("solve.area.add_a_constant"),
                tr!("solve.area.a_constant_has_no_slope"),
            );
            whole
        }
        Style::European => {
            story.add(
                is(&format!("{name}_{{h}}"), times(&Node::var("C"), &own)),
                Vec::new(),
                tr!("solve.differential.leave_out_the_rest", term = story.tex(rest)),
                tr!("solve.differential.this_one_separates"),
            );
            story.add(
                is(name, times(&Node::var(short("C")), &own)),
                Vec::new(),
                tr!("solve.differential.vary_the_constant"),
                tr!("solve.differential.let_the_constant_change"),
            );
            story.add(
                is_equal(times(&Node::var(short("C'")), &own), anew(rest)),
                Vec::new(),
                tr!("solve.differential.put_it_into_the_equation"),
                tr!("solve.differential.the_others_cancel", constant = short("C")),
            );
            story.add(
                is(&short("C'"), anew(&inside)),
                Vec::new(),
                tr!("solve.complex.get_the_letter_alone"),
                tr!("solve.equation.what_is_left_is_plain_arithmetic"),
            );
            let constant = short("C");
            story.add(
                is(&constant, area::of(anew(&inside), letter)),
                Vec::new(),
                tr!("solve.differential.integrate_both_sides"),
                tr!("solve.differential.the_integral_undoes_the_slope"),
            );
            let whole = integrated(story, &inside, letter, &|after| is(&constant, after))?;
            story.add(
                is(&constant, plus_constant(&whole)),
                Vec::new(),
                tr!("solve.area.add_a_constant"),
                tr!("solve.area.a_constant_has_no_slope"),
            );
            whole
        }
    };
    // Each term by itself keeps the constant apart.
    let mut terms = Vec::new();
    for term in plus_constant(&whole).terms() {
        terms.extend(together(&times(&term, &own), style)?.terms());
    }
    let (what, why) = match style {
        Style::American => (
            tr!("solve.complex.get_the_letter_alone"),
            tr!("solve.equation.what_is_left_is_plain_arithmetic"),
        ),
        Style::European => (
            tr!("solve.differential.put_the_constant_back"),
            tr!("solve.differential.this_is_the_function"),
        ),
    };
    story.add(is(name, simple(&Node::sum(terms), style)?), Vec::new(), what, why);
    Ok(())
}

/// Finds the constants from the values that are given.
fn settle(story: &mut Story, name: &str, letter: &str, given: &[Given]) -> Result<(), Stuck> {
    let style = story.style;
    let general = story.now.clone();
    let mut why = unknown();
    // With a ± only one of the two goes through the point.
    for branch in found(&general).ok_or_else(unknown)? {
        let mut own = Story::new(&general, style);
        match branch_settled(&mut own, name, letter, &branch, given) {
            Ok(()) => {
                for change in own.all {
                    story.push(change);
                }
                return Ok(());
            }
            Err(said) => why = said,
        }
    }
    Err(why)
}

fn branch_settled(
    story: &mut Story,
    name: &str,
    letter: &str,
    branch: &Node,
    given: &[Given],
) -> Result<(), Stuck> {
    let style = story.style;
    let mut lines = Vec::new();
    let mut raw = Vec::new();
    for one in given {
        let mut own = branch.clone();
        for order in 1..=one.order {
            let sloped = Node::new(Slope(Box::new(own), letter.into(), false));
            let mut side = Story::new(&sloped, style);
            slope::differentiate(&mut side, letter)?;
            own = side.now;
            story.add(
                is(&mark(name, order), own.clone()),
                Vec::new(),
                tr!("solve.differential.differentiate_the_answer"),
                tr!("solve.differential.a_value_of_the_slope_is_given"),
            );
        }
        let there = at(&own, letter, &one.place);
        raw.push(is_equal(there.clone(), one.value.clone()));
        lines.push(is_equal(simple(&there, style)?, simple(&one.value, style)?));
    }
    let stack = |mut all: Vec<Node>| match all.len() {
        1 => all.remove(0),
        _ => Node::new(List(Joint::Stack, all)),
    };
    story.add(
        stack(raw),
        Vec::new(),
        tr!("solve.differential.put_in_the_values"),
        tr!("solve.differential.only_the_constant_is_left"),
    );
    let system = stack(lines.clone());
    story.add(
        system.clone(),
        Vec::new(),
        tr!("solve.equation.work_it_out"),
        tr!("solve.equation.what_is_left_is_plain_arithmetic"),
    );
    let names: Vec<String> = system.letters();
    let constants: Vec<String> = names.iter().filter(|own| own.starts_with('C')).cloned().collect();
    if constants.len() != given.len() {
        return Err(unknown());
    }
    let is_settled = |line: &Node| constants.iter().any(|own| is_done(line, own));
    let done = lines.iter().all(is_settled);
    if !done {
        let task = if constants.len() == 1 { Task::Solve(constants[0].clone()) } else { Task::Both };
        run(story, &system, &task)?;
    }
    let last = match &story.now.kind {
        List(Joint::Stack, all) => all.clone(),
        _ => vec![story.now.clone()],
    };
    if !last.iter().all(is_settled) {
        return Err(unknown());
    }
    let mut answer = branch.clone();
    for line in last {
        let (Sign::Equal, left, right) = line.sides().ok_or_else(unknown)? else {
            return Err(unknown());
        };
        let Var(own) = &left.kind else { return Err(unknown()) };
        answer = at(&answer, own, right);
    }
    // A square has two roots, and only one of them is the value that is given.
    let reached = |one: &Given| {
        let place = one.place.value(&|_| None)?;
        let there = answer.value(&|own| (own == letter).then_some(place))?;
        Some((there - one.value.value(&|_| None)?).abs() < 1e-6)
    };
    if given.iter().any(|one| one.order == 0 && reached(one) == Some(false)) {
        return Err(unknown());
    }
    story.add(
        is(name, upright(simple(&answer, style)?)),
        Vec::new(),
        tr!("solve.differential.put_the_constant_back"),
        tr!("solve.differential.this_is_the_function"),
    );
    Ok(())
}
