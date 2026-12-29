//! What goes over the connection. Everything is a frame: a kind, a length and that many bytes. Most
//! frames hold JSON. What objects share, ink, pictures and sounds, goes ahead in frames of its own, once,
//! and either side says from then on which it means. Nothing that comes in is trusted: whatever is
//! too large, does not make sense or could not have been made in Mugen goes no further than here.

use super::rules::{Act, LONGEST, Lead, MOST_VOTES, Rules, State, Takes, Tally, Timer, Vote, Who};
use super::shared_document::{Level, MOST_LAYERS, MOST_OBJECTS, Op, Place};
use crate::audio::MOST_BYTES;
use crate::file::Stored;
use crate::file::mugen_format::{Shelf, body, get, store_body};
use crate::object::audio::Sound as Clip;
use crate::object::image::Picture;
use crate::object::ink::{self, Stroke};
use crate::object::{Body, Cut, Guard, Object, fresh};
use crate::pages::layers::Layer;
use crate::pages::paper::Paper;
use crate::pages::present::Talk;
use crate::tools::laser::{Beam, MOST as MOST_PLACES, PIECES, Piece};
use crate::tools::{image::decode, plausible};
use rune::rune_json::{Value, json, parse_owned, to_vec};
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Goes up with every change to what is sent. Both sides must have the same. 2 has formulas, 3
/// the highlights in them, 4 their graphs, 5 sounds, 6 links, 7 how a laser pointer looks, 8 one
/// without glow and trail, 9 what the host has set for everybody, and who made what, 10 what pages
/// have for presenting them.
pub const VERSION: u64 = 10;

/// The kinds of frames.
pub const NOTE: u8 = 0;
const STROKE: u8 = 1;
const PICTURE: u8 = 2;
const SOUND: u8 = 3;

const MB: usize = 1 << 20;
/// The largest a frame may be, by its kind, and one of somebody who has not shown the code yet.
// What is known of a sound goes in one frame with it.
const MOST: [usize; 4] = [32 * MB, 8 * MB, MOST_PICTURE, MOST_BYTES + MB];
pub const MOST_PICTURE: usize = 64 * MB;
pub const MOST_HELLO: usize = 4096;
pub const MOST_LIVE: usize = MB;
/// Points of one stroke, which is more than anybody draws in one go.
const MOST_SAMPLES: usize = 200_000;
/// Numbers further from 0 than this are nowhere on a board.
pub const FAR: f64 = 1e9;
/// How long a side of an object may be.
pub const LARGE: f64 = 1e7;

/// Something came that Mugen would not send.
#[derive(Debug, PartialEq)]
pub struct Malformed;

type Sound<T> = Result<T, Malformed>;

/// Somebody at the board, as the others know them.
#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    pub id: u64,
    pub name: String,
    /// Which of the colours is theirs.
    pub hue: usize,
    pub level: Level,
}

/// What somebody who wants in says first.
#[derive(Clone, Debug, PartialEq)]
pub struct Hello {
    pub version: u64,
    pub secret: [u8; 16],
    pub name: String,
    /// Whether their address stays hidden, and what it is if not, as far as they know.
    pub masked: bool,
    pub address: Option<IpAddr>,
}

/// Where somebody's pointer is and what they are drawing.
#[derive(Clone, Debug, PartialEq)]
pub struct Live {
    pub page: u64,
    pub at: Option<[f64; 2]>,
    pub ink: Option<Ink>,
    /// What the laser pointer did, if it is on.
    pub beam: Option<Beam>,
}

/// Part of a stroke that is still being drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Ink {
    /// The id the finished object gets.
    pub id: u64,
    /// Everything but the samples, and the look when it is new or another.
    pub head: Vec<f64>,
    pub look: Option<ink::Look>,
    /// The samples from this one on.
    pub from: usize,
    pub samples: Vec<f64>,
}

#[derive(Clone)]
pub enum Note {
    Hello(Hello),
    /// Who one is, before the board comes in parts.
    Welcome {
        you: u64,
    },
    Ready,
    /// Changes in the order of whoever shares the board. `count` is the sender's number for them, and
    /// `odd` tells that something was left out that Mugen's own controls could not have made.
    Ops {
        count: u64,
        ops: Vec<Op>,
        odd: bool,
    },
    /// Changes of one's own have their place in the order now, or were refused.
    Ack {
        count: u64,
        kept: bool,
    },
    People(Vec<Person>),
    Live {
        who: u64,
        live: Live,
    },
    /// What holds for everybody, as the one who gets it may know it.
    State(State),
    /// Something somebody does beside drawing.
    Act(Act),
    /// What those who came are called, and who made which object.
    Authors {
        names: Vec<(u64, String)>,
        of: Vec<(u64, u64)>,
    },
    View(View),
}

/// Where whoever shares the board looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub page: u64,
    /// Left, top, right and bottom.
    pub area: [f64; 4],
    /// Whether everybody goes there once, whatever else is set.
    pub all: bool,
}

/// What objects share, as both sides of a connection know it.
struct Shared<T> {
    sent: Vec<Arc<T>>,
    got: Vec<Arc<T>>,
    /// The name of each, by its address, which is its own as long as it is held here.
    places: HashMap<usize, usize>,
}

impl<T> Default for Shared<T> {
    fn default() -> Self {
        Self {
            sent: Vec::new(),
            got: Vec::new(),
            places: HashMap::new(),
        }
    }
}

impl<T> Shared<T> {
    /// What to call it: one's own have even numbers and those of the other side odd ones.
    fn put(&mut self, item: &Arc<T>) -> usize {
        *self
            .places
            .entry(Arc::as_ptr(item) as usize)
            .or_insert_with(|| {
                self.sent.push(item.clone());
                2 * (self.sent.len() - 1)
            })
    }

    fn take(&mut self, item: Arc<T>) {
        self.places
            .insert(Arc::as_ptr(&item) as usize, 2 * self.got.len() + 1);
        self.got.push(item);
    }

    /// The same, from the other side's name for it.
    fn find(&self, name: usize) -> Option<Arc<T>> {
        let all = if name.is_multiple_of(2) {
            &self.got
        } else {
            &self.sent
        };
        all.get(name / 2).cloned()
    }
}

/// What has gone over one connection and may be spoken of again.
// shortcut: holds on to all ink, pictures and sounds of a session until it ends, let go of what is on no
// board any more if somebody shares one for days.
#[derive(Default)]
pub struct Table {
    strokes: Shared<Stroke>,
    pictures: Shared<Picture>,
    sounds: Shared<Clip>,
    /// How much of what is in there was sent, and how much more may come in.
    told: [usize; 3],
    room: usize,
}

pub type Tables = Arc<Mutex<Table>>;

impl Table {
    /// One that takes in so many bytes of ink and pictures, counted as they are in memory.
    pub fn new(room: usize) -> Tables {
        Arc::new(Mutex::new(Self {
            room,
            ..Self::default()
        }))
    }
}

fn open(tables: &Tables) -> MutexGuard<'_, Table> {
    tables.lock().unwrap_or_else(PoisonError::into_inner)
}

