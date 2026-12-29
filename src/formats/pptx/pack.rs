//! What a `.pptx` file is made of: a zip of parts, most of them XML, that name each other in lists
//! beside them. Nothing it says about itself is believed: every part is measured while it is
//! unpacked, and there is an end to how much there may be and how deep it may go.

use super::super::{Kind, Refused};
use rune_deflate::{crc32, decompress_raw_limit};
use std::collections::HashMap;
use xml::reader::{EventReader, XmlEvent};

/// The most parts a file may have.
const MOST_PARTS: usize = 50_000;
/// The most bytes one part of XML may have, and all that is unpacked together.
const MOST_XML: usize = 32 << 20;
const MOST_UNPACKED: usize = 1 << 30;
/// The most elements in one part, and how deep they may lie in each other.
const MOST_NODES: usize = 1_000_000;
const DEEPEST: usize = 128;

/// An element with everything in it. Names are without what stands before their colon, but
/// attributes that name another part keep an `r:`.
#[derive(Debug, Default)]
pub struct Node {
    pub name: String,
    attributes: Vec<(String, String)>,
    pub kids: Vec<Node>,
    pub text: String,
}

impl Node {
    pub fn child(&self, name: &str) -> Option<&Self> {
        self.kids.iter().find(|kid| kid.name == name)
    }

    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Self> {
        self.kids.iter().filter(move |kid| kid.name == name)
    }

    /// What is reached by going from child to child.
    pub fn down(&self, path: &[&str]) -> Option<&Self> {
        path.iter().try_fold(self, |node, name| node.child(name))
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        let found = self.attributes.iter().find(|(name, _)| name == key);
        found.map(|(_, value)| value.as_str())
    }

    /// A number that can be worked with.
    pub fn number(&self, key: &str) -> Option<f64> {
        let value: f64 = self.get(key)?.trim().parse().ok()?;
        (value.abs() <= 1e12).then_some(value)
    }

    /// A share, which is written in thousandths of a percent or with a percent sign.
    pub fn share(&self, key: &str) -> Option<f64> {
        match self.get(key)?.trim().strip_suffix('%') {
            Some(percent) => percent.parse::<f64>().ok().map(|v| v / 100.0),
            None => self.number(key).map(|v| v / 100_000.0),
        }
        .filter(|share| share.abs() <= 1e6)
    }

    pub fn flag(&self, key: &str) -> Option<bool> {
        self.get(key).map(|value| matches!(value, "1" | "true" | "on"))
    }

    /// Whether something called this is anywhere in it.
    pub fn holds(&self, name: &str) -> bool {
        self.kids.iter().any(|kid| kid.name == name || kid.holds(name))
    }
}

pub fn tree(bytes: &[u8]) -> Result<Node, Refused> {
    let mut open: Vec<Node> = Vec::new();
    let mut count = 0;
    for event in EventReader::new(bytes) {
        match event.map_err(|_| Refused::Damaged)? {
            XmlEvent::StartElement {
                name, attributes, ..
            } => {
                count += 1;
                if count > MOST_NODES || open.len() >= DEEPEST {
                    return Err(Refused::Huge);
                }
                let attribute = |one: xml::attribute::OwnedAttribute| {
                    let space = one.name.namespace.as_deref().unwrap_or_default();
                    let key = match one.name.prefix {
                        _ if space.ends_with("/relationships") => format!("r:{}", one.name.local_name),
                        Some(prefix) => format!("{prefix}:{}", one.name.local_name),
                        None => one.name.local_name,
                    };
                    (key, one.value)
                };
                open.push(Node {
                    name: name.local_name,
                    attributes: attributes.into_iter().map(attribute).collect(),
                    ..Node::default()
                });
            }
            XmlEvent::EndElement { .. } => {
                let done = open.pop().ok_or(Refused::Damaged)?;
                match open.last_mut() {
                    Some(over) => over.kids.push(done),
                    None => return Ok(done),
                }
            }
            XmlEvent::Characters(words) | XmlEvent::Whitespace(words) | XmlEvent::CData(words) => {
                if let Some(node) = open.last_mut() {
                    node.text.push_str(&words);
                }
            }
            _ => {}
        }
    }
    Err(Refused::Damaged)
}

