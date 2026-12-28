use rune::{El, ScrollSpec, Tx, col, el, icon, row, text};
use sudoku_core::difficulty::Difficulty;

use super::{
    FOCUS_ROOM,
    controls::{Button, GAP, alert, body, card, choice, heading},
    icons,
};
use crate::{
    keys::Command,
    puzzles::{difficulty_description, difficulty_label},
    state::{CreateScreen, State, Task},
    theme::{self, Palette},
};

const COLUMN_GAP: f32 = 24.0;
const PADDING: f32 = 16.0;

pub fn create(screen: &CreateScreen, width: f32, colors: &Palette) -> El {
    let half = ((width - 2.0 * FOCUS_ROOM - COLUMN_GAP) / 2.0).floor();
    col()
        .key("create")
        .w_full()
        .grow(1.0)
        .scroll(ScrollSpec::default())
        .child(
            col()
                .padding(FOCUS_ROOM)
                .gap(PADDING)
                .child(heading(
                    "heading",
                    "A new puzzle.",
                    1,
                    theme::HEADING,
                    colors,
                ))
                .child(body(
                    "Start with a photo, enter the clues yourself, or have one made.",
                    colors,
                ))
                .child(
                    row()
                        .gap(COLUMN_GAP)
                        .items_start()
                        .child(add(screen, half, colors))
                        .child(
                            col()
                                .w(half)
                                .gap(COLUMN_GAP)
                                .child(generate(screen, half, colors))
                                .child(tips(half, colors)),
                        ),
                ),
        )
}

fn add(screen: &CreateScreen, width: f32, colors: &Palette) -> El {
    let idle = screen.running().is_none();
    let reading = screen.running() == Some(Task::Add);
    let buttons = row()
        .flex_wrap()
        .gap(GAP)
        .children(reading.then(|| {
            Button::new("cancel-photo", "Cancel reading")
                .build(colors)
                .on_press(State::cancel_job)
        }))
        .child(
            Button::new("paste-image", "Paste image")
                .icon(&icons::COPY)
                .enabled(idle)
                .build(colors)
                .on_press(State::paste_photo),
        )
        .child(
            Button::new("by-hand", "Enter clues by hand")
                .icon(&icons::PENCIL)
                .enabled(idle)
                .build(colors)
                .on_press(State::create_by_hand),
        )
        .child(
            Button::new("open-link", "Open a link")
                .icon(&icons::ARROW_RIGHT)
                .enabled(idle)
                .build(colors)
                .on_press(State::ask_for_link),
        );
    col()
        .w(width)
        .gap(12.0)
        .child(drop_zone(screen, width, colors))
        .children(notice(screen, Task::Add, width, colors))
        .child(buttons)
        .child(
            text("Photos are processed and saved on your device.")
                .font(theme::SMALL)
                .color(colors.ink_2),
        )
}

fn drop_zone(screen: &CreateScreen, width: f32, colors: &Palette) -> El {
    let idle = screen.running().is_none();
    let reading = screen.running() == Some(Task::Add);
    let failed = screen
        .notice
        .as_ref()
        .is_some_and(|notice| notice.failed && notice.task == Task::Add);
    let label = if reading {
        "Reading your photo…"
    } else if screen.dragging {
        "Drop to add"
    } else {
        "Choose a Sudoku photo"
    };
    let (disc, mark) = if failed {
        (colors.mistake_soft, colors.mistake)
    } else {
        (colors.flash, theme::on_flash())
    };
    let zone = col()
        .key("choose-photo")
        .role("button")
        .label(label)
        .description("Or drop or paste an image up to 20 MB")
        .busy(reading)
        .focusable(true)
        .disabled(!idle)
        .on_press(|state: &mut State, tx: &mut Tx| state.run(Command::OpenPhoto, tx))
        .size(width, 248.0)
        .center()
        .gap(12.0)
        .radius(20.0)
        .child(
            el().size(64.0, 64.0)
                .radius(32.0)
                .center()
                .fill(disc)
                .child(icon(&icons::CAMERA, 32.0).color(mark)),
        )
        .child(text(label).font(theme::TITLE).color(colors.ink))
        .child(body("or drop or paste an image up to 20 MB", colors).a11y_hidden());
    if screen.dragging {
        zone.fill(colors.flash_soft).border(2.0, colors.ink)
    } else {
        let zone = zone
            .fill(colors.card)
            .border(1.0, colors.ink_2)
            .border_dash(4.0, 4.0);
        if idle {
            zone.hover_fill(colors.peer)
        } else {
            zone
        }
    }
}

fn notice(screen: &CreateScreen, task: Task, width: f32, colors: &Palette) -> Option<El> {
    let notice = screen.notice.as_ref().filter(|it| it.task == task)?;
    Some(if notice.failed {
        alert("notice", &notice.message, width, colors)
    } else {
        body(&notice.message, colors).key("notice").w(width)
    })
}

fn generate(screen: &CreateScreen, width: f32, colors: &Palette) -> El {
    let idle = screen.running().is_none();
    let inner = width - 2.0 * PADDING;
    let pill = (inner - GAP) / 2.0;
    let levels = Difficulty::ALL.map(|level| {
        let name = difficulty_label(level);
        let chosen = screen.difficulty == level;
        choice(name.into(), name, chosen, idle, colors)
            .role("radio")
            .checked(chosen)
            .description(difficulty_description(level))
            .w(pill)
            .on_press(move |state: &mut State| state.set_difficulty(level))
    });
    let actions = row()
        .gap(12.0)
        .child(
            Button::new("generate", "Make a puzzle")
                .then_icon(&icons::ARROW_RIGHT)
                .enabled(idle)
                .build(colors)
                .on_press(State::generate),
        )
        .children((screen.running() == Some(Task::Generate)).then(|| {
            Button::new("cancel-generate", "Cancel")
                .build(colors)
                .on_press(State::cancel_job)
        }));
    card(colors)
        .role("region")
        .label("No puzzle to hand?")
        .w(width)
        .gap(12.0)
        .child(heading(
            "generate-heading",
            "No puzzle to hand?",
            2,
            theme::CONTROL,
            colors,
        ))
        .child(
            row()
                .key("difficulty")
                .role("radiogroup")
                .label("Difficulty")
                .focus_group()
                .w(inner)
                .flex_wrap()
                .gap(GAP)
                .children(levels),
        )
        .child(
            body(difficulty_description(screen.difficulty), colors)
                .w(inner)
                .h(48.0),
        )
        .child(actions)
        .children(notice(screen, Task::Generate, inner, colors))
}

fn tips(width: f32, colors: &Palette) -> El {
    let inner = width - 2.0 * PADDING;
    let tip = |message: &str| {
        row()
            .gap(12.0)
            .items_start()
            .child(icon(&icons::CHECK, 20.0).color(colors.pencil))
            .child(body(message, colors).w(inner - 32.0))
    };
    card(colors)
        .w(width)
        .gap(GAP)
        .child(heading(
            "tips-heading",
            "For the best scan",
            2,
            theme::CONTROL,
            colors,
        ))
        .child(tip("Include the whole board, straight on."))
        .child(tip("Use even light, without glare on the page."))
}
