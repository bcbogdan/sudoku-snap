//! Reads photos exactly as the app does and prints one JSON object per file, in the format of
//! the `scan` example in `crates/sudoku-scan`, so the two can be compared.
//!
//! `cargo run --release --example scan -- photo.jpg`

use std::{env, fs, ops::ControlFlow, time::Instant};

use serde_json::json;
use sudoku_desktop::photo::{Source, read};

fn main() {
    for path in env::args_os().skip(1) {
        // Linux only: restarts the peak, so each photo is measured alone.
        let _ = fs::write("/proc/self/clear_refs", "5");
        let before = memory("VmRSS:");
        let started = Instant::now();
        let result = read(Source::File(path.into()), |_| ControlFlow::Continue(()));
        let milliseconds = started.elapsed().as_millis();
        let added = memory("VmHWM:")
            .zip(before)
            .map(|(peak, before)| peak.saturating_sub(before));
        let mut line = match result {
            Ok(photo) => json!({
                "board": photo.clues.cells().as_slice(),
                "uncertain": photo.uncertain.iter().map(|cell| cell.get()).collect::<Vec<_>>(),
                "quarterTurns": photo.original.quarter_turns,
                "error": null,
            }),
            Err(error) => json!({ "board": null, "uncertain": [], "error": error.to_string() }),
        };
        line["milliseconds"] = json!(milliseconds);
        line["addedKilobytes"] = json!(added);
        println!("{line}");
    }
}

fn memory(field: &str) -> Option<u64> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find_map(|line| line.strip_prefix(field))?;
    line.trim().strip_suffix("kB")?.trim().parse().ok()
}
