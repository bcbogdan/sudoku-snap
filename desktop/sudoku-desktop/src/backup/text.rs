//! The web app's words for backups, from `lib/backup-text.ts`.

use sudoku_core::backup::Summary;
use sudoku_store::backup::{BackupReport, RestorePreview, Step};

pub fn step_label(step: Step) -> &'static str {
    match step {
        Step::ReadingPuzzles => "Reading your puzzles…",
        Step::AddingPhotos => "Adding your photos…",
        Step::CheckingFile => "Checking the backup…",
        Step::SavingPuzzles => "Saving your puzzles…",
        Step::SavingAttempts => "Saving your attempts…",
    }
}

fn number(value: u64) -> String {
    let digits = value.to_string();
    let mut grouped = String::new();
    for (place, digit) in digits.chars().enumerate() {
        if place > 0 && (digits.len() - place).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

fn count(value: u64, noun: &str) -> String {
    let plural = if value == 1 { "" } else { "s" };
    format!("{} {noun}{plural}", number(value))
}

pub fn puzzles(value: u64) -> String {
    count(value, "puzzle")
}

pub fn attempts(value: u64) -> String {
    count(value, "attempt")
}

fn both(puzzle_count: u64, attempt_count: u64) -> String {
    match (puzzle_count, attempt_count) {
        (_, 0) => puzzles(puzzle_count),
        (0, _) => attempts(attempt_count),
        _ => format!("{} and {}", puzzles(puzzle_count), attempts(attempt_count)),
    }
}

pub fn file_size(bytes: u64) -> String {
    match bytes {
        0..1_000 => count(bytes, "byte"),
        1_000..1_000_000 => format!("{} KB", (bytes + 500) / 1_000),
        1_000_000..10_000_000 => {
            let tenths = (bytes + 50_000) / 100_000;
            format!("{}.{} MB", tenths / 10, tenths % 10)
        }
        _ => format!("{} MB", (bytes + 500_000) / 1_000_000),
    }
}

pub fn contents(report: &BackupReport) -> String {
    let mut contents = format!("{}, {}", puzzles(report.puzzles), attempts(report.attempts));
    if report.photos > 0 {
        contents.push_str(&format!(", {}", count(report.photos, "photo")));
    }
    contents
}

fn pick(value: u64, one: &'static str, many: &'static str) -> &'static str {
    if value == 1 { one } else { many }
}

pub fn warnings(report: &BackupReport) -> Vec<String> {
    let BackupReport {
        damaged,
        unreadable,
        photos_left_out,
        ..
    } = *report;
    let mut warnings = Vec::new();
    if damaged > 0 {
        warnings.push(format!(
            "{} with damaged moves {} in the backup as saved. You can replay {} after restoring, \
             but not continue.",
            attempts(damaged),
            pick(damaged, "is", "are"),
            pick(damaged, "it", "them"),
        ));
    }
    if unreadable > 0 {
        warnings.push(format!(
            "{} {} too damaged to restore. What is left is in the file, in case it can be \
             repaired later.",
            count(unreadable, "record"),
            pick(unreadable, "is", "are"),
        ));
    }
    if photos_left_out > 0 {
        warnings.push(format!(
            "{} could not be read and {} not in the backup. The clues are.",
            count(photos_left_out, "photo"),
            pick(photos_left_out, "is", "are"),
        ));
    }
    warnings
}

/// Reads as what will happen before restoring, and as what happened after it.
pub fn restore_lines(preview: &RestorePreview, done: bool) -> Vec<String> {
    let Summary {
        puzzles_added,
        puzzles_beside,
        puzzles_present,
        puzzles_renamed,
        attempts_added,
        attempts_beside,
        attempts_extended,
        attempts_present,
    } = preview.summary;
    let [added, added_attempts] = [puzzles_added, attempts_added].map(|count| count as u64);
    let [beside, beside_attempts] = [puzzles_beside, attempts_beside].map(|count| count as u64);
    let [present, present_attempts] = [puzzles_present, attempts_present].map(|count| count as u64);
    let [extended, renamed] = [attempts_extended, puzzles_renamed].map(|count| count as u64);
    let [damaged, unreadable] = [preview.damaged, preview.unreadable].map(|count| count as u64);
    let were = |value| match done {
        true => pick(value, "was", "were"),
        false => "will be",
    };
    let mut lines = Vec::new();
    if added + added_attempts > 0 {
        lines.push(format!(
            "{} {} added.",
            both(added, added_attempts),
            were(added + added_attempts)
        ));
    }
    if extended > 0 {
        lines.push(format!(
            "{} went further in the backup. The later moves {} added.",
            attempts(extended),
            were(2)
        ));
    }
    if beside_attempts > 0 {
        lines.push(format!(
            "{} continued differently here. The {} from the backup {} added separately.",
            attempts(beside_attempts),
            pick(beside_attempts, "one", "ones"),
            were(beside_attempts)
        ));
    }
    if beside > 0 {
        lines.push(format!(
            "{} changed here since the backup. The {} from the backup {} added separately.",
            puzzles(beside),
            pick(beside, "one", "ones"),
            were(beside)
        ));
    }
    if present + present_attempts > 0 {
        lines.push(format!(
            "{} already here {} as {}.",
            both(present, present_attempts),
            if done { "stayed" } else { "will stay" },
            pick(present + present_attempts, "it is", "they are")
        ));
    }
    if renamed > 0 {
        lines.push(format!(
            "{} {} another name in the backup. The name here {} kept.",
            puzzles(renamed),
            pick(renamed, "has", "have"),
            if done { "was" } else { "will be" }
        ));
    }
    if damaged > 0 {
        lines.push(format!(
            "{} in the backup {} damaged moves. You can replay {}, but not continue.",
            attempts(damaged),
            pick(damaged, "has", "have"),
            pick(damaged, "it", "them")
        ));
    }
    if unreadable > 0 {
        lines.push(format!(
            "{} in the backup {} too damaged to restore. Keep the file in case {} can be \
             repaired later.",
            count(unreadable, "record"),
            pick(unreadable, "is", "are"),
            pick(unreadable, "it", "they")
        ));
    }
    lines
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    /// Written by `lib/backup-text.ts`, for one and for several of everything.
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct WebText {
        sizes: Vec<(u64, String)>,
        contents: Vec<String>,
        warnings: Vec<Vec<String>>,
        before: Vec<Vec<String>>,
        after: Vec<Vec<String>>,
    }

    #[test]
    fn the_words_are_the_web_apps() {
        let web = include_str!("../../tests/fixtures/web-backup-text.json");
        let web: WebText = serde_json::from_str(web).unwrap();
        for (bytes, label) in web.sizes {
            assert_eq!(file_size(bytes), label, "{bytes}");
        }
        for (place, value) in [0, 1, 2, 1_234].into_iter().enumerate() {
            let report = BackupReport {
                puzzles: value,
                attempts: value,
                photos: value,
                damaged: value,
                unreadable: value,
                photos_left_out: value,
            };
            assert_eq!(contents(&report), web.contents[place]);
            assert_eq!(warnings(&report), web.warnings[place]);
            let value = value as usize;
            let summary = Summary {
                puzzles_added: value,
                puzzles_beside: value,
                puzzles_present: value,
                puzzles_renamed: value,
                attempts_added: value,
                attempts_beside: value,
                attempts_extended: value,
                attempts_present: value,
            };
            let preview = RestorePreview {
                created_at: 0,
                damaged: value,
                unreadable: value,
                summary,
            };
            assert_eq!(restore_lines(&preview, false), web.before[place]);
            assert_eq!(restore_lines(&preview, true), web.after[place]);
        }
    }
}
