use rune::{Drag, El, Tx, col, el, row, text};

use super::{
    Panel,
    board::{Board, board},
    controls::{Button, Look, SMALL_CONTROL_HEIGHT, alert, body, press, surface},
    icons,
};
use crate::{
    cell::all_cells,
    game::Replay,
    state::{HISTORY, ReplayScreen, State},
    theme::{self, Palette},
};

const KNOB: f32 = 20.0;
const TRACK: f32 = 6.0;

pub fn board_and_panel(
    replay: &Replay,
    check: bool,
    sizes: Panel,
    panel: El,
    colors: &Palette,
) -> El {
    let shown = Board {
        cells: all_cells().map(|index| replay.cell(index, check)).collect(),
        completed: false,
        read_only: true,
        replay: true,
    };
    row()
        .key("replay")
        .gap(super::GAP)
        .items_start()
        .child(board(&shown, sizes.board, colors))
        .child(panel)
}

/// An attempt that can only be replayed.
pub fn replay(screen: &ReplayScreen, check: bool, sizes: Panel, colors: &Palette) -> El {
    let width = sizes.panel;
    let warning = "Saved moves are damaged. You can replay this attempt, but not continue.";
    let problem = screen.problem.as_ref();
    let panel = col()
        .key("panel")
        .w(width)
        .gap(16.0)
        .child(alert("damaged", warning, width, colors))
        .children(problem.map(|problem| alert("problem", problem, width, colors)))
        .child(controls(
            &screen.replay,
            "Replay is read-only.",
            width,
            colors,
        ))
        .child(
            Button::new("new-attempt", "Start a new attempt")
                .look(Look::Ink)
                .build(colors)
                .self_start()
                .on_press(State::start_new_attempt),
        );
    board_and_panel(&screen.replay, check, sizes, panel, colors)
}

/// The place in the history, the ways to move in it and the move that was made there.
pub fn controls(replay: &Replay, note: &str, width: f32, colors: &Palette) -> El {
    let (step, count) = (replay.step(), replay.move_count());
    let button = |key: &str, label: &str, picture, enabled| {
        surface(key.to_owned(), Look::Outline, enabled, colors)
            .label(label)
            .size(SMALL_CONTROL_HEIGHT, SMALL_CONTROL_HEIGHT)
            .child(rune::icon(picture, 20.0).color(if enabled { colors.ink } else { colors.ink_2 }))
    };
    let (back, on) = (step > 0, step < count);
    let buttons = row()
        .w(width)
        .justify_between()
        .child(
            button("first-move", "First move", &icons::FIRST, back)
                .on_press(press(|state, tx| state.replay_step(0, tx))),
        )
        .child(
            button("previous-move", "Previous move", &icons::PREVIOUS, back)
                .on_press(press(|state, tx| state.replay_by(-1, tx))),
        )
        .child(
            button("next-move", "Next move", &icons::ARROW_RIGHT, on)
                .on_press(press(|state, tx| state.replay_by(1, tx))),
        )
        .child(
            button("latest-move", "Latest move", &icons::LAST, on)
                .on_press(press(|state, tx| state.replay_step(usize::MAX, tx))),
        );
    col()
        .role("group")
        .label("Move history")
        .w(width)
        .gap(12.0)
        .child(
            text(replay.place())
                .key("replay-place")
                .font(theme::META)
                .color(colors.ink_2)
                .self_center(),
        )
        .child(slider(replay, width, colors))
        .child(buttons)
        .child(
            body(&format!("{} · {note}", replay.description()), colors)
                .key("move-description")
                .w(width)
                // Room for the longest move, so the button below stays in place.
                .min_h(96.0),
        )
}

fn slider(replay: &Replay, width: f32, colors: &Palette) -> El {
    let (step, count) = (replay.step(), replay.move_count());
    let enabled = count > 0;
    let color = if enabled { colors.ink } else { colors.ink_2 };
    let room = width - KNOB;
    let knob = room * step as f32 / count.max(1) as f32;
    let middle = (SMALL_CONTROL_HEIGHT - TRACK) / 2.0;
    let track = |length: f32, color| {
        el().absolute(KNOB / 2.0, middle)
            .size(length, TRACK)
            .radius(TRACK / 2.0)
            .fill(color)
    };
    el().key(HISTORY)
        .role("slider")
        .label("Attempt history")
        .range_value(step as f64, 0.0, count as f64)
        .range_step(1.0)
        .a11y_value(replay.place())
        .disabled(!enabled)
        .size(width, SMALL_CONTROL_HEIGHT)
        .on_step(|state: &mut State, steps, tx: &mut Tx| state.replay_by(steps as isize, tx))
        .on_step_limit(|state: &mut State, end, tx: &mut Tx| {
            state.replay_step(if end { usize::MAX } else { 0 }, tx);
        })
        .on_drag(move |state: &mut State, drag: &mut Drag, tx: &mut Tx| {
            let share = ((drag.x - KNOB / 2.0) / room).clamp(0.0, 1.0);
            state.replay_step((share * count as f32).round() as usize, tx);
        })
        .child(track(room, colors.line))
        .child(track(knob, color))
        .child(
            el().absolute(knob, (SMALL_CONTROL_HEIGHT - KNOB) / 2.0)
                .size(KNOB, KNOB)
                .radius(KNOB / 2.0)
                .fill(color)
                .border(2.0, colors.card),
        )
}
