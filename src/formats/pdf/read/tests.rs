//! Pages that are read back, and files that are not what they say.

use super::*;
use crate::formats::pdf::{Page, Settings, Watch, write};
use crate::formats::print_layout::{self, Plate, Press};
use crate::formats::scene::Painter;
use crate::formats::tests::board;
use crate::formats::{Leaf, Notes};
use crate::interface::theme::Theme;
use crate::object::shape::Fill;
use crate::object::{Body, Object};
use std::sync::Arc;

const FONTS: &[u8] = include_bytes!("fixtures/fonts.pdf");

/// What a page draws in a file that is all text, so that junk can be put anywhere.
const DRAWN: &str = "q 1 0 0 rg 20 220 60 40 re f 0 0 1 RG 4 w 100 220 60 40 re B Q
q 0 0.5 0 RG 3 w [9 6] 0 d 20 200 m 180 200 l S Q
q 1 J 1 j 2 w 20 150 m 30 170 40 130 50 150 c 60 170 70 130 80 150 c 90 170 100 130 110 150 c
120 170 130 130 140 150 c 150 170 160 130 170 150 c 175 160 l 180 150 l 185 160 l S Q
BT /F 14 Tf 1 0 0 1 20 110 Tm 17 TL (The first line) Tj T* (and the second) Tj T* [(spa) -300 (ced)] TJ ET
BT /F 12 Tf 0.7 0.7 -0.7 0.7 140 60 Tm (Turned) Tj ET
q /G gs 0 0 40 40 re W n /Fm Do Q
q /Pattern cs /P scn 60 10 40 30 re f /S scn 110 10 40 30 re f Q
q 30 0 0 20 155 10 cm BI /W 2 /H 2 /BPC 8 /CS /RGB /F /AHx ID FF000000FF000000FFFFFF00> EI Q
/OC /Off BDC 0 0 200 300 re f EMC";

fn plain() -> String {
    let form = "q 0 1 1 0 k 5 5 m 35 5 l 20 35 l h f* Q";
    let tile = "1 0 0 rg 0 0 4 4 re f";
    let stream = |about: &str, body: &str| {
        format!("<<{about}/Length {}>>stream\n{body}\nendstream", body.len())
    };
    let objects = [
        "<</Type/Catalog/Pages 2 0 R/OCProperties<</OCGs[8 0 R]/D<</OFF[8 0 R]>>>>>>".to_owned(),
        "<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 200 300]>>".into(),
        "<</Type/Page/Parent 2 0 R/Contents 4 0 R/Annots[9 0 R]/Resources<</Font<</F 5 0 R>>\
         /ExtGState<</G<</ca 0.5/BM/Multiply>>>>/XObject<</Fm 6 0 R>>/Properties<</Off 8 0 R>>\
         /Pattern<</P 7 0 R/S<</PatternType 2/Shading<</ShadingType 2/ColorSpace/DeviceRGB\
         /Coords[110 0 150 0]/Function<</FunctionType 2/Domain[0 1]/C0[1 0 0]/C1[0 0 1]/N 1>>\
         /Extend[true true]>>>>>>>>>>"
            .into(),
        stream("", DRAWN),
        "<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>".into(),
        stream(
            "/Type/XObject/Subtype/Form/BBox[0 0 40 40]/Group<</S/Transparency>>",
            form,
        ),
        stream(
            "/PatternType 1/PaintType 1/TilingType 1/BBox[0 0 8 8]/XStep 8/YStep 8/Resources<<>>",
            tile,
        ),
        "<</Type/OCG/Name(Off)>>".into(),
        "<</Type/Annot/Subtype/Ink/Rect[20 20 60 60]/C[1 0 0]/BS<</W 3>>\
         /InkList[[20 270 40 280 60 270 80 285 100 270]]>>"
            .into(),
    ];
    let mut file = "%PDF-1.7\n".to_owned();
    let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for (i, object) in objects.iter().enumerate() {
        table += &format!("{:010} 00000 n \n", file.len());
        file += &format!("{} 0 obj\n{object}\nendobj\n", i + 1);
    }
    let at = file.len();
    file + &table + &format!("trailer<</Root 1 0 R/Size 10>>\nstartxref\n{at}\n%%EOF")
}

fn words(sheet: &Sheet) -> Vec<&str> {
    let said = sheet.objects.iter().filter_map(|o| match &o.body {
        Body::Text(body) => Some(&*body.words),
        _ => None,
    });
    said.collect()
}

