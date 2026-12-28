# digit-trainer

Produces `crates/sudoku-scan/src/digits.bin`. It draws single Sudoku cells in many fonts,
damages them the way a phone camera does, prepares them with the scanner's own code, and
trains the scanner's network on the result.

```sh
crates/digit-trainer/fetch-fonts.sh /tmp/opencode/fonts
cargo run --release -p digit-trainer -- /tmp/opencode/fonts crates/sudoku-scan/src/digits.bin
```

The seed, sample count and font files are fixed, and the thread count does not affect the
result. Pass a file ending in `.pgm` as the second argument to get a sheet of samples instead.

`fonts.tsv` lists every font with its use, SHA-256 and licence. Fonts are downloaded from a
fixed revision of [Google Fonts](https://github.com/google/fonts) and are not part of this
repository. "train" fonts teach the network, "check" fonts measure it and tune the scanner,
and "test" and "final" fonts appear only in the synthetic pages of `tests/synthetic-pages.mts`.

Do not add photos or test fixtures here: they exist to judge the scanner.
