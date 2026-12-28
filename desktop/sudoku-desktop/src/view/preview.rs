use rune::{El, TextStyle, col, el, row, text};
use sudoku_core::board::Board;

use crate::{cell::SIDE, theme::Palette};

const FRAME: f32 = 2.0;

/// A small picture of a board. The card around it says what it shows.
pub fn preview(clues: &Board, board: &Board, completed: bool, size: f32, colors: &Palette) -> El {
    let cell = ((size - 2.0 * FRAME) / SIDE as f32).floor();
    let inner = cell * SIDE as f32;
    let entered = if completed {
        colors.completed
    } else {
        colors.pencil
    };
    let rows = (0..SIDE).map(|line| {
        row().children((0..SIDE).map(|column| {
            let place = line * SIDE + column;
            let given = clues.cells()[place];
            let value = if given == 0 {
                board.cells()[place]
            } else {
                given
            };
            let square = el().size(cell, cell).center();
            if value == 0 {
                return square;
            }
            let (weight, color) = if given == 0 {
                (500.0, entered)
            } else {
                (600.0, colors.ink)
            };
            let style = TextStyle::new(cell * 0.58, weight).mono();
            square.child(text(value.to_string()).font(style).color(color))
        }))
    });
    let rules = (1..SIDE).flat_map(|place| {
        let (width, color) = if place.is_multiple_of(3) {
            (1.5, colors.ink)
        } else {
            (1.0, colors.line)
        };
        let at = place as f32 * cell - width / 2.0;
        [
            el().absolute(at, 0.0).size(width, inner).fill(color),
            el().absolute(0.0, at).size(inner, width).fill(color),
        ]
    });
    let edge = if completed {
        colors.completed
    } else {
        colors.ink
    };
    el().a11y_hidden()
        .size(inner + 2.0 * FRAME, inner + 2.0 * FRAME)
        .padding(FRAME)
        .fill(colors.card)
        .border(FRAME, edge)
        .child(col().size(inner, inner).children(rows).children(rules))
}
