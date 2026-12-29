//! Mind maps: how far a line is moved in says what it hangs on. They become Mugen's own maps, so
//! they go on being one after they are drawn.

use super::scan::clean;
use super::{Fault, MOST_NODES, Read};
use crate::object::Object;
use crate::tools::mind_map;
use std::sync::Arc;

/// What is around the words of a node. Its form is the map's, whatever it says here.
const AROUND: [(&str, &str); 7] = [
    ("((", "))"),
    ("{{", "}}"),
    ("))", "(("),
    ("(-", "-)"),
    (")", "("),
    ("(", ")"),
    ("[", "]"),
];

/// How far a line is moved in. A tab goes on to the next fourth place.
fn depth(line: &str) -> usize {
    let blank = line.chars().take_while(|c| c.is_whitespace());
    blank.fold(0, |at, c| if c == '\t' { (at / 4 + 1) * 4 } else { at + 1 })
}

fn words(line: &str) -> String {
    // An id may stand before what is around the words, but not in quotes.
    let quote = line.find('"').unwrap_or(line.len());
    let inner = AROUND.iter().filter_map(|(open, close)| {
        let at = line[..quote].find(open)?;
        let inner = line[at + open.len()..].strip_suffix(close)?;
        Some((at, inner))
    });
    // The first there is, and of those that begin alike the longer one, which is listed first.
    let first = inner.reduce(|a, b| if b.0 < a.0 { b } else { a });
    clean(first.map_or(line, |(_, inner)| inner))
}

/// `lines` are those of `source` that say something, without what they are moved in by.
pub fn draw(source: &str, lines: &[(usize, &str)]) -> Read<Vec<Arc<Object>>> {
    let raw: Vec<&str> = source.lines().collect();
    let mut nodes: Vec<(String, usize)> = Vec::new();
    // Those a line could hang on, and how far each is moved in.
    let mut open: Vec<(usize, usize)> = Vec::new();
    for (number, line) in lines.iter().skip(1) {
        // Icons and classes are about the node before.
        if line.starts_with(":::") || line.starts_with("::icon") {
            continue;
        }
        let depth = depth(raw.get(number - 1).copied().unwrap_or_default());
        while open.last().is_some_and(|(_, other)| *other >= depth) {
            open.pop();
        }
        let on = match open.last() {
            Some((on, _)) => *on,
            None if nodes.is_empty() => 0,
            // There is one middle.
            None => return Err(Fault::Line(*number, (*line).into())),
        };
        open.push((nodes.len(), depth));
        nodes.push((words(line), on));
        if nodes.len() > MOST_NODES {
            return Err(Fault::Large);
        }
    }
    if nodes.is_empty() {
        return Err(Fault::Empty);
    }
    Ok(mind_map::drawn(&nodes))
}