fn frame(kind: u8, bytes: &[u8], out: &mut Vec<u8>) -> Sound<()> {
    if bytes.len() > MOST[usize::from(kind)] {
        return Err(Malformed);
    }
    out.push(kind);
    out.extend((bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(bytes);
    Ok(())
}

/// The kind and length a frame begins with, if there may be such a one.
pub fn begin(head: [u8; 5], most: usize) -> Sound<(u8, usize)> {
    let [kind, length @ ..] = head;
    let length = u32::from_le_bytes(length) as usize;
    let fits = MOST
        .get(usize::from(kind))
        .is_some_and(|own| length <= *own);
    if fits && length <= most {
        Ok((kind, length))
    } else {
        Err(Malformed)
    }
}

/// A note as frames, after the ink and pictures it speaks of for the first time.
pub fn pack(note: &Note, tables: &Tables) -> Sound<Vec<u8>> {
    let mut table = open(tables);
    let text = to_vec(&note.store(&mut table)).map_err(|_| Malformed)?;
    let mut out = Vec::new();
    let [strokes, pictures, sounds] = table.told;
    for stroke in &table.strokes.sent[strokes..] {
        let look = to_vec(&stroke.look.store()).map_err(|_| Malformed)?;
        let mut bytes = (look.len() as u32).to_le_bytes().to_vec();
        bytes.extend(look);
        bytes.extend(stroke.numbers().iter().flat_map(|n| n.to_le_bytes()));
        frame(STROKE, &bytes, &mut out)?;
    }
    for picture in &table.pictures.sent[pictures..] {
        frame(PICTURE, &picture.bytes, &mut out)?;
    }
    for sound in &table.sounds.sent[sounds..] {
        let about = to_vec(&sound.about()).map_err(|_| Malformed)?;
        let mut bytes = (about.len() as u32).to_le_bytes().to_vec();
        bytes.extend(about);
        bytes.extend_from_slice(&sound.bytes);
        frame(SOUND, &bytes, &mut out)?;
    }
    table.told = [
        table.strokes.sent.len(),
        table.pictures.sent.len(),
        table.sounds.sent.len(),
    ];
    frame(NOTE, &text, &mut out)?;
    Ok(out)
}

/// Takes a frame in. Only a note says something by itself.
///
/// Decoding a picture takes a while, and code that never saw such a file may panic over it, so this
/// is for a thread where neither matters.
pub fn unpack(kind: u8, bytes: Vec<u8>, tables: &Tables) -> Sound<Option<Note>> {
    match kind {
        NOTE => {
            let text = std::str::from_utf8(&bytes).map_err(|_| Malformed)?;
            let value = parse_owned(text).map_err(|_| Malformed)?;
            Note::restore(&value, &open(tables)).map(Some)
        }
        STROKE => {
            let stroke = stroke(&bytes).ok_or(Malformed)?;
            let mut table = open(tables);
            table.room = table.room.checked_sub(bytes.len()).ok_or(Malformed)?;
            table.strokes.take(Arc::new(stroke));
            Ok(None)
        }
        PICTURE => {
            let bytes: Arc<[u8]> = bytes.into();
            let images = rune::ImageCache::new(Arc::new(|| {}));
            let image = decode(&images, bytes.clone());
            image.wait().map_err(|_| Malformed)?;
            let size = image.size().ok_or(Malformed)?;
            let pixels = size.map(|v| v as usize).iter().product::<usize>();
            let picture = Picture::new(image, bytes.clone()).ok_or(Malformed)?;
            let mut table = open(tables);
            let taken = bytes.len().saturating_add(pixels.saturating_mul(4));
            table.room = table.room.checked_sub(taken).ok_or(Malformed)?;
            table.pictures.take(Arc::new(picture));
            Ok(None)
        }
        SOUND => {
            let clip = clip(&bytes).ok_or(Malformed)?;
            let mut table = open(tables);
            table.room = table.room.checked_sub(bytes.len()).ok_or(Malformed)?;
            table.sounds.take(Arc::new(clip));
            Ok(None)
        }
        _ => Err(Malformed),
    }
}

/// A stroke of numbers that could be one.
pub fn drawn(look: ink::Look, numbers: &[f64]) -> Option<Stroke> {
    let [unit, _, _, _, _, _, nib, l, t, r, b, _] = *numbers.first_chunk()?;
    let fits = numbers.len() <= 12 + 3 * MOST_SAMPLES
        && numbers.iter().all(|n| n.abs() <= FAR)
        && (1e-6..=1e6).contains(&unit)
        && (0.0..=1e6).contains(&nib)
        && (0.0..=LARGE).contains(&(r - l))
        && (0.0..=LARGE).contains(&(b - t));
    let stroke = fits
        .then(|| Stroke::from_numbers(look, numbers))
        .flatten()?;
    plausible(&Object::ink(stroke.clone())).then_some(stroke)
}

/// A sound with what the other side knows of it. It is only decoded when somebody plays it.
fn clip(bytes: &[u8]) -> Option<Clip> {
    let (length, rest) = bytes.split_first_chunk()?;
    let (about, bytes) = rest.split_at_checked(u32::from_le_bytes(*length) as usize)?;
    let about = parse_owned(std::str::from_utf8(about).ok()?).ok()?;
    let about = sane(&about, "").then_some(about)?;
    Clip::of(&about, bytes.into())
}

fn stroke(bytes: &[u8]) -> Option<Stroke> {
    let (length, rest) = bytes.split_first_chunk()?;
    let (look, numbers) = rest.split_at_checked(u32::from_le_bytes(*length) as usize)?;
    let look = parse_owned(std::str::from_utf8(look).ok()?).ok()?;
    let (numbers, []) = numbers.as_chunks() else {
        return None;
    };
    let numbers: Vec<f64> = numbers.iter().map(|n| f64::from_le_bytes(*n)).collect();
    let look = sane(&look, "").then(|| Stored::restore(&look)).flatten()?;
    drawn(look, &numbers)
}

/// Whether JSON holds only numbers that are on a board, and no more of anything than it takes.
fn sane(value: &Value, key: &str) -> bool {
    /// What is written by hand. Everything else that is text is the name of something.
    const WORDS: [&str; 14] = [
        "words", "title", "title_x", "title_y", "before", "after", "min", "max", "name", "x_min",
        "x_max", "step", "web", "lang",
    ];
    const IDS: [&str; 6] = ["id", "group", "layer", "object", "page", "set"];
    match value {
        Value::Null | Value::Bool(_) => true,
        Value::Int(_) | Value::Uint(_) if IDS.contains(&key) => true,
        Value::Int(_) | Value::Uint(_) | Value::Float(_) => {
            value.as_f64().is_some_and(|n| n.abs() <= FAR)
        }
        Value::String(text) if WORDS.contains(&key) => text.len() <= 4 * MB,
        // A number that is none is stored as text.
        Value::String(text) => text.len() <= 300 && text.parse::<f64>().is_err(),
        Value::Array(all) => all.len() <= 100_000 && all.iter().all(|one| sane(one, key)),
        Value::Object(all) => all.iter().all(|(key, one)| sane(one, key)),
    }
}

/// The cells of a table are made as many as it says there are.
fn few_cells(body: &Value) -> bool {
    let count = |from: Option<&Value>| from.and_then(Value::as_array).map_or(0, |all| all.len());
    let rows = body.get("cells").and_then(Value::as_array);
    let widest = rows.into_iter().flatten().map(|row| count(Some(row))).max();
    let wide = widest.unwrap_or(0).max(count(body.get("cols"))).max(20);
    let high = count(body.get("cells"))
        .max(count(body.get("rows")))
        .max(60);
    wide * high <= 1_000_000
}

fn store_object(
    object: &Object,
    stroke: &mut dyn FnMut(&Arc<Stroke>) -> usize,
    picture: &mut dyn FnMut(&Arc<Picture>) -> usize,
    clip: &mut dyn FnMut(&Arc<Clip>) -> usize,
) -> Value {
    let Object {
        id,
        rev: _,
        frame,
        body,
        group,
        locked,
        cuts,
        layer,
        link,
        veil,
        guard,
    } = object;
    let cuts: Vec<Value> = (cuts.iter())
        .map(|cut| json!({ "path": stroke(&cut.path), "home": cut.home.store() }))
        .collect();
    let (kind, body) = store_body(body, stroke, picture, clip);
    json!({
        "id": *id,
        "kind": kind,
        "body": body,
        "frame": frame.store(),
        "group": group.store(),
        "locked": *locked,
        "cuts": cuts,
        "layer": *layer,
        "link": link.store(),
        "veil": veil.store(),
        "guard": *guard as u64,
    })
}

fn restore_object(
    from: &Value,
    stroke: &dyn Fn(usize) -> Option<Arc<Stroke>>,
    picture: &dyn Fn(usize) -> Option<Arc<Picture>>,
    clip: &dyn Fn(usize) -> Option<Arc<Clip>>,
) -> Option<Object> {
    let mut cuts = Vec::new();
    for cut in from.get("cuts")?.as_array()? {
        cuts.push(Cut {
            path: stroke(get(cut, "path")?)?,
            home: get(cut, "home")?,
        });
    }
    let guard = match from.get("guard")?.as_u64()? {
        0 => Guard::None,
        1 => Guard::Host,
        2 => Guard::Cover,
        _ => return None,
    };
    let locked: bool = get(from, "locked")?;
    Some(Object {
        id: get(from, "id")?,
        rev: fresh(),
        frame: get(from, "frame")?,
        body: body(from, stroke, picture, clip)?,
        group: get(from, "group")?,
        // Also when several changes became one, a guard never comes without its lock.
        locked: locked || guard != Guard::None,
        cuts,
        layer: get(from, "layer")?,
        link: get(from, "link")?,
        veil: get(from, "veil")?,
        guard,
    })
}

/// An object from the other side. One that is made right but could not come from Mugen's own
/// controls is left out, which `odd` tells.
fn object(from: &Value, table: &Table, odd: &mut bool) -> Sound<Option<Arc<Object>>> {
    let made = sane(from, "") && from.get("body").is_some_and(few_cells);
    let find = |from| {
        restore_object(
            from,
            &|name| table.strokes.find(name),
            &|name| table.pictures.find(name),
            &|name| table.sounds.find(name),
        )
    };
    let object = made.then(|| find(from)).flatten().ok_or(Malformed)?;
    if sound(&object) {
        return Ok(Some(Arc::new(object)));
    }
    *odd = true;
    Ok(None)
}

/// `now` with those of its settings turned from `from` to `to` that nobody else has touched since.
/// `None` if that makes no object.
pub fn merged(now: &Object, from: &Object, to: &Object) -> Option<Arc<Object>> {
    let (mut strokes, mut pictures, mut sounds) = (Shelf::new(), Shelf::new(), Shelf::new());
    let mut store = |object| {
        store_object(
            object,
            &mut |one| strokes.put(one),
            &mut |one| pictures.put(one),
            &mut |one| sounds.put(one),
        )
    };
    let (mut next, from, to) = (store(now), store(from), store(to));
    let had = next.clone();
    mix(&mut next, &from, &to);
    if next == had {
        return Some(Arc::new(now.clone()));
    }
    let object = restore_object(
        &next,
        &|i| strokes.all.get(i).cloned(),
        &|i| pictures.all.get(i).cloned(),
        &|i| sounds.all.get(i).cloned(),
    );
    object.map(Arc::new)
}

fn mix(now: &mut Value, from: &Value, to: &Value) {
    if from == to {
        return;
    }
    if now == from {
        now.clone_from(to);
        return;
    }
    match (now, from, to) {
        (Value::Object(all), Value::Object(_), Value::Object(_)) => {
            for (key, now) in all {
                if let (Some(from), Some(to)) = (from.get(key), to.get(key)) {
                    mix(now, from, to);
                }
            }
        }
        (Value::Array(now), Value::Array(from), Value::Array(to))
            if now.len() == from.len() && from.len() == to.len() =>
        {
            for ((now, from), to) in now.iter_mut().zip(from).zip(to) {
                mix(now, from, to);
            }
        }
        _ => {}
    }
}

/// A name of anything, short enough to show.
pub fn tidy(name: &str, most: usize) -> String {
    let plain = name.chars().filter(|c| !c.is_control());
    let name: String = plain.take(most).collect();
    name.trim().to_owned()
}

fn numbers(from: &Value) -> Sound<Vec<f64>> {
    let all: Vec<f64> = Stored::restore(from).ok_or(Malformed)?;
    if all.iter().all(|n| n.abs() <= FAR) {
        Ok(all)
    } else {
        Err(Malformed)
    }
}

fn read<T: Stored>(from: &Value, key: &str) -> Sound<T> {
    get(from, key).ok_or(Malformed)
}

/// Something that may not be mentioned.
fn maybe<T>(from: &Value, key: &str, read: impl Fn(&Value) -> Sound<T>) -> Sound<Option<T>> {
    match from.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => read(value).map(Some),
    }
}

fn array<'a>(from: &'a Value, key: &str) -> Sound<&'a [Value]> {
    let all = from.get(key).and_then(Value::as_array);
    all.ok_or(Malformed)
}

