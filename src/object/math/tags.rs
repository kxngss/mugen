//! Which letter of the LaTeX every letter of a formula is. RaTeX keeps no such thing, but it does
//! carry a colour from every letter it reads to the one it places. So each gets a colour that is
//! really a number, and the number says where the letter comes from.

use super::set::shown;
use ratex_parser::ParseNode;
use rune::Color;
use serde_json::{Value, json};
use std::ops::Range;

/// What the colour of a letter stands for.
#[derive(Clone, Default)]
pub struct Tag {
    pub at: Option<Range<usize>>,
    pub letter: Option<String>,
    /// The colour the LaTeX gives it.
    pub own: Option<Color>,
}

impl Tag {
    /// The one a colour is the number of. Real ones are not this close to clear.
    pub fn of<'a>(color: &ratex_types::Color, tags: &'a [Self]) -> Option<&'a Self> {
        if color.r < 0.0 || (color.a * 255.0).round() != 1.0 {
            return None;
        }
        let [r, g, b] = [color.r, color.g, color.b].map(|v| (v * 255.0).round() as usize);
        tags.get(r << 16 | g << 8 | b)
    }
}

/// Greek letters that can stand for a number, as other letters do.
const GREEK: &str = "alpha beta gamma delta epsilon varepsilon zeta eta theta vartheta iota kappa \
    varkappa lambda mu nu xi omicron pi varpi rho varrho sigma varsigma tau upsilon phi varphi chi \
    psi omega Gamma Delta Theta Lambda Xi Pi Sigma Upsilon Phi Psi Omega";

/// The letter some LaTeX is, if it is one.
pub fn letter(text: &str) -> Option<&str> {
    let mut letters = text.chars();
    let single = letters.next().is_some_and(char::is_alphabetic) && letters.next().is_none();
    let greek = text.strip_prefix('\\');
    let greek = greek.is_some_and(|name| GREEK.split_whitespace().any(|own| own == name));
    (single || greek).then_some(text)
}

/// The nodes with a tag on every letter, sign and bar, and what the tags say. `before` is how many
/// bytes were put before `source` to read it.
pub fn tagged(nodes: Vec<ParseNode>, source: &str, before: usize) -> (Vec<ParseNode>, Vec<Tag>) {
    let Ok(mut tree) = serde_json::to_value(&nodes) else {
        return (nodes, Vec::new());
    };
    let mut tagger = Tagger {
        source,
        before,
        tags: Vec::new(),
        // The d of a derivative or an integral is a sign.
        d: [r"\int", r"\iint", r"\frac{d", r"\dfrac{d", r"\frac d"]
            .iter()
            .any(|sign| source.contains(sign)),
    };
    tagger.walk(&mut tree, None);
    match serde_json::from_value(tree) {
        Ok(done) => (done, tagger.tags),
        Err(_) => (nodes, Vec::new()),
    }
}

struct Tagger<'a> {
    source: &'a str,
    before: usize,
    tags: Vec<Tag>,
    d: bool,
}

fn kind(node: &Value) -> &str {
    node.get("type").and_then(Value::as_str).unwrap_or_default()
}

fn leaf(node: &Value) -> bool {
    let math = node.get("mode").and_then(Value::as_str) == Some("math");
    math && matches!(kind(node), "atom" | "mathord" | "textord" | "op-token")
}

/// Whether it is a letter in a font that leaves it the same letter.
fn fonted(node: &Value) -> bool {
    let font = node.get("font").and_then(Value::as_str).unwrap_or_default();
    let same = ["mathbf", "mathit", "mathsf", "boldsymbol", "bm"];
    kind(node) == "font" && same.contains(&font.trim_start_matches('\\'))
}

