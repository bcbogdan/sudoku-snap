use std::{fs, path::Path, thread, time::Duration};

use super::*;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures");

fn encoded(width: u32, height: u32, rgba: &[u8]) -> Source {
    let png = rune::task::block_on(rune::to_png(width, height, rgba.to_vec())).unwrap();
    Source::Encoded(png.into())
}

fn keep_going(_: Stage) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

fn message(source: Source) -> String {
    read(source, keep_going).unwrap_err().to_string()
}

fn fixture(name: &str) -> Source {
    Source::File(Path::new(FIXTURES).join(name))
}

#[test]
fn reads_a_photo() {
    let photo = read(fixture("original.jpeg"), keep_going).unwrap();
    assert!(photo.clues.clue_count() >= 17);
    assert_eq!(photo.original.media_type, "image/jpeg");
    assert_eq!(
        photo.original.bytes,
        fs::read(Path::new(FIXTURES).join("original.jpeg")).unwrap()
    );
    assert!(photo.upright.width.max(photo.upright.height) <= 1_800);
}

#[test]
fn turns_an_image_clockwise() {
    let image = Image {
        width: 2,
        height: 1,
        rgba: [[1; 4], [2; 4]].concat().into(),
    };
    let quarter = image.clone().turned(1);
    assert_eq!((quarter.width, quarter.height), (1, 2));
    assert_eq!(quarter.rgba[..], [[1; 4], [2; 4]].concat());
    assert_eq!(image.clone().turned(2).rgba[..], [[2; 4], [1; 4]].concat());
    assert_eq!(image.clone().turned(3).rgba[..], [[2; 4], [1; 4]].concat());
    assert_eq!(image.clone().turned(4), image);
}

/// The scanner must see the photo as the player does, whichever way the camera was held.
#[test]
fn applies_exif_orientation() {
    let jpeg = fs::read(Path::new(FIXTURES).join("original.jpeg")).unwrap();
    let plain = decode(jpeg.clone().into(), 0).unwrap();
    for (orientation, quarter_turns) in [(3, 2), (6, 1), (8, 3)] {
        let turned = decode(with_orientation(&jpeg, orientation).into(), 0).unwrap();
        assert_eq!(turned, plain.clone().turned(quarter_turns), "{orientation}");
    }
}

/// Replaces any metadata with an Exif block that holds only an orientation.
fn with_orientation(jpeg: &[u8], orientation: u8) -> Vec<u8> {
    let tiff = [
        b"MM\0*\0\0\0\x08\0\x01".as_slice(),
        &[0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, orientation, 0, 0],
        &[0; 4],
    ]
    .concat();
    let payload = [b"Exif\0\0".as_slice(), &tiff].concat();
    let length = u16::try_from(payload.len() + 2).unwrap().to_be_bytes();
    let mut rest = &jpeg[2..];
    while let [0xff, 0xe1, high, low, ..] = *rest {
        rest = &rest[2 + usize::from(u16::from_be_bytes([high, low]))..];
    }
    [&[0xff, 0xd8, 0xff, 0xe1], &length[..], &payload, rest].concat()
}

#[test]
fn explains_every_failure() {
    let missing = message(Source::File("/nowhere/photo.png".into()));
    assert!(missing.starts_with("Could not open this file"));
    assert_eq!(
        message(Source::Encoded(b"not an image".as_slice().into())),
        "Please choose an image file."
    );
    assert_eq!(
        message(Source::Encoded(b"\x89PNG broken".as_slice().into())),
        "This app cannot open this photo. Choose a JPEG or PNG. HEIC photos need converting first."
    );
    assert_eq!(
        message(Source::Encoded(vec![0xff; 20 * 1024 * 1024 + 1].into())),
        "Please use an image smaller than 20 MB."
    );
    assert_eq!(
        message(encoded(20, 20, &[255; 1_600])),
        "This image is too small to read. Choose a larger one."
    );
    assert_eq!(
        message(encoded(300, 300, &[255; 360_000])),
        "Could not find a Sudoku grid. Try a clear photo of the whole board."
    );
    for error in [
        ScanError::AmbiguousRotation,
        ScanError::NoDigits,
        ScanError::MismatchedPixels,
    ] {
        assert!(PhotoError::from(error).to_string().ends_with('.'));
    }
}

/// The desktop app only rewords what mentions a browser.
#[test]
fn uses_the_web_wording() {
    let lib = concat!(env!("CARGO_MANIFEST_DIR"), "/../../lib");
    let web = ["scan-failure.ts", "photo-scan-messages.ts"]
        .map(|file| fs::read_to_string(Path::new(lib).join(file)).unwrap())
        .concat()
        .replace("This browser cannot", "This app cannot");
    let errors = [
        PhotoError::Undecodable,
        PhotoError::Failed,
        ScanError::MismatchedPixels.into(),
        ScanError::ImageTooSmall.into(),
        ScanError::NoGrid.into(),
        ScanError::AmbiguousRotation.into(),
        ScanError::NoDigits.into(),
        ScanError::Cancelled.into(),
    ];
    for error in errors {
        assert!(web.contains(&error.to_string()), "{error}");
    }
}

#[test]
fn stops_when_told_to() {
    let mut asked = 0;
    let stopped = read(fixture("original.jpeg"), |_| {
        asked += 1;
        ControlFlow::Break(())
    });
    assert!(matches!(
        stopped,
        Err(PhotoError::Scan(ScanError::Cancelled))
    ));
    assert_eq!(asked, 1);
}

#[test]
fn scans_off_this_thread() {
    let mut scan = PhotoScan::start(fixture("original.jpeg"), None).unwrap();
    for _ in 0..3_000 {
        if let Some(result) = scan.take() {
            assert!(result.is_ok());
            assert_eq!(scan.progress(), Progress::ReadingClues);
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("the scan never finished");
}

#[test]
fn a_photo_from_a_backup_is_turned_upright_again() {
    let taken = read(fixture("original.jpeg"), keep_going).unwrap().upright;
    let turned = taken.clone().turned(1);
    let Source::Encoded(bytes) = encoded(turned.width, turned.height, &turned.rgba) else {
        unreachable!()
    };
    let saved = |quarter_turns| Photo {
        media_type: "image/png".into(),
        bytes: bytes.to_vec(),
        quarter_turns,
    };
    let opened = open_saved(saved(None)).unwrap();
    assert_eq!(opened.found_turns, Some(3));
    assert_eq!(opened.upright, taken);
    let known = open_saved(saved(Some(3))).unwrap();
    assert_eq!(known.found_turns, None);
    assert_eq!(known.upright, taken);
}

#[test]
fn a_saved_photo_that_cannot_be_read_is_shown_as_it_was_taken() {
    let Source::Encoded(bytes) = encoded(400, 300, &[200; 400 * 300 * 4]) else {
        unreachable!()
    };
    let photo = Photo {
        media_type: "image/png".into(),
        bytes: bytes.to_vec(),
        quarter_turns: None,
    };
    let opened = open_saved(photo).unwrap();
    assert_eq!(opened.found_turns, None);
    assert_eq!((opened.upright.width, opened.upright.height), (400, 300));
}
