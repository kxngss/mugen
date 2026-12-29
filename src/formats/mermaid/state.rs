//! State diagrams. A state with others in it is a group.

use super::class::note;
use super::scan::{Scan, clean};
use super::{Chart, Edge, End, Fault, Group, Paint, Read, Way, first};
use crate::object::shape::{Dash, Head};
use std::collections::HashMap;

struct Reader {
    chart: Chart,
    open: Vec<usize>,
    classes: HashMap<String, Paint>,
    classed: Vec<(String, String)>,
}

pub fn read(lines: &[(usize, &str)]) -> Read<Chart> {
    let mut reader = Reader {
        chart: Chart::default(),
        open: Vec::new(),
        classes: HashMap::new(),
        classed: Vec::new(),
    };
    // A note over several lines: what it is about and what it says so far.
    let mut noted: Option<(usize, Vec<String>)> = None;
    for (number, line) in &lines[1..] {
        if let Some((target, words)) = &mut noted {
            if *line == "end note" {
                let (target, words) = (*target, words.join("\n"));
                let group = reader.chart.nodes[target].group;
                note(&mut reader.chart, &words, Some(End::Node(target)), group);
                noted = None;
            } else {
                words.push(clean(line));
            }
            continue;
        }
        let line = line.trim_end_matches(';').trim();
        match reader.statement(line) {
            Some(target) => noted = target.map(|target| (target, Vec::new())),
            None => return Err(Fault::Line(*number, line.to_owned())),
        }
        if reader.chart.nodes.len() > super::MOST_NODES {
            return Err(Fault::Large);
        }
    }
    for (id, class) in &reader.classed {
        if let (Some(at), Some(paint)) = (reader.chart.known.get(id), reader.classes.get(class)) {
            reader.chart.nodes[*at].paint.over(paint);
        }
    }
    Ok(reader.chart)
}

impl Reader {
    /// The state with an id. `last` tells which of the two points `[*]` is.
    fn state(&mut self, words: &str, last: bool) -> Option<usize> {
        let mut parts = words.trim().splitn(2, ":::");
        let id = parts.next()?.trim();
        let group = self.open.last().copied();
        if id == "[*]" {
            // Each group has a point of its own to begin and to end at.
            let own = format!("[*] {last} {group:?}");
            let at = self.chart.node(&own, if last { "ring" } else { "circle" }, group);
            let node = &mut self.chart.nodes[at];
            (node.words, node.size, node.solid) = (String::new(), Some([22.0; 2]), true);
            return Some(at);
        }
        if id.is_empty() || id.contains(|c: char| c.is_whitespace() || "[]{}<>\"".contains(c)) {
            return None;
        }
        if let Some(class) = parts.next() {
            self.classed.push((id.into(), class.trim().into()));
        }
        Some(self.chart.node(id, "rounded", group))
    }

    /// Reads a line, and gives the state a longer note about begins with it.
    fn statement(&mut self, line: &str) -> Option<Option<usize>> {
        let word = first(line);
        let rest = line[word.len()..].trim();
        match word {
            "direction" => {
                let way = Way::named(rest)?;
                match self.open.last() {
                    Some(g) => self.chart.groups[*g].way = Some(way),
                    None => self.chart.way = way,
                }
            }
            "}" => {
                self.open.pop()?;
            }
            // Between parts that run side by side.
            "--" if rest.is_empty() => {}
            "state" => self.told(rest)?,
            "note" => {
                let rest = rest.strip_prefix("right of").or_else(|| rest.strip_prefix("left of"))?;
                let (name, words) = match rest.split_once(':') {
                    Some((name, words)) => (name, Some(words)),
                    None => (rest, None),
                };
                let target = self.state(name, false)?;
                let Some(words) = words else {
                    return Some(Some(target));
                };
                let group = self.chart.nodes[target].group;
                note(&mut self.chart, &clean(words), Some(End::Node(target)), group);
            }
            "classDef" => {
                let (names, look) = rest.split_once(' ')?;
                for name in names.split(',') {
                    self.classes.entry(name.trim().into()).or_default().read(look);
                }
            }
            "class" => {
                let (ids, name) = rest.rsplit_once(' ')?;
                let ids = ids.split(',').map(|id| (id.trim().to_owned(), name.to_owned()));
                self.classed.extend(ids);
            }
            "hide" | "scale" | "style" | "accTitle" | "accDescr" | "title" if !rest.is_empty() => {}
            _ => self.step(line)?,
        }
        Some(None)
    }

    /// What follows the word `state`.
    fn told(&mut self, rest: &str) -> Option<()> {
        let (rest, opens) = match rest.strip_suffix('{') {
            Some(rest) => (rest.trim(), true),
            None => (rest, false),
        };
        let mut scan = Scan(rest);
        let (id, words) = if scan.eat("\"") {
            let end = scan.0.find('"')?;
            let words = clean(&scan.0[..end]);
            (scan.0[end + 1..].trim().strip_prefix("as")?.trim(), words)
        } else {
            let id = scan.while_in(|c| c != '<' && !c.is_whitespace());
            (id, id.to_owned())
        };
        if opens {
            self.chart.groups.push(Group {
                id: id.into(),
                words,
                parent: self.open.last().copied(),
                way: None,
                paint: Paint::default(),
            });
            self.open.push(self.chart.groups.len() - 1);
            return Some(());
        }
        let at = self.state(id, false)?;
        let level = self.open.last().and_then(|g| self.chart.groups[*g].way);
        let level = level.unwrap_or(self.chart.way).level();
        let node = &mut self.chart.nodes[at];
        match scan.space().0.trim() {
            "<<fork>>" | "<<join>>" | "[[fork]]" | "[[join]]" => {
                (node.words, node.shape, node.solid) = (String::new(), "rect", true);
                node.size = Some(if level { [8.0, 90.0] } else { [90.0, 8.0] });
            }
            "<<choice>>" | "[[choice]]" => {
                (node.words, node.shape) = (String::new(), "flow-decision");
                node.size = Some([44.0; 2]);
            }
            _ => node.words = words,
        }
        Some(())
    }

    /// One state after another, or what a state is called.
    fn step(&mut self, line: &str) -> Option<()> {
        let Some((from, rest)) = line.split_once("-->") else {
            let (id, words) = line.split_once(':').unwrap_or((line, ""));
            let at = self.state(id, false)?;
            if !words.trim().is_empty() {
                let node = &mut self.chart.nodes[at];
                let more = clean(words);
                // The first description is its name, and the others go below.
                node.words = if node.words == node.id {
                    more
                } else {
                    format!("{}\n{more}", node.words)
                };
            }
            return Some(());
        };
        // A colon ends the name, but three of them begin a class.
        let (to, words) = match rest.replace(":::", "\u{1}").split_once(':') {
            Some((to, words)) => (to.replace('\u{1}', ":::"), clean(words)),
            None => (rest.to_owned(), String::new()),
        };
        let ends = [self.state(from, false)?, self.state(&to, true)?].map(End::Node);
        self.chart.edges.push(Edge {
            ends,
            words,
            heads: [Head::None, Head::Triangle],
            dash: Dash::Solid,
            width: 2.0,
            unseen: false,
            long: 1,
        });
        Some(())
    }
}
