//! Flowcharts.

use super::scan::{Scan, clean};
use super::{Chart, Edge, End, Fault, Group, Link, Paint, Read, Way, first};
use crate::object::shape::{Dash, Head};
use std::collections::HashMap;

/// What opens a node's words, what closes them and the shape that makes. Longer ones come first.
const BRACKETS: [(&str, &[&str], &str); 14] = [
    ("(((", &[")))"], "ring"),
    ("((", &["))"], "circle"),
    ("([", &["])"], "flow-terminator"),
    ("(", &[")"], "rounded"),
    ("[[", &["]]"], "flow-predefined"),
    ("[(", &[")]"], "flow-database"),
    ("[/", &["/]"], "flow-data"),
    ("[/", &["\\]"], "trapezoid"),
    ("[\\", &["\\]"], "flow-data"),
    ("[\\", &["/]"], "flow-manual-operation"),
    ("[", &["]"], "flow-process"),
    ("{{", &["}}"], "flow-preparation"),
    ("{", &["}"], "flow-decision"),
    (">", &["]"], "flow-card"),
];

/// The newer names of shapes, as in `A@{ shape: cyl }`.
fn shaped(name: &str) -> &'static str {
    match name {
        "rounded" | "event" => "rounded",
        "stadium" | "pill" | "terminal" => "flow-terminator",
        "subproc" | "subprocess" | "subroutine" | "fr-rect" | "framed-rectangle" => {
            "flow-predefined"
        }
        "cyl" | "cylinder" | "database" | "db" => "flow-database",
        "circle" | "circ" => "circle",
        "dbl-circ" | "double-circle" => "ring",
        "diam" | "diamond" | "decision" | "question" => "flow-decision",
        "hex" | "hexagon" | "prepare" => "flow-preparation",
        "lean-r" | "lean-right" | "in-out" | "lean-l" | "lean-left" | "out-in" => "flow-data",
        "trap-b" | "trapezoid" | "trapezoid-bottom" | "priority" => "trapezoid",
        "trap-t" | "trapezoid-top" | "inv-trapezoid" | "manual" => "flow-manual-operation",
        "doc" | "document" => "flow-document",
        "docs" | "documents" | "st-doc" => "flow-documents",
        "delay" | "half-rounded-rectangle" => "flow-delay",
        "tri" | "triangle" | "extract" => "triangle",
        "flag" | "paper-tape" => "flow-tape",
        "sl-rect" | "manual-input" | "sloped-rectangle" => "flow-manual-input",
        "win-pane" | "internal-storage" | "window-pane" => "flow-storage",
        "curv-trap" | "display" => "flow-display",
        "bow-rect" | "stored-data" => "flow-stored-data",
        "notch-rect" | "card" | "notched-rectangle" => "flow-card",
        "cloud" => "cloud",
        _ => "flow-process",
    }
}

struct Reader {
    chart: Chart,
    /// The groups that are open, from the outside in.
    open: Vec<usize>,
    classes: HashMap<String, Paint>,
    /// Which nodes and groups got which class. Classes may be told about later.
    classed: Vec<(String, String)>,
    painted: Vec<(String, Paint)>,
}

pub fn read(lines: &[(usize, &str)]) -> Read<Chart> {
    let mut reader = Reader {
        chart: Chart::default(),
        open: Vec::new(),
        classes: HashMap::new(),
        classed: Vec::new(),
        painted: Vec::new(),
    };
    for (i, (number, line)) in lines.iter().enumerate() {
        for (j, one) in statements(line).into_iter().enumerate() {
            let one = one.trim();
            let fine = if (i, j) == (0, 0) {
                let way = one[first(one).len()..].trim();
                reader.chart.way = Way::named(way).unwrap_or_default();
                way.is_empty() || Way::named(way).is_some()
            } else {
                one.is_empty() || reader.statement(one).is_some()
            };
            if !fine {
                return Err(Fault::Line(*number, one.into()));
            }
        }
        if reader.chart.nodes.len() > super::MOST_NODES || reader.chart.edges.len() > super::MOST_EDGES
        {
            return Err(Fault::Large);
        }
    }
    Ok(reader.finish())
}

/// A line cut at the semicolons between statements.
fn statements(line: &str) -> Vec<&str> {
    let (mut all, mut from) = (Vec::new(), 0);
    let (mut quoted, mut depth) = (false, 0i32);
    for (at, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '[' | '(' | '{' if !quoted => depth += 1,
            ']' | ')' | '}' if !quoted => depth -= 1,
            ';' if !quoted && depth <= 0 => {
                all.push(&line[from..at]);
                from = at + 1;
            }
            _ => {}
        }
    }
    all.push(&line[from..]);
    all
}

