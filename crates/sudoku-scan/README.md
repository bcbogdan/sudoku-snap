# sudoku-scan

Reads the printed clues of a 9x9 Sudoku from decoded pixels. It has no dependencies and
does no I/O, so it runs in a desktop app, on a server or in WebAssembly.

```rust
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicBool, Ordering};
use sudoku_scan::{Pixels, Reading, ScanError, scan};

/// Runs off the UI thread; `cancelled` is set when the player closes the dialog.
fn read_photo(
    rgba: &[u8],
    width: usize,
    height: usize,
    cancelled: &AtomicBool,
) -> Result<Reading, ScanError> {
    scan(Pixels::Rgba(rgba), width, height, |_stage| {
        if cancelled.load(Ordering::Relaxed) {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    })
}

let blank = vec![255; 400 * 400 * 4];
let result = read_photo(&blank, 400, 400, &AtomicBool::new(false));
assert_eq!(result, Err(ScanError::NoGrid));
```

`Reading::digits` gives 81 numbers, row by row, with 0 for an empty cell. Ask the player to
check the cells in `Reading::uncertain`. If `Reading::quarter_turns` is not 0, turn the photo
clockwise that many times when showing it next to the board.

The caller decodes the file and applies its EXIF orientation. Images are reduced to 1800
pixels on the longest side, so larger ones cost memory without improving the result.

## How it works

1. `ink` marks pixels darker than their surroundings, in normal and inverted colours.
2. `grid` takes large four-sided shapes, flattens each one, and keeps the shape whose inside
   shows the lines of a 9x9 grid. A sheet of paper or a 12x12 grid does not. It then follows
   every line cell by cell, so curved pages are cut in the right places.
3. `glyph` separates the ink of each cell from its paper, removes grid lines, and scales the
   digit to 28x28.
4. `network` classifies it as 1 to 9 or "not a digit".
5. `digits` marks doubtful cells and, if any are doubtful, checks whether the page reads
   better on its side or upside down. Digits that clash are doubtful too, and a grid full of
   clashes is some other table.
6. `style` finds the print, which repeats its size, place, stroke and ink closely. Digits in
   another ink are left out, and digits of another shape are kept. Both are marked uncertain.

## The network

Three convolutions and two dense layers, about 47,000 weights stored as bytes in
`src/digits.bin`. They are trained by `crates/digit-trainer` only on digits drawn from openly
licensed fonts; no photo and no test fixture is used.

The forward pass is written by hand instead of using a runtime such as RTen. It is about 100
lines, and `crates/digit-trainer` uses the same layers, so the two cannot drift apart. See
`docs/rust-scanner-evaluation.md` for the comparison and measured accuracy.

## Limits

- Printed digits only. Handwriting in the same ink colour, size and weight as the print, or
  any handwriting in a gray photo that resembles the print, may be read as clues.
- Digits of uneven height, as in old-style figures, are often marked uncertain although right.
- A partly filled page marks every answer it left out, so the player has more to check.
- The whole outer frame must be visible.
- A clue printed very faintly may be reported as an empty cell without being marked uncertain.
