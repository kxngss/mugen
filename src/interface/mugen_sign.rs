//! Mugen's sign: an infinity painted with one stroke of a brush. It is kept as the brush went, so
//! that it can be painted as far as one likes, and is drawn in one colour without anything behind it.
//! Lengths are those of the icon it was drawn for.

use rune::{Area, FillRule, Path};
use std::sync::LazyLock;

type Point = [f32; 2];
/// Both sides of a stroke, from its beginning to its end.
type Sides = Vec<[Point; 2]>;

/// The square the sign stands in the middle of, as wide as the sign with a little room.
pub const SIDE: f32 = 940.0;
/// The middle of the sign as it is written down here.
const MIDDLE: Point = [500.0, 300.0];
/// The point the metal of the opening turns about.
const HUB: Point = [540.0, 316.0];

/// When the brush is where, as shares of the painting: the stroke itself, the last dry bristles that
/// run out of it, and the gaps they leave in it.
const PAINTED: [f32; 2] = [0.0, 0.9];
const RUNS_OUT: [f32; 2] = [0.8, 1.0];
const DRY: [[f32; 2]; 2] = [[0.469, 0.890], [0.582, 0.892]];
/// How far the gaps stay from where the paint begins and ends, so none is cut into bare ground.
const INSIDE: f32 = 0.01;

/// Four numbers for each step of the brush: a point on one side, and one on the other.
#[rustfmt::skip]
const BODY: &str = "305 458 322 500 290 462 303 509 274 464 283 514 259 465 261 517 244 465 239 516 228 \
     463 217 511 212 461 195 501 194 457 177 486 179 445 156 472 167 428 134 458 158 409 \
     114 438 150 388 96 414 144 365 81 387 141 342 69 357 140 317 62 324 141 293 59 290 145 \
     270 60 256 152 247 66 223 160 227 76 192 169 209 90 163 180 194 108 137 191 181 129 \
     115 202 170 152 98 214 161 177 85 226 153 202 78 239 147 227 75 253 142 251 76 267 139 \
     274 80 283 139 294 87 298 140 314 96 314 143 331 106 330 148 348 117 346 155 363 129 \
     359 166 379 140 371 178 395 150 383 191 410 162 395 204 425 174 406 217 438 187 417 \
     231 451 201 428 244 464 214 438 259 476 228 449 273 488 243 459 287 499 257 470 302 \
     510 272 481 316 521 286 492 331 532 301 503 345 542 315 514 360 553 330 526 374 563 \
     344 538 388 574 358 551 402 585 372 564 415 596 385 578 428 607 398 592 440 619 411 \
     608 451 631 424 624 462 643 436 640 472 657 446 655 484 672 453 671 495 688 457 689 \
     505 704 460 709 514 720 461 730 520 735 460 752 524 749 457 776 525 763 452 802 521 \
     776 446 827 513 788 438 852 500 799 429 875 482 811 417 895 459 822 404 912 433 832 \
     388 926 404 842 370 935 372 850 349 940 338 855 327 941 304 859 303 937 271 860 279 \
     929 238 859 255 917 208 855 231 902 181 849 209 883 158 841 188 862 140 831 169 841 \
     126 819 152 821 112 803 142 801 97 785 139 780 86 769 138 758 79 753 140 735 76 739 \
     143 712 76 725 147 690 80 712 152 669 86 699 157 650 95 686 164 631 105 673 172 614 \
     117 660 180 598 130 647 189 584 143 634 199 570 158 621 210 557 172 609 221 545 187 \
     596 233 534 203 584 245 523 218 572 258 512 233 560 270 502 249 548 284 493 265 536 \
     297 483 280 524 310 474 296 512 324 465 311 499 337 455 327 487 351 446 342 474 364 \
     436 357 461 377 426 372 448 390 416 387 434 403 406 401 420 415";
#[rustfmt::skip]
const BRISTLES: [&str; 3] = [
    "511 221 519 228 499 240 507 245 489 258 496 263 478 276 485 281 468 294 474 299 458 \
     312 463 316 447 330 452 334 437 348 441 351 426 365 430 368 415 382 418 385 404 399 \
     406 402 391 415 393 418 378 431 380 433 364 445 364 447 347 457 347 458",
    "595 238 601 243 580 253 586 258 565 269 570 274 549 286 554 290 534 303 539 306 518 \
     320 523 323 503 337 507 340 487 354 490 356 470 370 473 373 453 387 456 389 436 403 \
     438 405 417 418 419 419 399 432 400 433 379 445 380 446 360 458 361 459",
    "485 307 490 311 471 327 475 331 457 347 460 350 442 367 445 370 426 387 429 389 410 \
     405 413 408 393 423 395 425 375 440 376 442 355 455 356 457 334 468 335 469 312 479 \
     312 480",
];
#[rustfmt::skip]
const GAPS: [&str; 2] = [
    "665 477 665 477 687 488 687 488 710 497 710 496 734 502 735 501 761 503 761 502 788 \
     500 787 498 816 490 814 488 842 474 840 472 866 451 864 449 887 422 884 420 902 388 \
     899 387 913 351 909 350 917 311 913 311 914 271 910 272 906 233 902 234 892 198 888 \
     200 873 168 869 171 850 144 847 148 826 126 823 130 801 110 799 115 776 100 775 105 \
     749 95 749 100 723 96 724 100 698 100 699 105 674 109 676 113 651 120 654 124 630 133 \
     633 137 611 148 614 152 593 165 596 168 576 182 579 185 561 200 563 202 546 219 548 \
     221 531 238 534 239 518 257 520 258 504 276 506 277 491 295 493 296 478 315 479 316 \
     465 334 466 334 452 353 452 353 438 371 438 372 424 390 424 390",
    "874 354 874 354 881 321 880 321 883 286 882 286 879 251 878 252 871 219 870 219 859 \
     189 857 190 843 163 841 165 824 142 822 144 801 129 800 132 777 123 776 126 754 121 \
     754 124 732 123 733 127 711 128 712 131 691 135 692 139 671 145 673 148 652 156 655 \
     159 634 169 637 172 617 183 620 186 600 199 603 202 584 215 587 218 569 232 571 234 \
     553 250 556 252 538 268 541 269 524 286 526 287 509 304 511 305 494 322 496 324 480 \
     341 481 342 464 359 465 360 449 377 450 377 433 394 433 394 416 411 416 411",
];

