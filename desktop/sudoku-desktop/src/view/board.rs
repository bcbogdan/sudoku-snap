use rune::{El, TextStyle, col, el, row, text};
use sudoku_core::board::Digit;

use super::cell_key;
use crate::{
    cell::{Cell, Flag, SIDE},
    state::State,
    theme::{self, Palette},
};

const FRAME: f32 = 3.0;
const BOX_LINE: f32 = 2.0;
const LINE: f32 = 1.0;
const DASH: f32 = 5.0;
const MIN_CELL: f32 = 36.0;

pub struct Board {
    pub cells: Vec<Cell>,
    pub completed: bool,
    pub read_only: bool,
    /// The square of the shown move stands out instead of the selected one.
    pub replay: bool,
}

pub fn board(board: &Board, room: f32, colors: &Palette) -> El {
    let cell_size = ((room - 2.0 * FRAME) / SIDE as f32).floor().max(MIN_CELL);
    let grid_size = cell_size * SIDE as f32;
    let rows = board.cells.chunks(SIDE).enumerate().map(|(line, cells)| {
        let cells = cells.iter().map(|it| cell(it, board, cell_size, colors));
        row()
            .key(format!("row-{}", line + 1))
            .role("row")
            // Without a name, the row is announced as all nine cells at once.
            .label(format!("Row {}", line + 1))
            .row_index(line + 1)
            .children(cells)
    });
    col()
        .key("board")
        .role("grid")
        .label("Sudoku board")
        .row_count(SIDE)
        .column_count(SIDE)
        .size(grid_size + 2.0 * FRAME, grid_size + 2.0 * FRAME)
        .padding(FRAME)
        .fill(colors.card)
        .border(FRAME, colors.ink)
        .children(rows)
}

fn cell(cell: &Cell, board: &Board, size: f32, colors: &Palette) -> El {
    let index = cell.index;
    let selected = cell.selected && !board.replay;
    let (row_number, column) = (index.get() / SIDE + 1, index.get() % SIDE + 1);
    let mut content = el()
        .key(cell_key(index))
        .role("gridcell")
        .label(cell.to_string())
        .row_index(row_number)
        .column_index(column)
        .a11y_selected(cell.selected)
        .read_only(cell.given || board.read_only)
        .invalid(matches!(cell.flag, Some(Flag::Incorrect | Flag::Repeated)))
        .focusable(true)
        .focus_on_press()
        .tab_index(if cell.selected { 0 } else { -1 })
        .focus_ring(LINE, -5.0, colors.ink)
        .on_focus_change(move |state: &mut State, focused, _| {
            if focused {
                state.select(index);
            }
        })
        .on_press(move |state: &mut State| state.select(index))
        .size(size, size)
        .center()
        .fill(fill(cell, selected, board.completed, colors));
    if cell.value != Digit::EMPTY {
        content = content.child(digit(cell, board.completed, size, colors));
    } else {
        content = content.child(notes(cell, size, colors));
    }
    if selected {
        content = content.child(ring(size, 0.0, FRAME, colors.pencil));
    }
    // An error sits inside the selection; dashes share its ring, so blue fills their gaps.
    match cell.flag {
        Some(Flag::Incorrect | Flag::Repeated) => {
            let inset = if selected { 4.0 } else { 1.0 };
            content = content.child(ring(size, inset, BOX_LINE, error_color(cell, colors)));
        }
        Some(Flag::Uncertain) => {
            let inset = if selected { 0.0 } else { 1.0 };
            let dashes = ring(size, inset, BOX_LINE, colors.ink).border_dash(DASH, DASH);
            content = content.child(dashes);
        }
        None => {}
    }
    content.children(lines(row_number, column, size, colors))
}

/// On yellow the usual red is too weak.
fn error_color(cell: &Cell, colors: &Palette) -> rune::Color {
    if cell.replayed {
        theme::error_on_flash(colors)
    } else {
        colors.mistake
    }
}

/// Later rules win: completion, peer, matching digit, unclear, error, selection, replay.
fn fill(cell: &Cell, selected: bool, completed: bool, colors: &Palette) -> rune::Color {
    if cell.replayed {
        colors.flash
    } else if selected {
        colors.pencil_soft
    } else if matches!(cell.flag, Some(Flag::Incorrect | Flag::Repeated)) {
        colors.mistake_soft
    } else if cell.flag == Some(Flag::Uncertain) {
        colors.flash_soft
    } else if cell.matches_selection {
        colors.same_digit
    } else if cell.peer {
        colors.peer
    } else if completed {
        colors.completed_soft
    } else {
        colors.card
    }
}

fn digit(cell: &Cell, completed: bool, size: f32, colors: &Palette) -> El {
    let error = matches!(cell.flag, Some(Flag::Incorrect | Flag::Repeated));
    let (weight, color) = if error {
        (500.0, error_color(cell, colors))
    } else if cell.replayed {
        (if cell.given { 600.0 } else { 500.0 }, theme::on_flash())
    } else if cell.given {
        (600.0, colors.ink)
    } else if completed {
        (500.0, colors.completed)
    } else {
        (500.0, colors.pencil)
    };
    text(cell.value.get().to_string())
        .a11y_hidden()
        .font(TextStyle::new((size * 0.56).clamp(16.0, 32.0), weight).mono())
        .color(color)
}

fn notes(cell: &Cell, size: f32, colors: &Palette) -> El {
    let slot = (size - 6.0) / 3.0;
    let style = TextStyle::new((size * 0.225).clamp(8.0, 12.0), 500.0).mono();
    let color = if cell.replayed {
        theme::on_flash()
    } else {
        colors.ink_2
    };
    let digits = cell.notes.digits().map(|note| {
        let position = usize::from(note.get()) - 1;
        el().absolute((position % 3) as f32 * slot, (position / 3) as f32 * slot)
            .size(slot, slot)
            .center()
            .child(text(note.get().to_string()).font(style).color(color))
    });
    el().a11y_hidden()
        .size(3.0 * slot, 3.0 * slot)
        .children(digits)
}

fn ring(size: f32, inset: f32, width: f32, color: rune::Color) -> El {
    el().a11y_hidden()
        .absolute(inset, inset)
        .size(size - 2.0 * inset, size - 2.0 * inset)
        .border(width, color)
}

/// The rules on a cell's right and bottom edges. The frame draws the outside of the board.
fn lines(row_number: usize, column: usize, size: f32, colors: &Palette) -> Vec<El> {
    let edge = |position: usize| match position {
        SIDE => None,
        _ if position.is_multiple_of(3) => Some((BOX_LINE, colors.ink)),
        _ => Some((LINE, colors.line)),
    };
    let right = edge(column).map(|(width, color)| {
        el().absolute(size - width, 0.0)
            .size(width, size)
            .fill(color)
    });
    let bottom = edge(row_number).map(|(width, color)| {
        el().absolute(0.0, size - width)
            .size(size, width)
            .fill(color)
    });
    right
        .into_iter()
        .chain(bottom)
        .map(El::a11y_hidden)
        .collect()
}
