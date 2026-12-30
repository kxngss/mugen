//! Works out formulas step by step, with words for every step. LaTeX goes in, and lines of LaTeX
//! come out that know which part of one became which part of the next.
//!
//! No answer leaves here unchecked: real numbers have to fit it and the problem alike.

mod area;
mod area_waves;
mod branch;
mod cases;
mod check;
mod clear;
mod complex;
mod complex_roots;
mod counting;
mod curves;
mod differential;
mod differential_check;
mod eigen;
mod equation;
mod exponents;
mod factor;
mod fractions;
pub mod graph;
mod grids;
mod higher;
mod improper;
mod inequality;
mod limit;
mod matrix;
mod mixed;
mod more_equations;
mod near;
mod node;
mod pair;
pub mod quadratic;
mod ranges;
mod read;
mod rows;
mod second_order;
mod series;
mod simplify;
mod slope;
mod sums;
pub mod symbolic;
pub mod two_equations;
mod term;
#[cfg(test)]
mod tests;
mod waves;
mod write;

pub use node::Id;
pub use write::Line;

use crate::object::math::tags;
use crate::tools::field::choices;
use node::{Kind, Node, Q, Sign};
use simplify::Stuck;

choices!(
    /// The school whose methods, signs and words are used.
    Style { European = "European", American = "American" }
);

/// Parts of a line that turn into parts of the next one. Without any after, they cancel.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Group {
    pub before: Vec<Id>,
    pub after: Vec<Id>,
}

fn group(before: impl IntoIterator<Item = Id>, after: impl IntoIterator<Item = Id>) -> Group {
    Group {
        before: before.into_iter().collect(),
        after: after.into_iter().collect(),
    }
}

/// What happens to a line.
#[derive(Clone)]
struct Change {
    after: Node,
    groups: Vec<Group>,
    what: String,
    why: String,
    hop: bool,
    /// Whether it is shown even where smaller steps are left out.
    long: bool,
}

#[derive(Clone, Debug)]
pub struct Step {
    pub before: Line,
    pub after: Line,
    pub groups: Vec<Group>,
    /// What is done, and why. What is between two `$` is LaTeX.
    pub what: String,
    pub why: String,
    /// Whether the parts in the groups go over the equals sign.
    pub hop: bool,
}

/// Something that can be done with a formula.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Task {
    Solve(String),
    /// A system of two equations.
    Both,
    /// A system of more than that.
    System,
    Simplify,
    Factor,
    Slope(String),
    /// The integral by a letter.
    Area(String),
    /// All limits in a term.
    Limit,
    /// A number with an imaginary part as `a+bi`.
    Complex,
    /// The same by its size and angle.
    Polar,
    /// All answers of an equation, those with an imaginary part too.
    Roots(String),
    /// The exact value of a long sum.
    Sum,
    /// A term with matrices or vectors in it.
    Matrix,
    Determinant,
    Inverse,
    /// The rows of a matrix brought down to steps.
    Reduce,
    Transpose,
    /// The eigenvalues of a matrix, with their vectors.
    Eigen,
    /// A function from an equation with its derivatives, and the letter it depends on.
    Function([String; 2]),
    /// The rounded value of a term without letters.
    Value,
}

impl Task {
    pub fn name(&self) -> String {
        match self {
            Self::Solve(letter) => tr!("solve.solve_for_term", term = said(letter)),
            Self::Both => tr!("solve.solve_both").into(),
            Self::System => tr!("solve.solve_the_system").into(),
            Self::Simplify => tr!("solve.simplify").into(),
            Self::Factor => tr!("solve.factor").into(),
            Self::Slope(letter) => tr!("solve.differentiate_by_term", term = said(letter)),
            Self::Area(_) => tr!("solve.integrate").into(),
            Self::Complex => tr!("solve.complex.write_as_a_bi").into(),
            Self::Polar => tr!("solve.complex.write_with_size_and_angle").into(),
            Self::Roots(letter) => {
                tr!("solve.complex.solve_with_complex_numbers", term = said(letter))
            }
            Self::Matrix => tr!("solve.matrix.work_it_out").into(),
            Self::Determinant => tr!("solve.matrix.work_out_the_determinant").into(),
            Self::Inverse => tr!("solve.matrix.find_the_inverse").into(),
            Self::Reduce => tr!("solve.matrix.reduce_the_rows").into(),
            Self::Transpose => tr!("solve.matrix.transpose").into(),
            Self::Eigen => tr!("solve.eigen.find_the_eigenvalues").into(),
            Self::Function(_) => tr!("solve.differential.solve_the_equation").into(),
            Self::Sum => tr!("solve.sums.work_out_the_sum").into(),
            Self::Limit => tr!("solve.limit.find_the_limit").into(),
            Self::Value => tr!("solve.mixed.work_out_the_value").into(),
        }
    }
}

