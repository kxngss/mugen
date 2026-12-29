//! Class diagrams. Each class is a table with its name, what it has and what it does.

use super::scan::{Scan, clean};
use super::{Chart, Edge, End, Fault, Group, Node, Paint, Read, Way, first};
use crate::object::shape::{Dash, Head};

/// The marks at the ends of a relation, before the line and after it.
const LEFT: [(&str, Head); 5] = [
    ("<|", Head::TriangleOpen),
    ("()", Head::CircleOpen),
    ("*", Head::Diamond),
    ("o", Head::DiamondOpen),
    ("<", Head::Arrow),
];
const RIGHT: [(&str, Head); 5] = [
    ("|>", Head::TriangleOpen),
    ("()", Head::CircleOpen),
    ("*", Head::Diamond),
    ("o", Head::DiamondOpen),
    (">", Head::Arrow),
];

struct Reader {
    chart: Chart,
    open: Vec<usize>,
}

/// `List~int~` is a list of whole numbers.
fn typed(words: &str) -> String {
    let mut open = false;
    let own = words.trim().trim_matches('`').chars().map(|c| match c {
        '~' => {
            open = !open;
            if open { '<' } else { '>' }
        }
        c => c,
    });
    own.collect()
}

pub fn read(lines: &[(usize, &str)]) -> Read<Chart> {
    let mut reader = Reader {
        chart: Chart::default(),
        open: Vec::new(),
    };
    // The class whose braces are open.
    let mut inside: Option<usize> = None;
    for (number, line) in &lines[1..] {
        let line = line.trim_end_matches(';').trim();
        if let Some(class) = inside {
            let (own, closed) = match line.strip_suffix('}') {
                Some(own) => (own.trim(), true),
                None => (line, false),
            };
            if !own.is_empty() {
                reader.member(class, own);
            }
            if closed {
                inside = None;
            }
            continue;
        }
        match reader.statement(line) {
            Some(class) => inside = class,
            None => return Err(Fault::Line(*number, line.to_owned())),
        }
        if reader.chart.nodes.len() > super::MOST_NODES {
            return Err(Fault::Large);
        }
    }
    for node in reader.chart.nodes.iter_mut().filter(|node| node.shape.is_empty()) {
        // Sections with nothing in them only show when the other one is there.
        while node.rows.len() > 1 && node.rows.last().is_some_and(String::is_empty) {
            node.rows.pop();
        }
    }
    Ok(reader.chart)
}

impl Reader {
    fn class(&mut self, words: &str) -> Option<usize> {
        let id = words.trim().trim_matches('`');
        let id = id.split('~').next().unwrap_or(id).trim();
        if id.is_empty() || id.contains(['"', '{', '}', '<', '>']) {
            return None;
        }
        let new = !self.chart.known.contains_key(id);
        let at = self.chart.node(id, "", self.open.last().copied());
        if new {
            self.chart.nodes[at].rows = vec![id.into(), String::new(), String::new()];
        }
        if words.contains('~') {
            self.chart.nodes[at].rows[0] = typed(words);
        }
        Some(at)
    }

    /// What a class has goes in its second row, and what it does in its third.
    fn member(&mut self, class: usize, words: &str) {
        let rows = &mut self.chart.nodes[class].rows;
        if let Some(kind) = words.strip_prefix("<<").and_then(|w| w.strip_suffix(">>")) {
            rows[0] = format!("«{}»\n{}", kind.trim(), rows[0]);
            return;
        }
        let row = &mut rows[if words.contains('(') { 2 } else { 1 }];
        if !row.is_empty() {
            row.push('\n');
        }
        // What is abstract or belongs to the class has a mark at its end.
        row.push_str(typed(words).trim_end_matches(['$', '*']));
    }