fn paper(from: &Value) -> Sound<Paper> {
    let paper = Paper::restore(from).filter(|p| p.center.iter().all(|v| v.abs() <= FAR));
    paper.ok_or(Malformed)
}

fn name(from: &Value) -> Sound<String> {
    let name = tidy(from.as_str().ok_or(Malformed)?, 200);
    Ok(if name.is_empty() { "Page".into() } else { name })
}

fn talk(from: &Value) -> Sound<Talk> {
    let talk = Talk::restore(from).ok_or(Malformed)?;
    Ok(talk.tidy())
}

impl Place {
    fn store(self) -> Value {
        match self {
            Self::Keep => "keep".into(),
            Self::Bottom => "bottom".into(),
            Self::Top => "top".into(),
            Self::After(id) => id.into(),
        }
    }

    fn restore(from: &Value) -> Sound<Self> {
        match from.as_str() {
            Some("keep") => Ok(Self::Keep),
            Some("bottom") => Ok(Self::Bottom),
            Some("top") => Ok(Self::Top),
            Some(_) => Err(Malformed),
            None => from.as_u64().map(Self::After).ok_or(Malformed),
        }
    }
}

impl Level {
    fn store(self) -> Value {
        (self as u64).into()
    }

    fn restore(from: &Value) -> Sound<Self> {
        let level = Self::ALL
            .into_iter()
            .find(|l| from.as_u64() == Some(*l as u64));
        level.ok_or(Malformed)
    }
}

fn store_layer(layer: &Layer) -> Value {
    json!({ "id": layer.id, "layer": layer.store() })
}

