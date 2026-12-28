//! The steps a person takes to solve a Sudoku without guessing. None of them relies on the
//! puzzle having one solution, so finishing a board this way also proves that it has.
use crate::board::{ALL_DIGITS, Board, UNITS, peer_indices};

const PEERS: [[usize; 20]; 81] = {
    let mut peers = [[0; 20]; 81];
    let mut cell = 0;
    while cell < 81 {
        let (mut other, mut found) = (0, 0);
        while other < 81 {
            if other != cell && peer_indices(cell, other) {
                peers[cell][found] = other;
                found += 1;
            }
            other += 1;
        }
        cell += 1;
    }
    peers
};

/// Ordered from easiest to hardest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Technique {
    /// A digit has one possible cell left in a row, column or box.
    HiddenSingle,
    /// A cell has one possible digit left.
    NakedSingle,
    /// A digit's cells in one box share a line, or its cells in one line share a box.
    LockedCandidates,
    /// Two cells of a unit hold the same two digits between them.
    NakedPair,
    /// Two digits of a unit fit only the same two cells.
    HiddenPair,
    NakedTriple,
    HiddenTriple,
    NakedQuad,
    HiddenQuad,
    /// A digit's cells in two parallel lines share the same two crossing lines.
    XWing,
    /// A two-digit cell sees two others that force a shared digit into one of them.
    XyWing,
    /// An X-wing over three lines.
    Swordfish,
    /// An XY-wing whose middle cell can also hold the shared digit.
    XyzWing,
}

impl Technique {
    pub const ALL: [Self; 13] = [
        Self::HiddenSingle,
        Self::NakedSingle,
        Self::LockedCandidates,
        Self::NakedPair,
        Self::HiddenPair,
        Self::NakedTriple,
        Self::HiddenTriple,
        Self::NakedQuad,
        Self::HiddenQuad,
        Self::XWing,
        Self::XyWing,
        Self::Swordfish,
        Self::XyzWing,
    ];
}

/// A board with the pencil marks that remain in each empty cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Position {
    digits: [u8; 81],
    candidates: [u16; 81],
    empty: usize,
}

impl Position {
    pub(crate) fn new(cells: &[u8; 81]) -> Self {
        let mut position = Self {
            digits: [0; 81],
            candidates: [ALL_DIGITS; 81],
            empty: 81,
        };
        for (cell, &digit) in cells.iter().enumerate() {
            if digit != 0 {
                position.place(cell, 1 << (digit - 1));
            }
        }
        position
    }

    /// Requires conflict-free clues to mean anything: a filled position is then a solution.
    pub(crate) fn solution(&self) -> Option<Board> {
        (self.empty == 0)
            .then(|| Board::try_from(self.digits.to_vec()).ok())
            .flatten()
    }

    /// Takes the first step this technique offers, or every step for singles. Returns
    /// whether anything changed.
    pub(crate) fn apply(&mut self, technique: Technique) -> bool {
        match technique {
            Technique::HiddenSingle => self.hidden_singles(),
            Technique::NakedSingle => self.naked_singles(),
            Technique::LockedCandidates => self.locked_candidates(),
            Technique::NakedPair => self.naked_subset(2),
            Technique::HiddenPair => self.hidden_subset(2),
            Technique::NakedTriple => self.naked_subset(3),
            Technique::HiddenTriple => self.hidden_subset(3),
            Technique::NakedQuad => self.naked_subset(4),
            Technique::HiddenQuad => self.hidden_subset(4),
            Technique::XWing => self.fish(2),
            Technique::XyWing => self.wing(2),
            Technique::Swordfish => self.fish(3),
            Technique::XyzWing => self.wing(3),
        }
    }

    /// The empty cell with the fewest candidates, which may be none.
    pub(crate) fn most_constrained(&self) -> Option<(usize, u16)> {
        (0..81)
            .filter(|&cell| self.digits[cell] == 0)
            .map(|cell| (cell, self.candidates[cell]))
            .min_by_key(|(_, candidates)| candidates.count_ones())
    }

    pub(crate) fn place(&mut self, cell: usize, bit: u16) {
        self.digits[cell] = bit.trailing_zeros() as u8 + 1;
        self.candidates[cell] = 0;
        self.empty -= 1;
        for &peer in &PEERS[cell] {
            self.candidates[peer] &= !bit;
        }
    }

