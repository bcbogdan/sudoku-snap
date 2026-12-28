//! Loads a puzzle photo. [`DecodedImage`] is what a scanner will be given.

use std::{fs::File, io::Read, path::PathBuf, sync::Arc};

use rune::{ImageLimits, Pixels, Waker, task::Reply};

/// The scanner needs readable digits, not every pixel of a phone photo.
const MAX_SIDE: u32 = 2_048;
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;

/// An upright image: RGBA, eight bits a channel, rows from the top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<[u8]>,
}

#[derive(Debug)]
pub enum Source {
    File(PathBuf),
    Encoded(Arc<[u8]>),
}

#[derive(Default)]
pub enum Photo {
    #[default]
    None,
    Loading(Reply<Result<DecodedImage, String>>),
    Ready {
        image: DecodedImage,
        preview: Pixels,
    },
    Failed(String),
}

impl Photo {
    /// Decodes off the UI thread. A newer load replaces one still running.
    pub fn load(&mut self, source: Source, wake: Option<Waker>) {
        *self = match rune::task::spawn_reply("decode-photo", wake, move || decode(source)) {
            Ok(reply) => Self::Loading(reply),
            Err(error) => Self::Failed(error.to_string()),
        };
    }

    /// Takes a finished load. Returns whether anything changed.
    pub fn poll(&mut self) -> bool {
        let Self::Loading(reply) = self else {
            return false;
        };
        let Some(result) = reply.take() else {
            return false;
        };
        *self = match result {
            Ok(Ok(image)) => Self::Ready {
                preview: Pixels::from_shared(image.width, image.height, Arc::clone(&image.rgba)),
                image,
            },
            Ok(Err(message)) => Self::Failed(message),
            Err(_) => Self::Failed("The image could not be read.".into()),
        };
        true
    }

    pub fn fail(&mut self, message: impl Into<String>) {
        *self = Self::Failed(message.into());
    }

    pub fn image(&self) -> Option<&DecodedImage> {
        match self {
            Self::Ready { image, .. } => Some(image),
            _ => None,
        }
    }
}

fn decode(source: Source) -> Result<DecodedImage, String> {
    let bytes = match source {
        Source::Encoded(bytes) => bytes,
        Source::File(path) => read(path)?,
    };
    let decoded = rune::decode_rgba_scaled(bytes, MAX_SIDE, ImageLimits::new());
    let (width, height, rgba) =
        rune::task::block_on(decoded).map_err(|_| "This is not an image we can open.")?;
    Ok(DecodedImage {
        width,
        height,
        rgba: rgba.into(),
    })
}

fn read(path: PathBuf) -> Result<Arc<[u8]>, String> {
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|error| format!("Could not read the file: {error}."))?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("This image is larger than 64 MB.".into());
    }
    Ok(bytes.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_to_rgba_rows_from_the_top() {
        let rgba = [255, 0, 0, 255, 0, 0, 255, 255];
        let png = rune::task::block_on(rune::to_png(1, 2, rgba.to_vec())).unwrap();
        let image = decode(Source::Encoded(png.into())).unwrap();
        assert_eq!((image.width, image.height), (1, 2));
        assert_eq!(image.rgba[..], rgba);
    }

    #[test]
    fn explains_bad_input() {
        let garbage = decode(Source::Encoded(b"not an image".as_slice().into()));
        assert_eq!(garbage.unwrap_err(), "This is not an image we can open.");
        let missing = decode(Source::File("/nowhere/photo.png".into()));
        assert!(missing.unwrap_err().starts_with("Could not read the file"));
    }
}
