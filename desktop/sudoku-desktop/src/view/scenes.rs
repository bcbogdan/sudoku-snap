//! Named states for headless renders: `sudoku-desktop --snap out.png --scene playing`.

use sudoku_core::board::{CellIndex, Digit};

use crate::app::State;

type Scene = (&'static str, fn(&mut State));

pub const SCENES: &[Scene] = &[("playing", playing), ("solved", solved)];

const SOLUTION: &[u8; 81] =
    b"534678912672195348198342567859761423426853791713924856961537284287419635345286179";

/// Notes, a correct digit and a selected mistake.
fn playing(state: &mut State) {
    state.game.toggle_notes_mode();
    for note in [1, 2, 4] {
        play(state, 3, note);
    }
    state.game.toggle_notes_mode();
    play(state, 2, 4);
    play(state, 10, 7);
    play(state, 40, 6);
}

fn solved(state: &mut State) {
    for (cell, digit) in SOLUTION.iter().enumerate() {
        let empty =
            CellIndex::new(cell).is_ok_and(|index| state.game.cell(index).value == Digit::EMPTY);
        if empty {
            play(state, cell, digit - b'0');
        }
    }
}

fn play(state: &mut State, cell: usize, value: u8) {
    let (Ok(cell), Ok(value)) = (CellIndex::new(cell), Digit::new(value)) else {
        return;
    };
    state.game.select(cell);
    match state.game.enter(value, crate::app::system_now()) {
        Ok(event) => state.message = event.to_string(),
        Err(error) => state.message = error.to_string(),
    }
}