    /// Reads a line, and gives the class whose braces it opens.
    fn statement(&mut self, line: &str) -> Option<Option<usize>> {
        let word = first(line);
        let rest = line[word.len()..].trim();
        match word {
            "direction" => self.chart.way = Way::named(rest)?,
            "namespace" => {
                let name = rest.strip_suffix('{')?.trim();
                self.chart.groups.push(Group {
                    id: format!("namespace {name}"),
                    words: name.into(),
                    parent: self.open.last().copied(),
                    way: None,
                    paint: Paint::default(),
                });
                self.open.push(self.chart.groups.len() - 1);
            }
            "}" => {
                self.open.pop()?;
            }
            "class" => {
                let mut scan = Scan(rest);
                let name = scan.while_in(|c| !"[{:<".contains(c));
                let class = self.class(name)?;
                if scan.eat("[") {
                    self.chart.nodes[class].rows[0] = clean(scan.until(&["]"])?.0);
                }
                if scan.space().eat(":::") {
                    scan.while_in(|c| c.is_alphanumeric() || c == '_' || c == '-');
                }
                if scan.space().eat("<<") {
                    let (kind, _) = scan.until(&[">>"])?;
                    self.member(class, &format!("<<{kind}>>"));
                }
                if scan.space().eat("{") {
                    return match scan.0.trim().strip_suffix('}') {
                        Some(own) => {
                            for own in own.split(';').filter(|own| !own.trim().is_empty()) {
                                self.member(class, own.trim());
                            }
                            Some(None)
                        }
                        None if scan.0.trim().is_empty() => Some(Some(class)),
                        None => None,
                    };
                }
                return scan.0.trim().is_empty().then_some(None);
            }
            "note" => {
                let (target, words) = match rest.strip_prefix("for ") {
                    Some(rest) => {
                        let (name, words) = rest.split_once('"')?;
                        (Some(self.class(name)?), words)
                    }
                    None => (None, rest.strip_prefix('"')?),
                };
                let words = clean(words.trim_end_matches('"'));
                note(&mut self.chart, &words, target.map(End::Node), self.open.last().copied());
            }
            "style" | "classDef" | "cssClass" | "click" | "link" | "callback" | "accTitle"
            | "accDescr" | "title"
                if !rest.is_empty() => {}
            _ if line.starts_with("<<") => {
                let (kind, name) = line[2..].split_once(">>")?;
                let class = self.class(name)?;
                self.member(class, &format!("<<{kind}>>"));
            }
            _ => return self.relation(line).or_else(|| self.told(line)),
        }
        Some(None)
    }

    /// `Duck : +swim()` tells one thing about a class.
    fn told(&mut self, line: &str) -> Option<Option<usize>> {
        let (name, member) = line.split_once(':').unwrap_or((line, ""));
        if name.trim().contains(' ') {
            return None;
        }
        let class = self.class(name)?;
        if !member.trim().is_empty() {
            self.member(class, member.trim());
        }
        Some(None)
    }

    fn relation(&mut self, line: &str) -> Option<Option<usize>> {
        let (line, words) = match line.split_once(" : ").or_else(|| line.split_once(": ")) {
            Some((line, words)) => (line.trim(), clean(words)),
            None => (line, String::new()),
        };
        // The line is where two dashes or dots are, outside of quotes.
        let mut scan = Scan(line);
        let (before, mark) = scan.until(&["--", ".."])?;
        let after = scan.0;
        let (mut before, mut after) = (before.trim_end(), after);
        let mut heads = [Head::None; 2];
        if let Some((sign, head)) = LEFT.iter().find(|(sign, _)| {
            // An o is only a mark where a space or a quote goes before it.
            before.strip_suffix(sign).is_some_and(|rest| *sign != "o" || rest.ends_with([' ', '"']))
        }) {
            (heads[0], before) = (*head, &before[..before.len() - sign.len()]);
        }
        if let Some((sign, head)) = RIGHT.iter().find(|(sign, _)| {
            let rest = after.strip_prefix(sign);
            rest.is_some_and(|rest| *sign != "o" || rest.starts_with([' ', '"']))
        }) {
            (heads[1], after) = (*head, &after[sign.len()..]);
        }
        // How many there are stands in quotes next to the line.
        let (from, many) = match before.trim().strip_suffix('"') {
            Some(rest) => rest.rsplit_once('"')?,
            None => (before, ""),
        };
        let (more, to) = match after.trim().strip_prefix('"') {
            Some(rest) => rest.split_once('"')?,
            None => ("", after),
        };
        let to = to.split(":::").next().unwrap_or(to);
        let ends = [self.class(from)?, self.class(to)?].map(End::Node);
        let words = [many, &words, more].into_iter().map(str::trim).filter(|w| !w.is_empty());
        self.chart.edges.push(Edge {
            ends,
            words: words.collect::<Vec<_>>().join("  "),
            heads,
            dash: if mark == ".." { Dash::Dashed } else { Dash::Solid },
            width: 2.0,
            unseen: false,
            long: 1,
        });
        Some(None)
    }
}

/// A note, held to what it is about.
pub fn note(chart: &mut Chart, words: &str, target: Option<End>, group: Option<usize>) {
    let at = chart.nodes.len();
    chart.nodes.push(Node {
        group,
        paint: Paint {
            fill: Some(0xfff3bf),
            line: Some(0xe0b400),
            words: Some(0x2b2b2b),
        },
        ..Node::new(&format!("note {at}"), words, "flow-card")
    });
    if let Some(target) = target {
        chart.edges.push(Edge {
            ends: [target, End::Node(at)],
            words: String::new(),
            heads: [Head::None; 2],
            dash: Dash::Dashed,
            width: 1.5,
            unseen: false,
            long: 1,
        });
    }
}
