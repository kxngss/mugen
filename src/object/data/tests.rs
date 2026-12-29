//! Checks cells, sizes, sorting and what tables and charts paint.

use super::*;

fn table(words: &str) -> DataBody {
    let mut body = DataBody::new(Look::default());
    body.put(cells::tabbed(words).unwrap());
    body
}

fn frame() -> Frame {
    Frame::around([0.0, 0.0, 300.0, 100.0])
}

#[test]
fn rows_are_as_high_as_their_words_and_the_corner_stays() {
    let mut body = table("a\tb\nc\td");
    let mut at = frame();
    at.angle = 0.3;
    let corner = at.to_world([-150.0, -50.0]);
    let short = body.fit(&at);
    body.cell_mut([1, 1]).unwrap().words = "many words that need more than a line ".repeat(3);
    let tall = body.fit(&short);
    assert!(tall.size[1] > short.size[1] + 30.0);
    assert_eq!(tall.size[0], 300.0);
    let now = tall.to_world(tall.size.map(|v| -v / 2.0));
    assert!((now[0] - corner[0]).abs() < 1e-9 && (now[1] - corner[1]).abs() < 1e-9);
    // The second row grew, the first did not.
    assert!(body.heights[1] > body.heights[0] * 1.5);
}

#[test]
fn rows_and_columns_come_and_go_with_their_cells() {
    let mut body = table("a\tb\nc\td");
    body.insert_row(1);
    body.insert_col(0);
    assert_eq!(body.tabbed(), "\ta\tb\n\t\t\n\tc\td");
    body.remove_row(1);
    body.remove_col(0);
    assert_eq!(body.tabbed(), "a\tb\nc\td");
    body.turn();
    assert_eq!(body.tabbed(), "a\tc\nb\td");
    // Fewer columns hide words, and more bring them back.
    let mut look = body.look.clone();
    look.cols = 1.0;
    let narrow = body.relook(&frame(), look.clone());
    assert_eq!(body.tabbed(), "a\nb");
    assert!((narrow.size[0] - 150.0).abs() < 1e-9);
    look.cols = 2.0;
    assert!((body.relook(&narrow, look).size[0] - 300.0).abs() < 1e-9);
    assert_eq!(body.tabbed(), "a\tc\nb\td");
    // Something always stays.
    for _ in 0..4 {
        body.remove_row(0);
        body.remove_col(0);
    }
    assert_eq!(body.size(), [1, 1]);
}

#[test]
fn sorting_knows_numbers_and_keeps_the_names_on_top() {
    let mut body = table("n\tv\na\t10\nb\t9\nc\t\nd\t1,000");
    body.sort(1, false);
    assert_eq!(body.tabbed(), "n\tv\nb\t9\na\t10\nd\t1,000\nc\t");
    body.sort(1, true);
    assert_eq!(body.tabbed(), "n\tv\nd\t1,000\na\t10\nb\t9\nc\t");
}

#[test]
fn a_border_takes_from_one_column_what_it_gives_the_other() {
    let mut body = table("a\tb\tc\nd\te\tf");
    let at = body.fit(&frame());
    let left = at.center[0] - 150.0;
    assert_eq!(
        body.border_at(&at, [left + 101.0, at.center[1]], 4.0),
        Some((0, 0))
    );
    assert_eq!(
        body.cell_at(&at, [left + 150.0, at.center[1] + 5.0]),
        Some([1, 1])
    );
    let next = body.move_border(&at, (0, 0), 40.0);
    assert_eq!(next.size[0], 300.0);
    let xs = body.edges(300.0);
    assert!((xs[1] - 140.0).abs() < 1e-6 && (xs[2] - 200.0).abs() < 1e-6);
    body.move_border(&at, (0, 0), 500.0);
    assert!(body.edges(300.0)[2] - body.edges(300.0)[1] >= LEAST - 1e-6);
}

#[test]
fn a_column_of_numbers_stands_at_the_right() {
    let body = table("n\tv\na\t10\nb\t9");
    let align = |at: [usize; 2]| body.cell_look(at, body.counts(at[1])).align;
    assert_eq!(align([1, 1]), AlignX::Right);
    assert_eq!(align([0, 1]), AlignX::Right);
    assert_eq!(align([1, 0]), AlignX::Left);
}
