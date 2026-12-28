use rune::{El, ScrollSpec, Tx, col, el, icon, row, text};

use super::{
    FOCUS_ROOM,
    controls::{BadgeKind, Button, GAP, Look, alert, badge, body, heading, progress},
    icons,
    preview::preview,
};
use crate::{
    attempts::{AttemptResult, AttemptRow, Attempts},
    dates::date_and_time,
    game::time_label,
    state::{DetailsScreen, State},
    theme::{self, Palette},
};

const PREVIEW: f32 = 180.0;
const MAX_WIDTH: f32 = 880.0;
const NUMBER: f32 = 44.0;
const ROW_PADDING: f32 = 12.0;
const RESULT: f32 = 140.0;
const UNKNOWN: &str = "—";

pub fn details(screen: &DetailsScreen, width: f32, colors: &Palette) -> El {
    let width = (width - 2.0 * FOCUS_ROOM).min(MAX_WIDTH);
    let problem = screen.problem.as_ref();
    let page = col()
        .padding(FOCUS_ROOM)
        .w(width + 2.0 * FOCUS_ROOM)
        .gap(24.0)
        .children(problem.map(|problem| alert("problem", problem, width, colors)))
        .child(overview(screen, width, colors))
        .child(primary_actions(&screen.attempts, colors))
        .child(statistics(&screen.attempts, width, colors))
        .child(attempts(&screen.attempts, width, colors))
        .child(
            row()
                .role("group")
                .label("Puzzle actions")
                .gap(GAP)
                .child(
                    Button::new("share", "Share puzzle")
                        .icon(&icons::COPY)
                        .build(colors)
                        .on_press(State::share),
                )
                .child(
                    Button::new("remove", "Remove puzzle")
                        .icon(&icons::DELETE)
                        .look(Look::Quiet)
                        .build(colors)
                        .on_press(State::ask_to_remove),
                ),
        );
    col()
        .key("details")
        .w_full()
        .grow(1.0)
        .scroll(ScrollSpec::default())
        .child(page)
}

fn overview(screen: &DetailsScreen, width: f32, colors: &Palette) -> El {
    let record = screen.puzzle.record();
    let shown = screen.attempts.to_show();
    let board = shown.map_or(&record.clues, |result| &result.board);
    let done = shown.is_some_and(|result| result.completed);
    let clues = record.clues.clue_count();
    let noun = if clues == 1 { "clue" } else { "clues" };
    let completed = screen.attempts.completed_count();
    let finished = if completed == 1 {
        "attempt"
    } else {
        "attempts"
    };
    let kind = match completed {
        0 => BadgeKind::Neutral,
        _ => BadgeKind::Completed,
    };
    let room = width - PREVIEW - super::GAP;
    row()
        .gap(super::GAP)
        .items_start()
        .child(preview(&record.clues, board, done, PREVIEW, colors))
        .child(
            col()
                .w(room)
                .gap(GAP)
                .child(
                    text(date_and_time(record.created_at))
                        .font(theme::META)
                        .color(colors.ink_2),
                )
                .child(
                    row()
                        .w(room)
                        .gap(GAP)
                        .items_center()
                        .child(
                            heading("title", &record.name, 1, theme::HEADING, colors)
                                .max_lines(2)
                                .shrink(),
                        )
                        .child(super::header::rename_button(colors)),
                )
                .child(body(&format!("{clues} original {noun}"), colors))
                .child(row().child(badge(
                    kind,
                    &format!("{completed} {finished} completed"),
                    colors,
                ))),
        )
}

fn primary_actions(attempts: &Attempts, colors: &Palette) -> El {
    let go_on = attempts.to_continue().map(|attempt| {
        let id = attempt.id.clone();
        Button::new("continue", &format!("Continue attempt {}", attempt.number))
            .then_icon(&icons::ARROW_RIGHT)
            .look(Look::Ink)
            .build(colors)
            .on_press(move |state: &mut State, tx: &mut Tx| state.open_attempt(&id, tx))
    });
    row().gap(GAP).children(go_on).child(
        Button::new("new-attempt", "New attempt")
            .icon(&icons::PLUS)
            .look(Look::Flash)
            .build(colors)
            .on_press(State::start_new_attempt),
    )
}

fn statistics(attempts: &Attempts, width: f32, colors: &Palette) -> El {
    let time = |time: Option<u64>| time.map_or_else(|| UNKNOWN.into(), time_label);
    let facts = [
        ("Attempts", attempts.rows.len().to_string()),
        ("Best time", time(attempts.best_ms())),
        ("Time played", time(attempts.total_ms())),
    ];
    let each = ((width - 2.0 * GAP) / 3.0).floor();
    let boxes = facts.map(|(name, value)| {
        let spoken = if value == UNKNOWN { "unknown" } else { &value };
        col()
            .role("group")
            .label(format!("{name}: {spoken}"))
            .w(each)
            .gap(4.0)
            .padding(ROW_PADDING)
            .radius(14.0)
            .fill(colors.card)
            .border(1.0, colors.line)
            .child(
                text(name)
                    .a11y_hidden()
                    .font(theme::META)
                    .color(colors.ink_2),
            )
            .child(
                text(value)
                    .a11y_hidden()
                    .font(theme::TIMER)
                    .color(colors.ink),
            )
    });
    row()
        .key("statistics")
        .role("group")
        .label("Attempt statistics")
        .gap(GAP)
        .children(boxes)
}

