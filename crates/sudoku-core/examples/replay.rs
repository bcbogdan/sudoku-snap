//! Runs command sequences from stdin for `npm run test:core-parity`, which compares every
//! result with the TypeScript engine.
use std::io::{BufReader, BufWriter, Write, stdin, stdout};

use serde::Deserialize;
use serde_json::json;
use sudoku_core::{
    board::{CellIndex, Digit},
    error::Error,
    puzzle::FinalizedPuzzle,
    record::{AttemptRecord, PuzzleRecord},
    session::{Command, CommandContext, SavedTiming, Session},
};

#[derive(Deserialize)]
struct Scenario {
    puzzle: PuzzleRecord,
    attempt: AttemptRecord,
    commands: Vec<Step>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Step {
    undo: bool,
    note: bool,
    check: bool,
    cell: CellIndex,
    value: Digit,
    at: u64,
    active_ms: Option<u64>,
    last_active_end: Option<u64>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let scenarios: Vec<Scenario> = serde_json::from_reader(BufReader::new(stdin()))?;
    let mut out = BufWriter::new(stdout());
    for scenario in scenarios {
        let puzzle = FinalizedPuzzle::from_record(scenario.puzzle)?;
        let mut session = Session::restore(&puzzle, scenario.attempt)?;
        let mut steps = Vec::with_capacity(scenario.commands.len());
        for step in scenario.commands {
            let (cell, value) = (step.cell, step.value);
            let command = if step.undo {
                Command::Undo
            } else if step.note && value != Digit::EMPTY {
                Command::ToggleNote { cell, value }
            } else {
                Command::SetEntry {
                    cell,
                    value,
                    check: step.check,
                }
            };
            let context = CommandContext {
                at: step.at,
                saved_timing: step.active_ms.map(|active_ms| SavedTiming {
                    active_ms,
                    last_active_end: step.last_active_end,
                }),
                focused_interval: None,
                normalize_legacy_time: true,
            };
            match session.prepare(command, context) {
                Ok(candidate) => {
                    let header = candidate.header();
                    steps.push(json!({
                        "revision": header.revision,
                        "completedAt": header.completed_at,
                        "durationMs": header.duration_ms,
                        "activeMs": header.active_ms,
                        "lastActiveEnd": header.last_active_end,
                        "move": candidate.appended_move(),
                    }));
                    session.accept(candidate)?;
                }
                Err(Error::Locked) => steps.push(json!("locked")),
                Err(error) => return Err(error.into()),
            }
        }
        // Whatever the session wrote must load again.
        let restored = Session::restore(&puzzle, session.export_record())?;
        serde_json::to_writer(
            &mut out,
            &json!({ "steps": steps, "record": restored.record() }),
        )?;
        out.write_all(b"\n")?;
    }
    Ok(())
}
