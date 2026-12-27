use std::sync::LazyLock;

use crate::glyph::{Content, PATCH, Patch};
use crate::network::Network;
use crate::style::{Match, compare_with_print};
use crate::{CellReading, Reading, ScanError};

static NETWORK: LazyLock<Network> = LazyLock::new(|| {
    Network::decode(include_bytes!("digits.bin")).expect("the embedded weights match the network")
});

const UNCERTAIN_BELOW: f32 = 0.9;
/// A tilt this close to a diagonal does not say which side is up.
const AMBIGUOUS_TILT: std::ops::RangeInclusive<f32> = 30.0..=60.0;
/// How much more likely (natural log) another orientation must be to win.
const TURN_EVIDENCE: f32 = 6.0;
/// A misread clue clashes with a few others. When this share of the digits clash, the
/// grid is some other table of numbers.
const CLASHES_OF_ANOTHER_TABLE: f32 = 0.5;

pub(crate) fn read(
    contents: &[Content],
    tilt: f32,
    mut proceed: impl FnMut() -> Result<(), ScanError>,
) -> Result<Reading, ScanError> {
    let mut turns = Vec::with_capacity(4);
    turns.push(classify(contents, 0));
    let ambiguous = AMBIGUOUS_TILT.contains(&tilt);
    if ambiguous || turns[0].iter().any(|cell| cell.uncertain) {
        for turn in 1..4 {
            proceed()?;
            turns.push(classify(contents, turn));
        }
    }
    let likelihoods: Vec<f32> = turns
        .iter()
        .map(|cells| cells.iter().map(|cell| cell.likelihood).sum())
        .collect();
    let best = (0..turns.len())
        .max_by(|&a, &b| likelihoods[a].total_cmp(&likelihoods[b]))
        .unwrap_or(0);
    let lead = |over: usize| likelihoods[best] - likelihoods[over];
    if ambiguous && (0..turns.len()).any(|turn| turn != best && lead(turn) < TURN_EVIDENCE) {
        return Err(ScanError::AmbiguousRotation);
    }
    let turn = if lead(0) >= TURN_EVIDENCE { best } else { 0 };
    let cells = &mut turns[turn];
    set_handwriting_apart(contents, cells, turn);
    if cells.iter().all(|cell| cell.reading.digit == 0) {
        return Err(ScanError::NoDigits);
    }
    let clashing = clashes(cells);
    let digits = cells.iter().filter(|cell| cell.reading.digit != 0).count();
    if clashing.len() as f32 > CLASHES_OF_ANOTHER_TABLE * digits as f32 {
        return Err(ScanError::NoGrid);
    }
    for index in clashing {
        cells[index].uncertain = true;
    }
    Ok(Reading {
        cells: std::array::from_fn(|index| cells[turned_index(index, turn)].reading),
        uncertain: (0..81)
            .filter(|&index| cells[turned_index(index, turn)].uncertain)
            .collect(),
        quarter_turns: turn as u8,
    })
}

/// Answers in another ink are left out of the clues, and digits that merely look unlike the
/// print are kept. The player should check both.
fn set_handwriting_apart(contents: &[Content], cells: &mut [Classified], turn: usize) {
    let (indices, styles): (Vec<_>, Vec<_>) = contents
        .iter()
        .enumerate()
        .filter_map(|(index, content)| match content {
            Content::Glyph(glyph) if cells[index].reading.digit != 0 => {
                Some((index, glyph.style.turned(turn)))
            }
            _ => None,
        })
        .unzip();
    for (index, found) in indices.into_iter().zip(compare_with_print(&styles)) {
        let cell = &mut cells[index];
        cell.uncertain |= found != Match::Print;
        if found == Match::OtherInk {
            cell.reading.digit = 0;
        }
    }
}

/// Cells whose digit appears again in their row, column or box.
fn clashes(cells: &[Classified]) -> Vec<usize> {
    let place = |index: usize| (index / 9, index % 9, index / 27 * 3 + index % 9 / 3);
    (0..cells.len())
        .filter(|&index| {
            let digit = cells[index].reading.digit;
            let (row, column, block) = place(index);
            digit != 0
                && (0..cells.len()).any(|other| {
                    let (other_row, other_column, other_block) = place(other);
                    other != index
                        && cells[other].reading.digit == digit
                        && (other_row == row || other_column == column || other_block == block)
                })
        })
        .collect()
}

struct Classified {
    reading: CellReading,
    uncertain: bool,
    likelihood: f32,
}

