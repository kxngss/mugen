//! Finding the objects of a PDF file: by its tables, or by looking for them if those are broken.

use super::filter::{unpack, unpredicted};
use super::syntax::{Dict, Lexer, Obj, Stream, is_space};
use crate::formats::{Kind, Refused};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// Most bytes one stream may unpack to, and all of them together.
const MOST_STREAM: usize = 256 << 20;
const MOST_ALL: usize = 2 << 30;
/// Most objects a file may have.
const MOST: u32 = 8_000_000;
/// How long a chain of references may be.
const CHAIN: usize = 32;

#[derive(Clone, Copy, Debug)]
enum Place {
    /// From here on in the file.
    At(usize),
    /// Inside a stream of objects, as the nth of them.
    In(u32, usize),
}

/// The bytes of a stream, and what is left to unpack: a picture format.
pub struct Unpacked {
    pub bytes: Rc<[u8]>,
    pub format: Option<(String, Dict)>,
}

/// An open file.
pub struct Book<'a> {
    bytes: &'a [u8],
    places: RefCell<HashMap<u32, Place>>,
    pub trailer: Dict,
    held: RefCell<HashMap<u32, Obj>>,
    /// Objects that are being read, so that none waits for itself.
    busy: RefCell<HashSet<u32>>,
    packs: RefCell<HashMap<u32, Rc<Pack>>>,
    /// How many bytes may still be unpacked.
    left: Cell<usize>,
    /// Whether its tables were damaged, and its objects had to be looked for.
    pub mended: bool,
}

/// A stream of objects: its bytes, and the number and place of each in them.
struct Pack {
    bytes: Rc<[u8]>,
    places: Vec<(u32, usize)>,
}

impl<'a> Book<'a> {
    pub fn open(bytes: &'a [u8]) -> Result<Self, Refused> {
        // Some files have a few bytes of something else in front.
        let start = bytes.len().min(1024);
        let start = find(&bytes[..start], b"%PDF-").ok_or(Refused::Not(Kind::Pdf))?;
        let bytes = &bytes[start..];
        let mut book = Self {
            bytes,
            places: RefCell::default(),
            trailer: Dict::default(),
            held: RefCell::default(),
            busy: RefCell::default(),
            packs: RefCell::default(),
            left: Cell::new(MOST_ALL),
            mended: false,
        };
        if !(book.by_tables().is_some() && book.has_pages()) {
            book.held.borrow_mut().clear();
            book.packs.borrow_mut().clear();
            book.by_looking();
            book.mended = true;
            if !book.has_pages() {
                return Err(Refused::Damaged);
            }
        }
        if !book.get(&book.trailer, "Encrypt").is_null() {
            return Err(Refused::Locked(Kind::Pdf));
        }
        Ok(book)
    }

    fn has_pages(&self) -> bool {
        let root = self.dict(self.trailer.raw("Root"));
        root.is_some_and(|root| self.dict(root.raw("Pages")).is_some())
    }

    /// Follows the tables back from the end of the file.
    fn by_tables(&mut self) -> Option<()> {
        let tail = self.bytes.len().saturating_sub(2048);
        let at = tail + rfind(&self.bytes[tail..], b"startxref")? + 9;
        let first = Lexer::new(self.bytes, at).object(false)?.num()? as usize;
        let mut next = vec![first];
        let mut seen = HashSet::new();
        while let Some(at) = next.pop() {
            if !seen.insert(at) || seen.len() > 4096 {
                continue;
            }
            let trailer = self.table(at)?;
            // Newer tables come first, and so do the ones for programs that know streams.
            for key in ["Prev", "XRefStm"] {
                if let Some(at) = trailer.raw(key).num() {
                    next.push(at as usize);
                }
            }
            if self.trailer.0.is_empty() {
                self.trailer = trailer;
            }
        }
        Some(())
    }

