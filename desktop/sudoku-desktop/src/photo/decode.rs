use std::{fs::File, io::Read, path::PathBuf, sync::Arc};

use rune::ImageLimits;

use super::PhotoError;

/// The scanner reduces anything larger to this, so decoding more only costs memory.
const LONGEST_SIDE: u32 = 1_800;
pub const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;
/// Enough for a 200 megapixel phone photo. Rune refuses more than 32 megapixels by default.
const MAX_SOURCE_PIXELS: u64 = 220_000_000;
const MAX_SOURCE_SIDE: u32 = 20_000;

#[derive(Debug)]
pub enum Source {
    File(PathBuf),
    Encoded(Arc<[u8]>),
}

impl Source {
    pub(super) fn load(self) -> Result<Arc<[u8]>, PhotoError> {
        let bytes: Arc<[u8]> = match self {
            Self::Encoded(bytes) => bytes,
            Self::File(path) => {
                let mut bytes = Vec::new();
                File::open(path)
                    .and_then(|file| file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes))?;
                bytes.into()
            }
        };
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err(PhotoError::TooLarge);
        }
        Ok(bytes)
    }
}

/// RGBA, eight bits a channel, rows from the top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<[u8]>,
}

impl Image {
    /// Turned clockwise.
    pub fn turned(self, quarter_turns: u8) -> Self {
        let (width, height) = (self.width as usize, self.height as usize);
        let pixels = self.rgba.as_chunks::<4>().0;
        let at = |x: usize, y: usize| pixels[y * width + x];
        let turned =
            |new_width: usize, new_height: usize, from: &dyn Fn(usize, usize) -> [u8; 4]| {
                let mut rgba = Vec::with_capacity(self.rgba.len());
                for y in 0..new_height {
                    for x in 0..new_width {
                        rgba.extend(from(x, y));
                    }
                }
                Self {
                    width: new_width as u32,
                    height: new_height as u32,
                    rgba: rgba.into(),
                }
            };
        match quarter_turns % 4 {
            1 => turned(height, width, &|x, y| at(y, height - 1 - x)),
            2 => turned(width, height, &|x, y| at(width - 1 - x, height - 1 - y)),
            3 => turned(height, width, &|x, y| at(width - 1 - y, x)),
            _ => self,
        }
    }
}

/// Opens an encoded photo at the scanner's working size, upright by its Exif orientation and
/// then turned clockwise by `quarter_turns`.
pub fn decode(bytes: Arc<[u8]>, quarter_turns: u8) -> Result<Image, PhotoError> {
    let limits = ImageLimits::new()
        .with_max_source_side(MAX_SOURCE_SIDE)
        .with_max_source_pixels(MAX_SOURCE_PIXELS)
        .with_max_source_alloc(4 * MAX_SOURCE_PIXELS)
        .with_first_frame_only(true)
        .with_mips(false);
    let decoded = rune::decode_rgba_scaled(bytes, LONGEST_SIDE, limits);
    let (width, height, rgba) =
        rune::task::block_on(decoded).map_err(|_| PhotoError::Undecodable)?;
    let image = Image {
        width,
        height,
        rgba: rgba.into(),
    };
    Ok(image.turned(quarter_turns))
}

/// Told from the first bytes, because names lie and pasted images have none.
pub(super) fn media_type(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [b'B', b'M', ..] => Some("image/bmp"),
        [b'I', b'I', b'*', 0, ..] | [b'M', b'M', 0, b'*', ..] => Some("image/tiff"),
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
        [_, _, _, _, b'f', b't', b'y', b'p', brand @ ..] if brand.starts_with(b"avif") => {
            Some("image/avif")
        }
        [_, _, _, _, b'f', b't', b'y', b'p', brand @ ..]
            if [b"heic", b"heix", b"mif1", b"msf1"]
                .iter()
                .any(|heif| brand.starts_with(*heif)) =>
        {
            Some("image/heic")
        }
        _ => None,
    }
}
