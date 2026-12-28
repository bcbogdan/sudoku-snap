use rune::{El, Pixels, col, el, row, text};

use super::{
    Panel,
    board::{Board, board},
    controls::{Button, GAP, Look, alert, body, press},
    header::icon_button,
    icons,
    keypad::keypad,
};
use crate::{
    cell::all_cells,
    state::{ReviewPhoto, ReviewScreen, State, ZOOM_LEVELS},
    theme::{self, Palette},
};

pub fn review(screen: &ReviewScreen, sizes: Panel, colors: &Palette) -> El {
    let shown = Board {
        cells: all_cells().map(|index| screen.review.cell(index)).collect(),
        completed: false,
        read_only: false,
        replay: false,
    };
    row()
        .key("review")
        .gap(super::GAP)
        .items_start()
        .child(board(&shown, sizes.board, colors))
        .child(panel(screen, sizes, colors))
}

fn panel(screen: &ReviewScreen, sizes: Panel, colors: &Palette) -> El {
    let width = sizes.panel;
    let review = &screen.review;
    let selected = review.clues().get(review.selected());
    let hint = match (review.uncertain_count(), &screen.photo) {
        (0, _) => "Select a square, then use 1–9 or Delete. Your draft saves automatically.",
        (_, ReviewPhoto::None) => "Highlighted clues need review.",
        _ => "Highlighted clues need review. Compare them with your original photo.",
    };
    let base = col()
        .key("panel")
        .size(width, sizes.height)
        .gap(12.0)
        .child(body(&summary(screen), colors).key("clue-summary").w(width));
    let base = match &screen.problem {
        Some(problem) => base.child(alert("problem", problem, width, colors)),
        None => base.child(
            text(hint)
                .font(theme::SMALL)
                .color(colors.ink_2)
                .w(width)
                .wrap(),
        ),
    };
    base.children(photo(screen, width, colors))
        .child(keypad(review.clues(), selected, "Enter", width, colors))
        .child(
            Button::new("confirm", "Confirm clues & play")
                .then_icon(&icons::ARROW_RIGHT)
                .look(Look::Ink)
                .build(colors)
                .self_start()
                .on_press(press(State::finish_review)),
        )
}

fn summary(screen: &ReviewScreen) -> String {
    let count = screen.review.clues().clue_count();
    let clues = if count == 1 { "clue" } else { "clues" };
    let check = format!("{count} {clues} · Check the numbers before playing.");
    match screen.review.uncertain_count() {
        0 => check,
        1 => format!("{check} 1 cell needs review."),
        cells => format!("{check} {cells} cells need review."),
    }
}

fn photo(screen: &ReviewScreen, width: f32, colors: &Palette) -> Option<El> {
    let note = |message: &str| el().padding(12.0).child(body(message, colors));
    let content = match &screen.photo {
        ReviewPhoto::None => return None,
        ReviewPhoto::Loading(_) => note("Opening photo…"),
        ReviewPhoto::Failed => note("Could not open the original photo."),
        ReviewPhoto::Ready(pixels) => picture(pixels, (width - 2.0) * ZOOM_LEVELS[screen.zoom]),
    };
    let zoom = row()
        .items_center()
        .gap(GAP)
        .child(
            text(format!("Photo zoom · {}×", ZOOM_LEVELS[screen.zoom]))
                .font(theme::META)
                .color(colors.ink_2)
                .grow(1.0),
        )
        .child(
            icon_button(
                "zoom-out",
                "Zoom out",
                &icons::MINUS,
                screen.zoom > 0,
                colors,
            )
            .on_press(press(|state, tx| state.zoom_photo(-1, tx))),
        )
        .child(
            icon_button(
                "zoom-in",
                "Zoom in",
                &icons::PLUS,
                screen.zoom + 1 < ZOOM_LEVELS.len(),
                colors,
            )
            .on_press(press(|state, tx| state.zoom_photo(1, tx))),
        );
    let viewport = col()
        .key("photo")
        .role("region")
        .label("Original photo; scroll to inspect enlarged clues")
        .focusable(true)
        .w(width)
        .grow(1.0)
        .min_h(80.0)
        .radius(8.0)
        .border(1.0, colors.line)
        .fill(colors.card)
        .scroll_xy()
        .child(content);
    Some(
        col()
            .w(width)
            .grow(1.0)
            .gap(GAP)
            .child(zoom)
            .child(viewport),
    )
}

fn picture(pixels: &Pixels, width: f32) -> El {
    let (across, down) = pixels.size();
    let height = width * down as f32 / across.max(1) as f32;
    el().role("image")
        .label("Original Sudoku photo for comparing recognized clues")
        .size(width, height)
        .pixels(pixels)
}