impl Tagger<'_> {
    fn wrap(&mut self, body: Value, tag: Tag) -> Value {
        let id = self.tags.len();
        // Formulas are far shorter than there are numbers.
        self.tags.push(tag);
        json!({
            "type": "html",
            "mode": "math",
            "attributes": { "style": format!("color:#{id:06x}01") },
            "body": if body.is_array() { body } else { Value::Array(vec![body]) },
        })
    }

    /// Where a letter is in the LaTeX. One out of a command says where it is in that, which only
    /// counts if the same letter is there too.
    fn place(&self, node: &Value) -> Option<Range<usize>> {
        let loc = node.get("loc")?;
        let end = |key: &str| (loc.get(key)?.as_u64()? as usize).checked_sub(self.before);
        let at = end("start")?..end("end")?;
        let text = node.get("text")?.as_str()?;
        (self.source.get(at.clone()) == Some(text)).then_some(at)
    }

    /// From the first to the last letter in a node.
    fn span(&self, node: &Value) -> Option<Range<usize>> {
        let join = |a: Range<usize>, b: Range<usize>| a.start.min(b.start)..a.end.max(b.end);
        match node {
            Value::Array(all) => all.iter().filter_map(|one| self.span(one)).reduce(join),
            Value::Object(_) if leaf(node) => self.place(node),
            Value::Object(parts) => parts.values().filter_map(|one| self.span(one)).reduce(join),
            _ => None,
        }
    }

    /// The same with the command before it and the braces around it.
    fn around(&self, node: &Value, name: &str, close: &str) -> Option<Range<usize>> {
        let at = self.span(node)?;
        let start = self.source[..at.start].rfind(name)?;
        let end = self.source[at.end..].find(close)?;
        Some(start..at.end + end + close.len())
    }

    fn tag(&self, node: &Value, own: Option<Color>, letters: bool) -> Tag {
        let text = node.get("text").and_then(Value::as_str).unwrap_or_default();
        let letter = letter(text).filter(|text| letters && !(self.d && *text == "d"));
        Tag {
            at: self.place(node),
            letter: letter.map(str::to_owned),
            own,
        }
    }

    /// The tag of what is a single letter, whatever its font.
    fn single(&self, node: &Value, own: Option<Color>) -> Option<Tag> {
        if leaf(node) {
            return Some(self.tag(node, own, true));
        }
        let body = node.get("body").filter(|_| kind(node) == "font")?;
        let body = match body.get("body").and_then(Value::as_array) {
            Some(all) if kind(body) == "ordgroup" && all.len() == 1 => &all[0],
            _ => body,
        };
        leaf(body).then(|| self.tag(body, own, fonted(node)))
    }

    /// Keeps what is in there from taking the tag of what is around it.
    fn apart(&mut self, node: &mut Value, own: Option<Color>) {
        self.walk(node, own);
        if node.is_null() {
            return;
        }
        let tag = Tag {
            own,
            ..Tag::default()
        };
        let list = node.is_array();
        let whole = self.wrap(node.take(), tag);
        *node = if list {
            Value::Array(vec![whole])
        } else {
            whole
        };
    }

    fn walk(&mut self, node: &mut Value, own: Option<Color>) {
        if let Value::Array(all) = node {
            all.iter_mut().for_each(|one| self.walk(one, own));
            return;
        }
        if !node.is_object() {
            return;
        }
        if let Some(tag) = self.single(node, own) {
            *node = self.wrap(node.take(), tag);
            return;
        }
        match kind(node) {
            "text" | "verb" | "op" | "operatorname" | "html" | "htmlmathml" | "href" | "cdArrow"
            | "cdlabel" | "cdlabelparent" | "spacing" | "accent-token" => {}
            "font" => {
                // Every letter can only be told apart if each has the font for itself.
                let font = node["font"].clone();
                let body = node["body"].get_mut("body").and_then(Value::as_array_mut);
                match body.filter(|all| all.iter().all(leaf)) {
                    Some(all) if fonted(&json!({ "type": "font", "font": font })) => {
                        let each = all.iter_mut().map(|one| {
                            json!({ "type": "font", "mode": "math", "font": font, "body": one.take() })
                        });
                        let mut each = Value::Array(each.collect());
                        self.walk(&mut each, own);
                        *node = json!({ "type": "ordgroup", "mode": "math", "body": each });
                    }
                    _ => {
                        let tag = Tag {
                            at: self.span(node),
                            letter: None,
                            own,
                        };
                        *node = self.wrap(node.take(), tag);
                    }
                }
            }
            "color" => {
                let color = node["color"].as_str().and_then(ratex_types::Color::parse);
                self.walk(&mut node["body"], color.as_ref().map(shown).or(own));
            }
            "supsub" => {
                // RaTeX looks at the letter itself for where its exponent goes, so the tag of that
                // goes around all of it.
                let base = node.get("base").and_then(|base| self.single(base, own));
                for part in ["sup", "sub"] {
                    match node.get_mut(part) {
                        Some(part) if base.is_some() => self.apart(part, own),
                        Some(part) => self.walk(part, own),
                        None => {}
                    }
                }
                match base {
                    Some(tag) => *node = self.wrap(node.take(), tag),
                    None => {
                        if let Some(base) = node.get_mut("base") {
                            self.walk(base, own);
                        }
                    }
                }
            }
            "genfrac" => {
                let at = self.span(node);
                for part in ["numer", "denom"] {
                    self.apart(&mut node[part], own);
                }
                *node = self.wrap(
                    node.take(),
                    Tag {
                        at,
                        letter: None,
                        own,
                    },
                );
            }
            "sqrt" => {
                let at = self.around(&node["body"], r"\sqrt", "");
                for part in ["body", "index"] {
                    if let Some(part) = node.get_mut(part) {
                        self.apart(part, own);
                    }
                }
                *node = self.wrap(
                    node.take(),
                    Tag {
                        at,
                        letter: None,
                        own,
                    },
                );
            }
            "leftright" => {
                let at = self.around(&node["body"], r"\left", r"\right");
                self.apart(&mut node["body"], own);
                *node = self.wrap(
                    node.take(),
                    Tag {
                        at,
                        letter: None,
                        own,
                    },
                );
            }
            _ => {
                if let Value::Object(parts) = node {
                    parts.values_mut().for_each(|part| self.walk(part, own));
                }
            }
        }
    }
}
