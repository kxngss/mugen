//! What a formula looks like in a coordinate system: which letter goes along which axis, and what
//! is drawn between them. Only the rules are made here. The points come from `object::graph`.

use super::node::{Kind::*, Node, Sign};
use super::read::drawn;
use super::write::Line;
use super::{Style, said};

/// Things in one coordinate system at most.
const MOST: usize = 8;
/// Letters that nearly always stand for what changes, the likeliest first.
const RUNNING: [&str; 7] = ["x", "t", r"\theta", "n", "u", "z", "s"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    /// One value for every place along the axis.
    Curve,
    /// All points where the rule is zero.
    Zero,
    /// All points where the rule is above zero.
    Side,
}

pub struct Part {
    pub what: What,
    /// The LaTeX of it, or nothing for what belongs to the part before it.
    pub name: String,
    /// The edge of a region that is not part of the region.
    pub dashed: bool,
    rule: Node,
    axes: [String; 2],
    values: Vec<(String, f64)>,
}

impl Part {
    /// The value of the rule at a point, or NaN where it has none. A curve only looks at the first
    /// number.
    pub fn at(&self, [x, y]: [f64; 2]) -> f64 {
        let of = |name: &str| {
            if name == self.axes[0] {
                return Some(x);
            }
            if name == self.axes[1] {
                return Some(y);
            }
            let own = self.values.iter().find(|(letter, _)| letter == name);
            own.map(|(_, value)| *value)
        };
        let value = self.rule.value(&of).filter(|v| v.is_finite());
        value.unwrap_or(f64::NAN)
    }
}

pub struct Plan {
    /// The letters along the axes, across and up. The second may be empty.
    pub axes: [String; 2],
    pub parts: Vec<Part>,
    /// Letters that stand for a number, and those of them nobody gave one yet.
    pub others: Vec<String>,
    pub asks: Vec<String>,
    /// Whether it is a shape in the plane, which one scale on both axes keeps in shape.
    pub flat: bool,
}

impl Plan {
    /// Whether every part has one value for every place along the axis.
    pub fn curves(&self) -> bool {
        self.parts.iter().all(|part| part.what == What::Curve)
    }

    pub fn shaded(&self) -> bool {
        self.parts.iter().any(|part| part.what == What::Side)
    }
}

/// One formula of a system.
struct Item {
    name: String,
    sides: Result<(Sign, Node, Node), Node>,
    names: [String; 2],
}

impl Item {
    fn has(&self, letter: &str) -> bool {
        match &self.sides {
            Ok((_, a, b)) => a.has(letter) || b.has(letter),
            Err(node) => node.has(letter),
        }
    }

    /// The side a letter is alone on, if it is not on the other one.
    fn alone(&self, letter: &str) -> Option<usize> {
        let (_, a, b) = self.sides.as_ref().ok()?;
        let is = |node: &Node| matches!(&node.kind, Var(own) if own == letter);
        match (is(a) && !b.has(letter), is(b) && !a.has(letter)) {
            (true, _) => Some(0),
            (_, true) => Some(1),
            _ => None,
        }
    }
}

/// The letter in the brackets of `f(x)`, for the name of a function.
fn inside(name: &str) -> Option<&str> {
    Some(name.split_once('(')?.1.trim_end_matches(')'))
}

/// The LaTeX some part was read from.
fn written(source: &str, line: &Line, node: &Node, style: Style) -> String {
    let own = line.spans.iter().filter(|(_, id)| *id == node.id);
    let Some((range, _)) = own.max_by_key(|(range, _)| range.len()) else {
        return Line::of(node, style).tex;
    };
    let mut from = range.start;
    // The bracket after it is nothing without it.
    for grows in [r"\left", r"\bigl", r"\big", r"\Big"] {
        let before = source[..from].trim_end();
        if before.ends_with(grows) {
            from = before.len() - grows.len();
        }
    }
    source[from..range.end].replace('&', " ").trim().to_owned()
}

