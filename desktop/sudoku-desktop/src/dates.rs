//! Dates in the player's time zone, in an order no one can misread. Has no UI types.

use rune::LocalTime;

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

fn local(at: u64) -> LocalTime {
    LocalTime::at(i64::try_from(at).unwrap_or(i64::MAX))
}

fn month(time: &LocalTime) -> &'static str {
    MONTHS[(time.month as usize - 1) % 12]
}

/// For example "28 December 2026".
pub fn long_date(at: u64) -> String {
    long(&local(at))
}

fn long(time: &LocalTime) -> String {
    format!("{} {} {}", time.day, month(time), time.year)
}

/// For example "28 Dec 2026, 09:05".
pub fn date_and_time(at: u64) -> String {
    short(&local(at))
}

fn short(time: &LocalTime) -> String {
    let LocalTime {
        year,
        day,
        hour,
        minute,
        ..
    } = time;
    format!("{day} {} {year}, {hour:02}:{minute:02}", &month(time)[..3])
}

/// Uses the player's own date, which is the one they will look for.
pub fn backup_file_name(at: u64) -> String {
    let LocalTime {
        year, month, day, ..
    } = local(at);
    format!("sudoku-snap-{year}-{month:02}-{day:02}.sudokubackup")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_spelled_out() {
        let time = LocalTime::at_offset(1_798_448_700_000, 3_600);
        assert_eq!(long(&time), "28 December 2026");
        assert_eq!(short(&time), "28 Dec 2026, 10:05");
        assert!(backup_file_name(1_798_448_700_000).starts_with("sudoku-snap-2026-12-2"));
        assert_eq!(long_date(u64::MAX).split(' ').count(), 3);
    }
}