fn kinds(sheet: &Sheet) -> Vec<String> {
    let kind = |o: &Arc<Object>| match &o.body {
        Body::Shape(body) => body.entry.id.to_owned(),
        Body::Image(body) if body.picture.art.is_some() => "art".into(),
        _ => format!("{:?}", o.kind()),
    };
    sheet.objects.iter().map(kind).collect()
}

#[test]
fn what_a_page_draws_becomes_objects() {
    let brought = read(plain().as_bytes(), "Notes").unwrap();
    assert_eq!(brought.sheets.len(), 1);
    let sheet = &brought.sheets[0];
    assert_eq!(sheet.name, "Notes");
    let near = |a: f64, b: f64| (a - b).abs() < 0.01;
    assert!(near(sheet.paper.size[0], 200.0 * SCALE) && near(sheet.paper.size[1], 300.0 * SCALE));
    assert_eq!(
        words(sheet),
        ["The first line\nand the second\nspa ced", "Turned"]
    );
    assert_eq!(
        kinds(sheet),
        [
            "rect", "rect", "line", "Ink", "Text", "Text", "art", "art", "Image", "Ink"
        ]
    );
    let Body::Shape(rect) = &sheet.objects[0].body else {
        unreachable!()
    };
    assert_eq!(
        (rect.look.fill, rect.look.color),
        (Fill::Solid, Some(0xFF_0000))
    );
    // From the corner below, in points, to the middle of the page, in pixels.
    let center = sheet.objects[0].frame.center;
    assert!(near(center[0], (50.0 - 100.0) * SCALE) && near(center[1], (150.0 - 240.0) * SCALE));
    let Body::Shape(both) = &sheet.objects[1].body else {
        unreachable!()
    };
    assert_eq!(both.look.stroke_color, Some(0x00_00FF));
    assert!(both.look.stroke && near(both.look.width, 4.0 * SCALE));
}

#[test]
fn letters_of_every_kind_of_font_are_read() {
    let brought = read(FONTS, "fonts").unwrap();
    assert_eq!(words(&brought.sheets[0]), ["AB\nAB\nAB\nAB"]);
    // Their shapes come from the file: a triangle and a box, 700 units apart.
    let (items, size) = steps(FONTS).unwrap();
    assert_eq!(size, [200.0, 300.0]);
    assert_eq!(items.len(), 4);
    for (i, item) in items.iter().enumerate() {
        let [l, t, r, b] = item.bounds().unwrap();
        let base = 80.0 + 60.0 * i as f64;
        let wanted = [20.0, base - 35.0, 20.0 + 35.0 + 30.0, base];
        let same = [l, t, r, b]
            .iter()
            .zip(wanted)
            .all(|(a, b)| (a - b).abs() < 0.1);
        assert!(same, "{i}: {:?} {wanted:?}", [l, t, r, b]);
    }
}

fn pages(leaves: &[Leaf]) -> Vec<Page> {
    let mut painter = Painter::new();
    let mut all = Vec::new();
    for leaf in leaves {
        let plate = Plate {
            leaf,
            drawing: &print_layout::drawing(&mut painter, leaf, false),
            theme: &Theme::default(),
        };
        let own = print_layout::sheets(&plate, &Press::default(), &mut Notes::default());
        all.extend(own.into_iter().map(|page| Page {
            board: print_layout::board(std::slice::from_ref(leaf), |_, _| true),
            ..page
        }));
    }
    all
}

#[test]
fn pages_of_mugen_come_back_as_they_were() {
    let leaves = board();
    let mut pages = pages(&leaves);
    let settings = Settings::default();
    let (bytes, _) = write(&pages, &settings, &Watch::default()).unwrap();
    let back = read(&bytes, "file").unwrap();
    assert_eq!(back.notes, Notes::default());
    for (leaf, sheet) in leaves.iter().zip(&back.sheets) {
        assert_eq!((&leaf.name, leaf.paper), (&sheet.name, sheet.paper));
        let kinds = |all: &[Arc<Object>]| -> Vec<_> { all.iter().map(|o| o.kind()).collect() };
        assert_eq!(kinds(&leaf.objects), kinds(&sheet.objects));
    }
    // Once somebody changed the page, the page is what counts.
    let other = pages[1].board.take();
    pages[0].board = other;
    pages.truncate(1);
    let (mut bytes, _) = write(&pages, &settings, &Watch::default()).unwrap();
    let at = file::find(&bytes, b"/Sum<").unwrap() + 5;
    bytes[at] ^= 1;
    let back = read(&bytes, "file").unwrap();
    assert!(!words(&back.sheets[0]).is_empty());
    assert!(kinds(&back.sheets[0]).contains(&"art".to_owned()));
}