/// A letter of LaTeX as a letter.
pub fn said(letter: &str) -> String {
    use ratex_font::symbols::{Mode, get_symbol};
    let sign = get_symbol(letter, Mode::Math).and_then(|sign| sign.codepoint);
    sign.map_or_else(|| letter.into(), String::from)
}

#[derive(Clone, Debug, Default)]
pub struct Solution {
    pub steps: Vec<Step>,
    /// Nothing if there is none, which the note then says.
    pub answer: Option<Line>,
    pub note: Option<String>,
}

const FAILED: &str = "I got an answer, but it failed my own check, so I won't show it.";
const UNKNOWN: &str = "I can read this, but I don't know how to solve this kind of problem yet.";

/// A line on its way to the answer.
pub(crate) struct Story {
    style: Style,
    now: Node,
    all: Vec<Change>,
    /// How many problems this one is inside of.
    deep: u8,
}

impl Story {
    fn new(node: &Node, style: Style) -> Self {
        Self {
            style,
            now: node.clone(),
            all: Vec::new(),
            deep: 0,
        }
    }

    /// Goes into a smaller problem, unless there have been too many already.
    fn deeper(&mut self) -> Result<(), Stuck> {
        self.deep += 1;
        if self.deep > 6 || self.all.len() > 80 {
            return Err(tr!("solve.simplify.this_takes_more_steps_than_anybody_would").into());
        }
        Ok(())
    }

    fn tex(&self, node: &Node) -> String {
        write::tex(node, self.style)
    }

    fn push(&mut self, change: Change) {
        if self.tex(&self.now) != self.tex(&change.after) {
            self.now = change.after.clone();
            self.all.push(change);
        }
    }

    fn add(
        &mut self,
        after: Node,
        groups: Vec<Group>,
        what: impl Into<String>,
        why: impl Into<String>,
    ) {
        self.push(Change {
            after,
            groups,
            what: what.into(),
            why: why.into(),
            hop: false,
            long: false,
        });
    }

    /// The same for what goes over the equals sign.
    fn hop(
        &mut self,
        after: Node,
        groups: Vec<Group>,
        what: impl Into<String>,
        why: impl Into<String>,
    ) {
        self.push(Change {
            after,
            groups,
            what: what.into(),
            why: why.into(),
            hop: true,
            long: false,
        });
    }

    fn simplify(&mut self) -> Result<(), Stuck> {
        for change in simplify::simplify(&self.now, self.style)? {
            self.push(change);
        }
        Ok(())
    }

    /// Works out one side alone.
    fn work_out_side(&mut self, at: usize) -> Result<(), Stuck> {
        let Kind::Rel(sign, left, right) = &self.now.kind else {
            return Ok(());
        };
        let (id, sign, mut sides) = (self.now.id, *sign, [left.clone(), right.clone()]);
        for mut change in simplify::simplify(&sides[at], self.style)? {
            *sides[at] = change.after;
            change.after = Node {
                id,
                kind: Kind::Rel(sign, sides[0].clone(), sides[1].clone()),
            };
            self.push(change);
        }
        Ok(())
    }

