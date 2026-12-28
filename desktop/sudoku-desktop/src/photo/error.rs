use std::{fmt, io};

use sudoku_scan::ScanError;

/// Every message is shown to the player as it is. The wording follows `lib/scan-failure.ts` and
/// `lib/photo-scan-messages.ts`.
#[derive(Debug)]
pub enum PhotoError {
    File(io::Error),
    TooLarge,
    NotAnImage,
    Undecodable,
    Scan(ScanError),
    /// The reader itself broke.
    Failed,
}

const FAILED: &str =
    "Something went wrong while reading this photo. Try again, or enter clues by hand.";

impl fmt::Display for PhotoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::File(error) => return write!(f, "Could not open this file: {error}."),
            Self::TooLarge => "Please use an image smaller than 20 MB.",
            Self::NotAnImage => "Please choose an image file.",
            Self::Undecodable => {
                "This app cannot open this photo. Choose a JPEG or PNG. HEIC photos need \
                 converting first."
            }
            Self::Scan(error) => scan_message(*error),
            Self::Failed => FAILED,
        })
    }
}

fn scan_message(error: ScanError) -> &'static str {
    match error {
        ScanError::ImageTooSmall => "This image is too small to read. Choose a larger one.",
        ScanError::NoGrid => "Could not find a Sudoku grid. Try a clear photo of the whole board.",
        ScanError::AmbiguousRotation => {
            "Could not tell which way up the puzzle is. Turn the photo upright and try again."
        }
        ScanError::NoDigits => "No digits were recognized. Try a sharper photo.",
        ScanError::Cancelled => "Photo reading cancelled.",
        // The scanner may add more. Nothing the player does can cause a mismatched buffer.
        _ => FAILED,
    }
}

impl std::error::Error for PhotoError {}

impl From<io::Error> for PhotoError {
    fn from(error: io::Error) -> Self {
        Self::File(error)
    }
}

impl From<ScanError> for PhotoError {
    fn from(error: ScanError) -> Self {
        Self::Scan(error)
    }
}