#[test]
fn artwork_keeps_what_it_is_made_of() {
    let brought = read(plain().as_bytes(), "file").unwrap();
    let art = brought.sheets[0]
        .objects
        .iter()
        .find_map(|o| match &o.body {
            Body::Image(body) => body.picture.art.clone(),
            _ => None,
        });
    let art = art.unwrap();
    assert!((art.size[0] - 30.0).abs() < 0.1, "{:?}", art.size);
    assert!(!art.steps().is_empty());

    // It goes on as paths into another PDF, and as itself into a board.
    let sheet = &brought.sheets[0];
    let leaf = Leaf {
        name: "Art".into(),
        paper: sheet.paper,
        fill: 0xff_ffff,
        ink: 0,
        objects: sheet.objects.clone(),
        stack: sheet.stack.clone(),
        tint: sheet.tint,
    };
    let mut pages = pages(std::slice::from_ref(&leaf));
    let kept = pages[0].board.take().unwrap();
    let (bytes, _) = write(&pages, &Settings::default(), &Watch::default()).unwrap();
    let again = read(&bytes, "file").unwrap();
    assert!(kinds(&again.sheets[0]).contains(&"art".to_owned()));
    let kept = crate::file::decode(&kept).unwrap();
    let art = |o: &Arc<Object>| matches!(&o.body, Body::Image(b) if b.picture.art.is_some());
    assert!(kept.pages[0].objects.iter().any(art));
}

#[test]
fn files_that_make_no_sense_are_refused() {
    let refused = |bytes: &[u8]| read(bytes, "file").err();
    let not = Some(Refused::Not(crate::formats::Kind::Pdf));
    assert_eq!(refused(b""), not);
    assert_eq!(refused(b"\x89PNG\r\n"), not);
    assert_eq!(refused(b"%PDF-1.7\n1 0 obj"), Some(Refused::Damaged));
    let locked = plain().replace("trailer<<", "trailer<</Encrypt 3 0 R");
    assert_eq!(refused(locked.as_bytes()), Some(Refused::Locked(crate::formats::Kind::Pdf)));
    let deep = plain().replace("/Annots", &format!("/X {}/Annots", "[".repeat(100_000)));
    let _ = refused(deep.as_bytes());
    // A drawing that draws itself, and pages that are their own children.
    let round = plain().replace("q 0 1 1 0 k 5 5 m", "/Fm Do /Fm Do 5 5 m");
    let _ = refused(round.as_bytes());
    let round = plain().replace("/Kids[3 0 R]", "/Kids[2 0 R]");
    assert_eq!(refused(round.as_bytes()), Some(Refused::Empty));
    // A table that points nowhere is made anew.
    let lost = plain().replace("startxref\n", "startxref\n9");
    let brought = read(lost.as_bytes(), "file").unwrap();
    assert_eq!(words(&brought.sheets[0]).len(), 2);
    assert!(brought.notes != Notes::default());
}

/// Whatever a file has in it, reading ends one way or the other, and soon.
#[test]
fn junk_does_no_harm() {
    let file = plain();
    let numbers: Vec<(usize, usize)> = {
        let bytes = file.as_bytes();
        let digit = |i: usize| bytes.get(i).is_some_and(u8::is_ascii_digit);
        let starts = (0..bytes.len()).filter(|i| digit(*i) && !digit(i.wrapping_sub(1)));
        starts
            .map(|i| (i, (i..).find(|i| !digit(*i)).unwrap()))
            .collect()
    };
    let seed = std::env::var("INFINITY_SEED").map_or(7, |v| v.parse().unwrap());
    let mut seed: u64 = seed;
    let mut next = |most: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) as usize % most
    };
    let rounds = std::env::var("INFINITY_ROUNDS").map_or(60, |v| v.parse().unwrap());
    let junk = [
        "-1",
        "0",
        "1e30",
        "99999999999",
        "/X",
        "[]",
        "<<",
        "(",
        "0.00001",
        "7",
    ];
    for i in 0..rounds {
        let mut bytes = if i % 3 == 0 {
            FONTS.to_vec()
        } else {
            file.clone().into_bytes()
        };
        if i % 3 == 1 {
            let (from, to) = numbers[next(numbers.len())];
            bytes.splice(from..to, junk[next(junk.len())].bytes());
        } else {
            for _ in 0..1 + next(6) {
                let at = next(bytes.len());
                bytes[at] = next(256) as u8;
            }
        }
        let since = std::time::Instant::now();
        let done = std::panic::catch_unwind(|| read(&bytes, "file").is_ok());
        let took = since.elapsed().as_secs_f64();
        if rounds > 60 && took > 0.5 {
            println!("round {i}: {took:.1} s");
        }
        let slow = took > 20.0;
        if done.is_err() || slow {
            if let Ok(to) = std::env::var("INFINITY_OUT") {
                std::fs::write(format!("{to}/junk-{i}.pdf"), &bytes).unwrap();
            }
            panic!("round {i}: {}", if slow { "slow" } else { "panicked" });
        }
    }
}

