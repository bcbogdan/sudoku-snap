use std::ops::ControlFlow;
use std::path::Path;

use image::{GrayImage, Luma, RgbaImage, imageops};
use sudoku_scan::{Pixels, Reading, ScanError, Stage, scan};

const SIDE: u32 = 700;

fn fixture(name: &str) -> RgbaImage {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    image::open(folder.join(name)).unwrap().into_rgba8()
}

fn scan_rgba(image: &RgbaImage) -> Result<Reading, ScanError> {
    let (width, height) = image.dimensions();
    scan(Pixels::Rgba(image), width as usize, height as usize, |_| {
        ControlFlow::Continue(())
    })
}

fn scan_gray(image: &GrayImage) -> Result<Reading, ScanError> {
    let (width, height) = image.dimensions();
    scan(Pixels::Gray(image), width as usize, height as usize, |_| {
        ControlFlow::Continue(())
    })
}

fn assert_reads(name: &str, rows: [&str; 9]) {
    let reading = scan_rgba(&fixture(name)).unwrap();
    let digits: Vec<String> = reading
        .digits()
        .chunks(9)
        .map(|row| row.iter().map(u8::to_string).collect())
        .collect();
    assert_eq!(digits, rows, "{name}");
}

const ORIGINAL: [&str; 9] = [
    "000005927",
    "007026400",
    "200970800",
    "004500080",
    "300600010",
    "006702040",
    "000010008",
    "018009004",
    "030000192",
];

#[test]
fn reads_a_printed_page() {
    assert_reads("original.jpeg", ORIGINAL);
}

#[test]
fn reads_a_dark_screen_with_highlights() {
    assert_reads(
        "dark-highlighted.jpeg",
        [
            "028705000",
            "900004010",
            "000060000",
            "704200900",
            "300900604",
            "000000000",
            "000000070",
            "002006800",
            "000300009",
        ],
    );
}

#[test]
fn reads_a_photographed_newspaper() {
    assert_reads(
        "ocr-evaluation/opencv-paper.png",
        [
            "000604700",
            "706000009",
            "000005080",
            "070020093",
            "800000005",
            "430010070",
            "050200000",
            "300000208",
            "002301000",
        ],
    );
}

#[test]
fn reads_a_drawn_grid() {
    assert_reads(
        "ocr-evaluation/wikimedia-l2g.png",
        [
            "530070000",
            "600195000",
            "098000060",
            "800060003",
            "400803001",
            "700020006",
            "060000280",
            "000419005",
            "000080079",
        ],
    );
}

#[test]
fn turns_a_sideways_photo_upright() {
    let sideways = imageops::rotate270(&fixture("original.jpeg"));
    let reading = scan_rgba(&sideways).unwrap();
    assert_eq!(reading.quarter_turns, 1);
    let digits: String = reading.digits().iter().map(u8::to_string).collect();
    assert_eq!(digits, ORIGINAL.concat());
}

#[test]
fn stops_wherever_the_caller_asks() {
    let image = imageops::thumbnail(&fixture("original.jpeg"), 550, 715);
    let run = |limit: usize| {
        let mut stages = Vec::new();
        let result = scan(Pixels::Rgba(&image), 550, 715, |stage| {
            stages.push(stage);
            if stages.len() > limit {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        });
        (result, stages)
    };
    let (complete, stages) = run(usize::MAX);
    assert!(complete.is_ok());
    assert_eq!(stages.first(), Some(&Stage::FindingGrid));
    assert_eq!(stages.last(), Some(&Stage::ReadingDigits));
    for limit in 0..stages.len() {
        let (result, seen) = run(limit);
        assert_eq!(result, Err(ScanError::Cancelled));
        assert_eq!(seen.len(), limit + 1);
    }
}

/// A square ruled into `count` rows and columns on light paper.
fn ruled(count: u32) -> GrayImage {
    let size = 600 / count * count;
    GrayImage::from_fn(SIDE, SIDE, |x, y| {
        let (x, y) = (x.wrapping_sub(50), y.wrapping_sub(50));
        let inside = x <= size + 2 && y <= size + 2;
        let spacing = 600 / count;
        Luma([if inside && (x % spacing < 3 || y % spacing < 3) {
            20
        } else {
            235
        }])
    })
}

#[test]
fn refuses_images_without_a_sudoku() {
    let blank = GrayImage::from_pixel(SIDE, SIDE, Luma([240]));
    assert_eq!(scan_gray(&blank), Err(ScanError::NoGrid));

    let paper_on_a_table = GrayImage::from_fn(SIDE, SIDE, |x, y| {
        let inside = (80..620).contains(&x) && (60..640).contains(&y);
        Luma([if inside { 240 } else { 60 }])
    });
    assert_eq!(scan_gray(&paper_on_a_table), Err(ScanError::NoGrid));
}

#[test]
fn refuses_grids_of_another_size() {
    for count in [1, 3, 6, 8, 10, 12, 16, 18] {
        assert_eq!(
            scan_gray(&ruled(count)),
            Err(ScanError::NoGrid),
            "{count} rows"
        );
    }
}

#[test]
fn tall_digits_in_every_cell_do_not_hide_the_grid() {
    let mut image = ruled(9);
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        if !(50..644).contains(&x) || !(50..644).contains(&y) {
            continue;
        }
        let (x, y) = ((x - 50) % 66, (y - 50) % 66);
        if (28..38).contains(&x) && (9..59).contains(&y) {
            *pixel = Luma([20]);
        }
    }
    assert_ne!(scan_gray(&image), Err(ScanError::NoGrid));
}

/// Joins a dark title bar and an empty box to the outer lines of a grid.
fn with_joined_boxes(count: u32) -> GrayImage {
    let mut image = ruled(count);
    let end = 50 + 600 / count * count;
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        let title = (50..=end + 35).contains(&x) && (15..50).contains(&y);
        let side = (end..end + 35).contains(&x) && (50..=end).contains(&y);
        let side_edge = side && (x >= end + 32 || y >= end - 3);
        if title || side_edge {
            *pixel = Luma([20]);
        }
    }
    image
}

#[test]
fn finds_a_grid_joined_to_other_boxes() {
    assert_eq!(scan_gray(&with_joined_boxes(9)), Err(ScanError::NoDigits));
    assert_eq!(scan_gray(&with_joined_boxes(8)), Err(ScanError::NoGrid));
}

#[test]
fn refuses_an_empty_grid() {
    assert_eq!(scan_gray(&ruled(9)), Err(ScanError::NoDigits));
}

#[test]
fn refuses_images_it_cannot_use() {
    let run = |pixels, width, height| scan(pixels, width, height, |_| ControlFlow::Continue(()));
    assert_eq!(
        run(Pixels::Gray(&[0; 50 * 50]), 50, 50),
        Err(ScanError::ImageTooSmall)
    );
    assert_eq!(run(Pixels::Gray(&[]), 0, 0), Err(ScanError::ImageTooSmall));
    assert_eq!(
        run(Pixels::Rgba(&[0; 400]), 400, 1),
        Err(ScanError::MismatchedPixels)
    );
}
