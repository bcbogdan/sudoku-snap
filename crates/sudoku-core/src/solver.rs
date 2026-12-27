use crate::{
    board::Board,
    error::{Error, Result},
};

/// Positions examined before giving up. Published hard puzzles need thousands; a few
/// sparse, unsolvable boards (typically a misread photo) need tens of millions.
pub const SEARCH_BUDGET: u32 = 1_000_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SolveResult {
    /// Zero means impossible, one unique, two means at least two solutions.
    pub count: u8,
    /// First solution found, including for ambiguous boards.
    /// None when unsatisfiable; uniqueness requires count == 1.
    pub solution: Option<Board>,
}

/// Stops after two completions; conflicting boards yield zero.
/// Fails with `BudgetExceeded` rather than searching without bound.
pub fn solve(board: &Board) -> Result<SolveResult> {
    solve_within(board, SEARCH_BUDGET)
}

/// The budget counts positions, not time, so every platform reaches the same answer.
pub fn solve_within(board: &Board, budget: u32) -> Result<SolveResult> {
    #[cfg(test)]
    SEARCH_COUNT.with(|count| count.set(count.get() + 1));
    let mut search = Search::new(board, budget);
    if board.conflict_free() {
        search.visit()?;
    }
    Ok(SolveResult {
        count: search.count,
        solution: search
            .solution
            .map(|cells| Board::try_from(cells.to_vec()))
            .transpose()?,
    })
}

#[cfg(test)]
std::thread_local! {
    pub(crate) static SEARCH_COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

const ALL: u16 = 511;

/// The 27 rows, columns and boxes, as cell indices.
const UNITS: [[usize; 9]; 27] = {
    let mut units = [[0; 9]; 27];
    let mut i = 0;
    while i < 9 {
        let mut j = 0;
        while j < 9 {
            units[i][j] = i * 9 + j;
            units[9 + i][j] = j * 9 + i;
            units[18 + i][j] = (i / 3 * 3 + j / 3) * 9 + i % 3 * 3 + j % 3;
            j += 1;
        }
        i += 1;
    }
    units
};

struct Search {
    cells: [u8; 81],
    rows: [u16; 9],
    columns: [u16; 9],
    boxes: [u16; 9],
    budget: u32,
    count: u8,
    solution: Option<[u8; 81]>,
}

impl Search {
    fn new(board: &Board, budget: u32) -> Self {
        let mut search = Self {
            cells: *board.cells(),
            rows: [0; 9],
            columns: [0; 9],
            boxes: [0; 9],
            budget,
            count: 0,
            solution: None,
        };
        for cell in 0..81 {
            if search.cells[cell] != 0 {
                search.toggle(cell, 1 << (search.cells[cell] - 1));
            }
        }
        search
    }

    fn toggle(&mut self, cell: usize, bit: u16) {
        self.rows[cell / 9] ^= bit;
        self.columns[cell % 9] ^= bit;
        self.boxes[cell / 27 * 3 + cell % 9 / 3] ^= bit;
    }

    fn visit(&mut self) -> Result<()> {
        self.budget = self.budget.checked_sub(1).ok_or(Error::BudgetExceeded)?;
        let mut candidates = [0; 81];
        let mut best: Option<(usize, u16)> = None;
        for (cell, options) in candidates.iter_mut().enumerate() {
            if self.cells[cell] != 0 {
                continue;
            }
            *options = ALL
                & !(self.rows[cell / 9]
                    | self.columns[cell % 9]
                    | self.boxes[cell / 27 * 3 + cell % 9 / 3]);
            if *options == 0 {
                return Ok(());
            }
            if best.is_none_or(|(_, fewest)| options.count_ones() < fewest.count_ones()) {
                best = Some((cell, *options));
            }
        }
        let Some((mut cell, mut options)) = best else {
            self.count += 1;
            self.solution.get_or_insert(self.cells);
            return Ok(());
        };
        if options.count_ones() > 1 {
            match self.forced_placement(&candidates) {
                Placement::Impossible => return Ok(()),
                Placement::Forced(at, bit) => (cell, options) = (at, bit),
                Placement::Open => {}
            }
        }
        while options != 0 && self.count < 2 {
            let bit = options & options.wrapping_neg();
            options ^= bit;
            self.cells[cell] = bit.trailing_zeros() as u8 + 1;
            self.toggle(cell, bit);
            let outcome = self.visit();
            self.toggle(cell, bit);
            self.cells[cell] = 0;
            outcome?;
        }
        Ok(())
    }

    /// Finds a digit with exactly one possible cell in some unit, or none at all.
    fn forced_placement(&self, candidates: &[u16; 81]) -> Placement {
        for unit in &UNITS {
            let (mut placed, mut once, mut repeated) = (0, 0, 0);
            for &cell in unit {
                if self.cells[cell] != 0 {
                    placed |= 1 << (self.cells[cell] - 1);
                } else {
                    repeated |= once & candidates[cell];
                    once |= candidates[cell];
                }
            }
            if placed | once != ALL {
                return Placement::Impossible;
            }
            let single = once & !repeated;
            if single != 0 {
                let bit = single & single.wrapping_neg();
                if let Some(&cell) = unit.iter().find(|&&cell| candidates[cell] & bit != 0) {
                    return Placement::Forced(cell, bit);
                }
            }
        }
        Placement::Open
    }
}

enum Placement {
    Impossible,
    Forced(usize, u16),
    Open,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board(digits: &str) -> Board {
        Board::parse(&digits.replace('.', "0")).unwrap()
    }

    #[test]
    fn hard_unique_boards_finish_far_inside_the_budget() {
        for digits in [
            "000000010400000000020000000000050407008000300001090000300400200050100000000806000",
            "800000000003600000070090200050007000000045700000100030001000068008500010090000400",
        ] {
            let result = solve_within(&board(digits), SEARCH_BUDGET / 50).unwrap();
            assert_eq!(result.count, 1);
            assert!(result.solution.unwrap().complete());
        }
    }

    #[test]
    fn a_pathological_misread_board_gives_up_instead_of_hanging() {
        let clues = board(
            ".....5.8....6.1.43..........1.5........1.6...3.......553.....61........4.........",
        );
        assert_eq!(solve(&clues), Err(Error::BudgetExceeded));
    }

    #[test]
    fn ambiguous_and_conflicting_boards_keep_their_counts() {
        assert_eq!(solve(&Board::default()).unwrap().count, 2);
        let conflict = solve(&board(&format!("11{}", ".".repeat(79)))).unwrap();
        assert_eq!((conflict.count, conflict.solution), (0, None));
    }
}
