//! Checks written PDF files, their progress and stopping them.

use super::*;
use crate::formats::scene::{Matrix, Painter, moved};
use rune::Color;

/// Everything the board can do on one page, as steps in points.
pub fn everything() -> Page {
    let mut painter = Painter::new();
    let mut items = Vec::new();
    let gallery = crate::formats::scene::gallery();
    let count = gallery.len();
    for (i, (_, objects)) in gallery.into_iter().enumerate() {
        let by = Matrix::moved([(i % 4) as f64 * 200.0, (i / 4) as f64 * 150.0]);
        let steps = objects
            .iter()
            .filter_map(|o| painter.object(o, Color::BLACK));
        items.extend(steps.map(|item| moved(item, &by)));
    }
    Page {
        name: "Everything".into(),
        size: [800.0, count.div_ceil(4) as f64 * 150.0],
        trim: None,
        items,
        board: None,
    }
}

#[test]
fn a_page_is_a_file() {
    let page = everything();
    for (i, outlines) in [false, true].into_iter().enumerate() {
        let settings = Settings {
            outlines,
            title: "All of it".into(),
            ..Settings::default()
        };
        let watch = Watch::default();
        let (bytes, _) = write(std::slice::from_ref(&page), &settings, &watch).unwrap();
        assert!(bytes.starts_with(b"%PDF-1.7") && bytes.ends_with(b"%%EOF\n"));
        assert_eq!(watch.share(), 1.0);
        if let Ok(to) = std::env::var("INFINITY_OUT") {
            std::fs::write(format!("{to}-{i}.pdf"), &bytes).unwrap();
        }
    }
    let watch = Watch::default();
    watch.stop.store(true, Ordering::Relaxed);
    assert!(write(&[page], &Settings::default(), &watch).is_none());
}