fn layer(from: &Value) -> Sound<Layer> {
    let layer = from.get("layer").and_then(Layer::restore);
    let mut layer = layer.ok_or(Malformed)?;
    layer.id = read(from, "id")?;
    layer.name = tidy(&layer.name, 200);
    Ok(layer)
}

fn store_op(op: &Op, table: &mut Table) -> Value {
    match op {
        Op::Template(paper) => json!({ "op": "template", "paper": paper.store() }),
        Op::NewPage {
            page,
            name,
            paper,
            tint,
            talk,
            layers,
            place,
        } => json!({
            "tint": tint.store(), "talk": talk.store(),
            "op": "new", "page": *page, "name": &**name, "paper": paper.store(),
            "layers": layers.iter().map(store_layer).collect::<Vec<_>>(), "place": place.store(),
        }),
        Op::Page {
            page,
            name,
            paper,
            tint,
            talk,
            place,
        } => json!({
            "tint": tint.store(), "talk": talk.store(),
            "op": "page", "page": *page, "name": name.store(), "paper": paper.store(),
            "place": place.store(),
        }),
        Op::DropPage(page) => json!({ "op": "drop", "page": *page }),
        Op::Layers { page, drop, put } => {
            let put = put.iter().map(
                |(layer, place)| json!({ "layer": store_layer(layer), "place": place.store() }),
            );
            json!({
                "op": "layers", "page": *page, "drop": drop.store(),
                "put": put.collect::<Vec<_>>(),
            })
        }
        Op::Objects { page, drop, put } => {
            let Table {
                strokes,
                pictures,
                sounds,
                ..
            } = table;
            let put = put.iter().map(|(object, place)| {
                let object = store_object(
                    object,
                    &mut |one| strokes.put(one),
                    &mut |one| pictures.put(one),
                    &mut |one| sounds.put(one),
                );
                json!({ "object": object, "place": place.store() })
            });
            json!({
                "op": "objects", "page": *page, "drop": drop.store(),
                "put": put.collect::<Vec<_>>(),
            })
        }
    }
}

fn op(from: &Value, table: &Table, odd: &mut bool) -> Sound<Op> {
    let place = |from: &Value| Place::restore(from.get("place").ok_or(Malformed)?);
    let page = || read(from, "page");
    Ok(match from.get("op").and_then(Value::as_str) {
        Some("template") => Op::Template(paper(from.get("paper").ok_or(Malformed)?)?),
        Some("new") => {
            let layers = array(from, "layers")?;
            if layers.is_empty() || layers.len() > MOST_LAYERS {
                return Err(Malformed);
            }
            Op::NewPage {
                page: page()?,
                name: name(from.get("name").ok_or(Malformed)?)?,
                paper: paper(from.get("paper").ok_or(Malformed)?)?,
                tint: read(from, "tint")?,
                talk: talk(from.get("talk").ok_or(Malformed)?)?,
                layers: layers.iter().map(layer).collect::<Sound<_>>()?,
                place: place(from)?,
            }
        }
        Some("page") => Op::Page {
            page: page()?,
            name: maybe(from, "name", name)?,
            paper: maybe(from, "paper", paper)?,
            tint: read(from, "tint")?,
            talk: maybe(from, "talk", talk)?,
            place: place(from)?,
        },
        Some("drop") => Op::DropPage(page()?),
        Some("layers") => Op::Layers {
            page: page()?,
            drop: read(from, "drop")?,
            put: (array(from, "put")?.iter())
                .map(|one| Ok((layer(one.get("layer").ok_or(Malformed)?)?, place(one)?)))
                .collect::<Sound<_>>()?,
        },
        Some("objects") => {
            let mut put = Vec::new();
            for one in array(from, "put")? {
                let object = object(one.get("object").ok_or(Malformed)?, table, odd)?;
                let place = place(one)?;
                put.extend(object.map(|object| (object, place)));
            }
            Op::Objects {
                page: page()?,
                drop: read(from, "drop")?,
                put,
            }
        }
        _ => return Err(Malformed),
    })
}

impl Live {
    fn store(&self) -> Value {
        let ink = self.ink.as_ref().map(|ink| {
            json!({
                "id": ink.id, "head": ink.head.store(), "look": ink.look.store(),
                "from": ink.from, "samples": ink.samples.store(),
            })
        });
        let beam = self.beam.as_ref().map(|beam| {
            let piece = |one: &Piece| {
                json!({ "mark": one.mark, "draws": one.draws.store(), "places": one.places.store() })
            };
            json!({
                "held": beam.held, "wiped": beam.wiped, "look": beam.look.store(),
                "pieces": Value::Array(beam.pieces.iter().map(piece).collect()),
            })
        });
        json!({
            "page": self.page, "at": self.at.store(), "ink": ink.unwrap_or(Value::Null),
            "beam": beam.unwrap_or(Value::Null),
        })
    }

    fn restore(from: &Value) -> Sound<Self> {
        let at = maybe(from, "at", |at| {
            <[f64; 2]>::try_from(numbers(at)?).map_err(|_| Malformed)
        });
        let ink = maybe(from, "ink", |ink| {
            Ok(Ink {
                id: read(ink, "id")?,
                head: numbers(ink.get("head").ok_or(Malformed)?)?,
                look: maybe(ink, "look", |look| {
                    let look = sane(look, "").then(|| Stored::restore(look)).flatten();
                    look.ok_or(Malformed)
                })?,
                from: read(ink, "from")?,
                samples: numbers(ink.get("samples").ok_or(Malformed)?)?,
            })
        });
        let beam = maybe(from, "beam", |beam| {
            let near = |p: &[f64; 2]| p.iter().all(|v| v.is_finite() && v.abs() <= FAR);
            let piece = |one: &Value| {
                let places: Vec<[f64; 2]> = read(one, "places")?;
                if !places.iter().all(near) {
                    return Err(Malformed);
                }
                Ok(Piece {
                    mark: read(one, "mark")?,
                    draws: read(one, "draws")?,
                    places,
                })
            };
            let pieces = array(beam, "pieces")?;
            if pieces.len() > PIECES {
                return Err(Malformed);
            }
            let pieces = pieces.iter().map(piece).collect::<Sound<Vec<_>>>()?;
            if pieces.iter().map(|one| one.places.len()).sum::<usize>() > MOST_PLACES {
                return Err(Malformed);
            }
            Ok(Beam {
                held: read(beam, "held")?,
                wiped: read(beam, "wiped")?,
                look: read(beam, "look")?,
                pieces,
            })
        });
        Ok(Self {
            page: read(from, "page")?,
            at: at?,
            ink: ink?,
            beam: beam?,
        })
    }
}

impl Hello {
    fn store(&self) -> Value {
        json!({
            "note": "hello", "version": self.version,
            "secret": self.secret.map(u32::from).store(), "name": &*self.name,
            "masked": self.masked, "address": self.address.map(|ip| ip.to_string()).store(),
        })
    }