    /// Works out both sides at once, or one after the other where a fraction needs more care.
    fn work_out(&mut self, what: &str, why: &str) -> Result<(), Stuck> {
        let Kind::Rel(sign, left, right) = &self.now.kind else {
            return self.simplify();
        };
        let (id, sign, mut sides) = (self.now.id, *sign, [(**left).clone(), (**right).clone()]);
        let mut groups = Vec::new();
        for i in 0..2 {
            let changes = simplify::simplify(&sides[i], self.style)?;
            let both = |sides: &[Node; 2]| Node {
                id,
                kind: Kind::Rel(sign, Box::new(sides[0].clone()), Box::new(sides[1].clone())),
            };
            if changes.iter().any(|change| change.long) {
                for mut change in changes {
                    sides[i] = change.after;
                    change.after = both(&sides);
                    self.push(change);
                }
                continue;
            }
            match &changes[..] {
                [] => {}
                [one] => groups.extend(one.groups.clone()),
                [.., last] => groups.push(group([sides[i].id], [last.after.id])),
            }
            if let Some(last) = changes.last() {
                sides[i] = last.after.clone();
            }
            // What was done in detail stands by itself.
            if i == 0 && !changes.is_empty() {
                let more = simplify::simplify(&sides[1], self.style)?;
                if more.iter().any(|change| change.long) {
                    let after = both(&sides);
                    self.add(after, std::mem::take(&mut groups), what, why);
                }
            }
        }
        let after = Node {
            id,
            kind: Kind::Rel(sign, Box::new(sides[0].clone()), Box::new(sides[1].clone())),
        };
        self.add(after, groups, what, why);
        Ok(())
    }
}

/// How a problem ended.
pub(crate) enum End {
    /// With this answer, and perhaps something to say about it.
    Done(Option<String>),
    /// Nothing fits.
    Never(String),
    /// Everything does.
    Always(String),
}

fn alone(node: &Node, name: &str) -> bool {
    matches!(&node.kind, Kind::Var(own) if own == name)
}

/// What might be done with a formula, before anybody tried.
fn tasks(given: &read::Given) -> Result<Vec<Task>, String> {
    if matrix::has(&given.node) {
        if given.slope.is_some() || given.sought.is_some() {
            return Err(crate::interface::i18n::label(UNKNOWN).into());
        }
        if matrix::is_equation(&given.node) {
            let (_, system) = matrix::equations(&given.node, Style::American)?;
            return tasks(&read::Given::of(system));
        }
        return matrix::tasks(&given.node);
    }
    if let Some(sought) = &given.sought {
        return Ok(vec![Task::Function(sought.clone())]);
    }
    if let Some(name) = &given.slope {
        return Ok(vec![Task::Slope(name.clone())]);
    }
    let node = &given.node;
    // The name of a function is no letter to solve for.
    let letters: Vec<String> = node.letters();
    let imaginary = mixed::is_imaginary(node);
    let own = |name: &&String| !name.contains('(') && !(imaginary && *name == "i");
    let letters = || letters.iter().filter(own).cloned();
    let apart = |node: &Node| matches!(node.kind, Kind::Rel(..) | Kind::List(..));
    match &node.kind {
        Kind::Area(_, name, _) => Ok(vec![Task::Area(name.clone()), Task::Value]),
        _ if !apart(node) && let Some(name) = slope::only(node) => Ok(vec![Task::Slope(name)]),
        _ if !apart(node) && sums::only(node) => Ok(vec![Task::Sum, Task::Value]),
        _ if !apart(node) && limit::only(node) => Ok(vec![Task::Limit, Task::Value]),
        _ if !apart(node) && mixed::is_large(node) => Ok(vec![Task::Value]),
        Kind::List(_, all) => {
            let equations = all
                .iter()
                .all(|one| matches!(one.kind, Kind::Rel(Sign::Equal, ..)));
            let names: Vec<String> = letters().collect();
            // More letters than equations only have an answer if all of them are looked for. `a` next
            // to `x` is most likely a number somebody else knows.
            let sought = |name: &&String| "xyzuvw".contains(name.as_str());
            let alike = names.iter().all(|name| sought(&name) == sought(&&names[0]));
            if let ([name], 2..=5) = (&names[..], all.len())
                && all.iter().all(|one| matches!(one.kind, Kind::Rel(..) | Kind::List(..)))
            {
                if ranges::is_answer(node, name) {
                    return Err(tr!("solve.this_is_already_solved").into());
                }
                Ok(vec![Task::Solve(name.clone())])
            } else if equations && all.len() == 2 && names.len() == 2 {
                Ok(vec![Task::Both])
            } else if equations
                && (2..=5).contains(&all.len())
                && (2..=6).contains(&names.len())
                && (names.len() <= all.len() || alike)
            {
                Ok(vec![Task::System])
            } else if equations {
                Err(tr!("solve.i_can_solve_two_equations_with_two").into())
            } else {
                Err(crate::interface::i18n::label(UNKNOWN).into())
            }
        }
        Kind::Rel(sign, left, right) => {
            if node.letters().is_empty() {
                return Err(tr!("solve.there_is_no_letter_in_it_to").into());
            }
            let settled = |a: &Node, b: &Node| {
                matches!(a.kind, Kind::Var(_))
                    && b.plain()
                        .is_some_and(|q| b.key() == Node::number(q, b.decimal()).key())
            };
            if settled(left, right) || settled(right, left) {
                return Err(tr!("solve.this_is_already_solved").into());
            }
            let apart = |name: &String| {
                alone(left, name) && !right.has(name) || alone(right, name) && !left.has(name)
            };
            let mut all: Vec<Task> = (letters())
                .filter(|name| !apart(name))
                .map(Task::Solve)
                .collect();
            if let Kind::Var(name) = &left.kind
                && *sign == Sign::Equal
                && !right.has(name)
            {
                all.extend(right.letters().into_iter().map(Task::Slope));
            }
            // What stands alone may still have something to work out on its other side.
            if all.is_empty() {
                all.extend(letters().map(Task::Solve));
            }
            // `i` may also be the root of -1, which is for whoever asks to say.
            let mut others = letters().filter(|name| name != "i");
            if let (Some(name), None, Sign::Equal) = (others.next(), others.next(), *sign)
                && complex_roots::is_wanted(node, &name)
                && !complex_roots::is_answer(node, &name)
            {
                all.push(Task::Roots(name));
            }
            Ok(all)
        }
        _ if complex::is_number(node) => {
            Ok(vec![Task::Complex, Task::Polar, Task::Simplify, Task::Factor])
        }
        _ => Ok(vec![Task::Simplify, Task::Factor]),
    }
}

