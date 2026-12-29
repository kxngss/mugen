//! Checks slides: what they inherit, groups, connectors, theme colours and refusing damaged files.

use super::*;
use crate::object::link::Link;
use rune_deflate::{compress_raw, crc32};

/// A zip of some parts.
fn zip(parts: &[(&str, &str)]) -> Vec<u8> {
    let (mut file, mut list) = (Vec::new(), Vec::new());
    for (name, words) in parts {
        let packed = compress_raw(words.as_bytes(), 6);
        let mut about = 8_u16.to_le_bytes().to_vec();
        about.extend([0; 4]);
        about.extend(crc32(words.as_bytes()).to_le_bytes());
        about.extend((packed.len() as u32).to_le_bytes());
        about.extend((words.len() as u32).to_le_bytes());
        about.extend((name.len() as u16).to_le_bytes());
        about.extend([0; 2]);
        let at = file.len() as u32;
        file.extend(b"PK\x03\x04\x14\0\0\0");
        file.extend(&about);
        file.extend(name.as_bytes());
        file.extend(packed);
        list.extend(b"PK\x01\x02\x14\0\x14\0\0\0");
        list.extend(&about);
        list.extend([0; 10]);
        list.extend(at.to_le_bytes());
        list.extend(name.as_bytes());
    }
    let from = file.len() as u32;
    let size = list.len() as u32;
    file.extend(list);
    file.extend(b"PK\x05\x06\0\0\0\0");
    file.extend((parts.len() as u16).to_le_bytes());
    file.extend((parts.len() as u16).to_le_bytes());
    file.extend(size.to_le_bytes());
    file.extend(from.to_le_bytes());
    file.extend([0; 2]);
    file
}

fn part(name: &str, inside: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><{name} xmlns:p="p" xmlns:a="a"
        xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">{inside}</{}>"#,
        name.split(' ').next().unwrap()
    )
}