    fn eliminate(&mut self, cell: usize, digits: u16) -> bool {
        let before = self.candidates[cell];
        self.candidates[cell] &= !digits;
        self.candidates[cell] != before
    }

    fn hidden_singles(&mut self) -> bool {
        let mut changed = false;
        for unit in &UNITS {
            let (mut once, mut repeated) = (0, 0);
            for &cell in unit {
                repeated |= once & self.candidates[cell];
                once |= self.candidates[cell];
            }
            let singles = once & !repeated;
            for &cell in unit {
                let bit = self.candidates[cell] & singles;
                if bit.is_power_of_two() {
                    self.place(cell, bit);
                    changed = true;
                }
            }
        }
        changed
    }

    fn naked_singles(&mut self) -> bool {
        let mut changed = false;
        for cell in 0..81 {
            if self.candidates[cell].is_power_of_two() {
                self.place(cell, self.candidates[cell]);
                changed = true;
            }
        }
        changed
    }

    fn locked_candidates(&mut self) -> bool {
        let union_outside = |position: &Self, unit: &[usize; 9], other: &[usize; 9]| {
            unit.iter()
                .filter(|cell| !other.contains(cell))
                .fold(0, |union, &cell| union | position.candidates[cell])
        };
        let (lines, boxes) = UNITS.split_at(18);
        for square in boxes {
            for line in lines {
                let shared = square
                    .iter()
                    .filter(|cell| line.contains(cell))
                    .fold(0, |union, &cell| union | self.candidates[cell]);
                if shared == 0 {
                    continue;
                }
                let box_only = shared & !union_outside(self, square, line);
                let line_only = shared & !union_outside(self, line, square);
                let mut changed = false;
                for &cell in line.iter().filter(|cell| !square.contains(cell)) {
                    changed |= self.eliminate(cell, box_only);
                }
                for &cell in square.iter().filter(|cell| !line.contains(cell)) {
                    changed |= self.eliminate(cell, line_only);
                }
                if changed {
                    return true;
                }
            }
        }
        false
    }

    fn naked_subset(&mut self, size: u32) -> bool {
        UNITS.iter().any(|unit| {
            let rows = unit.map(|cell| self.candidates[cell]);
            covered_subsets(&rows, size, |cell, digits| {
                self.eliminate(unit[cell], digits)
            })
        })
    }

    fn hidden_subset(&mut self, size: u32) -> bool {
        UNITS.iter().any(|unit| {
            let rows = std::array::from_fn(|digit| self.places(unit, 1 << digit));
            covered_subsets(&rows, size, |digit, places| {
                self.eliminate_places(unit, places, 1 << digit)
            })
        })
    }

    fn fish(&mut self, size: u32) -> bool {
        let (rows, others) = UNITS.split_at(9);
        let columns = &others[..9];
        (0..9).any(|digit| {
            [rows, columns].iter().any(|lines| {
                let places = std::array::from_fn(|line| self.places(&lines[line], 1 << digit));
                covered_subsets(&places, size, |line, crossings| {
                    self.eliminate_places(&lines[line], crossings, 1 << digit)
                })
            })
        })
    }

