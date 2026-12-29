//! Reading a PDF: its pages as pages of Mugen.

mod arrange;
mod cff;
mod cmap;
mod color;
mod content;
mod fax;
mod file;
mod filter;
mod font;
mod function;
mod names;
mod picture;
mod script;
mod shade;
mod syntax;
mod type1;

use crate::formats::scene::{Item, Matrix};
use crate::formats::{Brought, MOST_OBJECTS, Refused, Sheet};
use crate::pages::paper::{Model, Paper};
use crate::file::progress::{self, Doing};
use arrange::SCALE;
use content::Reader;
use file::Book;
use std::collections::HashSet;
use syntax::{Dict, Obj};

/// Most pages a file may have.
const MOST_PAGES: usize = 5000;

/// One page of a file, with what it takes over from those it is filed under.
struct Leaf {
    dict: Dict,
    /// From its own points to points from its top left corner.
    to: Matrix,
    size: [f64; 2],
}

/// The pages of a file in order.
fn leaves(book: &Book) -> Result<Vec<Leaf>, Refused> {
    let root = book.dict(book.trailer.raw("Root")).unwrap_or_default();
    let mut all = Vec::new();
    let mut seen = HashSet::new();
    // Each with the values it takes over.
    let mut next = vec![(root.raw("Pages").clone(), Dict::default())];
    while let Some((node, above)) = next.pop() {
        if let Obj::Ref(id) = node
            && !seen.insert(id)
        {
            continue;
        }
        let Some(dict) = book.dict(&node) else {
            continue;
        };
        let mut own = above;
        for key in ["Resources", "MediaBox", "CropBox", "Rotate"] {
            if !dict.raw(key).is_null() {
                own.0.push((key.into(), dict.raw(key).clone()));
            }
        }
        if let Obj::List(kids) = book.get(&dict, "Kids") {
            if next.len() + kids.len() > 1 << 20 {
                return Err(Refused::Huge);
            }
            next.extend(kids.iter().rev().map(|kid| (kid.clone(), own.clone())));
            continue;
        }
        if all.len() >= MOST_PAGES {
            return Err(Refused::Huge);
        }
        let mut page = dict;
        // What is found last counts, and that has to be the page's own.
        page.0.splice(0..0, own.0);
        all.push(leaf(book, page));
    }
    if all.is_empty() {
        return Err(Refused::Empty);
    }
    Ok(all)
}

fn leaf(book: &Book, dict: Dict) -> Leaf {
    let area = |key: &str| {
        let [a, b, c, d] = book.exactly::<4>(dict.raw(key))?;
        let area = [a.min(c), b.min(d), a.max(c), b.max(d)];
        (area[2] - area[0] > 0.5 && area[3] - area[1] > 0.5).then_some(area)
    };
    // American letter paper is what a page without a size gets.
    let media = area("MediaBox").unwrap_or([0.0, 0.0, 612.0, 792.0]);
    let crop = area("CropBox").and_then(|crop| content::joined(crop, media));
    let [l, b, r, t] = crop.unwrap_or(media);
    let turn = book.get(&dict, "Rotate").num().unwrap_or(0.0) / 90.0;
    let unit = book.get(&dict, "UserUnit").num().unwrap_or(1.0);
    let unit = unit.clamp(0.01, 1000.0);
    let [w, h] = [r - l, t - b];
    let (to, size) = match (turn as i64).rem_euclid(4) {
        0 => ([1.0, 0.0, 0.0, -1.0, -l, t], [w, h]),
        1 => ([0.0, 1.0, 1.0, 0.0, -b, -l], [h, w]),
        2 => ([-1.0, 0.0, 0.0, 1.0, r, -b], [w, h]),
        _ => ([0.0, -1.0, -1.0, 0.0, t, r], [h, w]),
    };
    Leaf {
        dict,
        to: Matrix::scaled([unit; 2]).after(&Matrix(to)),
        size: size.map(|v| (v * unit).min(200_000.0)),
    }
}

/// The names of the pages, if the table of contents has one for each.
fn names(book: &Book, count: usize) -> Option<Vec<String>> {
    let root = book.dict(book.trailer.raw("Root"))?;
    let mut next = book.dict(root.raw("Outlines"))?.raw("First").clone();
    let mut all = Vec::new();
    while let Some(entry) = book.dict(&next) {
        if all.len() == count {
            return None;
        }
        let Obj::Str(title) = book.get(&entry, "Title") else {
            return None;
        };
        all.push(words(&title));
        next = entry.raw("Next").clone();
    }
    (all.len() == count).then_some(all)
}