    /// Reads one table, and gives the dictionary that goes with it.
    fn table(&mut self, at: usize) -> Option<Dict> {
        let mut lexer = Lexer::new(self.bytes, at);
        let first = lexer.object(false)?;
        let mut places = self.places.borrow_mut();
        if first != Obj::Word("xref".into()) {
            drop(places);
            // A stream does what the table does.
            let Obj::Stream(stream) = self.at(at, None)? else {
                return None;
            };
            let bytes = self.unpacked(&stream).bytes;
            let numbers = |key: &str| -> Vec<usize> {
                match stream.dict.raw(key) {
                    Obj::List(all) => all
                        .iter()
                        .filter_map(Obj::num)
                        .map(|v| v as usize)
                        .collect(),
                    _ => Vec::new(),
                }
            };
            let wide = numbers("W");
            let [a, b, c] = wide[..] else { return None };
            if a > 8 || b > 8 || c > 8 || a + b + c == 0 {
                return None;
            }
            let mut index = numbers("Index");
            if index.is_empty() {
                index = vec![0, stream.dict.raw("Size").num()? as usize];
            }
            let mut rows = bytes.chunks_exact(a + b + c);
            let number = |bytes: &[u8]| bytes.iter().fold(0usize, |v, b| v << 8 | usize::from(*b));
            let mut places = self.places.borrow_mut();
            for part in index.chunks_exact(2) {
                for i in 0..part[1] {
                    let Some(row) = rows.next() else { break };
                    let kind = if a == 0 { 1 } else { number(&row[..a]) };
                    let (x, y) = (number(&row[a..a + b]), number(&row[a + b..]));
                    let place = match kind {
                        1 => Place::At(x),
                        2 => Place::In(x as u32, y),
                        _ => continue,
                    };
                    let id = u32::try_from(part[0] + i).ok().filter(|id| *id < MOST)?;
                    places.entry(id).or_insert(place);
                }
            }
            return Some(stream.dict.clone());
        }
        loop {
            match lexer.object(false)? {
                Obj::Word(word) if &*word == "trailer" => break,
                Obj::Num(from) => {
                    let count = lexer.object(false)?.num()?;
                    if from + count > f64::from(MOST) {
                        return None;
                    }
                    for i in 0..count as u32 {
                        let place = lexer.object(false)?.num()?;
                        lexer.object(false)?;
                        match lexer.object(false)? {
                            Obj::Word(word) if &*word == "n" => {
                                let id = from as u32 + i;
                                places.entry(id).or_insert(Place::At(place as usize));
                            }
                            Obj::Word(word) if &*word == "f" => {}
                            _ => return None,
                        }
                    }
                }
                _ => return None,
            }
        }
        match lexer.object(true)? {
            Obj::Dict(dict) => Some(Dict::clone(&dict)),
            _ => None,
        }
    }

    /// Goes through the whole file for whatever begins like an object. The last of each counts.
    fn by_looking(&mut self) {
        let mut places = HashMap::new();
        let mut trailer = Dict::default();
        let mut packs = Vec::new();
        let mut at = 0;
        while let Some(found) = find(&self.bytes[at..], b"obj") {
            let word = at + found;
            at = word + 3;
            if self.bytes[..word].ends_with(b"end") {
                continue;
            }
            // Two whole numbers stand in front.
            let back = |mut to: usize, digits: bool| {
                while to > 0 && {
                    let b = self.bytes[to - 1];
                    if digits {
                        b.is_ascii_digit()
                    } else {
                        is_space(b)
                    }
                } {
                    to -= 1;
                }
                to
            };
            let second = back(word, false);
            let second_from = back(second, true);
            let first = back(second_from, false);
            let first_from = back(first, true);
            if second == second_from || first == first_from || first == second_from {
                continue;
            }
            let digits = &self.bytes[first_from..first];
            let id = std::str::from_utf8(digits)
                .ok()
                .and_then(|d| d.parse().ok());
            let Some(id) = id.filter(|id: &u32| *id < MOST) else {
                continue;
            };
            places.insert(id, Place::At(first_from));
            // Only what comes right after tells what it is, so little of it is looked at.
            let mut lexer = Lexer::new(self.bytes, at);
            lexer.space();
            if self.bytes[lexer.at..].starts_with(b"<<")
                && let Some(Obj::Dict(dict)) = lexer.object(true)
            {
                at = lexer.at.max(at);
                match dict.raw("Type").name() {
                    Some("ObjStm") => packs.push(id),
                    Some("Catalog") if trailer.raw("Root").is_null() => {
                        trailer.0.push(("Root".into(), Obj::Ref(id)));
                    }
                    Some("XRef") => trailer.0.extend(
                        dict.0
                            .iter()
                            .filter(|(key, _)| matches!(&**key, "Root" | "Encrypt"))
                            .cloned(),
                    ),
                    _ => {}
                }
            }
        }
        *self.places.borrow_mut() = places;
        let mut at = 0;
        while let Some(found) = find(&self.bytes[at..], b"trailer") {
            at += found + 7;
            if let Some(Obj::Dict(dict)) = Lexer::new(self.bytes, at).object(true) {
                let known = dict.0.iter().filter(|(_, value)| !value.is_null());
                trailer.0.extend(known.cloned());
            }
        }
        self.trailer = trailer;
        for id in packs {
            let Some(pack) = self.pack(id) else { continue };
            let mut places = self.places.borrow_mut();
            for (i, (own, _)) in pack.places.iter().enumerate() {
                places.entry(*own).or_insert(Place::In(id, i));
            }
        }
        if self.dict(self.trailer.raw("Root")).is_none() {
            // The catalog may lie in one of those streams.
            let ids: Vec<u32> = self.places.borrow().keys().copied().collect();
            let root = ids.into_iter().find(|id| {
                let dict = self.dict(&Obj::Ref(*id));
                dict.is_some_and(|dict| dict.raw("Type").name() == Some("Catalog"))
            });
            if let Some(id) = root {
                self.trailer.0.push(("Root".into(), Obj::Ref(id)));
            }
        }
    }

