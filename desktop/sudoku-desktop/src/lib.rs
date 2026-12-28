//! Sudoku Snap for macOS and Linux. `game`, `review`, `attempts`, `sharing`, `cell` and
//! `puzzles` hold the rules and have no UI types; `photo` and `backup` do the slow work; `state`
//! turns what the player does into calls on them; `view` draws.

mod app;
mod attempts;
mod backup;
mod cell;
mod dates;
pub mod game;
mod keys;
mod menu;
pub mod photo;
mod puzzles;
mod review;
mod sharing;
mod state;
mod theme;
mod view;

pub use app::app;
pub use state::State;