fn attempts(attempts: &Attempts, width: f32, colors: &Palette) -> El {
    let page = col().w(width).gap(12.0).child(heading(
        "attempts-heading",
        "Attempts",
        2,
        theme::TITLE,
        colors,
    ));
    let page = if attempts.rows.is_empty() {
        page.child(body(
            "No attempts yet. Start a fresh one whenever you’re ready.",
            colors,
        ))
    } else {
        let rows = attempts.rows.iter().map(|it| attempt(it, width, colors));
        page.child(
            col()
                .key("attempts")
                .role("list")
                .label("Attempts")
                .w(width)
                .gap(GAP)
                .children(rows),
        )
    };
    page.child(
        text(
            "Time counts only while the attempt is open in the active window. Completed attempts \
             can still be replayed.",
        )
        .font(theme::SMALL)
        .color(colors.ink_2)
        .w(width)
        .wrap(),
    )
}

fn attempt(attempt: &AttemptRow, width: f32, colors: &Palette) -> El {
    let title = format!("Attempt {}", attempt.number);
    let started = format!("Started {}", date_and_time(attempt.started_at));
    let inner = width - 2.0 * ROW_PADDING - 2.0;
    let room = inner - NUMBER - RESULT - 2.0 * ROW_PADDING;
    let number = el()
        .a11y_hidden()
        .size(NUMBER, NUMBER)
        .center()
        .radius(14.0)
        .fill(colors.paper)
        .child(
            text(attempt.number.to_string())
                .font(theme::BRAND)
                .color(colors.ink),
        );
    let meta = |line: &str| {
        text(line)
            .font(theme::META)
            .color(colors.ink_2)
            .w(room)
            .wrap()
    };
    let words = col()
        .w(room)
        .gap(4.0)
        .child(text(title.as_str()).font(theme::CONTROL).color(colors.ink));
    let base = col()
        .key(format!("attempt-{}", attempt.number))
        .w(width)
        .gap(GAP)
        .padding(ROW_PADDING)
        .radius(14.0)
        .fill(colors.card)
        .border(1.0, colors.line);
    let top = row().w(inner).gap(ROW_PADDING).items_center().child(number);

    let Some(result) = &attempt.result else {
        let problem = "Saved moves are damaged, so this attempt can’t be opened.";
        return base
            .role("group")
            .label(format!("{title}. {started}. {problem}"))
            .child(
                top.child(
                    words
                        .child(meta(&started))
                        .child(meta(problem))
                        .a11y_hidden(),
                ),
            );
    };
    let AttemptResult {
        completed,
        whole,
        moves,
        mistakes,
        filled,
        to_fill,
        elapsed_ms,
        ..
    } = *result;
    let played = format!("{moves} {}", if moves == 1 { "move" } else { "moves" });
    let place = format!("{filled} of {to_fill} squares filled");
    let status = if completed {
        "Completed"
    } else {
        "In progress"
    };
    let warning = "Saved moves are damaged. You can replay this attempt, but not continue.";
    let mut name = format!("{title}, {status}");
    if let Some(elapsed) = elapsed_ms {
        name.push_str(&format!(", {}", time_label(elapsed)));
    }
    name.push_str(&format!(
        ", {started}, Mistakes {mistakes}, {played}, {place}"
    ));
    if !whole {
        name.push_str(&format!(". {warning}"));
    }
    let time = match elapsed_ms {
        Some(elapsed) => row()
            .child(icon(&icons::CLOCK, 16.0).color(colors.ink))
            .child(
                text(time_label(elapsed))
                    .font(theme::META)
                    .color(colors.ink),
            ),
        None => row()
            .child(
                text(if completed { "View moves" } else { "Resume" })
                    .font(theme::META)
                    .color(colors.ink),
            )
            .child(icon(&icons::ARROW_RIGHT, 16.0).color(colors.ink)),
    };
    let (kind, bar) = match completed {
        true => (BadgeKind::Completed, colors.completed),
        false => (BadgeKind::InProgress, colors.pencil),
    };
    let words = words
        .child(meta(&format!("{started} · Mistakes {mistakes}")))
        .child(meta(&format!("{played} · {place}")))
        .children((!whole).then(|| meta(warning).color(colors.mistake)));
    let share = filled as f64 / to_fill.max(1) as f64;
    let id = attempt.id.clone();
    base.role("button")
        .label(name)
        .focusable(true)
        .hover_fill(colors.peer)
        .press_fill(colors.pencil_soft)
        .on_press(move |state: &mut State, tx: &mut Tx| state.open_attempt(&id, tx))
        .child(
            top.child(words).child(
                col()
                    .w(RESULT)
                    .gap(GAP)
                    .items_end()
                    .child(time.gap(4.0).items_center())
                    .child(badge(kind, status, colors)),
            ),
        )
        .child(progress(share, inner, bar, colors).a11y_hidden())
}