    fn restore(from: &Value) -> Sound<Self> {
        let secret: [u32; 16] = read(from, "secret")?;
        let secret = secret.map(|v| u8::try_from(v).ok());
        if secret.contains(&None) {
            return Err(Malformed);
        }
        let masked = read(from, "masked")?;
        let address = maybe(from, "address", |ip| {
            let ip = ip.as_str().and_then(|ip| ip.parse().ok());
            ip.ok_or(Malformed)
        })?;
        let name = tidy(&read::<String>(from, "name")?, 40);
        Ok(Self {
            version: read(from, "version")?,
            secret: secret.map(Option::unwrap_or_default),
            name: if name.is_empty() {
                "Guest".into()
            } else {
                name
            },
            masked,
            address: address.filter(|_| !masked),
        })
    }

    /// Reads what comes before anybody is let in.
    pub fn read(bytes: &[u8]) -> Sound<Self> {
        let text = std::str::from_utf8(bytes).map_err(|_| Malformed)?;
        Self::restore(&parse_owned(text).map_err(|_| Malformed)?)
    }
}

/// One of a few, which goes over as its place among them.
fn one_of<T: Copy>(from: &Value, key: &str, all: &[T]) -> Sound<T> {
    let at: usize = read(from, key)?;
    all.get(at).copied().ok_or(Malformed)
}

fn few<'a>(from: &'a Value, key: &str) -> Sound<&'a [Value]> {
    let all = array(from, key)?;
    if all.len() <= MOST_OBJECTS { Ok(all) } else { Err(Malformed) }
}

fn pair(from: &Value) -> Sound<[&Value; 2]> {
    match from.as_array() {
        Some([a, b]) => Ok([a, b]),
        _ => Err(Malformed),
    }
}

/// How many votes something got, by what it is.
fn counts(from: &Value, key: &str) -> Sound<Vec<(u64, u32)>> {
    let one = |from: &Value| {
        let [id, count] = pair(from)?;
        let count = count.as_u64().and_then(|count| u32::try_from(count).ok());
        let count = count.filter(|count| (1..=MOST_VOTES).contains(count));
        Ok((id.as_u64().ok_or(Malformed)?, count.ok_or(Malformed)?))
    };
    few(from, key)?.iter().map(one).collect()
}

fn store_counts(all: &[(u64, u32)]) -> Value {
    Value::Array(all.iter().map(|(id, count)| json!([*id, *count])).collect())
}

impl State {
    const WHO: [Who; 2] = [Who::Host, Who::Editors];
    const LEAD: [Lead; 3] = [Lead::Off, Lead::Offered, Lead::Forced];
    const TAKES: [Takes; 3] = [Takes::Everyone, Takes::Editors, Takes::Host];

    fn store(&self) -> Value {
        let Rules {
            timers,
            votes,
            freezing,
            private,
            no_cursors,
            lead,
            takes,
            keeps,
        } = &self.rules;
        let timer = self.timer.map(|t| json!({ "left": t.left, "running": t.running }));
        let vote = self.vote.as_ref().map(|vote| {
            let results = vote.results.iter().map(|tally| {
                json!({
                    "object": tally.object, "count": tally.count,
                    "voters": store_counts(&tally.voters),
                })
            });
            json!({
                "id": vote.id, "each": vote.each, "named": vote.named, "open": vote.open,
                "mine": store_counts(&vote.mine), "results": results.collect::<Vec<_>>(),
            })
        });
        json!({
            "note": "state", "timers": *timers as u64, "votes": *votes as u64,
            "freezing": *freezing as u64, "private": *private, "no_cursors": *no_cursors,
            "lead": *lead as u64, "takes": *takes as u64, "keeps": *keeps,
            "frozen": self.frozen, "timer": timer.unwrap_or(Value::Null),
            "vote": vote.unwrap_or(Value::Null),
        })
    }

    fn restore(from: &Value) -> Sound<Self> {
        let rules = Rules {
            timers: one_of(from, "timers", &Self::WHO)?,
            votes: one_of(from, "votes", &Self::WHO)?,
            freezing: one_of(from, "freezing", &Self::WHO)?,
            private: read(from, "private")?,
            no_cursors: read(from, "no_cursors")?,
            lead: one_of(from, "lead", &Self::LEAD)?,
            takes: one_of(from, "takes", &Self::TAKES)?,
            keeps: read(from, "keeps")?,
        };
        let timer = maybe(from, "timer", |timer| {
            let left = read(timer, "left")?;
            let running = read(timer, "running")?;
            (left <= LONGEST).then_some(Timer { left, running }).ok_or(Malformed)
        })?;
        let vote = maybe(from, "vote", |vote| {
            let tally = |from: &Value| {
                Ok(Tally {
                    object: read(from, "object")?,
                    count: read(from, "count")?,
                    voters: counts(from, "voters")?,
                })
            };
            let vote = Vote {
                id: read(vote, "id")?,
                each: read(vote, "each")?,
                named: read(vote, "named")?,
                open: read(vote, "open")?,
                mine: counts(vote, "mine")?,
                results: few(vote, "results")?.iter().map(tally).collect::<Sound<_>>()?,
            };
            let fair = (1..=MOST_VOTES).contains(&vote.each)
                && vote.mine.len() <= vote.each as usize
                && (!vote.open || vote.results.is_empty())
                && (vote.named || vote.results.iter().all(|tally| tally.voters.is_empty()));
            fair.then_some(vote).ok_or(Malformed)
        })?;
        Ok(Self {
            rules,
            frozen: read(from, "frozen")?,
            timer,
            vote,
        })
    }
}

impl Act {
    fn store(self) -> Value {
        let (act, of): (_, Value) = match self {
            Self::Freeze(on) => ("freeze", on.into()),
            Self::Start(time) => ("start", time.into()),
            Self::Pause => ("pause", Value::Null),
            Self::Resume => ("resume", Value::Null),
            Self::Add(time) => ("add", time.into()),
            Self::Stop => ("stop", Value::Null),
            Self::Open { each, named } => ("open", json!({ "each": each, "named": named })),
            Self::Put(object) => ("put", object.into()),
            Self::Take(object) => ("take", object.into()),
            Self::Close => ("close", Value::Null),
            Self::Clear => ("clear", Value::Null),
        };
        json!({ "note": "act", "act": act, "of": of })
    }

    fn restore(from: &Value) -> Sound<Self> {
        let time = || {
            let time: u64 = read(from, "of")?;
            (1..=LONGEST).contains(&time).then_some(time).ok_or(Malformed)
        };
        Ok(match from.get("act").and_then(Value::as_str) {
            Some("freeze") => Self::Freeze(read(from, "of")?),
            Some("start") => Self::Start(time()?),
            Some("pause") => Self::Pause,
            Some("resume") => Self::Resume,
            Some("add") => Self::Add(time()?),
            Some("stop") => Self::Stop,
            Some("open") => {
                let of = from.get("of").ok_or(Malformed)?;
                let each = read(of, "each")?;
                if !(1..=MOST_VOTES).contains(&each) {
                    return Err(Malformed);
                }
                let named = read(of, "named")?;
                Self::Open { each, named }
            }
            Some("put") => Self::Put(read(from, "of")?),
            Some("take") => Self::Take(read(from, "of")?),
            Some("close") => Self::Close,
            Some("clear") => Self::Clear,
            _ => return Err(Malformed),
        })
    }
}

