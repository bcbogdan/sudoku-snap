//! Photos are stored exactly as they were added, so only their format is checked.

const MEDIA_TYPES: [&str; 11] = [
    "image/jpeg",
    "image/jpg",
    "image/png",
    "image/webp",
    "image/heic",
    "image/heif",
    "image/avif",
    "image/gif",
    "image/bmp",
    "image/tiff",
    "image/jxl",
];

/// SVG is left out on purpose: it is a document that can carry scripts, not a photo.
pub fn recognise(bytes: &[u8]) -> Option<&'static str> {
    let brand = bytes
        .get(8..12)
        .filter(|_| bytes.get(4..8) == Some(b"ftyp"));
    match bytes {
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, ..] => Some("image/png"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("image/webp"),
        [b'G', b'I', b'F', b'8', b'7' | b'9', b'a', ..] => Some("image/gif"),
        [b'B', b'M', ..] if bytes.len() > 26 => Some("image/bmp"),
        [b'I', b'I', 42, 0, ..] | [b'M', b'M', 0, 42, ..] => Some("image/tiff"),
        [0xFF, 0x0A, ..] | [0, 0, 0, 12, b'J', b'X', b'L', b' ', ..] => Some("image/jxl"),
        _ => match brand? {
            b"avif" | b"avis" => Some("image/avif"),
            b"heic" | b"heix" | b"heim" | b"heis" | b"hevc" | b"hevx" => Some("image/heic"),
            b"mif1" | b"msf1" => Some("image/heif"),
            _ => None,
        },
    }
}

/// Browsers name the type after the file's extension, which can be wrong, and then display
/// the photo by its contents. So the saved name is kept when it names any photo format.
pub fn media_type(saved: &str, bytes: &[u8]) -> Option<&'static str> {
    let recognised = recognise(bytes)?;
    Some(known(saved).unwrap_or(recognised))
}
pub fn known(media_type: &str) -> Option<&'static str> {
    MEDIA_TYPES.into_iter().find(|known| *known == media_type)
}
