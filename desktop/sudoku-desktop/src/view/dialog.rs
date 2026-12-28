use rune::{El, Tx, col, el, row};

use super::controls::{Button, GAP, Look, body, choice, heading, toggle};
use crate::{
    state::{APP_NAME, Dialog, State, Theme},
    theme::{self, Palette},
};

const WIDTH: f32 = 440.0;
const PADDING: f32 = 24.0;

/// The element that gets the keyboard when the dialog opens.
pub fn dialog_key(dialog: Dialog) -> &'static str {
    match dialog {
        Dialog::Preferences => Theme::System.label(),
        Dialog::About => "close-dialog",
    }
}

pub fn dialog(dialog: Dialog, state: &State, window: (f32, f32), colors: &Palette) -> El {
    let (title, content) = match dialog {
        Dialog::Preferences => ("Preferences", preferences(state, colors)),
        Dialog::About => (concat!("About ", "Sudoku Snap"), about(state, colors)),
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
        .child(
            Button::new("close-dialog", "Done")
                .look(Look::Ink)
                .build(colors)
                .self_end()
                .on_press(State::close_dialog),
        );
    el().absolute(0.0, 0.0)
        .size(window.0, window.1)
        .center()
        .fill(theme::scrim())
        .child(panel)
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
