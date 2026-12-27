//! What the digit trainer needs to match the scanner exactly. Not a stable interface.

pub use crate::glyph::{PATCH, Patch};
pub use crate::network::{
    CHANNELS, CLASSES, HIDDEN, Layer, Network, SIDES, SIZES, convolve, for_each_neighbour, halve,
    multiply, rectify, softmax,
};

use crate::glyph::{Content, isolate};
use crate::grid::Bounds;
use crate::pixels::GrayImage;

/// Edges of a cell within a flattened image, in pixels.
#[derive(Clone, Copy, Debug)]
pub struct CellEdges {
    pub left: usize,
    pub top: usize,
    pub right: usize,
    pub bottom: usize,
}

/// The classifier input for one cell, or `None` where the scanner would not ask it.
pub fn prepare(
    gray: Vec<u8>,
    width: usize,
    edges: CellEdges,
    light_on_dark: bool,
) -> Option<Patch> {
    let image = GrayImage {
        width,
        height: gray.len() / width,
        data: gray,
    };
    let bounds = Bounds {
        left: edges.left,
        top: edges.top,
        right: edges.right,
        bottom: edges.bottom,
    };
    match isolate(&image, bounds, light_on_dark) {
        Content::Glyph(glyph) => Some(glyph.patch),
        Content::Blank | Content::Unclear => None,
    }
}