    /// `size` is the number of digits in the middle cell: two for XY, three for XYZ.
    fn wing(&mut self, size: u32) -> bool {
        for (middle, around) in PEERS.iter().enumerate() {
            let digits = self.candidates[middle];
            if digits.count_ones() != size {
                continue;
            }
            let mut ends = *around;
            let mut count = 0;
            for &cell in around {
                if self.candidates[cell].count_ones() == 2 {
                    ends[count] = cell;
                    count += 1;
                }
            }
            for (index, &first) in ends[..count].iter().enumerate() {
                for &second in &ends[index + 1..count] {
                    let (a, b) = (self.candidates[first], self.candidates[second]);
                    let shared = a & b;
                    let forced = if size == 2 { a ^ b } else { a | b };
                    if shared.count_ones() != 1 || forced != digits {
                        continue;
                    }
                    let mut changed = false;
                    for target in PEERS[first] {
                        if target != second
                            && peer_indices(target, second)
                            && (size == 2 || (target != middle && peer_indices(target, middle)))
                        {
                            changed |= self.eliminate(target, shared);
                        }
                    }
                    if changed {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Which of a unit's nine cells can hold a digit.
    fn places(&self, unit: &[usize; 9], bit: u16) -> u16 {
        unit.iter().enumerate().fold(0, |places, (index, &cell)| {
            places | (u16::from(self.candidates[cell] & bit != 0) << index)
        })
    }

    fn eliminate_places(&mut self, unit: &[usize; 9], places: u16, digits: u16) -> bool {
        let mut changed = false;
        for (index, &cell) in unit.iter().enumerate() {
            if places & (1 << index) != 0 {
                changed |= self.eliminate(cell, digits);
            }
        }
        changed
    }
}

/// Naked subsets, hidden subsets and fish are one rule on different 9×9 grids: when `size`
/// rows need only `size` columns between them, no other row can use those columns. Calls
/// `clear(row, columns)` for the other rows, stopping at the first subset with an effect.
fn covered_subsets(rows: &[u16; 9], size: u32, mut clear: impl FnMut(usize, u16) -> bool) -> bool {
    let eligible = (0..9).fold(0u16, |eligible, row| {
        eligible | (u16::from((1..=size).contains(&rows[row].count_ones())) << row)
    });
    let mut subset = eligible;
    while subset != 0 {
        if subset.count_ones() == size {
            let columns = (0..9)
                .filter(|row| subset & (1 << row) != 0)
                .fold(0, |union, row| union | rows[row]);
            if columns.count_ones() == size {
                let mut changed = false;
                for (row, columns_used) in rows.iter().enumerate() {
                    if subset & (1 << row) == 0 && columns_used & columns != 0 {
                        changed |= clear(row, columns);
                    }
                }
                if changed {
                    return true;
                }
            }
        }
        subset = (subset - 1) & eligible;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        board::{CellIndex, Digit},
        difficulty::{Difficulty, rate},
        generator::generate,
        solver::solve,
    };
    use std::collections::BTreeMap;

    fn blank() -> Position {
        Position::new(&[0; 81])
    }

    fn bits(digits: &[u8]) -> u16 {
        digits.iter().fold(0, |bits, digit| bits | 1 << (digit - 1))
    }

    fn with_cells(cells: &[(usize, &[u8])]) -> Position {
        let mut position = blank();
        for &(cell, digits) in cells {
            position.candidates[cell] = bits(digits);
        }
        position
    }

    /// Leaves `digits` only in the listed cells of a unit.
    fn confine(position: &mut Position, unit: usize, cells: &[usize], digits: &[u8]) {
        for cell in UNITS[unit] {
            if !cells.contains(&cell) {
                position.eliminate(cell, bits(digits));
            }
        }
    }

    /// Applies the technique once and checks it removes exactly these candidates.
    fn removes(mut position: Position, technique: Technique, expected: &[(usize, &[u8])]) {
        let before = position.clone();
        assert!(position.apply(technique), "{technique:?} found nothing");
        let removed: BTreeMap<_, _> = (0..81)
            .map(|cell| (cell, before.candidates[cell] & !position.candidates[cell]))
            .filter(|&(_, digits)| digits != 0)
            .collect();
        let expected: BTreeMap<_, _> = expected
            .iter()
            .map(|&(cell, digits)| (cell, bits(digits)))
            .collect();
        assert_eq!(removed, expected, "{technique:?}");
        assert_eq!(position.empty, before.empty);
    }

    #[test]
    fn nothing_follows_from_an_empty_board() {
        for technique in Technique::ALL {
            assert!(!blank().apply(technique), "{technique:?}");
        }
    }

    #[test]
    fn hidden_single_fills_the_only_cell_for_a_digit() {
        for (unit, cell) in [(0, 4), (13, 40), (26, 80)] {
            let mut position = blank();
            confine(&mut position, unit, &[cell], &[5]);
            assert!(position.apply(Technique::HiddenSingle));
            assert_eq!((position.digits[cell], position.empty), (5, 80));
        }
    }

    #[test]
    fn naked_single_fills_the_only_digit_for_a_cell() {
        let mut position = with_cells(&[(10, &[7])]);
        assert!(!position.clone().apply(Technique::HiddenSingle));
        assert!(position.apply(Technique::NakedSingle));
        assert_eq!((position.digits[10], position.empty), (7, 80));
        assert!(
            PEERS[10]
                .iter()
                .all(|&peer| position.candidates[peer] == ALL_DIGITS & !bits(&[7]))
        );
    }

    #[test]
    fn locked_candidates_work_from_box_to_line_and_line_to_box() {
        let mut pointing = blank();
        confine(&mut pointing, 18, &[0, 1, 2], &[1]);
        let rest_of_row: [(usize, &[u8]); 6] = std::array::from_fn(|i| (i + 3, &[1][..]));
        removes(pointing, Technique::LockedCandidates, &rest_of_row);

        let mut claiming = blank();
        confine(&mut claiming, 0, &[0, 1, 2], &[1]);
        let rest_of_box = [9, 10, 11, 18, 19, 20].map(|cell| (cell, &[1][..]));
        removes(claiming, Technique::LockedCandidates, &rest_of_box);
    }

    #[test]
    fn naked_subsets_clear_the_rest_of_the_unit() {
        type Case<'a> = (Technique, &'a [(usize, &'a [u8])], &'a [u8]);
        let cases: [Case; 3] = [
            (Technique::NakedPair, &[(0, &[1, 2]), (3, &[1, 2])], &[1, 2]),
            (
                Technique::NakedTriple,
                &[(0, &[1, 2]), (3, &[2, 3]), (6, &[1, 3])],
                &[1, 2, 3],
            ),
            (
                Technique::NakedQuad,
                &[(0, &[1, 2]), (3, &[2, 3]), (6, &[3, 4]), (7, &[1, 4])],
                &[1, 2, 3, 4],
            ),
        ];
        for (technique, cells, digits) in cases {
            let others: Vec<_> = (0..9)
                .filter(|cell| cells.iter().all(|(used, _)| used != cell))
                .map(|cell| (cell, digits))
                .collect();
            removes(with_cells(cells), technique, &others);
        }
    }

    #[test]
    fn hidden_subsets_clear_other_digits_from_their_cells() {
        type Case<'a> = (Technique, &'a [usize], &'a [u8], &'a [u8]);
        let cases: [Case; 3] = [
            (
                Technique::HiddenPair,
                &[0, 5],
                &[1, 2],
                &[3, 4, 5, 6, 7, 8, 9],
            ),
            (
                Technique::HiddenTriple,
                &[0, 3, 6],
                &[1, 2, 3],
                &[4, 5, 6, 7, 8, 9],
            ),
            (
                Technique::HiddenQuad,
                &[0, 3, 6, 7],
                &[1, 2, 3, 4],
                &[5, 6, 7, 8, 9],
            ),
        ];
        for (technique, cells, digits, others) in cases {
            let mut position = blank();
            confine(&mut position, 0, cells, digits);
            let expected: Vec<_> = cells.iter().map(|&cell| (cell, others)).collect();
            removes(position, technique, &expected);
        }
    }

    #[test]
    fn x_wing_clears_the_crossing_lines_in_both_directions() {
        let mut by_row = blank();
        confine(&mut by_row, 0, &[1, 7], &[1]);
        confine(&mut by_row, 4, &[37, 43], &[1]);
        let columns: Vec<_> = (0..9)
            .filter(|row| ![0, 4].contains(row))
            .flat_map(|row| [(row * 9 + 1, &[1][..]), (row * 9 + 7, &[1][..])])
            .collect();
        removes(by_row, Technique::XWing, &columns);

        let mut by_column = blank();
        confine(&mut by_column, 9, &[9, 63], &[1]);
        confine(&mut by_column, 13, &[13, 67], &[1]);
        let rows: Vec<_> = (0..9)
            .filter(|column| ![0, 4].contains(column))
            .flat_map(|column| [(9 + column, &[1][..]), (63 + column, &[1][..])])
            .collect();
        removes(by_column, Technique::XWing, &rows);
    }

    #[test]
    fn swordfish_needs_only_two_cells_in_each_line() {
        let mut position = blank();
        confine(&mut position, 0, &[1, 4], &[1]);
        confine(&mut position, 4, &[40, 43], &[1]);
        confine(&mut position, 8, &[73, 79], &[1]);
        assert!(!position.clone().apply(Technique::XWing));
        let columns: Vec<_> = (0..9)
            .filter(|row| ![0, 4, 8].contains(row))
            .flat_map(|row| [1, 4, 7].map(|column| (row * 9 + column, &[1][..])))
            .collect();
        removes(position, Technique::Swordfish, &columns);
    }

    #[test]
    fn xy_wing_clears_cells_that_see_both_ends() {
        let position = with_cells(&[(0, &[1, 2]), (4, &[1, 3]), (27, &[2, 3])]);
        removes(position, Technique::XyWing, &[(31, &[3])]);
    }

    #[test]
    fn xyz_wing_clears_cells_that_see_all_three() {
        let position = with_cells(&[(0, &[1, 2, 3]), (10, &[1, 3]), (6, &[2, 3])]);
        assert!(!position.clone().apply(Technique::XyWing));
        removes(position, Technique::XyzWing, &[(1, &[3]), (2, &[3])]);
    }

    /// Removes clues while the solution stays unique, whatever techniques that calls for.
    fn sparse_board(solution: &Board, seed: usize) -> Board {
        (0..81).fold(solution.clone(), |clues, index| {
            let cell = CellIndex::new((index * 32 + seed) % 81).unwrap();
            let fewer = clues.with(cell, Digit::EMPTY);
            if solve(&fewer).unwrap().count == 1 {
                fewer
            } else {
                clues
            }
        })
    }

    #[test]
    fn no_technique_ever_removes_a_digit_of_the_solution() {
        let mut boards = vec![
            Board::parse(
                "000000010400000000020000000000050407008000300001090000300400200050100000000806000",
            )
            .unwrap(),
            Board::parse(
                "800000000003600000070090200050007000000045700000100030001000068008500010090000400",
            )
            .unwrap(),
        ];
        for seed in 0..24 {
            let made = generate(Difficulty::ALL[seed % 4], seed as u64).unwrap();
            boards.push(sparse_board(&made.solution, seed));
            boards.push(made.clues);
        }
        let mut used = BTreeMap::new();
        for clues in boards {
            let solution = solve(&clues).unwrap().solution.unwrap();
            let mut position = Position::new(clues.cells());
            loop {
                // Every technique is tried at every step, not only the one that is needed.
                let mut next = None;
                for technique in Technique::ALL {
                    let mut tried = position.clone();
                    if !tried.apply(technique) {
                        continue;
                    }
                    *used.entry(technique).or_insert(0) += 1;
                    for (cell, &digit) in solution.cells().iter().enumerate() {
                        let kept = if tried.digits[cell] == 0 {
                            tried.candidates[cell] & bits(&[digit]) != 0
                        } else {
                            tried.digits[cell] == digit
                        };
                        assert!(kept, "{technique:?}, cell {cell} of {}", clues.digits());
                    }
                    next.get_or_insert(tried);
                }
                let Some(next) = next else { break };
                position = next;
            }
        }
        for technique in Technique::ALL {
            assert!(
                used.contains_key(&technique),
                "{technique:?} was never exercised"
            );
        }
    }

    /// Without this, "needs a pair" could mean only that the steps were tried in one order.
    #[test]
    fn easier_techniques_get_stuck_in_any_order() {
        for level in &Difficulty::ALL[1..] {
            for seed in 0..8 {
                let clues = generate(*level, seed).unwrap().clues;
                let easier: Vec<_> = Technique::ALL
                    .into_iter()
                    .filter(|&technique| Difficulty::from(technique) < *level)
                    .collect();
                let exhaust = |order: &[Technique]| {
                    let mut position = Position::new(clues.cells());
                    while order.iter().any(|&technique| position.apply(technique)) {}
                    position
                };
                let forward = exhaust(&easier);
                let backward = exhaust(&easier.iter().rev().copied().collect::<Vec<_>>());
                assert_eq!(forward, backward, "{}", clues.digits());
                assert_eq!(forward.solution(), None);
                assert_eq!(rate(&clues).unwrap().difficulty(), *level);
            }
        }
    }
}