/// Where a part leads.
pub struct Relation {
    /// The last word of its address, such as `slideLayout`.
    pub kind: String,
    /// Another part, or an address on the web if it is `outside`.
    pub target: String,
    pub outside: bool,
}

/// A part of XML with where it leads.
#[derive(Default)]
pub struct Part {
    pub root: Node,
    relations: HashMap<String, Relation>,
}

impl Part {
    pub fn relation(&self, id: &str) -> Option<&Relation> {
        self.relations.get(id)
    }

    /// The first part of a kind it leads to.
    pub fn leads(&self, kind: &str) -> Option<&str> {
        let mut all: Vec<(&String, &Relation)> = self.relations.iter().collect();
        all.sort_by_key(|(id, _)| *id);
        let found = all.iter().find(|(_, one)| one.kind == kind && !one.outside);
        found.map(|(_, one)| one.target.as_str())
    }
}

#[derive(Clone, Copy)]
struct Place {
    at: usize,
    packed: usize,
    size: usize,
    sum: u32,
    method: u16,
}

pub struct Pack<'a> {
    bytes: &'a [u8],
    places: HashMap<String, Place>,
    /// How many bytes may still be unpacked.
    left: usize,
}

fn short(bytes: &[u8], at: usize) -> Option<usize> {
    let pair = bytes.get(at..at.checked_add(2)?)?;
    Some(usize::from(u16::from_le_bytes(pair.try_into().ok()?)))
}

fn long(bytes: &[u8], at: usize) -> Option<usize> {
    let four = bytes.get(at..at.checked_add(4)?)?;
    usize::try_from(u32::from_le_bytes(four.try_into().ok()?)).ok()
}

/// Parts are found whatever the case of their names.
fn key(path: &str) -> String {
    path.trim_start_matches('/').to_lowercase()
}

/// `path` as seen from the part `from`.
fn beside(from: &str, path: &str) -> String {
    let mut steps: Vec<&str> = match path.starts_with('/') {
        true => Vec::new(),
        false => from.split('/').collect(),
    };
    steps.pop();
    for step in path.split('/') {
        match step {
            "" | "." => {}
            ".." => drop(steps.pop()),
            step => steps.push(step),
        }
    }
    steps.join("/")
}

