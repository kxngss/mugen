//! From what a formula means to LaTeX, in either notation. Every line remembers which part of it
//! was written where.

use super::Style;
use super::node::{Id, Joint, Kind::*, Node, Q, Sign};
use std::ops::Range;

/// A line of a solution.
#[derive(Clone, Debug, Default)]
pub struct Line {
    pub tex: String,
    /// What was written where. What is inside something comes before it.
    pub spans: Vec<(Range<usize>, Id)>,
}

impl Line {
    pub fn of(node: &Node, style: Style) -> Self {
        let mut pen = Pen {
            line: Self::default(),
            style,
        };
        pen.put(node, true);
        pen.line
    }

    /// Whatever is closest around these bytes.
    pub fn owner(&self, at: &Range<usize>) -> Option<Id> {
        let around = |(range, _): &&(Range<usize>, Id)| {
            range.start <= at.start && at.end <= range.end
        };
        let own = self.spans.iter().filter(around);
        own.min_by_key(|(range, _)| range.len()).map(|(_, id)| *id)
    }

    /// Whether these bytes are part of one of these.
    pub fn within(&self, at: &Range<usize>, ids: &[Id]) -> bool {
        self.spans.iter().any(|(range, id)| {
            ids.contains(id) && range.start <= at.start && at.end <= range.end
        })
    }
}

/// The LaTeX without anything about it that depends on the notation.
pub fn plain(node: &Node) -> String {
    Line::of(node, Style::American).tex
}

pub fn tex(node: &Node, style: Style) -> String {
    Line::of(node, style).tex
}

/// A number with decimals.
pub fn decimal(q: Q, style: Style) -> String {
    let mut digits = 0usize;
    let mut by = 1;
    while by % q.low != 0 && digits < 9 {
        by *= 10;
        digits += 1;
    }
    let all = (q.top * (by / q.low)).abs();
    let sign = if q.top < 0 { "-" } else { "" };
    if digits == 0 {
        return format!("{sign}{all}");
    }
    let mark = match style {
        Style::European => "{,}",
        Style::American => ".",
    };
    format!("{sign}{}{mark}{:0digits$}", all / by, all % by)
}

struct Pen {
    line: Line,
    style: Style,
}

/// Whether it is higher than a line of words, so that brackets have to grow with it.
fn tall(node: &Node) -> bool {
    node.any(&|part| matches!(part.kind, Div(..)))
}

fn mark(sign: Sign) -> &'static str {
    match sign {
        Sign::Equal => "=",
        Sign::Less => "<",
        Sign::Most => r"\leq ",
        Sign::More => ">",
        Sign::Least => r"\geq ",
        Sign::Near => r"\approx ",
    }
}

