//! Browser binding for the photo scanner. It is separate from `sudoku-wasm` so that players
//! who never scan a photo do not download it.

use std::ops::ControlFlow;

use sudoku_scan::{Pixels, ScanError, Stage};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(typescript_type = "{ readingDigits(): void }")]
    pub type Progress;

    #[wasm_bindgen(method, js_name = readingDigits)]
    fn reading_digits(this: &Progress);
}

#[wasm_bindgen(getter_with_clone)]
pub struct PhotoReading {
    /// 81 numbers, row by row with the puzzle upright, 0 for an empty cell.
    pub digits: Vec<u8>,
    /// Indices of cells the player should check.
    pub uncertain: Vec<u8>,
    /// Clockwise quarter turns that make the photo match `digits`.
    #[wasm_bindgen(js_name = quarterTurns)]
    pub quarter_turns: u8,
}

/// Thrown by `scan` as a number.
#[wasm_bindgen]
#[derive(Clone, Copy)]
pub enum ScanFailure {
    MismatchedPixels,
    ImageTooSmall,
    NoGrid,
    AmbiguousRotation,
    NoDigits,
    Cancelled,
    /// A `ScanError` added after this binding was written.
    Other,
}

impl From<ScanError> for ScanFailure {
    fn from(error: ScanError) -> Self {
        match error {
            ScanError::MismatchedPixels => Self::MismatchedPixels,
            ScanError::ImageTooSmall => Self::ImageTooSmall,
            ScanError::NoGrid => Self::NoGrid,
            ScanError::AmbiguousRotation => Self::AmbiguousRotation,
            ScanError::NoDigits => Self::NoDigits,
            ScanError::Cancelled => Self::Cancelled,
            _ => Self::Other,
        }
    }
}

/// Blocks its thread until the photo is read; stop the worker that runs it to cancel.
#[wasm_bindgen]
pub fn scan(
    rgba: &[u8],
    width: usize,
    height: usize,
    progress: &Progress,
) -> Result<PhotoReading, ScanFailure> {
    let mut stage = Stage::FindingGrid;
    let reading = sudoku_scan::scan(Pixels::Rgba(rgba), width, height, |next| {
        if next != stage && next == Stage::ReadingDigits {
            progress.reading_digits();
        }
        stage = next;
        ControlFlow::Continue(())
    })?;
    Ok(PhotoReading {
        digits: reading.digits().into(),
        uncertain: reading.uncertain.iter().map(|&cell| cell as u8).collect(),
        quarter_turns: reading.quarter_turns,
    })
}
