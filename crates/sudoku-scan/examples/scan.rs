//! Scans image files and prints one JSON object per file.
//!
//! `cargo run --release -p sudoku-scan --example scan -- photo.png`

use std::error::Error;
use std::ops::ControlFlow;
use std::time::Instant;
use std::{env, fs};

use image::{DynamicImage, ImageDecoder, ImageReader};
use sudoku_scan::{Pixels, scan};

fn main() -> Result<(), Box<dyn Error>> {
    for path in env::args_os().skip(1) {
        let mut decoder = ImageReader::open(&path)?
            .with_guessed_format()?
            .into_decoder()?;
        let orientation = decoder.orientation()?;
        let mut image = DynamicImage::from_decoder(decoder)?;
        image.apply_orientation(orientation);
        let image = image.into_rgba8();

        // Linux only: restarts the peak so that decoding does not count.
        let _ = fs::write("/proc/self/clear_refs", "5");
        let before = memory("VmRSS:");
        let started = Instant::now();
        let result = scan(
            Pixels::Rgba(image.as_raw()),
            image.width() as usize,
            image.height() as usize,
            |_| ControlFlow::Continue(()),
        );
        let milliseconds = started.elapsed().as_secs_f64() * 1000.0;
        let added = memory("VmHWM:")
            .zip(before)
            .map(|(peak, before)| peak.saturating_sub(before));
        let measured = format!(
            r#""milliseconds":{milliseconds:.1},"addedKilobytes":{}"#,
            added.map_or("null".into(), |added| added.to_string())
        );
        match result {
            Ok(reading) => println!(
                r#"{{"board":{:?},"uncertain":{:?},"confidence":{:?},"quarterTurns":{},"error":null,{measured}}}"#,
                reading.digits(),
                reading.uncertain,
                reading.cells.map(|cell| cell.confidence),
                reading.quarter_turns,
            ),
            Err(error) => {
                println!(r#"{{"board":null,"uncertain":[],"error":"{error}",{measured}}}"#)
            }
        }
    }
    Ok(())
}

fn memory(field: &str) -> Option<u64> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find_map(|line| line.strip_prefix(field))?;
    line.trim().strip_suffix("kB")?.trim().parse().ok()
}
