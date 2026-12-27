#![doc = include_str!("../README.md")]

mod digits;
mod geometry;
mod glyph;
mod grid;
mod ink;
mod network;
mod pixels;
mod style;
#[cfg(feature = "training")]
pub mod training;

use std::error::Error;
use std::fmt;
use std::ops::ControlFlow;

pub use pixels::Pixels;

const WORKING_SIZE: usize = 1800;
/// Below this a cell has too few pixels to tell digits apart.
const SMALLEST_SIDE: usize = 120;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellReading {
    /// 1 to 9, or 0 for an empty cell.
    pub digit: u8,
    /// From 0 to 1. Not a calibrated probability; use `Reading::uncertain` for review.
    pub confidence: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    /// Row by row from the top left of the upright puzzle.
    pub cells: [CellReading; 81],
    /// Indices of cells the player should check, in ascending order.
    pub uncertain: Vec<usize>,
    /// Clockwise quarter turns that make the photo match `cells`.
    pub quarter_turns: u8,
}

impl Reading {
    pub fn digits(&self) -> [u8; 81] {
        self.cells.map(|cell| cell.digit)
    }
}

/// The work about to start when the caller is asked whether to go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Stage {
    FindingGrid,
    ReadingDigits,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ScanError {
    /// The buffer length does not match the width, height and pixel format.
    MismatchedPixels,
    ImageTooSmall,
    NoGrid,
    /// The puzzle lies diagonally and its digits do not show which side is up.
    AmbiguousRotation,
    /// There is a grid, but nothing in it looks like a digit.
    NoDigits,
    Cancelled,
}

impl fmt::Display for ScanError {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str(match self {
            Self::MismatchedPixels => "the pixel buffer does not match the image size",
            Self::ImageTooSmall => "the image is too small to read",
            Self::NoGrid => "no Sudoku grid was found",
            Self::AmbiguousRotation => "the puzzle is not upright",
            Self::NoDigits => "the grid has no readable digits",
            Self::Cancelled => "the scan was cancelled",
        })
    }
}

impl Error for ScanError {}

/// Reads the printed clues of a 9x9 Sudoku.
///
/// `check` runs before each stage and regularly within it. Returning `Break` ends the scan with [`ScanError::Cancelled`].
pub fn scan(
    pixels: Pixels,
    width: usize,
    height: usize,
    mut check: impl FnMut(Stage) -> ControlFlow<()>,
) -> Result<Reading, ScanError> {
    let mut proceed = |stage| match check(stage) {
        ControlFlow::Continue(()) => Ok(()),
        ControlFlow::Break(()) => Err(ScanError::Cancelled),
    };
    let image = pixels::GrayImage::new(pixels, width, height)?;
    if width.min(height) < SMALLEST_SIDE {
        return Err(ScanError::ImageTooSmall);
    }
    let image = image.shrink_to(WORKING_SIZE);
    let grid = grid::Grid::find(&image, pixels, (width, height), || {
        proceed(Stage::FindingGrid)
    })?;
    let mut contents = Vec::with_capacity(81);
    for index in 0..81 {
        if index % 9 == 0 {
            proceed(Stage::ReadingDigits)?;
        }
        let bounds = grid.cell(index / 9, index % 9);
        contents.push(glyph::isolate(&grid.flat, bounds, grid.light_on_dark));
    }
    digits::read(&contents, grid.tilt, || proceed(Stage::ReadingDigits))
}
