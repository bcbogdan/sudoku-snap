//! Draws the state.

mod backup;
mod board;
mod controls;
mod create;
mod details;
mod dialog;
mod header;
mod icons;
mod keypad;
mod library;
mod play;
mod preview;
mod replay;
mod review;

use rune::{Cx, El, col, el, icon, row, text};
use sudoku_core::board::CellIndex;

use crate::{
    state::{APP_NAME, Screen, State},
    theme::{self, Palette, palette},
};
use controls::{Button, alert, heading};
pub use dialog::dialog_key;

const PADDING: f32 = 24.0;
const GAP: f32 = 24.0;
/// A scrolling page cuts off what leaves it, so its edge keeps room for a focus ring.
const FOCUS_ROOM: f32 = RING_WIDTH + RING_GAP;
const RING_WIDTH: f32 = 3.0;
const RING_GAP: f32 = 3.0;
const HEADER_HEIGHT: f32 = 64.0;
const NARROW_PANEL: f32 = 324.0;
const WIDE_PANEL: f32 = 440.0;

/// How a screen with a board divides the window.
#[derive(Debug, Clone, Copy)]
struct Panel {
    board: f32,
    panel: f32,
    height: f32,
}

impl Panel {
    /// The board gets the height it can use, and the panel what is left, within limits.
    fn new(width: f32, height: f32) -> Self {
        let panel = (width - height - GAP).clamp(NARROW_PANEL, WIDE_PANEL);
        Self {
            board: height.min(width - GAP - panel),
            panel,
            height,
        }
    }
}

pub fn cell_key(cell: CellIndex) -> String {
    format!("cell-{}", cell.get())
}

pub fn root(state: &State, cx: &mut Cx<State>) -> El {
    let colors = palette(state.preferences.theme.is_dark(cx.system_dark()));
    // Cells opt back in; see `controls::press` for what else is on a board screen.
    cx.keyboard_focus_only();
    // Rune's own rule is Space alone, but the web app takes both.
    cx.press_on_return();
    cx.focus_ring(RING_WIDTH, RING_GAP, colors.pencil);
    let window = cx.window_size();
    let width = window.0 - 2.0 * PADDING;
    let height = window.1 - HEADER_HEIGHT - PADDING;
    let sizes = Panel::new(width, height);
    let content = match &state.screen {
        Screen::Unavailable(message) => unavailable(message, width, &colors),
        Screen::Library(screen) => library::library(state, screen, width, &colors),
        Screen::Create(screen) => create::create(screen, width, &colors),
        Screen::Review(screen) => review::review(screen, sizes, &colors),
        Screen::Play(screen) => play::play(screen, sizes, &colors),
        Screen::Replay(screen) => {
            replay::replay(screen, state.preferences.mistake_check, sizes, &colors)
        }
        Screen::Details(screen) => details::details(screen, width, &colors),
        Screen::Backup { empty } => backup::backup(state, *empty, width, &colors),
    };
    let page = col()
        .role("main")
        .label(APP_NAME)
        .w_full()
        .h_full()
        .px(PADDING)
        .pb(PADDING)
        .fill(colors.paper)
        .on_paste_content(State::pasted)
        .on_drop_files(|state: &mut State, files, tx| state.dropped(files, tx))
        .on_drop_hover(|state: &mut State, over, _| state.drag_over(over))
        .child(header::header(state, &colors))
        .child(content)
        .children(notice(state, window, &colors));
    match state.dialog {
        Some(dialog) => page.child(dialog::dialog(dialog, state, window, &colors)),
        None => page,
    }
}

/// Good news at the bottom of the window. It is announced, and goes away by itself.
fn notice(state: &State, window: (f32, f32), colors: &Palette) -> Option<El> {
    const HEIGHT: f32 = 48.0;
    let (message, _) = state.notice.as_ref()?;
    let pill = row()
        .key("notice-pill")
        .h(HEIGHT)
        .px(20.0)
        .gap(8.0)
        .items_center()
        .radius(HEIGHT / 2.0)
        .fill(colors.ink)
        .child(icon(&icons::CHECK, 20.0).color(colors.card))
        .child(
            text(message.as_str())
                .font(theme::CONTROL)
                .color(colors.card)
                .max_lines(1),
        );
    Some(
        el().key("notice")
            .absolute(0.0, window.1 - HEIGHT - PADDING)
            .size(window.0, HEIGHT)
            .center()
            .child(pill),
    )
}

fn unavailable(message: &str, width: f32, colors: &Palette) -> El {
    col()
        .key("unavailable")
        .gap(16.0)
        .child(heading(
            "heading",
            "Your puzzles could not be opened.",
            1,
            theme::TITLE,
            colors,
        ))
        .child(alert("problem", message, width, colors))
        .child(
            Button::new("retry", "Reload saved puzzles")
                .build(colors)
                .self_start()
                .on_press(State::retry),
        )
}
