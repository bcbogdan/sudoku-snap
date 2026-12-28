use rune::{El, ScrollSpec, Tx, col, icon, row, text};
use sudoku_core::record::PuzzleStatus;
use sudoku_store::LibraryEntry;

use super::{
    FOCUS_ROOM,
    controls::{BadgeKind, Button, GAP, Look, alert, badge, body, choice, heading},
    icons,
    preview::preview,
};
use crate::{
    keys::Command,
    state::{Filter, LibraryScreen, Screen, State},
    theme::{self, Palette},
};

const CARD_WIDTH: f32 = 224.0;
const CARD_PADDING: f32 = 8.0;
const CARD_HEIGHT: f32 = 348.0;
const CARD_GAP: f32 = 16.0;

pub fn library(state: &State, screen: &LibraryScreen, width: f32, colors: &Palette) -> El {
    let entries = &screen.library.entries;
    let top = row()
        .w_full()
        .items_center()
        .justify_between()
        .child(heading("heading", "My puzzles", 1, theme::HEADING, colors))
        .child(
            Button::new("new-puzzle", "New puzzle")
                .icon(&icons::PLUS)
                .look(Look::Ink)
                .build(colors)
                .on_press(|state: &mut State, tx: &mut Tx| state.run(Command::NewPuzzle, tx)),
        );
    let page = col()
        .key("library")
        .w_full()
        .grow(1.0)
        .gap(16.0)
        .child(top)
        .child(summary(screen, colors))
        .children(
            screen
                .problem
                .as_ref()
                .map(|problem| alert("problem", problem, width, colors)),
        )
        .child(filters(screen, colors));
    let page = if entries.is_empty() {
        page.child(empty(colors))
    } else if screen.shown.is_empty() {
        page.child(nothing_shown(screen.filter, colors))
    } else {
        page.child(cards(screen, colors))
    };
    let backup = if entries.is_empty() {
        "Restore a backup"
    } else {
        "Back up or restore"
    };
    page.child(
        row()
            .w_full()
            .gap(16.0)
            .items_center()
            .justify_between()
            .child(
                text(storage_note(state, screen))
                    .key("storage-note")
                    .font(theme::SMALL)
                    .color(colors.ink_2)
                    .max_lines(2)
                    .shrink(),
            )
            .child(
                Button::new("backup", backup)
                    .look(Look::Quiet)
                    .build(colors)
                    .on_press(State::show_backup),
            ),
    )
}

fn storage_note(state: &State, screen: &LibraryScreen) -> String {
    let place = state.data_folder().unwrap_or_else(|| "memory".into());
    let note = format!("Saved on this computer in {place}.");
    match screen.library.unreadable {
        0 => note,
        1 => format!("{note} 1 damaged puzzle is not shown."),
        count => format!("{note} {count} damaged puzzles are not shown."),
    }
}

fn summary(screen: &LibraryScreen, colors: &Palette) -> El {
    let noun = |count| if count == 1 { "puzzle" } else { "puzzles" };
    let all = screen.count(Filter::All);
    let completed = screen.count(Filter::Completed);
    body(
        &format!(
            "{all} {} · {completed} {} completed",
            noun(all),
            noun(completed)
        ),
        colors,
    )
    .key("summary")
}

fn filters(screen: &LibraryScreen, colors: &Palette) -> El {
    let choices = Filter::ALL.map(|filter| {
        let chosen = screen.filter == filter;
        let count = screen.count(filter);
        let noun = if count == 1 { "puzzle" } else { "puzzles" };
        let color = if chosen { colors.card } else { colors.ink_2 };
        choice(filter.label().into(), filter.label(), chosen, true, colors)
            .role("button")
            .checked(chosen)
            .label(format!("{}, {count} {noun}", filter.label()))
            .on_press(move |state: &mut State, tx: &mut Tx| state.set_filter(filter, tx))
            .child(text(count.to_string()).font(theme::META).color(color))
    });
    row()
        .role("group")
        .label("Filter puzzles")
        .gap(GAP)
        .children(choices)
}

fn cards(screen: &LibraryScreen, colors: &Palette) -> El {
    let colors = *colors;
    col()
        .key("puzzles-scroll")
        .grow(1.0)
        .w_full()
        .scroll(ScrollSpec::default())
        .child(
            col()
                .key("puzzles")
                .role("list")
                .label("Puzzles")
                .padding(FOCUS_ROOM)
                .w_full()
                .gap(CARD_GAP)
                .virtual_grid(
                    screen.shown.len(),
                    (CARD_WIDTH, CARD_HEIGHT),
                    |state: &State, place| match entry(state, place) {
                        Some(entry) => entry.puzzle.id.as_str().into(),
                        None => place.to_string().into(),
                    },
                    move |state: &State, place| match entry(state, place) {
                        Some(entry) => card(entry, &colors),
                        None => rune::el(),
                    },
                ),
        )
}