impl Note {
    fn store(&self, table: &mut Table) -> Value {
        match self {
            Self::Hello(hello) => hello.store(),
            Self::Welcome { you } => json!({ "note": "welcome", "you": *you }),
            Self::Ready => json!({ "note": "ready" }),
            Self::Ops { count, ops, .. } => {
                let ops: Vec<Value> = ops.iter().map(|op| store_op(op, table)).collect();
                json!({ "note": "ops", "count": *count, "ops": ops })
            }
            Self::Ack { count, kept } => json!({ "note": "ack", "count": *count, "kept": *kept }),
            Self::People(people) => {
                let people = people.iter().map(|person| {
                    json!({
                        "id": person.id, "name": &*person.name, "hue": person.hue,
                        "level": person.level.store(),
                    })
                });
                json!({ "note": "people", "people": people.collect::<Vec<_>>() })
            }
            Self::Live { who, live } => {
                json!({ "note": "live", "who": *who, "live": live.store() })
            }
            Self::State(state) => state.store(),
            Self::Act(act) => act.store(),
            Self::Authors { names, of } => {
                let names = names.iter().map(|(id, name)| json!([*id, &**name]));
                let of = of.iter().map(|(object, who)| json!([*object, *who]));
                json!({
                    "note": "authors", "names": names.collect::<Vec<_>>(),
                    "of": of.collect::<Vec<_>>(),
                })
            }
            Self::View(view) => json!({
                "note": "view", "page": view.page, "area": view.area.store(), "all": view.all,
            }),
        }
    }

    fn restore(from: &Value, table: &Table) -> Sound<Self> {
        Ok(match from.get("note").and_then(Value::as_str) {
            Some("welcome") => Self::Welcome {
                you: read(from, "you")?,
            },
            Some("ready") => Self::Ready,
            Some("ops") => {
                let mut odd = false;
                let all = array(from, "ops")?.iter();
                let ops = all
                    .map(|one| op(one, table, &mut odd))
                    .collect::<Sound<_>>()?;
                Self::Ops {
                    count: read(from, "count")?,
                    ops,
                    odd,
                }
            }
            Some("ack") => Self::Ack {
                count: read(from, "count")?,
                kept: read(from, "kept")?,
            },
            Some("people") => {
                let people = array(from, "people")?;
                if people.len() > super::MOST_PEOPLE {
                    return Err(Malformed);
                }
                let person = |from: &Value| {
                    Ok(Person {
                        id: read(from, "id")?,
                        name: tidy(&read::<String>(from, "name")?, 40),
                        hue: read(from, "hue")?,
                        level: Level::restore(from.get("level").ok_or(Malformed)?)?,
                    })
                };
                Self::People(people.iter().map(person).collect::<Sound<_>>()?)
            }
            Some("live") => Self::Live {
                who: read(from, "who")?,
                live: Live::restore(from.get("live").ok_or(Malformed)?)?,
            },
            Some("state") => Self::State(State::restore(from)?),
            Some("act") => Self::Act(Act::restore(from)?),
            Some("authors") => {
                let id = |from: &Value| from.as_u64().ok_or(Malformed);
                let named = |from: &Value| {
                    let [who, name] = pair(from)?;
                    Ok((id(who)?, tidy(name.as_str().ok_or(Malformed)?, 40)))
                };
                let made = |from: &Value| {
                    let [object, who] = pair(from)?;
                    Ok((id(object)?, id(who)?))
                };
                Self::Authors {
                    names: few(from, "names")?.iter().map(named).collect::<Sound<_>>()?,
                    of: few(from, "of")?.iter().map(made).collect::<Sound<_>>()?,
                }
            }
            Some("view") => {
                let area = numbers(from.get("area").ok_or(Malformed)?)?;
                let area = <[f64; 4]>::try_from(area).map_err(|_| Malformed)?;
                let [l, t, r, b] = area;
                if !(l < r && t < b) {
                    return Err(Malformed);
                }
                Self::View(View {
                    page: read(from, "page")?,
                    area,
                    all: read(from, "all")?,
                })
            }
            _ => return Err(Malformed),
        })
    }
}

/// Whether an object can be shared: what it is made of is small enough to send, and it is somewhere
/// on a board.
pub fn sound(object: &Object) -> bool {
    let short = |stroke: &Stroke| stroke.count() <= MOST_SAMPLES;
    let light = match &object.body {
        Body::Ink { stroke, .. } => short(stroke),
        Body::Image(image) => image.picture.bytes.len() <= MOST_PICTURE,
        Body::Math(math) => math.plausible(),
        Body::Graph(graph) => graph.plausible(),
        Body::Audio(audio) => audio.sound.bytes.len() <= MOST_BYTES,
        _ => true,
    };
    let sides = object.frame.size.iter().all(|v| v.abs() <= LARGE);
    // Working out where it is goes through all of its geometry.
    light
        && sides
        && object.cuts.iter().all(|cut| short(&cut.path))
        && plausible(object)
        && object.bounds().iter().all(|v| v.abs() <= 10.0 * FAR)
}

#[cfg(test)]
mod tests {
    use crate::together::shared_document::Doc;
    use super::*;

    fn note(text: &str, tables: &Tables) -> Sound<Option<Note>> {
        unpack(NOTE, text.as_bytes().to_vec(), tables)
    }

    /// Takes in what `pack` made, as the other side does.
    fn across(note: &Note, from: &Tables, to: &Tables) -> Vec<Note> {
        let bytes = pack(note, from).unwrap();
        let (mut rest, mut all) = (&bytes[..], Vec::new());
        while let Some((head, more)) = rest.split_first_chunk() {
            let (kind, length) = begin(*head, usize::MAX).unwrap();
            let (frame, more) = more.split_at(length);
            all.extend(unpack(kind, frame.to_vec(), to).unwrap());
            rest = more;
        }
        all
    }

    fn dot() -> Arc<Object> {
        let mut stroke = Stroke::new([10.0; 2], None, 1.0, 0.0);
        stroke.extend([50.0, 20.0], None, 1.0);
        Arc::new(Object::ink(stroke))
    }

    #[test]
    fn ink_goes_over_once_and_comes_out_the_same() {
        let (here, there) = (Table::new(MB), Table::new(MB));
        let object = dot();
        let ops = |object: &Arc<Object>| Note::Ops {
            count: 3,
            ops: vec![Op::Objects {
                page: 1,
                drop: vec![9],
                put: vec![(object.clone(), Place::After(4))],
            }],
            odd: false,
        };
        let first = pack(&ops(&object), &here).unwrap().len();
        let moved = object.with(|o| o.frame.center[0] += 5.0);
        let second = pack(&ops(&moved), &here).unwrap();
        assert!(second.len() < first && second[0] == NOTE);

        let here = Table::new(MB);
        let got = across(&ops(&object), &here, &there);
        let [
            Note::Ops {
                count: 3,
                ops: got,
                odd: false,
            },
        ] = &got[..]
        else {
            panic!("one note");
        };
        let Op::Objects { page: 1, drop, put } = &got[0] else {
            panic!("objects");
        };
        assert_eq!((&drop[..], put[0].1), (&[9][..], Place::After(4)));
        let same = &put[0].0;
        assert_eq!((same.id, same.frame), (object.id, object.frame));
        let numbers = |o: &Object| o.stroke().unwrap().numbers();
        assert_eq!(numbers(same), numbers(&object));
        // What came from there is named, not sent, on its way back.
        let back = Note::Ops {
            count: 1,
            ops: got.clone(),
            odd: false,
        };
        assert_eq!(pack(&back, &there).unwrap()[0], NOTE);
        assert_eq!(across(&back, &there, &here).len(), 1);
    }