    /// The object that begins somewhere in the file, if it is the one that is asked for.
    fn at(&self, at: usize, id: Option<u32>) -> Option<Obj> {
        let mut lexer = Lexer::new(self.bytes, at);
        let own = lexer.object(false)?.num()?;
        lexer.object(false)?.num()?;
        if lexer.object(false)? != Obj::Word("obj".into()) {
            return None;
        }
        if id.is_some_and(|id| f64::from(id) != own) {
            return None;
        }
        let object = lexer.object(true)?;
        let Obj::Dict(dict) = &object else {
            return Some(object);
        };
        lexer.space();
        if !self.bytes[lexer.at..].starts_with(b"stream") {
            return Some(object);
        }
        let mut from = lexer.at + 6;
        if self.bytes.get(from) == Some(&b'\r') {
            from += 1;
        }
        if self.bytes.get(from) == Some(&b'\n') {
            from += 1;
        }
        let told = self.resolved(dict.raw("Length")).num();
        let told = told.map(|v| from.saturating_add(v.max(0.0) as usize));
        // The length is right if the end is where it says.
        let right = told.filter(|to| {
            self.bytes.get(*to..).is_some_and(|rest| {
                let skip = rest.iter().take_while(|b| is_space(**b)).count();
                rest[skip..].starts_with(b"endstream")
            })
        });
        let to = right.unwrap_or_else(|| {
            let rest = &self.bytes[from.min(self.bytes.len())..];
            let end = find(rest, b"endstream").or_else(|| find(rest, b"endobj"));
            from + end.unwrap_or(rest.len())
        });
        Some(Obj::Stream(Rc::new(Stream {
            dict: Dict::clone(dict),
            from: from.min(self.bytes.len()),
            to: to.min(self.bytes.len()),
            own: None,
        })))
    }

    fn pack(&self, id: u32) -> Option<Rc<Pack>> {
        if let Some(pack) = self.packs.borrow().get(&id) {
            return Some(pack.clone());
        }
        let Obj::Stream(stream) = self.resolved(&Obj::Ref(id)) else {
            return None;
        };
        let bytes = self.unpacked(&stream).bytes;
        let count = self.get(&stream.dict, "N").num()?.clamp(0.0, 1e6) as usize;
        let first = self.get(&stream.dict, "First").num()?.max(0.0) as usize;
        let mut lexer = Lexer::new(&bytes, 0);
        let mut places = Vec::new();
        for _ in 0..count {
            let pair = [lexer.object(false), lexer.object(false)];
            let [Some(Obj::Num(own)), Some(Obj::Num(at))] = pair else {
                break;
            };
            places.push((own as u32, first.saturating_add(at.max(0.0) as usize)));
        }
        let pack = Rc::new(Pack { bytes, places });
        self.packs.borrow_mut().insert(id, pack.clone());
        Some(pack)
    }

