//! Draws the state. Game rules stay in `game`.

mod board;
mod panel;
mod scenes;

use rune::{Cx, El, col, row, text};
use sudoku_core::{board::CellIndex, time::duration_label};

use crate::{
    app::State,
    theme::{self, Palette, palette},
};
pub use scenes::SCENES;

const PADDING: f32 = 24.0;
const GAP: f32 = 24.0;
const HEADER_HEIGHT: f32 = 44.0;
const PANEL_WIDTH: f32 = 300.0;

pub fn cell_key(cell: CellIndex) -> String {
    format!("cell-{}", cell.get())
}

pub fn root(state: &State, cx: &mut Cx<State>) -> El {
    let colors = palette(cx.system_dark());
    // Cells opt back in; see `panel::press` for the other controls.
    cx.keyboard_focus_only();
    cx.focus_ring(2.0, 2.0, colors.pencil);
    let (width, height) = cx.window_size();
    let room = (width - 2.0 * PADDING - GAP - PANEL_WIDTH)
        .min(height - 2.0 * PADDING - GAP - HEADER_HEIGHT);
    col()
        .role("main")
        .label("Sudoku")
        .w_full()
        .h_full()
        .padding(PADDING)
        .gap(GAP)
        .fill(colors.paper)
        .on_paste_content(State::pasted)
        .child(header(state, &colors))
        .child(
            row()
                .gap(GAP)
                .items_start()
                .justify_between()
                .child(board::board(&state.game, room, &colors))
                .child(panel::panel(state, PANEL_WIDTH, &colors)),
        )
}

fn header(state: &State, colors: &Palette) -> El {
    let game = &state.game;
    let elapsed = duration_label(i64::try_from(game.elapsed_ms()).unwrap_or(i64::MAX));
    let mistakes = format!("Mistakes {}", game.mistakes());
    row()
        .h(HEADER_HEIGHT)
        .gap(GAP)
        .items_center()
        .child(
            text(game.name())
                .key("title")
                .role("heading")
                .level(1)
                .font(theme::TITLE)
                .color(colors.ink)
                .grow(1.0),
        )
        .child(
            text(mistakes)
                .key("mistakes")
                .font(theme::META)
                .color(if game.mistakes() > 0 {
                    colors.mistake
                } else {
                    colors.ink_2
                }),
        )
        .child(
            text(elapsed.as_str())
                .key("timer")
                .role("timer")
                .label(format!("Elapsed time {elapsed}"))
                .font(theme::TIMER)
                .color(if game.timer_running() || game.completed() {
                    colors.ink
                } else {
                    colors.ink_2
                }),
        )
}