    #[test]
    fn what_makes_no_sense_goes_no_further() {
        let tables = Table::new(1000);
        for text in [
            "",
            "{",
            "[]",
            "null",
            r#"{"note":"what"}"#,
            r#"{"note":"ops","count":1}"#,
            r#"{"note":"ops","count":-1,"ops":[]}"#,
            r#"{"note":"ops","count":1,"ops":[{"op":"drop"}]}"#,
            r#"{"note":"ops","count":1,"ops":[{"op":"objects","page":1,"drop":["a"],"put":[]}]}"#,
            r#"{"note":"ops","count":1,"ops":[{"op":"objects","page":1,"drop":[],"put":[{"place":"top","object":{}}]}]}"#,
            r#"{"note":"live","who":1,"live":{"page":1,"at":[1e300,0]}}"#,
            r#"{"note":"live","who":1,"live":{"page":1,"at":[0]}}"#,
            r#"{"note":"people","people":[{"id":1,"name":"A","hue":0,"level":7}]}"#,
        ] {
            assert!(note(text, &tables).is_err(), "{text}");
        }
        assert!(note(&"[".repeat(100_000), &tables).is_err());
        assert!(unpack(NOTE, vec![0xff; 40], &tables).is_err());
        assert!(unpack(STROKE, vec![0xff; 40], &tables).is_err());
        assert!(unpack(PICTURE, b"no picture".to_vec(), &tables).is_err());
        assert!(unpack(SOUND, vec![0xff; 40], &tables).is_err());
        assert!(unpack(9, Vec::new(), &tables).is_err());
        assert_eq!(begin([9, 0, 0, 0, 0], usize::MAX), Err(Malformed));
        assert_eq!(
            begin([PICTURE, 255, 255, 255, 255], usize::MAX),
            Err(Malformed)
        );
        assert_eq!(begin([NOTE, 0, 0, 1, 0], MOST_HELLO), Err(Malformed));
    }

    #[test]
    fn what_holds_for_everybody_goes_over_the_same() {
        let tables = Table::new(MB);
        let state = State {
            rules: Rules {
                timers: Who::Editors,
                private: true,
                lead: Lead::Forced,
                takes: Takes::Editors,
                keeps: false,
                ..Rules::default()
            },
            frozen: true,
            timer: Some(Timer {
                left: 61_000,
                running: true,
            }),
            vote: Some(Vote {
                id: u64::MAX,
                each: 3,
                named: true,
                open: false,
                mine: vec![(u64::MAX, 2)],
                results: vec![Tally {
                    object: u64::MAX,
                    count: 2,
                    voters: vec![(1, 2)],
                }],
            }),
        };
        for state in [state, State::default()] {
            let got = across(&Note::State(state.clone()), &tables, &tables);
            assert!(matches!(&got[..], [Note::State(same)] if *same == state));
        }
        for act in [
            Act::Freeze(true),
            Act::Start(5000),
            Act::Pause,
            Act::Resume,
            Act::Add(60_000),
            Act::Stop,
            Act::Open {
                each: 5,
                named: false,
            },
            Act::Put(u64::MAX),
            Act::Take(7),
            Act::Close,
            Act::Clear,
        ] {
            let got = across(&Note::Act(act), &tables, &tables);
            assert!(matches!(&got[..], [Note::Act(same)] if *same == act));
        }
        let view = View {
            page: 4,
            area: [-5.0, 0.0, 800.0, 600.5],
            all: true,
        };
        let got = across(&Note::View(view), &tables, &tables);
        assert!(matches!(&got[..], [Note::View(same)] if *same == view));
        let note = Note::Authors {
            names: vec![(2, "Ann".into())],
            of: vec![(u64::MAX, 2)],
        };
        let got = across(&note, &tables, &tables);
        assert!(matches!(&got[..], [Note::Authors { names, of }]
            if names[0] == (2, "Ann".into()) && of[..] == [(u64::MAX, 2)]));
    }