impl Pen {
    fn say(&mut self, words: &str) {
        // A letter right after a command would be part of its name.
        let named = self.line.tex.rfind('\\').is_some_and(|at| {
            let name = &self.line.tex[at + 1..];
            !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphabetic())
        });
        if named && words.starts_with(|c: char| c.is_ascii_alphabetic()) {
            self.line.tex.push(' ');
        }
        self.line.tex.push_str(words);
    }

    fn within(&mut self, node: &Node) {
        let [open, close] = if tall(node) {
            [r"\left(", r"\right)"]
        } else {
            ["(", ")"]
        };
        self.say(open);
        self.put(node, true);
        self.say(close);
    }

    fn ends(&mut self, ends: &[Node; 2]) {
        self.say("_{");
        self.put(&ends[0], true);
        self.say("}^{");
        self.put(&ends[1], true);
        self.say("}");
    }

    /// Writes a part that has brackets around it if `when` says so.
    fn held(&mut self, node: &Node, when: bool, first: bool) {
        if when {
            self.within(node);
        } else {
            self.put(node, first);
        }
    }

    /// `first` says that nothing comes before it that a minus could run into.
    fn put(&mut self, node: &Node, first: bool) {
        let start = self.line.tex.len();
        match &node.kind {
            Num(q) => {
                let words = decimal(*q, self.style);
                self.say(&words);
            }
            Var(name) => self.say(name),
            Fixed(name, _) => self.say(name),
            Add(all) => {
                for (i, term) in all.iter().enumerate() {
                    if i > 0 && !matches!(term.kind, Neg(_)) {
                        self.say("+");
                    }
                    let sum = matches!(term.kind, Add(_) | PlusMinus(..));
                    let bare = i == 0 || matches!(term.kind, Neg(_));
                    self.held(term, sum, bare && (first || i > 0));
                }
            }
            Neg(a) => {
                let open = !first;
                if open {
                    self.say("(");
                }
                self.say("-");
                let held = matches!(a.kind, Add(_) | Neg(_) | PlusMinus(..));
                self.held(a, held, false);
                if open {
                    self.say(")");
                }
            }
            Mul(all) => {
                for (i, factor) in all.iter().enumerate() {
                    if i > 0 && dotted(&all[i - 1], factor) {
                        self.say(r"\cdot ");
                    }
                    let held = matches!(factor.kind, Add(_) | PlusMinus(..) | Ratio(..) | Mul(_));
                    self.held(factor, held, first && i == 0);
                }
            }
            Div(a, b) => {
                self.say(r"\frac{");
                self.put(a, true);
                self.say("}{");
                self.put(b, true);
                self.say("}");
            }
            Ratio(a, b) => {
                let sum = |node: &Node| matches!(node.kind, Add(_) | PlusMinus(..));
                self.held(a, sum(a), first);
                self.say(match self.style {
                    Style::European => ":",
                    Style::American => r"\div ",
                });
                self.held(b, sum(b) || matches!(b.kind, Mul(_) | Ratio(..)), false);
            }
            Pow(a, b) => {
                let bare = matches!(a.kind, Num(_) | Var(_) | Fixed(..) | Slope(..));
                self.held(a, !bare, false);
                self.say("^{");
                self.put(b, true);
                self.say("}");
            }
            Root(a, index) => {
                if *index == 2 {
                    self.say(r"\sqrt{");
                } else {
                    self.say(&format!(r"\sqrt[{index}]{{"));
                }
                self.put(a, true);
                self.say("}");
            }
            PlusMinus(a, b) => {
                if let Some(a) = a {
                    self.put(a, first);
                }
                self.say(r"\pm ");
                self.held(b, matches!(b.kind, Add(_) | Neg(_)), false);
            }
            Call("abs", a) => {
                self.say(r"\left|");
                self.put(a, true);
                self.say(r"\right|");
            }
            Call(name, a) => {
                // The only one LaTeX has no name for.
                if *name == "arccot" {
                    self.say(r"\operatorname{arccot}");
                } else {
                    self.say(&format!(r"\{name}"));
                }
                self.within(a);
            }
            Log(base, a) => {
                self.say(r"\log_{");
                self.put(base, true);
                self.say("}");
                self.within(a);
            }
            Slope(a, name) => {
                // One right inside another is a derivative of a higher order.
                let (mut inside, mut times) = (a, 1);
                while let Slope(next, own) = &inside.kind
                    && own == name
                {
                    (inside, times) = (next, times + 1);
                }
                if self.style == Style::American {
                    self.say(&match times {
                        1 => format!(r"\frac{{d}}{{d{name}}}"),
                        _ => format!(r"\frac{{d^{{{times}}}}}{{d{name}^{{{times}}}}}"),
                    });
                }
                self.within(inside);
                if self.style == Style::European {
                    self.say(&"'".repeat(times));
                }
            }
            Area(a, name, ends) => {
                self.say(r"\int");
                if let Some(ends) = ends {
                    self.ends(ends);
                }
                self.held(a, matches!(a.kind, Add(_) | Neg(_) | PlusMinus(..)), true);
                self.say(&format!(r"\,d{name}"));
            }
            Sum(a, name, ends) => {
                self.say(&format!(r"\sum_{{{name}="));
                self.put(&ends[0], true);
                self.say("}^{");
                self.put(&ends[1], true);
                self.say("}");
                self.held(a, matches!(a.kind, Add(_) | Neg(_) | PlusMinus(..)), true);
            }
            Limit(a, name, to) => {
                self.say(&format!(r"\lim_{{{name}\to "));
                self.put(to, true);
                self.say("}");
                self.held(a, matches!(a.kind, Add(_) | Neg(_) | PlusMinus(..)), true);
            }
            Reach(a, _, ends) => {
                self.say(r"\left[");
                self.put(a, true);
                self.say(r"\right]");
                self.ends(ends);
            }
            Rel(sign, a, b) => {
                self.put(a, true);
                self.say(mark(*sign));
                self.put(b, true);
            }
            List(Joint::Between, all) => {
                for (i, one) in all.iter().enumerate() {
                    match &one.kind {
                        // What is in the middle is there already.
                        Rel(sign, _, b) if i > 0 => {
                            self.say(mark(*sign));
                            self.put(b, true);
                        }
                        _ => self.put(one, true),
                    }
                }
            }
            List(joint, all) => {
                let (open, between, close) = match (joint, self.style) {
                    (Joint::Stack, _) => (r"\begin{cases}", r"\\", r"\end{cases}"),
                    (Joint::Or, Style::American) => ("", r"\text{ or }", ""),
                    (_, Style::European) => ("", r";\quad ", ""),
                    (_, Style::American) => ("", r",\quad ", ""),
                };
                self.say(open);
                for (i, one) in all.iter().enumerate() {
                    if i > 0 {
                        self.say(between);
                    }
                    self.put(one, true);
                }
                self.say(close);
            }
        }
        self.line.spans.push((start..self.line.tex.len(), node.id));
    }
}

/// Whether a multiplication needs its sign to be read right.
fn dotted(before: &Node, after: &Node) -> bool {
    fn digit(node: &Node) -> bool {
        match &node.kind {
            Num(_) => true,
            Pow(a, _) => digit(a),
            _ => false,
        }
    }
    let root = |node: &Node| matches!(node.kind, Root(..));
    let bar = |node: &Node| matches!(node.kind, Div(..));
    let minus = |node: &Node| matches!(node.kind, Neg(_));
    digit(after)
        || bar(after)
        || minus(after)
        || root(before) && !matches!(after.kind, Add(_))
        || matches!(before.kind, Call(..) | Log(..)) && matches!(after.kind, Add(_))
        || matches!(before.kind, Slope(..) | Area(..) | Sum(..) | Limit(..))
        || matches!(after.kind, Slope(..))
}