impl Reader {
    fn statement(&mut self, line: &str) -> Option<()> {
        let word = first(line);
        let rest = line[word.len()..].trim();
        // A node may be called like anything.
        if ["--", "==", "-.", "~~", "<", "&"].iter().any(|mark| rest.starts_with(mark)) {
            return self.chain(line);
        }
        match word {
            "subgraph" => self.group(rest),
            "end" if rest.is_empty() => {
                self.open.pop()?;
                Some(())
            }
            "direction" if Way::named(rest).is_some() => {
                match self.open.last() {
                    Some(g) => self.chart.groups[*g].way = Way::named(rest),
                    None => self.chart.way = Way::named(rest)?,
                }
                Some(())
            }
            "style" => {
                let (ids, look) = rest.split_once(' ')?;
                let mut paint = Paint::default();
                paint.read(look);
                let ids = ids.split(',').map(|id| (id.trim().to_owned(), paint.clone()));
                self.painted.extend(ids);
                Some(())
            }
            "classDef" => {
                let (names, look) = rest.split_once(' ')?;
                for name in names.split(',') {
                    self.classes.entry(name.trim().into()).or_default().read(look);
                }
                Some(())
            }
            "class" => {
                let (ids, name) = rest.rsplit_once(' ')?;
                let ids = ids.split(',').map(|id| (id.trim().to_owned(), name.to_owned()));
                self.classed.extend(ids);
                Some(())
            }
            "click" => {
                let (id, rest) = rest.split_once(' ')?;
                let rest = rest.trim().strip_prefix("href").unwrap_or(rest).trim();
                // Only addresses count. A call of a script leads nowhere here.
                let address = rest.strip_prefix('"').and_then(|r| r.split('"').next());
                let at = self.node(id);
                self.chart.nodes[at].link = address.and_then(Link::typed);
                Some(())
            }
            "linkStyle" | "accTitle" | "accDescr" if !rest.is_empty() => Some(()),
            _ => self.chain(line),
        }
    }

    fn group(&mut self, rest: &str) -> Option<()> {
        let mut scan = Scan(rest);
        let id = scan.while_in(|c| c != '[' && c != '"').trim();
        let words = if scan.eat("[") {
            clean(scan.until(&["]"])?.0)
        } else if scan.0.starts_with('"') {
            clean(scan.0)
        } else {
            clean(id)
        };
        let id = if id.is_empty() { words.as_str() } else { id };
        self.chart.groups.push(Group {
            id: id.into(),
            words: words.clone(),
            parent: self.open.last().copied(),
            way: None,
            paint: Paint::default(),
        });
        self.open.push(self.chart.groups.len() - 1);
        Some(())
    }

    /// The node with an id. One named inside a group for the first time belongs to it.
    fn node(&mut self, id: &str) -> usize {
        let group = self.open.last().copied();
        let at = self.chart.node(id, "flow-process", group);
        if self.chart.nodes[at].group.is_none() {
            self.chart.nodes[at].group = group;
        }
        at
    }

    /// Nodes with links between them.
    fn chain(&mut self, line: &str) -> Option<()> {
        let mut scan = Scan(line);
        let mut from = self.nodes(&mut scan)?;
        while !scan.space().0.is_empty() {
            let edge = link(&mut scan)?;
            let to = self.nodes(scan.space())?;
            for a in &from {
                for b in &to {
                    let ends = [End::Node(*a), End::Node(*b)];
                    self.chart.edges.push(Edge { ends, ..edge.clone() });
                }
            }
            if self.chart.edges.len() > super::MOST_EDGES {
                return Some(());
            }
            from = to;
        }
        Some(())
    }

    /// One node, or some with & between them.
    fn nodes(&mut self, scan: &mut Scan) -> Option<Vec<usize>> {
        let mut all = vec![self.one(scan)?];
        loop {
            let before = *scan;
            if !scan.space().eat("&") {
                *scan = before;
                return Some(all);
            }
            all.push(self.one(scan)?);
        }
    }

    fn one(&mut self, scan: &mut Scan) -> Option<usize> {
        scan.space();
        let id = name(scan)?;
        let at = self.node(id);
        if scan.eat("@{") {
            let (inner, _) = scan.until(&["}"])?;
            for one in inner.split(',') {
                let Some((key, value)) = one.split_once(':') else {
                    continue;
                };
                match key.trim() {
                    "shape" => self.chart.nodes[at].shape = shaped(value.trim()),
                    "label" => self.chart.nodes[at].words = clean(value),
                    _ => {}
                }
            }
        } else if BRACKETS.iter().any(|(open, ..)| scan.0.starts_with(open)) {
            let found = BRACKETS.iter().find_map(|(open, close, shape)| {
                let mut inner = *scan;
                if !inner.eat(open) {
                    return None;
                }
                let (words, _) = inner.until(close)?;
                Some((inner, words, *shape))
            });
            let (rest, words, shape) = found?;
            *scan = rest;
            (self.chart.nodes[at].words, self.chart.nodes[at].shape) = (clean(words), shape);
        }
        if scan.eat(":::") {
            let class = scan.while_in(|c| c.is_alphanumeric() || c == '_' || c == '-');
            self.classed.push((id.into(), class.into()));
        }
        Some(at)
    }