    #[test]
    fn what_nobody_could_have_set_goes_no_further() {
        let tables = Table::new(1000);
        let state = |old: &str, new: &str| {
            let good = r#"{"note":"state","timers":0,"votes":0,"freezing":0,"private":false,"no_cursors":false,"lead":0,"takes":0,"keeps":true,"frozen":false,"timer":{"left":5,"running":true},"vote":{"id":1,"each":2,"named":false,"open":true,"mine":[[1,1]],"results":[]}}"#;
            assert!(good.contains(old));
            note(&good.replace(old, new), &tables)
        };
        assert!(state("", "").is_ok());
        for (old, new) in [
            (r#""timers":0"#, r#""timers":2"#),
            (r#""lead":0"#, r#""lead":-1"#),
            (r#""takes":0"#, r#""takes":"all""#),
            (r#""keeps":true,"#, ""),
            (r#""left":5"#, r#""left":1e99"#),
            (r#""left":5"#, r#""left":86400001"#),
            (r#""each":2"#, r#""each":0"#),
            (r#""each":2"#, r#""each":21"#),
            (r#"[[1,1]]"#, r#"[[1,1],[2,1],[3,1]]"#),
            (r#"[[1,1]]"#, r#"[[1]]"#),
            (r#"[[1,1]]"#, r#"[[1,0]]"#),
            // Totals of a vote that is not over, and names in one without names.
            (r#""results":[]"#, r#""results":[{"object":1,"count":1,"voters":[]}]"#),
            (
                r#""open":true,"mine":[[1,1]],"results":[]"#,
                r#""open":false,"mine":[],"results":[{"object":1,"count":1,"voters":[[1,1]]}]"#,
            ),
        ] {
            assert!(state(old, new).is_err(), "{new}");
        }
        for text in [
            r#"{"note":"act"}"#,
            r#"{"note":"act","act":"rules","of":{}}"#,
            r#"{"note":"act","act":"freeze","of":1}"#,
            r#"{"note":"act","act":"start","of":0}"#,
            r#"{"note":"act","act":"add","of":-5}"#,
            r#"{"note":"act","act":"open","of":{"each":99,"named":true}}"#,
            r#"{"note":"act","act":"put"}"#,
            r#"{"note":"authors","names":[[1]],"of":[]}"#,
            r#"{"note":"authors","names":[],"of":[["a",1]]}"#,
            r#"{"note":"view","page":1,"area":[0,0,1],"all":false}"#,
            r#"{"note":"view","page":1,"area":[0,0,0,5],"all":false}"#,
            r#"{"note":"view","page":1,"area":[0,0,1e300,5],"all":false}"#,
        ] {
            assert!(note(text, &tables).is_err(), "{text}");
        }
    }

    #[test]
    fn a_lock_of_the_host_never_comes_without_an_ordinary_one() {
        let tables = Table::new(MB);
        let object = dot();
        let mut table = open(&tables);
        let mut stored = store_object(&object, &mut |_| 0, &mut |_| 0, &mut |_| 0);
        table.strokes.take(Arc::new(object.stroke().unwrap()));
        let mut read = |guard: Value| {
            *stored.get_mut("guard").unwrap() = guard;
            let got = super::object(&stored, &table, &mut false).map(Option::unwrap);
            got.map(|o| (o.locked, o.guard))
        };
        assert_eq!(read(json!(0)), Ok((false, Guard::None)));
        assert_eq!(read(json!(1)), Ok((true, Guard::Host)));
        assert_eq!(read(json!(2)), Ok((true, Guard::Cover)));
        assert_eq!(read(json!(3)), Err(Malformed));
        assert_eq!(read(Value::Null), Err(Malformed));
    }

    #[test]
    fn nothing_of_a_hidden_note_is_in_what_the_others_get() {
        use super::super::room::Room;
        use crate::object::frame::Frame;
        use crate::object::text;
        let layer = Layer::new("Layer 1".into());
        let mut doc = Doc::blank();
        doc.apply(&Op::NewPage {
            page: 1,
            name: "Page 1".into(),
            paper: Paper::default(),
            tint: Default::default(),
            talk: Default::default(),
            layers: vec![layer.clone()],
            place: Place::Top,
        });
        let mut room = Room::new(doc);
        room.hide();
        let words = text::TextBody::new("my secret idea".into(), Default::default());
        let mut note = Object::new(Frame::around([3.0, 4.0, 90.0, 50.0]), Body::Text(words));
        (note.layer, note.group) = (layer.id, Some(5));
        let (note, ink) = (Arc::new(note), dot().with(|o| o.layer = layer.id));
        let put = vec![(note.clone(), Place::Top), (ink.clone(), Place::After(note.id))];
        let (page, drop) = (1, Vec::new());
        let ops = vec![Op::Objects { page, drop, put }];
        assert!(room.take(1, Level::Edit, &ops));
        for who in [0, 2] {
            for ops in [room.mask(&ops, who), Doc::blank().delta(&room.seen_by(who))] {
                let (count, odd) = (0, false);
                let bytes = pack(&Note::Ops { count, ops, odd }, &Table::new(MB)).unwrap();
                // No ink goes ahead of it, and neither the words nor the ids are in it.
                assert_eq!(bytes[0], NOTE);
                let text = String::from_utf8(bytes[5..].to_vec()).unwrap();
                for secret in ["secret", &note.id.to_string(), &ink.id.to_string()] {
                    assert!(!text.contains(secret), "{secret}");
                }
            }
        }
    }

    #[test]
    fn objects_that_cannot_be_are_turned_away() {
        let tables = Table::new(MB);
        let object = dot();
        let mut table = open(&tables);
        let mut stored = store_object(&object, &mut |_| 0, &mut |_| 0, &mut |_| 0);
        table.strokes.take(Arc::new(object.stroke().unwrap()));
        let read = |value: &Value| {
            let mut odd = false;
            let got = super::object(value, &table, &mut odd);
            (got.map(|got| got.is_some()), odd)
        };
        assert_eq!(read(&stored), (Ok(true), false));
        // Ink that never came.
        let mut other = stored.clone();
        *other.get_mut("body").unwrap().get_mut("stroke").unwrap() = json!(2);
        assert_eq!(read(&other).0, Err(Malformed));
        // A number that is none, as a file may have it, and one far off every board.
        let size = |to: Value| {
            let mut frame = stored.get("frame").unwrap().clone();
            *frame.get_mut("size").unwrap() = to;
            frame
        };
        let frames = [json!(["inf", 1.0]), json!([1e200, 1.0]), json!([1e8, 1.0])].map(size);
        let [infinite, far, large] = frames.map(|frame| {
            *stored.get_mut("frame").unwrap() = frame;
            read(&stored)
        });
        assert_eq!((infinite.0, far.0), (Err(Malformed), Err(Malformed)));
        assert_eq!(large, (Ok(false), true));
        // Too many numbers for the room there is.
        let small = Table::new(10);
        let bytes = pack(
            &Note::Ops {
                count: 1,
                ops: Doc::blank().delta(&Doc::blank()),
                odd: false,
            },
            &tables_with(&object),
        )
        .unwrap();
        let (head, rest) = bytes.split_first_chunk().unwrap();
        let (kind, length) = begin(*head, usize::MAX).unwrap();
        assert_eq!(kind, STROKE);
        assert!(unpack(kind, rest[..length].to_vec(), &small).is_err());
    }

    #[test]
    fn highlights_go_along_unless_no_menu_could_have_made_them() {
        use crate::object::math::{Highlight, Look, MathBody};
        let tables = Table::new(MB);
        let table = open(&tables);
        let mut body = MathBody::new("3x+5=20", &[], Look::default());
        body.highlight("x", Some(0xe03131));
        let frame = body.fit(&crate::object::frame::Frame::around([0.0; 4]));
        let read = |body: &MathBody| {
            let object = Object::new(frame, Body::Math(body.clone()));
            let stored = store_object(&object, &mut |_| 0, &mut |_| 0, &mut |_| 0);
            super::object(&stored, &table, &mut false).unwrap()
        };
        let Some(Body::Math(got)) = read(&body).map(|o| o.body.clone()) else {
            panic!("it was turned away");
        };
        assert_eq!(got.highlights, body.highlights);
        for (letter, color) in [("x}", 1), ("x", 0x100_0000)] {
            let mut odd = body.clone();
            odd.highlights = vec![Highlight {
                letter: letter.into(),
                color,
            }];
            assert!(read(&odd).is_none(), "{letter} {color}");
        }
    }

    #[test]
    fn a_sound_goes_over_with_its_settings() {
        let (here, there) = (Table::new(MB), Table::new(MB));
        let mut body = crate::object::audio::tests::sample();
        (body.look.speed, body.look.reverse) = (1.5, true);
        let frame = crate::object::frame::Frame::around([0.0, 0.0, 340.0, 88.0]);
        let object = Arc::new(Object::new(frame, Body::Audio(body.clone())));
        let note = Note::Ops {
            count: 1,
            ops: vec![Op::Objects {
                page: 1,
                drop: Vec::new(),
                put: vec![(object, Place::Top)],
            }],
            odd: false,
        };
        let got = across(&note, &here, &there);
        let [Note::Ops { ops, odd: false, .. }] = &got[..] else {
            panic!("one note");
        };
        let Op::Objects { put, .. } = &ops[0] else {
            panic!("objects");
        };
        let Body::Audio(same) = &put[0].0.body else {
            panic!("a sound");
        };
        assert_eq!(same.look, body.look);
        assert_eq!(same.sound.bytes, body.sound.bytes);
        assert_eq!(same.sound.about(), body.sound.about());
    }

    fn tables_with(object: &Object) -> Tables {
        let tables = Table::new(0);
        let stroke = Arc::new(object.stroke().unwrap());
        open(&tables).strokes.put(&stroke);
        tables
    }

    #[test]
    fn a_hidden_address_is_never_said() {
        let hello = |masked| Hello {
            version: VERSION,
            secret: [7; 16],
            name: "Ann\n".into(),
            masked,
            address: Some([129, 132, 1, 1].into()),
        };
        let read = |hello: Hello| {
            let bytes = pack(&Note::Hello(hello), &Table::new(0)).unwrap();
            Hello::read(&bytes[5..]).unwrap()
        };
        let shown = read(hello(false));
        assert_eq!((&*shown.name, shown.secret), ("Ann", [7; 16]));
        assert!(shown.address.is_some());
        assert_eq!(read(hello(true)).address, None);
    }
}
