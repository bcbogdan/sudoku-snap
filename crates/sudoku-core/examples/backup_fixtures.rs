//! Rewrites `benchmarks/fixtures/backup`. Changing those files means the format changed, so
//! files that players already have would need `backup::VERSION` to go up.
use std::{fs, path::Path};

#[path = "../tests/support/collection.rs"]
mod collection;
#[path = "../tests/support/fixtures.rs"]
mod fixtures;
#[path = "../tests/support/samples.rs"]
mod samples;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../benchmarks/fixtures/backup");
    let write_json =
        |name: &str, value: &serde_json::Value| fs::write(folder.join(name), format!("{value}\n"));

    let everyday = fixtures::everyday();
    let file = everyday.back_up(samples::EPOCH, &fixtures::UNREADABLE);
    fs::write(folder.join("everyday.sudokubackup"), &file)?;
    write_json("everyday.json", &serde_json::to_value(&everyday)?)?;

    let mut newer = file;
    newer[8] = 2;
    fs::write(folder.join("newer-version.sudokubackup"), newer)?;

    let empty = collection::Collection::default().back_up(samples::EPOCH, &[]);
    fs::write(folder.join("empty.sudokubackup"), empty)?;

    let (here, elsewhere) = fixtures::conflicting();
    let file = elsewhere.back_up(samples::EPOCH, &[]);
    fs::write(folder.join("conflicts.sudokubackup"), &file)?;
    let mut after = here.clone();
    let summary = after.restore(&file)?;
    write_json(
        "conflicts.json",
        &serde_json::json!({ "before": here, "summary": summary, "after": after }),
    )?;
    Ok(())
}