fn entry(state: &State, place: usize) -> Option<&LibraryEntry> {
    match &state.screen {
        Screen::Library(screen) => screen.entry(place),
        _ => None,
    }
}

fn card(entry: &LibraryEntry, colors: &Palette) -> El {
    let puzzle = &entry.puzzle;
    let completed = entry.completed_count();
    let attempts = entry.attempts.len();
    let status = status(entry);
    let kind = match &entry.preview {
        _ if puzzle.status == PuzzleStatus::Draft => BadgeKind::Draft,
        Some(preview) if !preview.completed => BadgeKind::InProgress,
        _ if completed == 0 => BadgeKind::Neutral,
        _ => BadgeKind::Completed,
    };
    let clue_count = puzzle.clues.clue_count();
    let clues = if clue_count == 1 { "clue" } else { "clues" };
    let noun = if attempts == 1 { "attempt" } else { "attempts" };
    let meta = format!("{clue_count} {clues} · {attempts} {noun}");
    let mut name = format!(
        "{}, {status}, {clue_count} {clues}, {attempts} {noun}",
        puzzle.name
    );
    if entry.damaged() {
        name.push_str(", latest attempt can’t be read");
    }
    let (board, done) = match &entry.preview {
        Some(preview) => (&preview.board, preview.completed),
        None => (&puzzle.clues, false),
    };
    let room = CARD_WIDTH - 2.0 * CARD_PADDING;
    let id = puzzle.id.clone();
    col()
        .key(puzzle.id.clone())
        .role("button")
        .label(name)
        .focusable(true)
        .size(CARD_WIDTH, CARD_HEIGHT)
        .padding(CARD_PADDING)
        .gap(GAP)
        .radius(20.0)
        .fill(colors.card)
        .border(1.0, colors.line)
        .hover_fill(colors.peer)
        .press_fill(colors.pencil_soft)
        .on_press(move |state: &mut State, tx: &mut Tx| state.open_puzzle(&id, tx))
        .child(
            preview(&puzzle.clues, board, done, room, colors)
                .radius(12.0)
                .self_center(),
        )
        .child(
            text(puzzle.name.as_str())
                .font(theme::CONTROL)
                .color(colors.ink)
                .w(room)
                .h(48.0)
                .wrap()
                .max_lines(2),
        )
        .child(row().child(badge(kind, &status, colors)))
        .child(if entry.damaged() {
            row()
                .gap(4.0)
                .items_center()
                .child(icon(&icons::ALERT, 16.0).color(colors.mistake))
                .child(
                    text("Latest attempt can’t be read")
                        .font(theme::SMALL)
                        .color(colors.mistake),
                )
        } else {
            text(meta).font(theme::SMALL).color(colors.ink_2)
        })
}

/// Progress on the attempt the card opens, or how often the puzzle was solved.
fn status(entry: &LibraryEntry) -> String {
    if entry.puzzle.status == PuzzleStatus::Draft {
        return "Draft".into();
    }
    match &entry.preview {
        Some(preview) if !preview.completed => {
            let clues = entry.puzzle.clues.clue_count();
            let (filled, total) = (preview.board.clue_count() - clues, 81 - clues);
            format!("{filled} of {total} filled")
        }
        _ => format!("{} completed", entry.completed_count()),
    }
}

fn empty(colors: &Palette) -> El {
    message(
        "A place for every puzzle.",
        "Choose a photo or enter clues to start your collection.",
        colors,
    )
    .child(
        Button::new("create-first", "Create a puzzle")
            .look(Look::Ink)
            .build(colors)
            .on_press(|state: &mut State, tx: &mut Tx| state.run(Command::NewPuzzle, tx)),
    )
}

fn nothing_shown(filter: Filter, colors: &Palette) -> El {
    match filter {
        Filter::Completed => message(
            "No completed puzzles yet.",
            "Completed puzzles will appear here after you finish an attempt.",
            colors,
        ),
        _ => message(
            "No puzzles in progress yet.",
            "Start an attempt on a ready puzzle to see it here.",
            colors,
        ),
    }
}

fn message(title: &str, detail: &str, colors: &Palette) -> El {
    col()
        .key("empty")
        .w_full()
        .grow(1.0)
        .center()
        .gap(12.0)
        .child(heading("empty-title", title, 2, theme::TITLE, colors))
        .child(body(detail, colors))
}
