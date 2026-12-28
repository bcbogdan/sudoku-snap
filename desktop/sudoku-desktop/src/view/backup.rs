use rune::{El, ScrollSpec, col, row, text};

use super::{
    FOCUS_ROOM,
    controls::{Button, GAP, Look, alert, body, card, heading, progress},
};
use crate::{
    backup::text::{contents, file_size, restore_lines, step_label, warnings},
    dates::long_date,
    state::{Backup, CHANGED, State, cancelled, failed, share_done},
    theme::{self, Palette},
};

const MAX_WIDTH: f32 = 640.0;
const PADDING: f32 = 16.0;

pub fn backup(state: &State, empty: bool, width: f32, colors: &Palette) -> El {
    let width = (width - 2.0 * FOCUS_ROOM).min(MAX_WIDTH);
    let inner = width - 2.0 * PADDING - 2.0;
    let (title, detail) = if empty {
        (
            "Have a backup?",
            "Restore puzzles, photos and attempts from a file you saved earlier or on another \
             device.",
        )
    } else {
        (
            "Back up your puzzles",
            "Save every puzzle, photo and attempt in one file. Keep it somewhere safe, or \
             restore it on another device.",
        )
    };
    let backup = &state.backup;
    let idle = backup.work().is_none() && !matches!(backup, Backup::Opened { .. });
    let create = (!empty).then(|| {
        Button::new("create-backup", "Back up")
            .enabled(idle)
            .build(colors)
            .on_press(State::choose_backup_place)
    });
    let page = card(colors)
        .w(width)
        .gap(PADDING)
        .child(heading("heading", title, 1, theme::TITLE, colors))
        .child(body(detail, colors).w(inner))
        .child(
            row().gap(12.0).children(create).child(
                Button::new("open-backup", "Restore from a file")
                    .enabled(idle)
                    .build(colors)
                    .on_press(State::choose_backup),
            ),
        )
        .children(outcome(backup, inner, colors));
    col()
        // Its own key for each version, or the button in both would slide over the other one.
        .key(if empty { "restore-only" } else { "backup" })
        .w_full()
        .grow(1.0)
        .scroll(ScrollSpec::default())
        .child(col().padding(FOCUS_ROOM).child(page))
}

fn outcome(backup: &Backup, width: f32, colors: &Palette) -> Option<El> {
    let base = col()
        .key("outcome")
        .w(width)
        .gap(12.0)
        .child(rune::el().a11y_hidden().size(width, 1.0).fill(colors.line));
    let title = |title: &str| heading("outcome-title", title, 2, theme::CONTROL, colors);
    let line = |message: &str| body(message, colors).w(width);
    let close = |label| {
        Button::new("close-backup", label)
            .build(colors)
            .on_press(State::close_backup)
    };
    Some(match backup {
        Backup::Idle => return None,
        Backup::Working { progress: now, .. } => {
            let step = step_label(now.step);
            let share = share_done(now);
            base.child(line(step).key("step"))
                .child(
                    progress(share, width, colors.ink, colors)
                        .key("progress")
                        .role("progressbar")
                        .label(step)
                        .range_value((share * 100.0).round(), 0.0, 100.0),
                )
                .child(
                    row().key("choices").child(
                        Button::new("cancel-backup", "Cancel")
                            .build(colors)
                            .on_press(State::cancel_backup),
                    ),
                )
        }
        Backup::Made { made, path } => base
            .child(title("Your backup is saved"))
            .child(
                line(&format!(
                    "{} ({}).",
                    contents(&made.report),
                    file_size(made.size)
                ))
                .key("contents"),
            )
            .child(line(&format!("Saved as {}.", path.display())).key("backup-path"))
            .children(lines(&warnings(&made.report), width, colors))
            .child(row().key("choices").child(close("Close"))),
        Backup::Opened {
            preview, changed, ..
        } => {
            let nothing = preview.summary.changes_nothing();
            let made = format!("Made on {}.", long_date(preview.created_at));
            let (heading, made) = if nothing {
                let made = format!("{made} Everything in it is already here.");
                ("Nothing to restore", made)
            } else {
                ("Restore this backup?", made)
            };
            let restore = (!nothing).then(|| {
                Button::new("restore", "Restore")
                    .look(Look::Ink)
                    .build(colors)
                    .on_press(State::restore_backup)
            });
            base.child(title(heading))
                .children(changed.then(|| alert("changed", CHANGED, width, colors)))
                .child(line(&made).key("made"))
                .children(lines(&restore_lines(preview, false), width, colors))
                .child(row().gap(12.0).children(restore).child(close(if nothing {
                    "Close"
                } else {
                    "Cancel"
                })))
        }
        Backup::Restored(done) => base
            .child(title("Your backup is restored"))
            .children(lines(&restore_lines(done, true), width, colors))
            .child(row().key("choices").child(close("Close"))),
        Backup::Cancelled(work) => base.child(line(cancelled(*work)).key("cancelled")),
        Backup::Failed(work, message) => base
            .child(alert("problem", &failed(*work, message), width, colors))
            .child(row().key("choices").child(close("Close"))),
    })
}

fn lines(lines: &[String], width: f32, colors: &Palette) -> Option<El> {
    const BULLET: f32 = 16.0;
    let items = lines.iter().map(|line| {
        row()
            .role("listitem")
            .label(line.as_str())
            .items_start()
            .child(
                text("•")
                    .a11y_hidden()
                    .font(theme::BODY)
                    .color(colors.ink_2)
                    .w(BULLET),
            )
            .child(body(line, colors).a11y_hidden().w(width - BULLET))
    });
    (!lines.is_empty()).then(|| col().key("lines").role("list").gap(GAP).children(items))
}
