use rune::{El, SurfaceFit, Tx, col, el, row, text};
use sudoku_core::board::Digit;

use crate::{
    app::State,
    game::SIDE,
    photo::Photo,
    theme::{self, Palette},
};

const GAP: f32 = 8.0;
const CONTROL_HEIGHT: f32 = 44.0;
/// Room for two lines, so the controls below stay put.
const MESSAGE_HEIGHT: f32 = 64.0;
const RADIUS: f32 = 8.0;
const DISABLED_OPACITY: f32 = 0.45;
const PREVIEW_HEIGHT: f32 = 130.0;

pub fn panel(state: &State, width: f32, colors: &Palette) -> El {
    let half = (width - GAP) / 2.0;
    let game = &state.game;
    let tools = [
        toggle("notes", "Notes", game.notes_mode(), half, colors)
            .description("Shortcut: N")
            .on_press(press(State::toggle_notes)),
        toggle("check", "Check", game.check(), half, colors)
            .description("Marks and counts mistakes")
            .on_press(press(State::toggle_check)),
    ];
    let edits = if game.completed() {
        vec![button("restart", "Play again", width, colors).on_press(press(State::restart))]
    } else {
        vec![
            available(button("undo", "Undo", half, colors), game.can_undo())
                .on_press(press(State::undo)),
            button("erase", "Erase", half, colors).on_press(press(State::erase)),
        ]
    };
    let images = [
        button("open-image", "Open image…", half, colors).on_press(press(State::open_image)),
        button("paste-image", "Paste image", half, colors).on_press(press(State::paste_image)),
    ];
    col()
        .key("panel")
        .w(width)
        .gap(16.0)
        .child(message(state, colors))
        .child(keypad(state, width, colors))
        .child(controls("Tools", tools.into_iter().chain(edits)))
        .child(controls("Puzzle photo", images))
        .child(preview(&state.photo, width, colors))
}

/// A mouse click on a control clears focus, so hand the keyboard back to the board. A control
/// pressed from the keyboard keeps its focus.
fn press(action: impl Fn(&mut State, &mut Tx) + 'static) -> impl Fn(&mut State, &mut Tx) + 'static {
    move |state, tx| {
        action(state, tx);
        if tx.focused().is_none() {
            state.focus_board(false, tx);
        }
    }
}

fn message(state: &State, colors: &Palette) -> El {
    let (fill, color) = if state.game.completed() {
        (colors.completed_soft, colors.completed)
    } else {
        (colors.card, colors.ink)
    };
    el().min_h(MESSAGE_HEIGHT)
        .px(12.0)
        .py(GAP)
        .items_center()
        .radius(RADIUS)
        .fill(fill)
        .child(
            text(state.message.as_str())
                .key("message")
                .font(theme::BODY)
                .color(color)
                .grow(1.0)
                .wrap(),
        )
}

fn keypad(state: &State, width: f32, colors: &Palette) -> El {
    let key_width = (width - 2.0 * GAP) / 3.0;
    let verb = if state.game.notes_mode() {
        "Note"
    } else {
        "Enter"
    };
    let locked = state.game.completed();
    let keys = (1..=SIDE as u8)
        .zip(state.game.remaining())
        .filter_map(|(value, left)| Digit::new(value).ok().zip(Some(left)))
        .map(|(value, left)| {
            let key = control(format!("digit-{}", value.get()), key_width, colors);
            available(key, !locked)
                .label(format!("{verb} {}, {left} left", value.get()))
                .gap(GAP)
                .on_press(press(move |state, tx| state.enter(value, tx)))
                .child(
                    text(value.get().to_string())
                        .font(theme::TITLE.mono())
                        .color(colors.pencil),
                )
                .child(text(left.to_string()).font(theme::META).color(colors.ink_2))
        });
    controls("Numbers", keys)
}

fn controls(label: &str, children: impl IntoIterator<Item = El>) -> El {
    row()
        .role("group")
        .label(label)
        .flex_wrap()
        .gap(GAP)
        .children(children)
}

fn control(key: String, width: f32, colors: &Palette) -> El {
    row()
        .key(key)
        .role("button")
        .focusable(true)
        .size(width, CONTROL_HEIGHT)
        .center()
        .radius(RADIUS)
        .fill(colors.card)
        .border(1.0, colors.line)
        .hover_fill(colors.peer)
        .press_fill(colors.pencil_soft)
}

fn available(control: El, available: bool) -> El {
    control
        .disabled(!available)
        .opacity(if available { 1.0 } else { DISABLED_OPACITY })
}

fn button(key: &str, label: &str, width: f32, colors: &Palette) -> El {
    control(key.into(), width, colors)
        .label(label)
        .child(text(label).font(theme::CONTROL).color(colors.ink))
}

fn toggle(key: &str, label: &str, on: bool, width: f32, colors: &Palette) -> El {
    let color = if on { colors.pencil } else { colors.ink };
    let control = control(key.into(), width, colors)
        .role("switch")
        .label(label)
        .checked(on)
        .gap(GAP)
        .child(text(label).font(theme::CONTROL).color(color))
        .child(
            text(if on { "on" } else { "off" })
                .a11y_hidden()
                .font(theme::META)
                .color(color),
        );
    if on {
        control.fill(colors.pencil_soft).border(2.0, colors.pencil)
    } else {
        control
    }
}

fn preview(photo: &Photo, width: f32, colors: &Palette) -> El {
    let frame = el()
        .key("photo")
        .size(width, PREVIEW_HEIGHT)
        .center()
        .radius(RADIUS)
        .border(1.0, colors.line);
    let note = |message: &str| {
        text(message)
            .font(theme::BODY)
            .color(colors.ink_2)
            .max_w(width - 24.0)
            .wrap()
    };
    match photo {
        Photo::None => frame.child(note("No image open")),
        Photo::Loading(_) => frame.child(note("Opening image…")),
        Photo::Failed(message) => frame.child(note(message)),
        Photo::Ready { image, preview } => frame.fill(colors.card).child(
            el().role("image")
                .label(format!(
                    "Puzzle photo, {} by {} pixels",
                    image.width, image.height
                ))
                .size(width - 8.0, PREVIEW_HEIGHT - 8.0)
                .pixels_fit(preview, SurfaceFit::Fit),
        ),
    }
}