    fn finish(mut self) -> Chart {
        let mut paints: Vec<(String, Paint)> = Vec::new();
        for (id, class) in &self.classed {
            if let Some(paint) = self.classes.get(class) {
                paints.push((id.clone(), paint.clone()));
            }
        }
        paints.extend(self.painted);
        if let Some(usual) = self.classes.get("default") {
            for node in &mut self.chart.nodes {
                node.paint = usual.clone();
            }
        }
        for (id, paint) in paints {
            if let Some(group) = self.chart.groups.iter_mut().find(|g| g.id == id) {
                group.paint.over(&paint);
            } else if let Some(at) = self.chart.known.get(&id) {
                self.chart.nodes[*at].paint.over(&paint);
            }
        }
        self.chart
    }
}

/// An id. A dash is part of it unless a link begins there.
fn name<'a>(scan: &mut Scan<'a>) -> Option<&'a str> {
    let words = scan.0;
    let mut end = words.len();
    for (at, c) in words.char_indices() {
        let rest = &words[at..];
        let link = ["--", "-.", "==", "~~~", ":::", "@{"].iter().any(|mark| rest.starts_with(mark));
        if link || !(c.is_alphanumeric() || "_-.:/#$*+!?%'`".contains(c)) {
            end = at;
            break;
        }
    }
    scan.0 = &words[end..];
    Some(&words[..end]).filter(|id| !id.is_empty())
}

fn head(sign: char) -> Head {
    match sign {
        '>' | '<' => Head::Triangle,
        'o' => Head::Circle,
        'x' => Head::Bar,
        _ => Head::None,
    }
}

/// A link with its words, such as `-->|yes|` or `-- yes -->`.
fn link(scan: &mut Scan) -> Option<Edge> {
    scan.space();
    let mut start = Head::None;
    for sign in ['<', 'o', 'x'] {
        if let Some(rest) = scan.0.strip_prefix(sign)
            && ["--", "==", "-."].iter().any(|mark| rest.starts_with(mark))
        {
            (start, scan.0) = (head(sign), rest);
            break;
        }
    }
    let mut edge = Edge {
        ends: [End::Node(0); 2],
        words: String::new(),
        heads: [start, Head::None],
        dash: Dash::Solid,
        width: 2.0,
        unseen: false,
        long: 1,
    };
    if scan.0.starts_with("~~~") {
        edge.long = (scan.while_in(|c| c == '~').len() - 2).min(8);
        edge.unseen = true;
        return Some(edge);
    }
    let end = |scan: &mut Scan| {
        let sign = scan.0.chars().next().filter(|c| ">ox".contains(*c))?;
        scan.0 = &scan.0[1..];
        Some(head(sign))
    };
    let closed;
    if scan.0.starts_with("-.") {
        edge.dash = Dash::Dashed;
        scan.eat("-");
        let dots = scan.while_in(|c| c == '.').len();
        closed = scan.eat("-");
        edge.long = dots;
        if !closed {
            let (words, _) = scan.until(&[".-"])?;
            edge.words = clean(words);
            scan.while_in(|c| c == '-' || c == '.');
        }
        edge.heads[1] = end(scan).unwrap_or(Head::None);
    } else {
        let mark = scan.0.chars().next().filter(|c| *c == '-' || *c == '=')?;
        let count = scan.while_in(|c| c == mark).len();
        if count < 2 {
            return None;
        }
        if mark == '=' {
            edge.width = 3.5;
        }
        // A head right after the dashes ends the link. An o or x also begins words.
        let same = if mark == '-' { "--" } else { "==" };
        let round = scan.0.strip_prefix(['o', 'x']);
        let tip = scan.0.starts_with('>')
            || round.is_some_and(|rest| rest.starts_with(' ') || !rest.contains(same));
        closed = count > 2 || tip;
        if closed {
            let tip = end(scan);
            edge.long = if tip.is_some() { count - 1 } else { count - 2 };
            edge.heads[1] = tip.unwrap_or(Head::None);
        } else {
            let (words, _) = scan.until(&[same])?;
            edge.words = clean(words);
            let more = scan.while_in(|c| c == mark).len();
            let tip = end(scan);
            edge.long = if tip.is_some() { more + 1 } else { more };
            edge.heads[1] = tip.unwrap_or(Head::None);
        }
    }
    edge.long = edge.long.clamp(1, 8);
    if scan.space().eat("|") {
        edge.words = clean(scan.until(&["|"])?.0);
    }
    Some(edge)
}