/// Words outside of pages, which have one of two forms.
fn words(bytes: &[u8]) -> String {
    let wide = |rest: &[u8], big: bool| {
        let units = rest.as_chunks().0.iter().map(|&pair| {
            if big {
                u16::from_be_bytes(pair)
            } else {
                u16::from_le_bytes(pair)
            }
        });
        String::from_utf16_lossy(&units.collect::<Vec<_>>())
    };
    match bytes {
        [0xFE, 0xFF, rest @ ..] => wide(rest, true),
        [0xFF, 0xFE, rest @ ..] => wide(rest, false),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => bytes
            .iter()
            .filter_map(|b| names::Way::Windows.letter(*b))
            .collect(),
    }
}

/// The page as Mugen had it, if Mugen wrote it and nobody changed it since.
fn own(book: &Book, page: &Dict) -> Option<crate::canvas::Page> {
    let pieces = book.dict(page.raw("PieceInfo"))?;
    let mugen = book.dict(pieces.raw("Mugen"))?;
    let private = book.dict(mugen.raw("Private"))?;
    let (Obj::Str(sum), Obj::Stream(board)) =
        (book.get(&private, "Sum"), book.get(&private, "Board"))
    else {
        return None;
    };
    let Obj::Stream(content) = book.get(page, "Contents") else {
        return None;
    };
    let now = crate::file::sum(&book.unpacked(&content).bytes);
    let same = *sum == now.to_be_bytes() && book.list(page.raw("Annots")).is_empty();
    // The pages of the PDF are what is counted, not the one in here.
    let read = || progress::within(None, || crate::file::decode(&book.unpacked(&board).bytes));
    let board = same.then(read)?;
    let mut pages = board.ok()?.pages;
    (pages.len() == 1).then(|| pages.remove(0))
}

pub fn read(bytes: &[u8], name: &str) -> Result<Brought, Refused> {
    read_first(bytes, name, usize::MAX).map(|(brought, _)| brought)
}

/// Only the first `most` pages of a file, and how many it has.
pub fn read_first(bytes: &[u8], name: &str, most: usize) -> Result<(Brought, usize), Refused> {
    let book = Book::open(bytes)?;
    let leaves = leaves(&book)?;
    let mut reader = Reader::new(&book);
    if book.mended {
        reader
            .notes
            .add(tr!("infinity.pdf.read.the_file_is_damaged_what_could_be"));
    }
    let names = names(&book, leaves.len());
    let mut sheets = Vec::new();
    let mut count = 0;
    for (i, leaf) in leaves.iter().take(most).enumerate() {
        progress::tell(Doing::Pages, i, leaves.len());
        let called = match &names {
            Some(names) => names[i].clone(),
            None if leaves.len() == 1 => name.to_owned(),
            None => format!("{name} {}", i + 1),
        };
        let sheet = match own(&book, &leaf.dict) {
            Some(page) => Sheet {
                name: called,
                paper: page.paper,
                objects: page.objects,
                stack: page.stack,
                tint: page.tint,
                talk: Default::default(),
            },
            None => {
                let marks = reader.page(&leaf.dict, leaf.to, leaf.size)?;
                let arranged = arrange::arrange(&mut reader, marks, leaf.size)?;
                Sheet {
                    name: called,
                    paper: Paper {
                        infinite: false,
                        size: leaf.size.map(|v| v * SCALE),
                        dpi: 96,
                        color: Some(arranged.fill.unwrap_or(0xFF_FFFF)),
                        model: Model::None,
                        ..Paper::default()
                    },
                    objects: arranged.objects,
                    stack: Default::default(),
                    tint: Default::default(),
                    talk: Default::default(),
                }
            }
        };
        count += sheet.objects.len();
        if count > MOST_OBJECTS {
            return Err(Refused::Huge);
        }
        sheets.push(sheet);
    }
    let notes = reader.notes;
    Ok((Brought { sheets, notes }, leaves.len()))
}

/// The first page of a file as drawing steps, in points from its top left corner, and its size.
pub fn steps(bytes: &[u8]) -> Option<(Vec<Item>, [f64; 2])> {
    let book = Book::open(bytes).ok()?;
    let leaf = leaves(&book).ok()?.swap_remove(0);
    let mut reader = Reader::new(&book);
    let marks = reader.page(&leaf.dict, leaf.to, leaf.size).ok()?;
    Some((reader.flat(marks), leaf.size))
}

/// How large the first page of a file is, in points.
pub fn size(bytes: &[u8]) -> Option<[f64; 2]> {
    let book = Book::open(bytes).ok()?;
    leaves(&book).ok()?.first().map(|leaf| leaf.size)
}

#[cfg(test)]
mod tests;