struct Strip {
    sides: Sides,
    /// When it is painted.
    span: [f32; 2],
    gap: bool,
}

static STRIPS: LazyLock<Vec<Strip>> = LazyLock::new(|| {
    let strip = |words: &str, span, gap| {
        let all: Vec<f32> = words
            .split_whitespace()
            .filter_map(|v| v.parse().ok())
            .collect();
        let sides = all
            .chunks_exact(4)
            .map(|v| [[v[0], v[1]], [v[2], v[3]]])
            .collect();
        Strip { sides, span, gap }
    };
    let mut all = vec![strip(BODY, PAINTED, false)];
    all.extend(BRISTLES.map(|words| strip(words, RUNS_OUT, false)));
    all.extend(
        GAPS.iter()
            .zip(DRY)
            .map(|(words, span)| strip(words, span, true)),
    );
    all
});

static WHOLE: LazyLock<Area> = LazyLock::new(|| Area::new(&painted(0.0, 1.0), FillRule::NonZero));

/// Both sides `share` of the way along.
fn at(sides: &Sides, share: f32) -> [Point; 2] {
    let place = share.clamp(0.0, 1.0) * (sides.len() - 1) as f32;
    let i = (place as usize).min(sides.len() - 2);
    let (a, b, k) = (sides[i], sides[i + 1], place - i as f32);
    [0, 1].map(|side| [0, 1].map(|v| a[side][v] + (b[side][v] - a[side][v]) * k))
}

/// The sign between two moments of its painting, from 0 to 1, in a square of `SIDE`. To be filled
/// under `FillRule::NonZero`: the gaps run the other way round.
pub fn painted(from: f32, to: f32) -> Path {
    let mut path = Path::new();
    for strip in STRIPS.iter() {
        let [first, last] = strip.span;
        let room = if strip.gap { INSIDE } else { 0.0 };
        let share = |v: f32| ((v - first) / (last - first)).clamp(0.0, 1.0);
        let (from, to) = (share(from + room), share(to - room));
        if to <= from {
            continue;
        }
        let steps = (strip.sides.len() - 1) as f32;
        let between = (0..strip.sides.len())
            .filter(|i| {
                (from * steps..to * steps).contains(&(*i as f32)) && *i as f32 > from * steps
            })
            .map(|i| strip.sides[i]);
        let mut sides: Sides = vec![at(&strip.sides, from)];
        sides.extend(between);
        sides.push(at(&strip.sides, to));
        let one = sides.iter().map(|s| s[0]);
        let mut round: Vec<Point> = one.chain(sides.iter().rev().map(|s| s[1])).collect();
        if strip.gap {
            round.reverse();
        }
        for point in &mut round {
            *point = [0, 1].map(|v| point[v] - MIDDLE[v] + SIDE / 2.0);
        }
        path = path.polygon(round);
    }
    path
}

/// All of it.
pub fn whole() -> &'static Area {
    &WHOLE
}

/// The middle of the stroke `share` of the way along it, from the point it turns about.
pub fn along(share: f32) -> Point {
    let [a, b] = at(&STRIPS[0].sides, share);
    [0, 1].map(|v| (a[v] + b[v]) / 2.0 - HUB[v])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn covers(from: f32, to: f32, icon: Point) -> bool {
        let at = [0, 1].map(|v| icon[v] - MIDDLE[v] + SIDE / 2.0);
        Area::new(&painted(from, to), FillRule::NonZero).contains(at)
    }

    #[test]
    fn it_fills_its_square_and_leaves_its_loops_and_dry_gaps_open() {
        let [left, top, right, bottom] = whole().bounds().unwrap();
        assert!(left > 0.0 && right < SIDE && right - left > 0.9 * SIDE);
        assert!((top + bottom - SIDE).abs() < 1.0, "it stands in the middle");
        // On the first turn, where the two passes cross, and in either loop.
        assert!(covers(0.0, 1.0, [100.0, 290.0]) && covers(0.0, 1.0, [495.0, 285.0]));
        assert!(!covers(0.0, 1.0, [270.0, 300.0]) && !covers(0.0, 1.0, [730.0, 300.0]));
        for gap in STRIPS.iter().filter(|strip| strip.gap) {
            let [a, b] = at(&gap.sides, 0.3);
            let middle = [0, 1].map(|v| (a[v] + b[v]) / 2.0);
            assert!(!covers(0.0, 1.0, middle), "{middle:?} is a gap");
        }
    }

    #[test]
    fn it_is_painted_from_its_beginning_and_goes_the_same_way() {
        let (start, late) = ([100.0, 290.0], [900.0, 300.0]);
        assert!(painted(0.0, 0.0).is_empty() && painted(1.0, 1.0).is_empty());
        assert!(covers(0.0, 0.3, start) && !covers(0.0, 0.3, late));
        assert!(!covers(0.4, 1.0, start) && covers(0.4, 1.0, late));
    }
}
