use crate::{
    board::{Board, CellIndex, Digit},
    difficulty::{Difficulty, rate_within},
    error::{Error, Result},
    random::Random,
    solver::solve,
    technique::Position,
};

/// Solved grids tried before giving up. Expert, the rarest level, typically needs seven.
const MAX_ATTEMPTS: u32 = 500;
/// Positions examined while filling one grid. Nearly all need under a hundred.
const FILL_BUDGET: u32 = 2_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedPuzzle {
    pub clues: Board,
    pub solution: Board,
    /// Solved grids tried, including the one that worked.
    pub attempts: u32,
}

/// Makes a puzzle with one solution that needs this difficulty's techniques and no harder
/// ones. The seed decides the puzzle completely. Fails with `GenerationFailed` rather than
/// returning another difficulty or searching without bound.
pub fn generate(difficulty: Difficulty, seed: u64) -> Result<GeneratedPuzzle> {
    generate_within(difficulty, seed, MAX_ATTEMPTS)
}

fn generate_within(difficulty: Difficulty, seed: u64, limit: u32) -> Result<GeneratedPuzzle> {
    let mut random = Random::new(seed);
    for attempts in 1..=limit {
        let Some(solution) = random_solution(&mut random) else {
            continue;
        };
        let (clues, reached) = remove_clues(&solution, difficulty, &mut random)?;
        if reached != difficulty {
            continue;
        }
        let solved = solve(&clues)?;
        if solved.count == 1 && solved.solution.as_ref() == Some(&solution) {
            return Ok(GeneratedPuzzle {
                clues,
                solution,
                attempts,
            });
        }
    }
    Err(Error::GenerationFailed)
}

/// Easier levels keep spare clues, so there is usually more than one place to continue.
fn fewest_clues(difficulty: Difficulty) -> usize {
    match difficulty {
        Difficulty::Easy => 36,
        Difficulty::Medium => 28,
        Difficulty::Hard | Difficulty::Expert => 17,
    }
}

/// Removes clues in random order while the puzzle stays within `limit`, and returns the
/// difficulty it reached. One pass is enough: a clue that is needed now stays needed,
/// because removing others only leaves less to work with.
fn remove_clues(
    solution: &Board,
    limit: Difficulty,
    random: &mut Random,
) -> Result<(Board, Difficulty)> {
    let mut cells: [usize; 81] = std::array::from_fn(|cell| cell);
    random.shuffle(&mut cells);
    let mut clues = solution.clone();
    let mut remaining = 81;
    let mut reached = Difficulty::Easy;
    for cell in cells {
        if remaining == fewest_clues(limit) {
            break;
        }
        let fewer = clues.with(CellIndex::new(cell)?, Digit::EMPTY);
        if let Some(rating) = rate_within(&fewer, limit) {
            clues = fewer;
            remaining -= 1;
            reached = rating.difficulty();
        }
    }
    Ok((clues, reached))
}

fn random_solution(random: &mut Random) -> Option<Board> {
    let mut budget = FILL_BUDGET;
    fill(Position::new(&[0; 81]), random, &mut budget)
}

fn fill(position: Position, random: &mut Random, budget: &mut u32) -> Option<Board> {
    *budget = budget.checked_sub(1)?;
    let Some((cell, candidates)) = position.most_constrained() else {
        return position.solution();
    };
    let mut bits: [u16; 9] = std::array::from_fn(|digit| 1 << digit);
    random.shuffle(&mut bits);
    bits.into_iter()
        .filter(|bit| candidates & bit != 0)
        .find_map(|bit| {
            let mut next = position.clone();
            next.place(cell, bit);
            fill(next, random, budget)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gives_up_instead_of_returning_another_difficulty() {
        let seed = 0;
        let attempts = generate(Difficulty::Expert, seed).unwrap().attempts;
        assert!(
            attempts > 1,
            "choose a seed whose first grid misses the level"
        );
        assert_eq!(
            generate_within(Difficulty::Expert, seed, attempts - 1),
            Err(Error::GenerationFailed)
        );
        assert!(generate_within(Difficulty::Expert, seed, attempts).is_ok());
    }
}