impl<'a> Pack<'a> {
    pub fn open(bytes: &'a [u8]) -> Result<Self, Refused> {
        if bytes.is_empty() {
            return Err(Refused::Empty);
        }
        // Protected files and those of old versions are in the container that came before.
        if bytes.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]) {
            let sign: Vec<u8> = "EncryptedPackage".bytes().flat_map(|b| [b, 0]).collect();
            let locked = bytes.windows(sign.len()).any(|part| part == sign);
            return Err(match locked {
                true => Refused::Locked(Kind::PowerPoint),
                false => Refused::Older(Kind::PowerPoint),
            });
        }
        if !bytes.starts_with(b"PK") {
            return Err(Refused::Not(Kind::PowerPoint));
        }
        let places = Self::contents(bytes).ok_or(Refused::Damaged)?;
        if places.len() > MOST_PARTS {
            return Err(Refused::Huge);
        }
        Ok(Self {
            bytes,
            places,
            left: MOST_UNPACKED,
        })
    }

    /// The list at the end of the file of what is in it.
    fn contents(bytes: &[u8]) -> Option<HashMap<String, Place>> {
        // After the list comes its end, and after that at most a comment.
        let last = bytes.len().checked_sub(22)?;
        let end = (last.saturating_sub(0xffff)..=last)
            .rev()
            .find(|at| bytes[*at..].starts_with(b"PK\x05\x06"))?;
        let count = short(bytes, end + 10)?;
        let mut at = long(bytes, end + 16)?;
        let mut places = HashMap::new();
        for _ in 0..count {
            if !bytes.get(at..)?.starts_with(b"PK\x01\x02") {
                return None;
            }
            let [name, extra, comment] = [28, 30, 32].map(|by| short(bytes, at + by));
            let (name, extra, comment) = (name?, extra?, comment?);
            let called = String::from_utf8_lossy(bytes.get(at + 46..at + 46 + name)?);
            let place = Place {
                method: u16::try_from(short(bytes, at + 10)?).ok()?,
                sum: u32::try_from(long(bytes, at + 16)?).ok()?,
                packed: long(bytes, at + 20)?,
                size: long(bytes, at + 24)?,
                at: long(bytes, at + 42)?,
            };
            places.insert(key(&called), place);
            at += 46 + name + extra + comment;
        }
        Some(places)
    }

    /// The bytes of a part. `None` if there is none of that name.
    pub fn bytes(&mut self, path: &str) -> Result<Option<Vec<u8>>, Refused> {
        let Some(place) = self.places.get(&key(path)).copied() else {
            return Ok(None);
        };
        self.left = self.left.checked_sub(place.size).ok_or(Refused::Huge)?;
        let unpacked = self.unpack(place).ok_or(Refused::Damaged)?;
        if unpacked.len() != place.size || crc32(&unpacked) != place.sum {
            return Err(Refused::Damaged);
        }
        Ok(Some(unpacked))
    }

    fn unpack(&self, place: Place) -> Option<Vec<u8>> {
        let head = place.at;
        if !self.bytes.get(head..)?.starts_with(b"PK\x03\x04") {
            return None;
        }
        // Its name and what follows it can be longer here than in the list.
        let from = head + 30 + short(self.bytes, head + 26)? + short(self.bytes, head + 28)?;
        let packed = self.bytes.get(from..from.checked_add(place.packed)?)?;
        match place.method {
            0 => Some(packed.to_vec()),
            8 => decompress_raw_limit(packed, place.size).ok(),
            _ => None,
        }
    }

    fn xml(&mut self, path: &str) -> Result<Option<Node>, Refused> {
        let size = self.places.get(&key(path)).map_or(0, |place| place.size);
        if size > MOST_XML {
            return Err(Refused::Huge);
        }
        self.bytes(path)?.map(|bytes| tree(&bytes)).transpose()
    }

    /// Where the presentation itself is.
    pub fn main(&mut self) -> Result<String, Refused> {
        let list = self.xml("_rels/.rels")?;
        let list = list.ok_or(Refused::Not(Kind::PowerPoint))?;
        let ends = |one: &&Node| one.get("Type").is_some_and(|kind| kind.ends_with("/officeDocument"));
        let main = list.kids.iter().find(ends).and_then(|one| one.get("Target"));
        main.map(|target| beside("", target))
            .ok_or(Refused::Not(Kind::PowerPoint))
    }

    pub fn part(&mut self, path: &str) -> Result<Option<Part>, Refused> {
        let Some(root) = self.xml(path)? else {
            return Ok(None);
        };
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        let list = self.xml(&format!("{folder}/_rels/{name}.rels"))?;
        let list = list.unwrap_or_default();
        let relation = |one: &Node| {
            let (outside, target) = (one.get("TargetMode") == Some("External"), one.get("Target")?);
            let relation = Relation {
                kind: one.get("Type")?.rsplit('/').next()?.to_owned(),
                target: match outside {
                    true => target.to_owned(),
                    false => beside(path, target),
                },
                outside,
            };
            Some((one.get("Id")?.to_owned(), relation))
        };
        Ok(Some(Part {
            root,
            relations: list.kids.iter().filter_map(relation).collect(),
        }))
    }
}