/// Everything that can be done with a formula, or why there is nothing.
pub fn offers(source: &str, style: Style) -> Result<Vec<Task>, String> {
    let given = read::read(source, style)?;
    let mut why = None;
    let mut all = Vec::new();
    let tasks = tasks(&given)?;
    for task in &tasks {
        match by_rules(&given, task, style) {
            Ok(_) => all.push(task.clone()),
            Err(said) => _ = why.get_or_insert(said),
        }
    }
    // It takes a second, so it is only asked where nothing else leads anywhere.
    if all.is_empty() {
        all.extend(tasks.into_iter().filter(|task| symbolic::solve(&given.node, task, style).is_some()));
    }
    if all.is_empty() {
        Err(why.unwrap_or_else(|| crate::interface::i18n::label(UNKNOWN).into()))
    } else {
        Ok(all)
    }
}

/// Works a formula out. What goes wrong is said in words for whoever reads it.
pub fn solve(source: &str, task: &Task, style: Style) -> Result<Solution, String> {
    let given = read::read(source, style)?;
    let own = by_rules(&given, task, style);
    let exact = matches!(&own, Ok((story, _)) if *task != Task::Value && !near::is_rough(&story.now));
    let better = if exact { None } else { symbolic::solve(&given.node, task, style) };
    let (mut story, end) = match better {
        Some(better) => better,
        None => own?,
    };
    // Where nothing had to be done to see it, the only step is to say so.
    if let (true, End::Never(why) | End::Always(why)) = (story.all.is_empty(), &end) {
        story.all.push(Change {
            after: story.now.clone(),
            groups: Vec::new(),
            what: tr!("solve.symbolic.look_at_it").into(),
            why: why.clone(),
            hop: false,
            long: false,
        });
    }
    let mut before = given.line;
    let mut steps = Vec::new();
    for change in &story.all {
        let after = Line::of(&change.after, style);
        steps.push(Step {
            before: std::mem::replace(&mut before, after.clone()),
            after,
            groups: change.groups.clone(),
            what: change.what.clone(),
            why: change.why.clone(),
            hop: change.hop,
        });
    }
    let (answer, note) = match end {
        End::Done(note) => (Some(before), note),
        End::Never(note) | End::Always(note) => (None, Some(note)),
    };
    Ok(Solution {
        steps,
        answer,
        note,
    })
}

