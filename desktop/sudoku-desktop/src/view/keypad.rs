use rune::{El, icon, row, text};
use sudoku_core::board::{Board, Digit};

use super::{
    controls::{CONTROL_HEIGHT, GAP, Look, press, surface},
    icons,
};
use crate::{
    cell::{SIDE, remaining},
    theme::{self, Palette},
};

const COLUMNS: f32 = 5.0;

/// `verb` says what a number does here.
pub fn keypad(board: &Board, selected: Digit, verb: &str, width: f32, colors: &Palette) -> El {
    let key_width = ((width - (COLUMNS - 1.0) * GAP) / COLUMNS).floor();
    let key = |name: String| {
        surface(name, Look::Outline, true, colors)
            .size(key_width, CONTROL_HEIGHT)
            .border(1.0, colors.line)
    };
    let digits = (1..=SIDE as u8)
        .zip(remaining(board))
        .filter_map(|(value, left)| Digit::new(value).ok().zip(Some(left)))
        .map(|(value, left)| {
            let chosen = value == selected;
            let color = match (chosen, left) {
                (true, _) => colors.pencil,
                (_, 0) => colors.ink_2,
                _ => colors.ink,
            };
            let count = text(left.to_string()).font(theme::META).color(colors.ink_2);
            let digit = key(format!("digit-{}", value.get()))
                .label(format!("{verb} {}, {left} remaining", value.get()))
                .on_press(press(move |state, tx| state.enter(value, tx)))
                .child(
                    text(value.get().to_string())
                        .font(theme::TIMER)
                        .color(color),
                )
                .children((left > 0).then(|| count.absolute(key_width - 16.0, 3.0)));
            match (chosen, left) {
                (true, _) => digit.fill(colors.pencil_soft).border(2.0, colors.pencil),
                (_, 0) => digit.fill(colors.peer),
                _ => digit,
            }
        });
    let erase = key("erase".into())
        .label("Erase cell")
        .on_press(press(|state, tx| state.enter(Digit::EMPTY, tx)))
        .child(icon(&icons::DELETE, 20.0).color(colors.ink));
    row()
        .key("keypad")
        .role("group")
        .label("Number pad")
        .w(width)
        .flex_wrap()
        .gap(GAP)
        .children(digits)
        .child(erase)
}
