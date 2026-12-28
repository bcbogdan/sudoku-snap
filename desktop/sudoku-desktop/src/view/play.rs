use rune::{El, col, icon, row, text};

use super::{
    Panel,
    board::{Board, board},
    controls::{Button, GAP, Look, alert, body, press, toggle},
    icons,
    keypad::keypad,
    replay::{board_and_panel, controls},
};
use crate::{
    cell::all_cells,
    game::{Replay, time_label},
    keys::Command,
    state::{PlayScreen, State},
    theme::{self, Palette},
};

pub fn play(screen: &PlayScreen, sizes: Panel, colors: &Palette) -> El {
    let game = &screen.game;
    if let Some(shown) = &screen.replay {
        let panel = replay_panel(screen, shown, sizes.panel, colors);
        return board_and_panel(shown, game.check(), sizes, panel, colors);
    }
    let shown = Board {
        cells: all_cells().map(|index| game.cell(index)).collect(),
        completed: game.completed(),
        read_only: game.completed(),
        replay: false,
    };
    row()
        .key("play")
        .gap(super::GAP)
        .items_start()
        .child(board(&shown, sizes.board, colors))
        .child(panel(screen, sizes.panel, colors))
}

fn panel(screen: &PlayScreen, width: f32, colors: &Palette) -> El {
    let game = &screen.game;
    let completed = game.completed();
    let switches = row()
        .flex_wrap()
        .gap(GAP)
        .child(
            toggle(
                "notes",
                "Pencil notes",
                game.notes_mode(),
                !completed,
                colors,
            )
            .description("Shortcut: N")
            .on_press(press(State::toggle_notes)),
        )
        .child(
            toggle("check", "Mistake check", game.check(), true, colors)
                .on_press(press(State::toggle_check)),
        );
    let base = col()
        .key("panel")
        .w(width)
        .gap(16.0)
        .child(status(screen, colors))
        .children(problems(screen, width, colors))
        .child(switches);
    if completed {
        return base
            .child(completion(screen, width, colors))
            .child(row().child(history_button("Move history", colors)));
    }
    let verb = if game.notes_mode() { "Note" } else { "Enter" };
    let selected = game.board().get(game.selected());
    base.child(keypad(game.board(), selected, verb, width, colors))
        .child(
            row()
                .gap(GAP)
                .child(
                    Button::new("undo", "Undo move")
                        .icon(&icons::UNDO)
                        .enabled(game.can_undo())
                        .build(colors)
                        .on_press(press(|state, tx| state.run(Command::Undo, tx))),
                )
                .child(history_button("Move history", colors)),
        )
}

fn history_button(label: &str, colors: &Palette) -> El {
    Button::new("history-toggle", label)
        .build(colors)
        .on_press(State::toggle_replay)
}

fn replay_panel(screen: &PlayScreen, replay: &Replay, width: f32, colors: &Palette) -> El {
    let introduction = "Every move, in order. This replay is read-only.";
    let note = "Replay is read-only. Return to play to restore the latest position.";
    col()
        .key("panel")
        .w(width)
        .gap(16.0)
        .child(body(introduction, colors).w(width))
        .children(problems(screen, width, colors))
        .child(controls(replay, note, width, colors))
        .child(row().child(history_button("Return to play", colors)))
}

fn status(screen: &PlayScreen, colors: &Palette) -> El {
    let game = &screen.game;
    let elapsed = time_label(game.elapsed_ms());
    let counting = game.timer_running() || game.completed();
    let count = game.mistakes();
    let mistakes = text(format!("Mistakes {count}")).font(theme::META);
    let mistakes = if count == 0 {
        row().child(mistakes.color(colors.ink_2))
    } else {
        row()
            .gap(4.0)
            .items_center()
            .px(8.0)
            .py(4.0)
            .radius(8.0)
            .fill(colors.mistake_soft)
            .child(icon(&icons::ALERT, 16.0).color(colors.mistake))
            .child(mistakes.color(colors.mistake))
    };
    let saved = screen.problem.is_none() && screen.timer_problem.is_none();
    row()
        .h(36.0)
        .gap(16.0)
        .items_center()
        .child(
            text(elapsed.as_str())
                .key("timer")
                .role("timer")
                .label(format!("Elapsed time {elapsed}"))
                .font(theme::TIMER)
                .color(if counting { colors.ink } else { colors.ink_2 }),
        )
        .child(
            mistakes
                .key("mistakes")
                .role("group")
                .label(format!("Mistakes {count}")),
        )
        .children(saved.then(|| {
            text("Saved")
                .key("save-state")
                .font(theme::META)
                .color(colors.ink_2)
        }))
}

fn problems(screen: &PlayScreen, width: f32, colors: &Palette) -> Vec<El> {
    [
        ("problem", &screen.problem),
        ("timer-problem", &screen.timer_problem),
    ]
    .into_iter()
    .filter_map(|(key, problem)| Some(alert(key, problem.as_ref()?, width, colors)))
    .collect()
}

fn completion(screen: &PlayScreen, width: f32, colors: &Palette) -> El {
    let elapsed = time_label(screen.game.elapsed_ms());
    col()
        .key("completion")
        .w(width)
        .gap(16.0)
        .padding(16.0)
        .radius(20.0)
        .fill(colors.completed_soft)
        .border(1.0, colors.completed)
        .child(
            text(format!("Completed in {elapsed}. This attempt is locked."))
                .font(theme::CONTROL)
                .color(colors.completed)
                .w(width - 32.0)
                .wrap(),
        )
        .child(
            Button::new("new-attempt", "Start a new attempt")
                .look(Look::Ink)
                .build(colors)
                .self_start()
                .on_press(State::start_new_attempt),
        )
}