/// Works out what a formula shows. Why it cannot be drawn is said in words for whoever reads it.
/// With letters that have no number yet it says which, and the rest is not to be used.
pub fn plan(source: &str, style: Style, values: &[(String, f64)]) -> Result<Plan, String> {
    let given = drawn(source, style)?;
    if given.slope.is_some() {
        return Err(tr!("solve.graph.work_out_the_derivative_first_then_it").into());
    }
    let mut nodes = Vec::new();
    let mut open = vec![given.node];
    while let Some(node) = open.pop() {
        match node.kind {
            List(_, all) => open.extend(all.into_iter().rev()),
            _ => nodes.push(node),
        }
    }
    if nodes.len() > MOST {
        return Err(tr!("solve.graph.these_are_too_many_for_one_graph").into());
    }
    let name = |node: &Node| written(source, &given.line, node, style);
    let items: Vec<Item> = (nodes.into_iter())
        .map(|node| Item {
            name: name(&node),
            names: node
                .sides()
                .map_or_else(Default::default, |(_, a, b)| [name(a), name(b)]),
            sides: match node.kind {
                Rel(sign, a, b) => Ok((sign, *a, *b)),
                _ => Err(node),
            },
        })
        .collect();

    let mut letters = Vec::new();
    for item in &items {
        match &item.sides {
            Ok((_, a, b)) => letters.extend([a, b].into_iter().flat_map(Node::letters)),
            Err(node) => letters.extend(node.letters()),
        }
    }
    letters.sort();
    letters.dedup();
    let (functions, letters): (Vec<String>, Vec<String>) =
        letters.into_iter().partition(|name| name.contains('('));
    let axes = axes(&items, &functions, &letters)?;
    let others: Vec<String> = letters
        .into_iter()
        .filter(|name| !axes.contains(name))
        .collect();
    let known = |name: &String| values.iter().any(|(own, _)| own == name);
    let asks = others.iter().filter(|name| !known(name)).cloned().collect();

    let [across, up] = &axes;
    let mut parts = Vec::new();
    let mut add = |what: What, name: &str, rule: Node, dashed: bool| {
        parts.push(Part {
            what,
            name: name.into(),
            dashed,
            rule,
            axes: axes.clone(),
            values: values.to_vec(),
        });
    };
    let apart =
        |a: &Node, b: &Node| Node::new(Add(vec![a.clone(), Node::new(Neg(Box::new(b.clone())))]));
    // Without anything that goes up, the two sides of an equation are what there is to compare.
    let plane = items.iter().any(|item| {
        let solved = functions.iter().any(|f| item.has(f));
        !up.is_empty() && item.has(up)
            || solved
            || item
                .sides
                .as_ref()
                .is_ok_and(|(sign, ..)| *sign != Sign::Equal)
    });
    for (i, item) in items.iter().enumerate() {
        let (sign, a, b) = match &item.sides {
            Err(node) if !up.is_empty() && node.has(up) => {
                return Err(tr!(
                    "solve.graph.without_an_equals_sign_i_can_t",
                    term = said(across),
                    other = said(up)
                ));
            }
            Err(node) => {
                add(What::Curve, &item.name, node.clone(), false);
                continue;
            }
            Ok((sign, a, b)) => (*sign, a, b),
        };
        let solved = (functions.iter())
            .find_map(|f| item.alone(f))
            .or_else(|| item.alone(up));
        // The side the letter is not on.
        let rest = solved.map(|side| if side == 0 { b } else { a });
        if sign == Sign::Equal {
            if let Some(rest) = rest {
                add(What::Curve, &item.name, rest.clone(), false);
            } else if !item.has(across) && !item.has(up) {
                return Err(tr!("solve.graph.there_is_no_letter_in_it_that").into());
            } else if plane || item.alone(across).is_some() {
                add(What::Zero, &item.name, apart(a, b), false);
            } else {
                for (side, name) in [a, b].into_iter().zip(&item.names) {
                    add(What::Curve, name, side.clone(), false);
                }
            }
            continue;
        }
        if !item.has(across) && !item.has(up) {
            return Err(tr!("solve.graph.there_is_no_letter_in_it_that").into());
        }
        let dashed = matches!(sign, Sign::Less | Sign::More);
        let more = matches!(sign, Sign::More | Sign::Least);
        let above = if more { apart(a, b) } else { apart(b, a) };
        // Both halves of `1 < x < 3` have the same name.
        let again = i > 0 && items[i - 1].name == item.name;
        let name = if again { "" } else { &item.name };
        match rest {
            Some(rest) => add(What::Curve, name, rest.clone(), dashed),
            None => add(What::Zero, name, above.clone(), dashed),
        }
        add(What::Side, "", above, false);
    }
    if parts.len() > 2 * MOST {
        return Err(tr!("solve.graph.these_are_too_many_for_one_graph").into());
    }
    let both = |part: &Part| part.what != What::Curve && part.rule.has(across) && part.rule.has(up);
    Ok(Plan {
        flat: parts.iter().any(both),
        parts,
        axes,
        others,
        asks,
    })
}

