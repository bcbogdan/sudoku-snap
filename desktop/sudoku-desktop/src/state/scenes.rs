//! Named states for headless renders: `sudoku-desktop --snap out.png --scene playing`. They
//! replace the store with one in memory, so they never touch saved puzzles.

use sudoku_core::{
    board::{Board, CellIndex, Digit},
    difficulty::Difficulty,
};
use sudoku_store::Store;

use super::{Dialog, PlayScreen, Screen, State};
use crate::{cell::all_cells, game::Game, puzzles};

type Scene = (&'static str, fn(&mut State));

pub const SCENES: &[Scene] = &[
    ("empty", |state| {
        demo(state);
    }),
    ("playing", playing),
    ("solved", solved),
    ("replaying", |state| {
        playing(state);
        if let Screen::Play(screen) = &mut state.screen {
            let mut replay = screen.game.replay();
            replay.move_by(-1);
            screen.replay = Some(replay);
        }
    }),
    ("preferences", |state| {
        demo(state);
        state.dialog = Some(Dialog::Preferences);
    }),
];

const CLUES: &str =
    "530070000600195000098000060800060003400803001700020006060000280000419005000080079";
const SOLUTION: &[u8; 81] =
    b"534678912672195348198342567859761423426853791713924856961537284287419635345286179";
const START: u64 = 1_700_000_000_000;

fn demo(state: &mut State) -> Option<()> {
    *state = State::with_store(Store::in_memory().ok()?);
    Some(())
}

fn game(state: &mut State) -> Option<&mut Game<Store>> {
    demo(state)?;
    let store = state.store.clone()?;
    let clues = Board::parse(CLUES).ok()?;
    let (puzzle, attempt) = puzzles::create_game(&store, clues, Difficulty::Easy, START).ok()?;
    let game = Game::resume(puzzle, attempt, store).ok()?;
    state.screen = Screen::Play(Box::new(PlayScreen::new(game)));
    match &mut state.screen {
        Screen::Play(screen) => Some(&mut screen.game),
        _ => None,
    }
}

/// Notes, a correct digit and a selected mistake.
fn playing(state: &mut State) {
    let Some(game) = game(state) else {
        return;
    };
    game.set_notes_mode(true);
    for note in [1, 2, 4] {
        play(game, 3, note);
    }
    game.set_notes_mode(false);
    play(game, 2, 4);
    play(game, 10, 7);
    play(game, 40, 6);
}

fn solved(state: &mut State) {
    let Some(game) = game(state) else {
        return;
    };
    for (cell, digit) in all_cells().zip(SOLUTION) {
        if game.cell(cell).value == Digit::EMPTY {
            play(game, cell.get(), digit - b'0');
        }
    }
}

fn play(game: &mut Game<Store>, cell: usize, value: u8) {
    if let (Ok(cell), Ok(value)) = (CellIndex::new(cell), Digit::new(value)) {
        game.select(cell);
        // A scene that fails shows it by what is missing.
        let _ = game.enter(value, START);
    }
}