/// The same without help from outside, and without the words around it.
fn by_rules(given: &read::Given, task: &Task, style: Style) -> Result<(Story, End), String> {
    if matrix::is_equation(&given.node) {
        let (mut story, system) = matrix::equations(&given.node, style)?;
        let (own, end) = by_rules(&read::Given::of(system), task, style)?;
        story.all.extend(own.all);
        story.now = own.now;
        return Ok((story, end));
    }
    let mut story = Story::new(&given.node, style);
    if given.loose {
        // As the brackets are already gone from what was read, only the line shows them.
        story.all.push(Change {
            after: given.node.clone(),
            groups: Vec::new(),
            what: tr!("solve.remove_the_extra_brackets").into(),
            why: tr!("solve.they_change_nothing_here_adding_a_negative").into(),
            hop: false,
            long: false,
        });
    }
    let loose = story.all.len();
    let end = match task {
        Task::Simplify => {
            story.simplify()?;
            if story.all.len() == loose && loose == 0 {
                return Err(tr!("solve.i_can_t_make_this_any_simpler").into());
            }
            End::Done(None)
        }
        Task::Factor => factor::factor(&mut story)?,
        Task::Slope(name) => slope::differentiate(&mut story, name)?,
        Task::Area(name) => area::integrate(&mut story, name)?,
        Task::Complex => complex::number(&mut story)?,
        Task::Polar => complex::polar(&mut story)?,
        Task::Roots(name) => complex_roots::roots(&mut story, name)?,
        Task::Matrix
        | Task::Determinant
        | Task::Inverse
        | Task::Reduce
        | Task::Transpose
        | Task::Eigen => matrix::run(&mut story, task)?,
        Task::Function([name, letter]) => differential::solve(&mut story, name, letter)?,
        Task::Sum => sums::sums(&mut story)?,
        Task::Limit => limit::limits(&mut story)?,
        Task::Value => mixed::value(&mut story)?,
        Task::Solve(name) => equation::solve(&mut story, name)?,
        Task::Both => two_equations::system(&mut story)?,
        Task::System => more_equations::system(&mut story)?,
    };
    if story.all.is_empty() && matches!(end, End::Done(_)) {
        return Err(tr!("solve.there_is_nothing_left_to_do_here").into());
    }
    if check::fits(&given.node, task, &story, &end) != Some(true) {
        return Err(crate::interface::i18n::label(FAILED).into());
    }
    Ok((story, end))
}

/// Does the first thing that can be done with a formula.
#[cfg(test)]
fn first_task(source: &str, style: Style) -> Result<Solution, String> {
    solve(source, &offers(source, style)?[0], style)
}

/// A number typed in by hand, as LaTeX. Both kinds of decimals are understood.
pub fn typed(words: &str, style: Style) -> Option<String> {
    Some(write::decimal(exact(words)?, style))
}

/// The same as a number to work with.
pub fn amount(words: &str) -> Option<f64> {
    exact(words).map(Q::value)
}

fn exact(words: &str) -> Option<Q> {
    let words = words.trim().replace(',', ".").replace('−', "-");
    let (minus, size) = match words.strip_prefix('-') {
        Some(rest) => (true, rest.trim()),
        None => (false, &*words),
    };
    let (whole, after) = size.split_once('.').unwrap_or((size, ""));
    let digits = |part: &str| part.bytes().all(|b| b.is_ascii_digit());
    if !digits(whole) || !digits(after) || whole.is_empty() || size.len() > 12 || after.len() > 6 {
        return None;
    }
    if size.contains('.') && after.is_empty() {
        return None;
    }
    let top = format!("{whole}{after}").parse().ok()?;
    let q = Q::new(top, 10i128.pow(after.len() as u32))?;
    Some(if minus { q.minus() } else { q })
}

/// Whether some LaTeX is a letter by itself, for giving another one its name.
pub fn letter(words: &str) -> Option<String> {
    tags::letter(words.trim()).map(str::to_owned)
}
