# Puzzle generator

`crates/sudoku-core` makes puzzles of a chosen difficulty. The web app runs it as Wasm in a
worker; the desktop app can call it directly. It always runs in Rust, including in builds that
select the TypeScript engine.

## Difficulty

`difficulty::rate` solves a puzzle the way a person would, always taking the easiest step
available. The hardest step it needed is the puzzle's level.

| Level  | Techniques it adds                              | Fewest clues |
| ------ | ----------------------------------------------- | -----------: |
| Easy   | Hidden singles: a digit has one place in a unit |           36 |
| Medium | Naked singles, locked candidates                |           28 |
| Hard   | Naked and hidden pairs, triples and quads       |     no floor |
| Expert | X-wing, XY-wing, swordfish, XYZ-wing            |     no floor |

- **Every level is solvable without guessing.** A puzzle that needs anything beyond this list
  is never generated, and `rate` returns `None` for it.
- **A level's techniques are needed, not just useful.** All easier techniques together get
  stuck on the puzzle, in whatever order they are tried; a test checks this.
- **Level names are not comparable with other publishers'.** There is no standard scale.
- No technique assumes that the solution is unique, so solving a board this way also proves it.

Clue counts only make the lower levels more comfortable. They do not decide the level.

## Generation

1. Fill a grid using the caller's seed.
2. Visit the 81 cells in random order. Remove each clue if the puzzle stays solvable with the
   level's techniques.
3. Start again with a new grid if the result is easier than requested.
4. Confirm with the independent search solver that there is exactly one solution.

After 500 grids it returns `GenerationFailed`; it never returns a different level. The most
needed for any of the 300 measured seeds per level was 48. The core reads no clock or system
randomness, so a seed and level give the same puzzle everywhere.
`benchmarks/fixtures/generator.json` holds puzzles that both native and Wasm tests must
reproduce. Changing the algorithm changes them; no saved data depends on seeds.

## Measurements

2026-12-27, 300 puzzles per level, seeds 0–299, AMD EPYC-Rome virtual machine under heavy
unrelated load. Times are in milliseconds; each is the higher of two runs. All 1,200 succeeded.

| Level  | Native median / p95 / worst | Chromium Wasm median / p95 / worst | Clues (median) |
| ------ | --------------------------: | ---------------------------------: | -------------: |
| Easy   |            0.3 / 0.8 / 11.4 |                    0.5 / 1.2 / 7.3 |             36 |
| Medium |           1.8 / 11.8 / 29.8 |                   1.9 / 8.2 / 23.8 |             28 |
| Hard   |            9.2 / 39.0 / 154 |                  17.2 / 72.5 / 203 |     22–27 (25) |
| Expert |           15.8 / 57.0 / 112 |                   26.0 / 105 / 241 |     21–28 (25) |

```sh
cargo run --release -p sudoku-core --example generator_benchmark 300
npm run benchmark:generator 300 # the committed Wasm, in Node
```

## In the web app

The difficulty is not stored. It appears only in the puzzle's default name, such as
“Hard · Quiet Meadow 1A2B”, which the player can change. The puzzle and its first attempt are
saved in one transaction, so cancelling or failing leaves nothing behind.
