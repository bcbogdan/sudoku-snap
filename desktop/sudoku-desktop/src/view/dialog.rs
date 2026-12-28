use rune::{Align, El, Tx, col, el, row, text_input};

use super::controls::{Button, CONTROL_HEIGHT, GAP, Look, alert, body, choice, heading, toggle};
use crate::{
    state::{APP_NAME, Dialog, NAME_LENGTH, State, Theme},
    theme::{self, Palette},
};

const WIDTH: f32 = 440.0;
const PADDING: f32 = 24.0;
const ROOM: f32 = WIDTH - 2.0 * PADDING - 2.0;

/// The element that gets the keyboard when the dialog opens.
pub fn dialog_key(dialog: Dialog) -> &'static str {
    match dialog {
        Dialog::Preferences => Theme::System.label(),
        Dialog::About => "close-dialog",
        // The one that changes nothing, because Enter may still be on its way.
        Dialog::Remove => "close-dialog",
        Dialog::Rename | Dialog::ShareLink | Dialog::OpenLink => "field",
    }
}

pub fn dialog(dialog: Dialog, state: &State, window: (f32, f32), colors: &Palette) -> El {
    let (title, content) = match dialog {
        Dialog::Preferences => ("Preferences", preferences(state, colors)),
        Dialog::About => (concat!("About ", "Sudoku Snap"), about(state, colors)),
        Dialog::Rename => ("Rename puzzle", rename(state, colors)),
        Dialog::Remove => ("Remove puzzle?", remove(state, colors)),
        Dialog::ShareLink => ("Share puzzle", share_link(state, colors)),
        Dialog::OpenLink => ("Open a puzzle link", open_link(state, colors)),
    };
    let panel = col()
        .key("dialog")
        .role("dialog")
        .label(title)
        .w(WIDTH)
        .padding(PADDING)
        .gap(16.0)
        .radius(20.0)
        .fill(colors.card)
        .border(1.0, colors.line)
        .modal_tx(true, State::close_dialog)
        .child(heading("dialog-title", title, 2, theme::TITLE, colors))
        .children(content)
        .children(
            state
                .dialog_problem
                .as_ref()
                .map(|problem| alert("dialog-problem", problem, ROOM, colors)),
        )
        .child(actions(dialog, colors));
    el().absolute(0.0, 0.0)
        .size(window.0, window.1)
        .center()
        .fill(theme::scrim())
        .child(panel)
}

type Action = fn(&mut State, &mut Tx);

fn actions(dialog: Dialog, colors: &Palette) -> El {
    let action: Option<(&str, &str, Action)> = match dialog {
        Dialog::Rename => Some(("save-name", "Save name", State::save_name)),
        Dialog::Remove => Some(("confirm-remove", "Remove puzzle", State::remove)),
        Dialog::OpenLink => Some(("open-link", "Open puzzle", State::open_typed_link)),
        Dialog::Preferences | Dialog::About | Dialog::ShareLink => None,
    };
    let close = |label, look| {
        Button::new("close-dialog", label)
            .look(look)
            .build(colors)
            .on_press(State::close_dialog)
    };
    let row = row().self_end().gap(12.0);
    match action {
        None => row.child(close("Done", Look::Ink)),
        Some((key, label, action)) => row.child(close("Cancel", Look::Outline)).child(
            Button::new(key, label)
                .look(Look::Ink)
                .build(colors)
                .on_press(action),
        ),
    }
}

fn field(state: &State, label: &str, colors: &Palette) -> El {
    text_input(&state.field, theme::BODY)
        .key("field")
        .label(label)
        .single_line()
        .align_y(Align::Center)
        .w(ROOM)
        .h(CONTROL_HEIGHT)
        .px(12.0)
        .radius(14.0)
        .color(colors.ink)
        .caret(colors.pencil, colors.same_digit)
        .fill(colors.paper)
        .border(1.0, colors.ink_2)
        .invalid(state.dialog_problem.is_some())
        .on_edit(|state: &mut State| &mut state.field)
}

fn label(message: &str, colors: &Palette) -> El {
    body(message, colors).a11y_hidden().w(ROOM)
}

fn rename(state: &State, colors: &Palette) -> Vec<El> {
    vec![
        label("Puzzle name", colors),
        field(state, "Puzzle name", colors)
            .max_len(NAME_LENGTH)
            .on_submit(State::save_name),
    ]
}

fn share_link(state: &State, colors: &Palette) -> Vec<El> {
    let message = "Copy this link to share the puzzle";
    vec![
        label(message, colors),
        field(state, message, colors).read_only(true),
    ]
}

fn open_link(state: &State, colors: &Palette) -> Vec<El> {
    vec![
        body(
            "Paste a link someone shared with you. The puzzle is in the link itself, so nothing \
             is downloaded.",
            colors,
        )
        .w(ROOM),
        field(state, "Puzzle link", colors).on_submit(State::open_typed_link),
    ]
}

/// Names everything that is lost, because it cannot be brought back.
fn remove(state: &State, colors: &Palette) -> Vec<El> {
    let Some(removal) = &state.removal else {
        return Vec::new();
    };
    let contents = &removal.contents;
    let count = |count: u64, noun: &str| match count {
        1 => format!("1 {noun}"),
        _ => format!("{count} {noun}s"),
    };
    let mut lost = Vec::new();
    if contents.attempts > 0 {
        lost.push(format!(
            "{} with {}",
            count(contents.attempts, "attempt"),
            count(contents.moves, "move")
        ));
    }
    if contents.photo {
        lost.push("its original photo".into());
    }
    let also = match lost.as_slice() {
        [] => String::new(),
        lost => format!(", along with {},", lost.join(" and ")),
    };
    let message = format!(
        "“{}”{also} will be removed from this computer. This cannot be undone.",
        removal.name
    );
    vec![body(&message, colors).key("removal").w(ROOM)]
}

fn preferences(state: &State, colors: &Palette) -> Vec<El> {
    let themes = Theme::ALL.map(|theme| {
        let chosen = state.preferences.theme == theme;
        choice(theme.label().into(), theme.label(), chosen, true, colors)
            .role("radio")
            .checked(chosen)
            .on_press(move |state: &mut State, tx: &mut Tx| state.set_theme(theme, tx))
    });
    vec![
        heading("theme-title", "Theme", 3, theme::CONTROL, colors),
        row()
            .key("themes")
            .role("radiogroup")
            .label("Theme")
            .focus_group()
            .gap(GAP)
            .children(themes),
        toggle(
            "default-check",
            "Mistake check",
            state.preferences.mistake_check,
            true,
            colors,
        )
        .self_start()
        .on_press(State::toggle_check),
        body(
            "Marks and counts numbers that do not match the solution.",
            colors,
        )
        .w(WIDTH - 2.0 * PADDING),
        Button::new("about", concat!("About ", "Sudoku Snap"))
            .look(Look::Quiet)
            .build(colors)
            .self_start()
            .on_press(|state: &mut State, tx: &mut Tx| state.show_dialog(Dialog::About, tx)),
    ]
}

fn about(state: &State, colors: &Palette) -> Vec<El> {
    let line = |message: &str| body(message, colors).w(WIDTH - 2.0 * PADDING);
    let place = state.data_folder().unwrap_or_else(|| "memory".into());
    vec![
        line(&format!("{APP_NAME} {}", env!("CARGO_PKG_VERSION"))),
        line("Photos are processed on your device. This app never uses the network."),
        line(&format!("Your puzzles are saved in {place}.")),
    ]
}