/// Says what is on a page, for looking at it.
fn told(object: &Object) -> String {
    let f = object.frame;
    let place = format!(
        "{:.1},{:.1} {:.1}x{:.1} a{:.3}",
        f.center[0], f.center[1], f.size[0], f.size[1], f.angle
    );
    let what = match &object.body {
        Body::Text(body) => format!(
            "text {} {:.1} w{} i{} gap{} lead{:.0} {:?} {:?}",
            body.look.font,
            body.look.size,
            body.look.weight,
            body.look.italic,
            body.look.letter_gap,
            body.look.line_gap,
            body.look.align,
            body.words
        ),
        Body::Image(body) => match &body.picture.art {
            Some(art) => format!(
                "art {} steps, {} bytes",
                art.steps().len(),
                body.picture.bytes.len()
            ),
            None => format!("picture {:?} {:?}", body.picture.size, body.look.crop()),
        },
        Body::Shape(body) => format!(
            "{} fill {:?} {:?} line {} {:?}",
            body.entry.id, body.look.fill, body.look.color, body.look.stroke, body.look.width
        ),
        Body::Ink { .. } => "ink".into(),
        Body::Data(_) => "data".into(),
        Body::Math(body) => format!("math {}", body.source),
        Body::Graph(body) => format!("graph {}", body.source),
        Body::Audio(body) => format!("audio {}", body.sound.name),
    };
    format!("{what} at {place}")
}

/// Reads `INFINITY_IN`, and paints its pages as they were read and as they were arranged.
#[test]
#[ignore = "for looking at files by hand"]
fn look() {
    let (Ok(from), Ok(to)) = (std::env::var("INFINITY_IN"), std::env::var("INFINITY_OUT")) else {
        return;
    };
    let dpi: f64 = std::env::var("INFINITY_DPI").map_or(110.0, |v| v.parse().unwrap());
    let quiet = std::env::var("INFINITY_QUIET").is_ok();
    for file in from.split(';') {
        let name = std::path::Path::new(file)
            .file_stem()
            .unwrap()
            .to_string_lossy();
        let Ok(bytes) = std::fs::read(file) else {
            println!("no {file}");
            continue;
        };
        let since = std::time::Instant::now();
        let brought = match read(&bytes, &name) {
            Ok(brought) => brought,
            Err(why) => {
                println!("{name}: refused, {why}");
                continue;
            }
        };
        println!(
            "{name}: {} pages in {:?}",
            brought.sheets.len(),
            since.elapsed()
        );
        for line in brought.notes.lines() {
            println!("  note: {line}");
        }
        let mut painter = crate::formats::scene::Painter::new();
        for (i, sheet) in brought.sheets.iter().enumerate().take(12) {
            println!(
                "  page {i} {:?} {:?} {} objects",
                sheet.name,
                sheet.paper.size,
                sheet.objects.len()
            );
            if !quiet {
                for object in sheet.objects.iter().take(60) {
                    println!("    {}", told(object));
                }
            }
            let scale = dpi / 96.0;
            let [w, h] = sheet.paper.size;
            let size = [w, h].map(|v| ((v * scale).round() as usize).max(1));
            let mut canvas = crate::formats::scene::pixels::Canvas::new(size);
            canvas.fill(crate::formats::scene::Tone {
                rgb: sheet.paper.color.unwrap_or(0xFF_FFFF),
                alpha: 1.0,
            });
            let ink = rune::Color::BLACK;
            let items: Vec<Arc<Item>> = sheet
                .objects
                .iter()
                .filter_map(|o| painter.object(o, ink))
                .map(Arc::new)
                .collect();
            let place = Matrix([scale, 0.0, 0.0, scale, w / 2.0 * scale, h / 2.0 * scale]);
            canvas.draw(&items, &place, &Default::default());
            let png = rune::encode_png_rgba8(size[0] as u32, size[1] as u32, &canvas.pixels().rgba);
            std::fs::write(format!("{to}/{name}-own-{i}.png"), png.unwrap()).unwrap();
        }
    }
}