    /// The object itself, wherever it is.
    pub fn resolved(&self, object: &Obj) -> Obj {
        let mut object = object.clone();
        for _ in 0..CHAIN {
            let Obj::Ref(id) = object else {
                return object;
            };
            if let Some(held) = self.held.borrow().get(&id) {
                object = held.clone();
                continue;
            }
            let place = self.places.borrow().get(&id).copied();
            let Some(place) = place else { return Obj::Null };
            if !self.busy.borrow_mut().insert(id) {
                return Obj::Null;
            }
            let found = match place {
                Place::At(at) => self.at(at, Some(id)),
                Place::In(pack, nth) => self.pack(pack).and_then(|pack| {
                    let own = pack.places.get(nth).filter(|(own, _)| *own == id);
                    let own = own.or_else(|| pack.places.iter().find(|(own, _)| *own == id));
                    Lexer::new(&pack.bytes, own?.1).object(true)
                }),
            };
            self.busy.borrow_mut().remove(&id);
            object = found.unwrap_or_default();
            self.held.borrow_mut().insert(id, object.clone());
        }
        Obj::Null
    }

    pub fn get(&self, dict: &Dict, key: &str) -> Obj {
        self.resolved(dict.raw(key))
    }

    /// A dictionary, or the one of a stream.
    pub fn dict(&self, object: &Obj) -> Option<Dict> {
        match self.resolved(object) {
            Obj::Dict(dict) => Some(Dict::clone(&dict)),
            Obj::Stream(stream) => Some(stream.dict.clone()),
            _ => None,
        }
    }

    pub fn list(&self, object: &Obj) -> Vec<Obj> {
        match self.resolved(object) {
            Obj::List(all) => all.iter().map(|object| self.resolved(object)).collect(),
            _ => Vec::new(),
        }
    }

    pub fn numbers(&self, object: &Obj) -> Vec<f64> {
        self.list(object).iter().filter_map(Obj::num).collect()
    }

    /// As many numbers as asked for, or nothing.
    pub fn exactly<const N: usize>(&self, object: &Obj) -> Option<[f64; N]> {
        self.numbers(object).try_into().ok()
    }

    pub fn raw<'s>(&'s self, stream: &'s Stream) -> &'s [u8] {
        match &stream.own {
            Some(own) => own,
            None => self.bytes.get(stream.from..stream.to).unwrap_or_default(),
        }
    }

    pub fn unpacked(&self, stream: &Stream) -> Unpacked {
        let either = |a: &str, b: &str| {
            let first = self.get(&stream.dict, a);
            if first.is_null() {
                self.get(&stream.dict, b)
            } else {
                first
            }
        };
        let all = |object: Obj| match object {
            Obj::List(_) => self.list(&object),
            Obj::Null => Vec::new(),
            other => vec![other],
        };
        let filters = all(either("Filter", "F"));
        let about = all(either("DecodeParms", "DP"));
        let mut bytes: Option<Vec<u8>> = None;
        for (i, filter) in filters.iter().take(16).enumerate() {
            let Some(name) = filter.name() else { continue };
            let about = about.get(i).and_then(|about| self.dict(about));
            let about = about.unwrap_or_default();
            let number = |key: &str, usual: f64| self.get(&about, key).num().unwrap_or(usual);
            if name == "Crypt" {
                continue;
            }
            let packed = bytes.as_deref().unwrap_or_else(|| self.raw(stream));
            let most = MOST_STREAM.min(self.left.get());
            let early = number("EarlyChange", 1.0) != 0.0;
            let Some(mut out) = unpack(name, packed, most, early) else {
                let format = Some((name.to_owned(), about));
                return Unpacked {
                    bytes: packed.into(),
                    format,
                };
            };
            self.left.set(self.left.get().saturating_sub(out.len()));
            let sized = |key: &str, usual: f64, most: f64| number(key, usual).clamp(1.0, most);
            out = unpredicted(
                out,
                number("Predictor", 1.0).max(0.0) as usize,
                sized("Colors", 1.0, 64.0) as usize,
                match number("BitsPerComponent", 8.0) as u8 {
                    bits @ (1 | 2 | 4 | 8 | 16) => bits.into(),
                    _ => 8,
                },
                sized("Columns", 1.0, 1e8) as usize,
            );
            bytes = Some(out);
        }
        Unpacked {
            bytes: bytes.map_or_else(|| self.raw(stream).into(), Into::into),
            format: None,
        }
    }
}

pub fn find(bytes: &[u8], what: &[u8]) -> Option<usize> {
    let first = what[0];
    let mut at = 0;
    loop {
        at += bytes.get(at..)?.iter().position(|b| *b == first)?;
        if bytes[at..].starts_with(what) {
            return Some(at);
        }
        at += 1;
    }
}

fn rfind(bytes: &[u8], what: &[u8]) -> Option<usize> {
    bytes.windows(what.len()).rposition(|part| part == what)
}