fn leads(all: &[(&str, &str, &str)]) -> String {
    let one = |(id, kind, target): &(&str, &str, &str)| {
        let mode = if target.starts_with("http") { r#" TargetMode="External""# } else { "" };
        format!(r#"<Relationship Id="{id}" Type="http://x/{kind}" Target="{target}"{mode}/>"#)
    };
    format!("<Relationships>{}</Relationships>", all.iter().map(one).collect::<String>())
}

/// A presentation of one hidden slide and a second that is empty, on a layout, a master and a
/// theme. The slide is 960 by 540 pixels.
fn deck(shapes: &str) -> Vec<u8> {
    let list = r#"<p:sldIdLst><p:sldId id="256" r:id="r1"/><p:sldId id="257" r:id="r2"/></p:sldIdLst>
        <p:sldSz cx="9144000" cy="5143500"/>"#;
    let theme = r#"<a:themeElements><a:clrScheme name="x"><a:dk1><a:sysClr val="windowText" lastClr="000000"/></a:dk1>
        <a:lt1><a:srgbClr val="FFFFFF"/></a:lt1><a:accent1><a:srgbClr val="4472C4"/></a:accent1></a:clrScheme>
        <a:fontScheme name="x"><a:majorFont><a:latin typeface="Inter"/></a:majorFont>
        <a:minorFont><a:latin typeface="Inter"/></a:minorFont></a:fontScheme></a:themeElements>"#;
    let master = r#"<p:cSld><p:bg><p:bgPr><a:solidFill><a:schemeClr val="bg1"/></a:solidFill></p:bgPr></p:bg><p:spTree>
        <p:sp><p:nvSpPr><p:cNvPr id="9" name="Bar"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="9144000" cy="95250"/></a:xfrm>
        <a:prstGeom prst="rect"/><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></p:spPr></p:sp></p:spTree></p:cSld>
        <p:clrMap bg1="lt1" tx1="dk1" accent1="accent1"/>
        <p:txStyles><p:titleStyle><a:lvl1pPr algn="ctr"><a:defRPr sz="4400" b="1"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill></a:defRPr></a:lvl1pPr></p:titleStyle></p:txStyles>"#;
    let layout = r#"<p:cSld><p:spTree><p:sp><p:nvSpPr><p:cNvPr id="2" name="Title"/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr>
        <p:spPr><a:xfrm><a:off x="952500" y="952500"/><a:ext cx="4762500" cy="952500"/></a:xfrm></p:spPr>
        <p:txBody><a:bodyPr anchor="b"/><a:lstStyle><a:lvl1pPr><a:defRPr sz="3000"/></a:lvl1pPr></a:lstStyle><a:p/></p:txBody></p:sp></p:spTree></p:cSld>"#;
    let notes = r#"<p:cSld><p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr>
        <p:txBody><a:p><a:r><a:t>Say hello.</a:t></a:r></a:p><a:p><a:r><a:t>Then wait.</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld>"#;
    let slide = format!("<p:cSld><p:spTree>{shapes}</p:spTree></p:cSld>");
    let parts = [
        ("_rels/.rels", leads(&[("r1", "officeDocument", "ppt/presentation.xml")])),
        ("ppt/presentation.xml", part("p:presentation", list)),
        (
            "ppt/_rels/presentation.xml.rels",
            leads(&[("r1", "slide", "slides/slide1.xml"), ("r2", "slide", "/ppt/slides/slide2.xml")]),
        ),
        ("ppt/slides/slide1.xml", part(r#"p:sld show="0""#, &slide)),
        (
            "ppt/slides/_rels/slide1.xml.rels",
            leads(&[
                ("r1", "slideLayout", "../slideLayouts/slideLayout1.xml"),
                ("r2", "notesSlide", "../notesSlides/notesSlide1.xml"),
                ("r3", "slide", "slide2.xml"),
            ]),
        ),
        ("ppt/slides/slide2.xml", part("p:sld", "<p:cSld><p:spTree/></p:cSld>")),
        ("ppt/slideLayouts/slideLayout1.xml", part("p:sldLayout", layout)),
        (
            "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
            leads(&[("r1", "slideMaster", "../slideMasters/slideMaster1.xml")]),
        ),
        ("ppt/slideMasters/slideMaster1.xml", part("p:sldMaster", master)),
        (
            "ppt/slideMasters/_rels/slideMaster1.xml.rels",
            leads(&[("r1", "theme", "../theme/theme1.xml")]),
        ),
        ("ppt/theme/theme1.xml", part("a:theme", theme)),
        ("ppt/notesSlides/notesSlide1.xml", part("p:notes", notes)),
    ];
    let parts: Vec<(&str, &str)> = parts.iter().map(|(name, words)| (*name, words.as_str())).collect();
    zip(&parts)
}

fn sheets(shapes: &str) -> Vec<Sheet> {
    read(&deck(shapes), "Deck").expect("a presentation").sheets
}

fn close(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 0.01
}

#[test]
fn a_title_takes_after_its_layout_master_and_theme() {
    let title = r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Title 1"/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:spPr/>
        <p:txBody><a:bodyPr/><a:p><a:r><a:t>Hello </a:t></a:r><a:r><a:rPr><a:solidFill><a:schemeClr val="accent1"/></a:solidFill>
        <a:hlinkClick r:id="r3"/></a:rPr><a:t>you</a:t></a:r></a:p></p:txBody></p:sp>"#;
    let sheets = sheets(title);
    let sheet = &sheets[0];
    assert_eq!(sheets.len(), 2);
    assert_eq!((sheet.name.as_str(), sheet.paper.size), ("Hello you", [960.0, 540.0]));
    assert_eq!(sheet.paper.color, Some(0xff_ffff));
    assert_eq!(sheet.talk.notes, "Say hello.\nThen wait.");
    assert!(sheet.talk.left_out && !sheets[1].talk.left_out);
    // The bar of the master lies under it and stays put.
    let [bar, title] = &sheet.objects[..] else {
        panic!("{} objects", sheet.objects.len());
    };
    let Body::Shape(shape) = &bar.body else {
        panic!("no shape");
    };
    assert_eq!((shape.look.color, bar.locked), (Some(0x44_72c4), true));
    let Body::Text(text) = &title.body else {
        panic!("no text");
    };
    // Its size is the layout's, its weight and side the master's.
    assert_eq!((text.look.size, text.look.weight), (40.0, 700.0));
    assert_eq!((text.look.align, text.look.color), (AlignX::Center, Some(0)));
    let [_, _, _, bottom] = title.frame.bounds(0.0);
    assert!((bottom - (200.0 - 4.8)).abs() < 0.5, "{bottom}");
    let link = text.parts.within(6, 9).next().and_then(|(.., style)| style.link);
    assert_eq!(link, Some(Link::Page(1)));
}

#[test]
fn things_in_a_turned_group_lie_where_they_did() {
    let group = r#"<p:grpSp><p:nvGrpSpPr><p:cNvPr id="3" name="G"/></p:nvGrpSpPr><p:grpSpPr>
        <a:xfrm rot="5400000"><a:off x="952500" y="952500"/><a:ext cx="1905000" cy="952500"/><a:chOff x="0" y="0"/><a:chExt cx="952500" cy="476250"/></a:xfrm></p:grpSpPr>
        <p:sp><p:nvSpPr><p:cNvPr id="4" name="A"/></p:nvSpPr><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="95250" cy="95250"/></a:xfrm>
        <a:prstGeom prst="ellipse"/><a:solidFill><a:srgbClr val="ff0000"/></a:solidFill></p:spPr></p:sp>
        <p:sp><p:nvSpPr><p:cNvPr id="5" name="B"/></p:nvSpPr><p:spPr><a:xfrm><a:off x="857250" y="381000"/><a:ext cx="95250" cy="95250"/></a:xfrm>
        <a:prstGeom prst="rect"/><a:solidFill><a:srgbClr val="00ff00"/></a:solidFill></p:spPr></p:sp></p:grpSp>"#;
    let sheets = sheets(group);
    let [_, a, b] = &sheets[0].objects[..] else {
        panic!("{} objects", sheets[0].objects.len());
    };
    assert!(a.group.is_some() && a.group == b.group);
    // Twice as large around 200, 150, and what was at the top left is at the top right.
    assert_eq!(a.frame.size, [20.0, 20.0]);
    assert!(close(a.frame.center, [240.0, 60.0]), "{:?}", a.frame);
    assert!(close(b.frame.center, [160.0, 240.0]), "{:?}", b.frame);
}

#[test]
fn a_connector_holds_on_to_what_it_touches() {
    let shapes = r#"<p:sp><p:nvSpPr><p:cNvPr id="4" name="A"/></p:nvSpPr><p:spPr><a:xfrm><a:off x="0" y="952500"/><a:ext cx="952500" cy="952500"/></a:xfrm>
        <a:prstGeom prst="rect"/><a:solidFill><a:srgbClr val="ff0000"/></a:solidFill></p:spPr></p:sp>
        <p:cxnSp><p:nvCxnSpPr><p:cNvPr id="5" name="C"/><p:cNvCxnSpPr><a:stCxn id="4" idx="3"/></p:cNvCxnSpPr></p:nvCxnSpPr>
        <p:spPr><a:xfrm flipV="1"><a:off x="952500" y="476250"/><a:ext cx="952500" cy="952500"/></a:xfrm><a:prstGeom prst="bentConnector3"/>
        <a:ln w="19050"><a:solidFill><a:srgbClr val="000000"/></a:solidFill><a:tailEnd type="triangle"/></a:ln></p:spPr></p:cxnSp>"#;
    let sheets = sheets(shapes);
    let [_, a, line] = &sheets[0].objects[..] else {
        panic!("{} objects", sheets[0].objects.len());
    };
    let Body::Shape(shape) = &line.body else {
        panic!("no line");
    };
    assert_eq!((shape.entry.id, shape.look.head_end), ("elbow", Head::Triangle));
    let [from, to] = ends(line).expect("a line");
    assert!(close(from, [100.0, 150.0]) && close(to, [200.0, 50.0]), "{from:?} {to:?}");
    assert_eq!(shape.binds.map(|bind| bind.map(|bind| bind.object)), [Some(a.id), None]);
}

#[test]
fn colours_change_as_the_theme_asks() {
    let theme = Part::default();
    let palette = Palette::new(&theme, None);
    let ink = |words: &str| {
        let node = pack::tree(words.as_bytes()).expect("xml");
        palette.color(&node, None).expect("a colour").rgb
    };
    let lighter = r#"<f><srgbClr val="4472C4"><lumMod val="40000"/><lumOff val="60000"/></srgbClr></f>"#;
    assert_eq!(ink(lighter), 0xb4_c7e7);
    assert_eq!(ink(r#"<f><prstClr val="white"><shade val="0"/></prstClr></f>"#), 0);
}

#[test]
fn what_is_damaged_or_meant_to_do_harm_is_refused() {
    let refused = |bytes: &[u8]| read(bytes, "x").err();
    let good = deck("");
    assert_eq!(refused(b""), Some(Refused::Empty));
    assert_eq!(refused(b"hello there"), Some(Refused::Not(Kind::PowerPoint)));
    assert_eq!(refused(&zip(&[("word/document.xml", "<w/>")])), Some(Refused::Not(Kind::PowerPoint)));
    assert_eq!(refused(&good[..good.len() / 2]), Some(Refused::Damaged));
    let mut changed = good.clone();
    let at = good.windows(20).position(|part| part == b"ppt/presentation.xml").expect("a part");
    changed[at + 40] ^= 0xff;
    assert_eq!(refused(&changed), Some(Refused::Damaged));
    // One element in the other, far deeper than anybody nests.
    let deep = "<p:grpSp>".repeat(5000) + &"</p:grpSp>".repeat(5000);
    assert_eq!(refused(&deck(&deep)), Some(Refused::Huge));
    let mut locked = vec![0xd0, 0xcf, 0x11, 0xe0];
    assert_eq!(refused(&locked), Some(Refused::Older(Kind::PowerPoint)));
    locked.extend("EncryptedPackage".bytes().flat_map(|b| [b, 0]));
    assert_eq!(refused(&locked), Some(Refused::Locked(Kind::PowerPoint)));
}
