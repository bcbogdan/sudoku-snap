//! Desktop trial of Sudoku on Rune. `game` holds the rules and has no UI types; `app` wires it
//! to the window.

mod app;
pub mod game;
mod keys;
pub mod photo;
mod puzzle;
mod theme;
mod view;

pub use app::{State, app};
