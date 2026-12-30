//! Checks that all the board draws makes a sound SVG file and that words stay words.

use super::*;
use crate::formats::scene::{Painter, Soft, gallery};
use rune::Color;

fn page(items: Vec<Item>) -> Page {
    Page {
        name: "A <page> & more".into(),
        size: [300.0, 150.0],
        trim: None,
        items,
        board: None,
    }
}

fn written(items: Vec<Item>, outlines: bool) -> String {
    let settings = Settings {
        outlines,
        dpi: 72.0,
        ..Settings::default()
    };
    let (bytes, _) = write(&page(items), &settings, &Watch::default()).unwrap();
    String::from_utf8(bytes).unwrap()
}

/// Every tag is closed in turn, and nothing refers to what is not there.
fn sound(svg: &str) {
    let mut open = Vec::new();
    for part in svg.split('<').skip(1) {
        let (tag, _) = part.split_once('>').expect("a tag ends");
        if let Some(name) = tag.strip_prefix('/') {
            assert_eq!(open.pop(), Some(name), "{tag}");
        } else if !tag.ends_with('/') {
            open.push(tag.split(' ').next().unwrap());
        }
    }
    assert!(open.is_empty(), "{open:?}");
    for part in svg.split("#i").skip(1) {
        let id: String = part.chars().take_while(char::is_ascii_digit).collect();
        assert!(svg.contains(&format!("id=\"i{id}\"")), "{id}");
    }
    // Not in the fonts and pictures, whose letters can spell anything.
    let plain: String = (svg.split("base64,").enumerate())
        .map(|(i, part)| if i == 0 { part } else { part.split_once(['\"', ')']).unwrap().1 })
        .collect();
    assert!(!plain.contains("NaN") && !plain.contains("inf"));
}

#[test]
fn all_that_the_board_draws_is_a_sound_file() {
    let mut painter = Painter::new();
    for (name, objects) in gallery() {
        let items: Vec<Item> = (objects.iter())
            .filter_map(|o| painter.object(o, Color::BLACK))
            .collect();
        for outlines in [false, true] {
            let svg = written(items.clone(), outlines);
            sound(&svg);
            assert!(!outlines || !svg.contains("<text"), "{name}");
        }
    }
}

#[test]
fn words_stay_words_and_shapes_stay_shapes() {
    let mut painter = Painter::new();
    let look = crate::object::text::Look::default();
    let parts = Default::default();
    let words = painter.words(&look, "a < b", &parts, [200.0, 40.0], &Matrix::SAME, Color::BLACK);
    let svg = written(words.clone(), false);
    assert!(svg.contains("a &lt; b</tspan>") && svg.contains("@font-face"), "{svg}");
    let svg = written(words, true);
    assert!(!svg.contains("<text") && svg.contains("<path"));
    // Only the shadow is a picture.
    let square = Item::fill(Path::rect([10.0, 10.0, 50.0, 50.0]), Color::BLACK);
    let shade = Item::Soft(Soft::Shadow {
        of: vec![square.clone()],
        by: [2.0, 2.0],
        blur: 4.0,
        tone: Color::BLACK.into(),
    });
    let svg = written(vec![shade, square], false);
    sound(&svg);
    assert_eq!((svg.matches("<image").count(), svg.matches("<path").count()), (1, 1));
}
