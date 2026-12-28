//! Sudoku Snap for macOS and Linux. `game`, `review`, `cell` and `puzzles` hold the rules and
//! have no UI types; `state` turns what the player does into calls on them; `view` draws.

mod app;
mod cell;
pub mod game;
mod keys;
mod menu;
pub mod photo;
mod puzzles;
mod review;
mod state;
mod theme;
mod view;

pub use app::app;
pub use state::State;