/// Reads every cell as if the page were turned clockwise by `turn` quarters.
fn classify(contents: &[Content], turn: usize) -> Vec<Classified> {
    let contrast = typical_contrast(contents);
    contents
        .iter()
        .map(|content| match content {
            Content::Blank => Classified::blank(1.0),
            Content::Unclear => Classified::blank(0.5),
            Content::Glyph(glyph) => {
                let classes = NETWORK.classify(&turned(&glyph.patch, turn));
                let (digit, confidence) = likeliest(&classes, 0);
                // Print showing through from the back of the page is much fainter. A digit
                // that faint is suspicious, and so is strong ink that is not a digit.
                let faint = glyph.contrast < 0.4 * contrast;
                // A doubtful digit is easier to check than a clue that is not shown at all.
                let reading = if digit == 0 && confidence < UNCERTAIN_BELOW && !faint {
                    likeliest(&classes, 1)
                } else {
                    (digit, confidence)
                };
                Classified {
                    reading: CellReading {
                        digit: reading.0,
                        confidence: reading.1,
                    },
                    uncertain: confidence < UNCERTAIN_BELOW || faint == (digit != 0),
                    likelihood: (1.0 - classes[0]).max(1e-4).ln() + confidence.ln(),
                }
            }
        })
        .collect()
}

/// The likeliest class from `first` on, with its probability.
fn likeliest(classes: &[f32], first: usize) -> (u8, f32) {
    (0u8..)
        .zip(classes.iter().copied())
        .skip(first)
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap_or_default()
}

impl Classified {
    fn blank(confidence: f32) -> Self {
        Self {
            reading: CellReading {
                digit: 0,
                confidence,
            },
            uncertain: confidence < UNCERTAIN_BELOW,
            likelihood: 0.0,
        }
    }
}

fn typical_contrast(contents: &[Content]) -> f32 {
    let mut found: Vec<f32> = contents
        .iter()
        .filter_map(|content| match content {
            Content::Glyph(glyph) => Some(glyph.contrast),
            _ => None,
        })
        .collect();
    found.sort_by(f32::total_cmp);
    found.get(found.len() / 2).copied().unwrap_or(0.0)
}

/// Where a square's item comes from once the square is turned clockwise.
fn source(row: usize, column: usize, side: usize, turn: usize) -> usize {
    let last = side - 1;
    let (row, column) = match turn {
        0 => (row, column),
        1 => (last - column, row),
        2 => (last - row, last - column),
        _ => (column, last - row),
    };
    row * side + column
}

fn turned_index(index: usize, turn: usize) -> usize {
    source(index / 9, index % 9, 9, turn)
}

fn turned(patch: &Patch, turn: usize) -> Patch {
    std::array::from_fn(|at| patch[source(at / PATCH, at % PATCH, PATCH, turn)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyph::Glyph;

    #[test]
    fn turning_clockwise_moves_the_bottom_left_to_the_top_left() {
        assert_eq!(turned_index(0, 1), 72);
        assert_eq!(turned_index(0, 2), 80);
        assert_eq!(turned_index(0, 3), 8);
        for turn in 0..4 {
            let mut seen: Vec<_> = (0..81).map(|index| turned_index(index, turn)).collect();
            seen.sort_unstable();
            assert!(seen.into_iter().eq(0..81));
        }
    }

    #[test]
    fn an_empty_grid_is_not_a_puzzle() {
        let contents: Vec<_> = (0..81).map(|_| Content::Blank).collect();
        assert_eq!(
            read(&contents, 0.0, || Ok(())).unwrap_err(),
            ScanError::NoDigits
        );
    }

    fn cells(digits: impl Fn(usize, usize) -> usize) -> Vec<Classified> {
        (0..81)
            .map(|index| Classified {
                reading: CellReading {
                    digit: digits(index / 9, index % 9) as u8,
                    confidence: 1.0,
                },
                uncertain: false,
                likelihood: 0.0,
            })
            .collect()
    }

    #[test]
    fn a_solved_board_has_no_clashes() {
        let board = cells(|row, column| (row * 3 + row / 3 + column) % 9 + 1);
        assert!(clashes(&board).is_empty());
    }

    #[test]
    fn a_misread_clue_clashes_with_its_twin() {
        let mut board = cells(|_, _| 0);
        board[0].reading.digit = 7;
        board[10].reading.digit = 7;
        board[80].reading.digit = 7;
        assert_eq!(clashes(&board), [0, 10]);
    }

    #[test]
    fn a_table_of_products_clashes_throughout() {
        let table = cells(|row, column| (row + 1) * (column + 1) % 10);
        let digits = table.iter().filter(|cell| cell.reading.digit != 0).count();
        assert!(clashes(&table).len() as f32 > CLASHES_OF_ANOTHER_TABLE * digits as f32);
    }

    #[test]
    fn a_diagonal_page_needs_digits_that_show_which_side_is_up() {
        let mut patch = [0.0; PATCH * PATCH];
        for along in 4..24 {
            for across in 12..16 {
                patch[along * PATCH + across] = 1.0;
                patch[across * PATCH + along] = 1.0;
            }
        }
        let contents: Vec<_> = (0..81)
            .map(|_| Content::Glyph(Box::new(Glyph::new(patch, 100.0))))
            .collect();
        assert_eq!(
            read(&contents, 45.0, || Ok(())).unwrap_err(),
            ScanError::AmbiguousRotation
        );
    }
}