/// The letters that go along the axes.
fn axes(items: &[Item], functions: &[String], letters: &[String]) -> Result<[String; 2], String> {
    let has = |name: &str| letters.iter().any(|own| own == name);
    let likely = |among: &[String]| -> Option<String> {
        let known = RUNNING
            .iter()
            .find(|name| among.iter().any(|own| own == *name));
        known
            .map(|name| (*name).to_owned())
            .or_else(|| among.first().cloned())
    };
    let without = |name: &str| -> Vec<String> {
        letters.iter().filter(|own| *own != name).cloned().collect()
    };
    if let Some(across) = functions.iter().find_map(|name| inside(name)) {
        let up = match functions {
            [name] if !has("y") || across == "y" => name,
            _ => "y",
        };
        return Ok([across.into(), up.into()]);
    }
    if has("x") && has("y") {
        return Ok(["x".into(), "y".into()]);
    }
    if letters.is_empty() {
        return Err(tr!("solve.graph.there_is_no_letter_in_it_that").into());
    }
    let bare = items.iter().any(|item| item.sides.is_err());
    if let [only] = letters {
        let level = |item: &Item| {
            let compares = item
                .sides
                .as_ref()
                .is_ok_and(|(sign, ..)| *sign != Sign::Equal);
            item.alone("y").is_some() || compares
        };
        return Ok(match &**only {
            "y" if items.iter().all(level) => ["x".into(), "y".into()],
            "y" => ["y".into(), String::new()],
            _ => [only.clone(), "y".into()],
        });
    }
    let alone = |name: &&String| !bare && items.iter().all(|item| item.alone(name).is_some());
    let solved = ["y"].iter().find(|_| has("y") && alone(&&"y".to_owned()));
    let solved = solved.map(|name| (*name).to_owned());
    let solved = solved.or_else(|| {
        // Of `x = t`, what is on the left depends on what is on the right.
        let first = |name: &&String| items[0].alone(name) == Some(0);
        let mut all: Vec<&String> = letters.iter().filter(alone).collect();
        all.sort_by_key(|name| !first(name));
        all.first().map(|name| (*name).clone())
    });
    if let Some(up) = solved {
        let across = likely(&without(&up)).unwrap_or_else(|| "x".into());
        return Ok([across, up]);
    }
    if has("y") && !bare {
        return Ok([
            likely(&without("y")).unwrap_or_else(|| "x".into()),
            "y".into(),
        ]);
    }
    let across = likely(letters).unwrap_or_else(|| "x".into());
    let up = if has("y") {
        String::new()
    } else if across == "x" || bare {
        "y".into()
    } else {
        likely(&without(&across)).unwrap_or_default()
    };
    Ok([across, up])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(source: &str) -> (Vec<What>, [String; 2], Vec<String>) {
        let plan =
            plan(source, Style::American, &[]).unwrap_or_else(|why| panic!("{source}: {why}"));
        (
            plan.parts.iter().map(|part| part.what).collect(),
            plan.axes,
            plan.asks,
        )
    }

    #[test]
    fn formulas_become_curves_shapes_and_regions() {
        use What::*;
        for (source, what, axes, asks) in [
            ("y = x^2 - 3", vec![Curve], ["x", "y"], vec![]),
            (r"f(x) = \sin x", vec![Curve], ["x", "f(x)"], vec![]),
            ("2x + 1", vec![Curve], ["x", "y"], vec![]),
            ("x^2 + y^2 = 9", vec![Zero], ["x", "y"], vec![]),
            ("y > x^2", vec![Curve, Side], ["x", "y"], vec![]),
            (
                "1 < x < 3",
                vec![Zero, Side, Zero, Side],
                ["x", "y"],
                vec![],
            ),
            (
                r"x + y = 3 \\ y = 2x",
                vec![Zero, Curve],
                ["x", "y"],
                vec![],
            ),
            ("x^2 = x + 2", vec![Curve, Curve], ["x", "y"], vec![]),
            ("x = 3", vec![Zero], ["x", "y"], vec![]),
            ("y = 3", vec![Curve], ["x", "y"], vec![]),
            ("y = ax + b", vec![Curve], ["x", "y"], vec!["a", "b"]),
            ("s = 5t + 2", vec![Curve], ["t", "s"], vec![]),
        ] {
            let (all, [across, up], needs) = shown(source);
            assert_eq!(
                (all, [&*across, &*up], needs),
                (what, axes, asks.into_iter().map(String::from).collect()),
                "{source}"
            );
        }
        for source in ["3 + 4 = 7", "x + y", r"\frac{d}{dx}(x^2)", "x_1 + 2", ""] {
            assert!(plan(source, Style::American, &[]).is_err(), "{source}");
        }
    }

    #[test]
    fn functions_have_their_values() {
        let at = |source: &str, x: f64| {
            plan(source, Style::American, &[]).unwrap().parts[0].at([x, 0.0])
        };
        for (source, x, value) in [
            (r"\sin^2 x", 2.0, 2.0_f64.sin().powi(2)),
            (r"\sin 2x \cos x", 1.0, 2.0_f64.sin() * 1.0_f64.cos()),
            (r"\ln\left(x\right)", 3.0, 3.0_f64.ln()),
            (r"\log_2 x", 8.0, 3.0),
            ("e^{-x}", 1.0, (-1.0_f64).exp()),
            ("|x - 3|", 1.0, 2.0),
            (r"\sin^{-1} x", 0.5, 0.5_f64.asin()),
        ] {
            assert!((at(source, x) - value).abs() < 1e-12, "{source}");
        }
        assert!(at(r"\ln x", -1.0).is_nan());
        assert!(at(r"\frac{1}{x}", 0.0).is_nan());
    }
}
