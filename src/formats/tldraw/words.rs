//! Words the way tldraw keeps them: a tree of paragraphs and lists with marks on stretches.

use crate::formats::Notes;
use crate::formats::json_values::{num, words};
use crate::object::link::Link;
use crate::object::text::parts::Parts;
use rune::rune_json::{Value, json};

/// What highlighted words get behind them.
const MARKER: u32 = 0xfddd00;

/// The words of a shape, from its tree or from the plain text older files have.
pub fn read(props: &Value, notes: &mut Notes) -> (String, Parts) {
    let Some(root) = props.get("richText") else {
        return (words(props, "text").to_owned(), Parts::default());
    };
    let mut reader = Reader {
        text: String::new(),
        parts: Parts::default(),
        begun: false,
        notes,
    };
    reader.blocks(root, "", 0);
    (reader.text, reader.parts)
}

struct Reader<'a> {
    text: String,
    parts: Parts,
    begun: bool,
    notes: &'a mut Notes,
}

impl Reader<'_> {
    /// The lines of a block. `mark` goes before the first of them.
    fn blocks(&mut self, block: &Value, mark: &str, deep: usize) {
        let all = block
            .get("content")
            .and_then(Value::as_array)
            .unwrap_or(&[]);
        let mut first = true;
        let mut count = num(block.get("attrs").unwrap_or(&Value::Null), "start", 1.0);
        for child in all.iter().filter(|_| deep < 100) {
            let kind = words(child, "type");
            let mark = if first { mark } else { "" };
            match (kind, words(block, "type")) {
                ("listItem" | "taskItem", list) => {
                    let indent = "   ".repeat(deep / 2);
                    let own = if list == "orderedList" {
                        format!("{indent}{count}. ")
                    } else {
                        format!("{indent}• ")
                    };
                    count += 1.0;
                    self.blocks(child, &own, deep + 1);
                }
                ("bulletList" | "orderedList" | "taskList" | "blockquote", _) => {
                    self.blocks(child, mark, deep + 1);
                }
                _ => {
                    if self.begun {
                        self.text.push('\n');
                    }
                    self.begun = true;
                    self.text.push_str(mark);
                    let from = self.text.len();
                    self.line(child);
                    if kind == "heading" {
                        let to = self.text.len();
                        self.parts.restyle(from, to, |style| style.bold = true);
                    }
                }
            }
            first = false;
        }
    }

    fn line(&mut self, block: &Value) {
        for piece in block
            .get("content")
            .and_then(Value::as_array)
            .unwrap_or(&[])
        {
            if words(piece, "type") == "hardBreak" {
                self.text.push('\n');
                continue;
            }
            let from = self.text.len();
            self.text.push_str(words(piece, "text"));
            let to = self.text.len();
            for mark in piece.get("marks").and_then(Value::as_array).unwrap_or(&[]) {
                let kind = words(mark, "type");
                let link = (kind == "link")
                    .then(|| Link::typed(words(mark.get("attrs").unwrap_or(&Value::Null), "href")))
                    .flatten();
                if kind == "link" && link.is_none() {
                    self.notes
                        .add(tr!("infinity.excalidraw.a_link_was_left_out"));
                }
                self.parts.restyle(from, to, |style| match kind {
                    "bold" => style.bold = true,
                    "italic" => style.italic = true,
                    "strike" => style.strike = true,
                    "underline" => style.underline = true,
                    "code" => style.code = true,
                    "link" => style.link.clone_from(&link),
                    "highlight" => style.back = Some(MARKER),
                    _ => {}
                });
            }
        }
    }
}

/// The tree for words, with what tldraw knows of their look: bold, italic and struck through, and
/// where they lead.
pub fn write(text: &str, parts: &Parts, all: [bool; 3]) -> Value {
    let mut at = 0;
    let mut paragraphs = Vec::new();
    for line in text.split('\n') {
        let end = at + line.len();
        let mut pieces = Vec::new();
        let mut piece = |from: usize, to: usize, on: [bool; 3], code: bool, link: Option<&str>| {
            // An empty text is an error over there.
            if from == to {
                return;
            }
            let mut marks: Vec<Value> = ["bold", "italic", "strike"]
                .into_iter()
                .zip(on)
                .filter(|(_, on)| *on)
                .map(|(name, _)| json!({ "type": name }))
                .collect();
            if code {
                marks.push(json!({ "type": "code" }));
            }
            if let Some(address) = link {
                marks.push(json!({ "type": "link", "attrs": { "href": address } }));
            }
            let mut piece = json!({ "type": "text", "text": &line[from..to] });
            if !marks.is_empty()
                && let Some(piece) = piece.as_object_mut()
            {
                piece.push(("marks".into(), Value::Array(marks)));
            }
            pieces.push(piece);
        };
        let mut done = 0;
        for (from, to, style) in parts.within(at, end) {
            piece(done, from, all, false, None);
            let on = [style.bold, style.italic, style.strike];
            let link = style.link.as_ref().and_then(Link::address);
            piece(from, to, [0, 1, 2].map(|i| on[i] || all[i]), style.code, link);
            done = to;
        }
        piece(done, line.len(), all, false, None);
        paragraphs.push(if pieces.is_empty() {
            json!({ "type": "paragraph" })
        } else {
            json!({ "type": "paragraph", "content": Value::Array(pieces) })
        });
        at = end + 1;
    }
    json!({ "type": "doc", "content": Value::Array(paragraphs) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn styled_words_go_there_and_back() {
        let text = "one two\n\nthree é four";
        let mut parts = Parts::default();
        parts.restyle(4, 7, |style| style.bold = true);
        parts.restyle(9, 17, |style| style.strike = true);
        parts.restyle(10, 12, |style| style.code = true);
        parts.restyle(0, 3, |style| style.link = Link::typed("https://a.b"));
        let tree = write(text, &parts, [false; 3]);
        let mut notes = Notes::default();
        let back = read(&json!({ "richText": tree }), &mut notes);
        assert_eq!(back, (text.to_owned(), parts));
        assert_eq!(read(&json!({ "text": "old" }), &mut notes).0, "old");
    }

    #[test]
    fn lists_become_lines_with_their_marks() {
        let item = |text: &str| {
            let words = json!([{ "type": "text", "text": text }]);
            json!({ "type": "listItem", "content": [{ "type": "paragraph", "content": words }] })
        };
        let list = json!({ "type": "orderedList", "content": [item("a"), item("b")] });
        let tree = json!({ "richText": { "type": "doc", "content": [list] } });
        assert_eq!(read(&tree, &mut Notes::default()).0, "1. a\n2. b");
    }
}
