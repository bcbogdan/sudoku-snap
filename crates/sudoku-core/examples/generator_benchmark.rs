//! Times puzzle generation: `generator_benchmark [puzzles per level]`, one CSV row per level.
use std::time::Instant;
use sudoku_core::{difficulty::Difficulty, generator::generate};

fn main() {
    let samples: u64 = std::env::args()
        .nth(1)
        .map_or(200, |value| value.parse().expect("a number of puzzles"));
    println!("level,made,failed,median_ms,p95_ms,worst_ms,median_attempts,worst_attempts,clues");
    for level in Difficulty::ALL {
        let (mut times, mut attempts, mut clues) = (vec![], vec![], vec![]);
        for seed in 0..samples {
            let started = Instant::now();
            let result = generate(level, seed);
            times.push(started.elapsed().as_secs_f64() * 1000.0);
            if let Ok(puzzle) = result {
                attempts.push(puzzle.attempts);
                clues.push(puzzle.clues.clue_count());
            }
        }
        times.sort_by(f64::total_cmp);
        attempts.sort_unstable();
        clues.sort_unstable();
        let made = clues.len();
        if made == 0 {
            println!("{level:?},0,{samples}");
            continue;
        }
        println!(
            "{level:?},{made},{},{:.2},{:.2},{:.2},{},{},{}-{}-{}",
            times.len() - made,
            times[times.len() / 2],
            times[(times.len() * 95).div_ceil(100) - 1],
            times[times.len() - 1],
            attempts[made / 2],
            attempts[made - 1],
            clues[0],
            clues[made / 2],
            clues[made - 1],
        );
    }
}
