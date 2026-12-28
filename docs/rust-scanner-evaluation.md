# Rust scanner evaluation

`crates/sudoku-scan` against the browser scanner (OpenCV.js and Tesseract) of `68894cb`,
which accepts smaller grids and rereads them at full resolution. Measured on 27 December 2026
on a shared Linux machine, so times are rough.

## Result against the phase 4 gate

| Requirement                                                 | Result                                           |
| ----------------------------------------------------------- | ------------------------------------------------ |
| `original` and `dark-highlighted` 81/81                     | Pass                                             |
| No regression on a case the browser scanner reads correctly | Pass: all 8 such fixtures, 10 development photos |
| Fewer unflagged wrong cells on new images                   | Pass: 0 against 64 on 20 development photos      |

The separate evaluation photos below confirm it. The weakest case is
`rozet-rendered`, which neither scanner reads fully: 76 cells right against 78 for the browser
scanner, with every error flagged. Its rotated and blurred copies score 78 and 80 against 77
and 78.

## Fixtures

"Wrong" counts every cell that differs from the printed clues, including missed clues and
handwriting read as clues. The number in brackets was not marked uncertain.

| Case                    | Browser: wrong (unflagged) | Time    | Rust: wrong (unflagged) | Flagged | Time   |
| ----------------------- | -------------------------- | ------- | ----------------------- | ------- | ------ |
| original                | 0 (0)                      | 3151 ms | 0 (0)                   | 0       | 197 ms |
| dark-highlighted        | 0 (0)                      | 1934 ms | 0 (0)                   | 0       | 433 ms |
| opencv-paper            | 0 (0)                      | 2286 ms | 0 (0)                   | 1       | 146 ms |
| opencv-paper/rotate-2   | 0 (0)                      | 2728 ms | 0 (0)                   | 1       | 153 ms |
| opencv-paper/blur-1     | 0 (0)                      | 2841 ms | 0 (0)                   | 0       | 255 ms |
| wikimedia-l2g           | 0 (0)                      | 2197 ms | 0 (0)                   | 0       | 139 ms |
| wikimedia-l2g/rotate-2  | 0 (0)                      | 2101 ms | 0 (0)                   | 0       | 151 ms |
| wikimedia-l2g/blur-1    | 0 (0)                      | 1937 ms | 0 (0)                   | 0       | 187 ms |
| rozet-rendered          | 3 (0)                      | 2713 ms | 5 (0)                   | 14      | 221 ms |
| rozet-rendered/rotate-2 | 4 (0)                      | 2494 ms | 3 (0)                   | 14      | 231 ms |
| rozet-rendered/blur-1   | 3 (0)                      | 2275 ms | 1 (0)                   | 13      | 209 ms |
| blank                   | rejected                   | 871 ms  | rejected                | 0       | 521 ms |
| text-only               | rejected                   | 992 ms  | rejected                | 0       | 530 ms |

## Development photos

Twenty real photos and six without a 9x9 Sudoku, not part of this repository. They were used
to find weaknesses, so they do not measure accuracy independently.

| Case                                    | Browser: wrong (unflagged) | Time    | Rust: wrong (unflagged) | Flagged | Time    |
| --------------------------------------- | -------------------------- | ------- | ----------------------- | ------- | ------- |
| wicht1003-tv-page-ghosting              | 0 (0)                      | 2363 ms | 0 (0)                   | 0       | 252 ms  |
| wicht1005-green-tint-second-puzzle      | 0 (0)                      | 2185 ms | 0 (0)                   | 0       | 282 ms  |
| wicht1006-warm-light-shadow             | 0 (0)                      | 3164 ms | 0 (0)                   | 0       | 207 ms  |
| wicht1007-warm-light-streaks            | 0 (0)                      | 2864 ms | 0 (0)                   | 0       | 245 ms  |
| wicht1008-curved-page                   | 0 (0)                      | 2461 ms | 0 (0)                   | 0       | 219 ms  |
| wicht1009-curved-page-thin-lines        | 0 (0)                      | 2382 ms | 0 (0)                   | 0       | 238 ms  |
| wicht1011-two-grids-shaded              | 0 (0)                      | 2197 ms | 0 (0)                   | 0       | 248 ms  |
| wicht1024-sideways-two-grids            | no grid                    | 3126 ms | 0 (0)                   | 1       | 267 ms  |
| wicht1028-sideways-wavy-shaded          | 28 (2)                     | 3220 ms | 0 (0)                   | 0       | 268 ms  |
| wicht1031-sideways-shaded               | 32 (18)                    | 3365 ms | 0 (0)                   | 0       | 246 ms  |
| wicht1035-sideways-skewed-yellow-shadow | 27 (1)                     | 2789 ms | 0 (0)                   | 0       | 281 ms  |
| wicht1040-sideways-shaded-two-grids     | 28 (12)                    | 3286 ms | 0 (0)                   | 0       | 272 ms  |
| wicht1043-sideways-rules-text           | no grid                    | 3378 ms | 0 (0)                   | 0       | 258 ms  |
| wicht201-lowres-dark-edge               | 1 (0)                      | 2467 ms | 0 (0)                   | 0       | 354 ms  |
| wicht203-lowres-yellow-noise-shaded     | 0 (0)                      | 2499 ms | 0 (0)                   | 0       | 122 ms  |
| wicht206-lowres-dim-curved              | 0 (0)                      | 2480 ms | 0 (0)                   | 0       | 154 ms  |
| wicht211-lowres-green-cast              | 0 (0)                      | 2308 ms | 0 (0)                   | 0       | 155 ms  |
| wicht2000-partly-filled-red-pen         | 32 (11)                    | 4856 ms | 0 (0)                   | 23      | 281 ms  |
| wicht2003-fully-filled-blue-pen         | 18 (12)                    | 4168 ms | 1 (0)                   | 51      | 311 ms  |
| commons-partly-filled-dotted-lines      | 9 (8)                      | 2385 ms | 1 (0)                   | 19      | 221 ms  |
| commons-chessboard-inlaid-table         | rejected                   | 1601 ms | rejected                | 0       | 804 ms  |
| commons-crossword-kurdish-page          | **accepted**               | 3078 ms | rejected                | 0       | 1055 ms |
| commons-crossword-us-newspaper          | rejected                   | 1399 ms | rejected                | 0       | 649 ms  |
| commons-magic-square-4x4-house          | rejected                   | 1708 ms | rejected                | 0       | 767 ms  |
| commons-multiplication-table-poster     | rejected                   | 1412 ms | rejected                | 0       | 544 ms  |
| commons-squared-paper                   | rejected                   | 1279 ms | rejected                | 0       | 469 ms  |

With sideways photos turned upright first, the browser scanner reads 14 of 20 without error and
has 30 unflagged wrong cells. Turned in all four directions and reduced to 1600 and 800 pixels,
the photos gave the Rust scanner no unflagged error.

## Evaluation photos

Twenty-six real puzzles and nine other images, scanned once at `14bbbf4` by someone other than
the scanner's author, who was not given them. They are not part of this repository.

|                                  | Browser  | Rust     |
| -------------------------------- | -------- | -------- |
| Clue-only puzzles read perfectly | 12 of 25 | 21 of 25 |
| Puzzles with no reading          | 5        | 0        |
| Wrong digits (unflagged)         | 46 (19)  | 1 (0)    |
| Missed clues (unflagged)         | 180 (86) | 13 (7)   |
| Other images rejected            | 8 of 9   | 9 of 9   |

Wrong and missed cells leave out the puzzles with no reading. The seven unflagged misses are in
four blurred or faint low-resolution photos. One more puzzle was already filled in by hand: the
Rust scanner got one cell wrong there, flagged, along with 55 correct ones.

Twenty-four of the puzzles come from `wichtounet/sudoku_dataset`, as do most development photos,
from different phones. They say little about books, screens or recent phones, and may include
some of the thumbnails mentioned below.

The same photos through the web app's own decoding, worker and Wasm in Chromium gave the same
result, except that the filled-in puzzle's one wrong cell came out right.

## Synthetic pages

These are drawn by `tests/synthetic-pages.mts`, not photographed. Each split has 72 puzzles and
12 other pages, with its own fonts and seeds.

| Split | Scanner | Perfect          | Missed (unflagged) | Wrong (unflagged) | Flagged | Others rejected |
| ----- | ------- | ---------------- | ------------------ | ----------------- | ------- | --------------- |
| test  | Browser | 55/72            | 262 (194)          | 53 (32)           | 251     | 10/12           |
| test  | Rust    | 72/72            | 0 (0)              | 0 (0)             | 11      | 12/12           |
| final | Browser | 53/72, 4 no grid | 237 (189)          | 57 (22)           | 234     | 10/12           |
| final | Rust    | 72/72            | 0 (0)              | 0 (0)             | 150     | 12/12           |

The first look at "test" gave 69/72 and led to a change in the training data, so it is no
longer independent. "final" was opened once training was finished and gave 72/72 at first
look. The 150 flags on correct digits come mostly from fonts with digits of uneven height.

## Cost

|                                    | Rust                         | Browser                             |
| ---------------------------------- | ---------------------------- | ----------------------------------- |
| Time per development photo, median | about 0.27 s                 | about 2.5 s                         |
| Memory                             | 5–27 MB added to the process | 166–270 MB across browser processes |

The two memory figures are measured differently and only show the order of magnitude. As
WebAssembly the scanner is 142 KB, 82 KB compressed, including its weights.

## In the web app

The web app uses this scanner. `NEXT_PUBLIC_SUDOKU_SCANNER=current` at build time selects OpenCV.js
and Tesseract instead. `lib/photo-reader.ts` makes the choice, and neither build downloads the other's
files. The main thread reads the photo's size from its header. A worker, one per photo, decodes it
straight to the scanner's 1800 pixels and scans it. Stopping the worker cancels the scan.

Measured on 28 December 2026 in Chromium 153, on the same shared machine:

- **Accuracy:** digits, flags and turns are the same as natively on all 13 fixtures and all 26
  development photos. The browser's low, medium and high quality reductions and its full-size
  pixels also all gave the same result.
- **Download:** 151 KB (85 KB with gzip) against 17.8 MB (7.9 MB) for the current scanner.

|                                  | Current: first, later | Peak    | Rust: first, later | Peak    |
| -------------------------------- | --------------------- | ------- | ------------------ | ------- |
| `original` fixture               | 2.6 s, 1.9 s          | +193 MB | 0.5 s, 0.4 s       | +43 MB  |
| 12 megapixels                    | 3.6 s, 3.2 s          | +279 MB | 0.7 s, 0.5 s       | +82 MB  |
| 48 megapixels                    | 3.9 s, 3.5 s          | +420 MB | 1.0 s, 0.7 s       | +267 MB |
| `original`, quarter of a core    | 13.6 s, 13.1 s        |         | 2.0 s, 2.1 s       |         |
| 12 megapixels, quarter of a core | 20.2 s, 20.7 s        |         | 3.7 s, 3.7 s       |         |
| 48 megapixels, quarter of a core | 23.2 s, 21.7 s        |         | 4.2 s, 3.9 s       |         |

"Quarter of a core" is a CPU quota on the whole browser, as a rough stand-in for a slow phone:
DevTools throttling does not reach workers. Images without a Sudoku take about three times as long
as puzzles. Memory at 48 megapixels is almost all the decoded photo. WebKit on Linux needs about
430 MB for that step, and 590 MB without resizing while decoding.

It relies on `OffscreenCanvas` with a 2D context and module workers, so Safari 16.4 or later; the
current scanner needs `OffscreenCanvas` too. The resize options of `createImageBitmap` only save
memory, and a browser that ignores them still gets a correct reading.

Known limits:

- A photo taken sideways gives upright clues, but the review screen shows it as it was taken. The
  scanner reports the turns, but the page reloads between scanning and review, so showing it
  upright needs a new field in the saved puzzle.
- Chromium and Firefox cannot open HEIC photos. The player is asked for a JPEG or PNG.

To make this scanner permanent, delete the switch together with `lib/localSudokuReader.ts`,
`lib/sudoku-preprocess.worker.ts`, `lib/sudoku-reader-protocol.ts`, `lib/sudoku-image-processing.ts`,
`lib/digit-recognition.ts`, `lib/image-polarity.ts`, `scripts/copy-assets.mjs`, their tests and the
OpenCV and Tesseract packages.

## Runtime

The network has about 47,000 weights, so its forward pass is written by hand. RTen 0.28.0 gave
the same probabilities to within 4e-7 on 400 cells. It took 0.06–0.26 s for them in one batch
against 0.25 s by hand. A small program using it was 2.9 MB instead of 0.3 MB. A reading has at
most 81 cells, so the size mattered more than the speed.

## What influenced the scanner

- Training uses only digits drawn from fonts. No photo or fixture is in the training data.
- Fixtures influenced code: grid-line limits after measuring all of them, the paper estimate
  after `opencv-paper/blur-1`, and showing doubtful digits after `rozet-rendered`.
- The development photos led to the separation of print from handwriting and the rejection of
  tables full of clashes.
- 40 photos of the public `wichtounet/sudoku_dataset` were looked at as thumbnails early on to
  see typical conditions, and one label file was read. None was scanned or trained on.

## Licences

- Fonts: OFL-1.1, except Roboto Slab (Apache-2.0) and Ubuntu (UFL-1.0, synthetic pages only).
  `crates/digit-trainer/fonts.tsv` lists each file. Fonts are not redistributed.
- Weights: trained here from those fonts, seed 20261227.
- `sudoku-scan` has no runtime dependencies. Its tests use `image` (MIT or Apache-2.0).
- `digit-trainer` uses `ab_glyph` (Apache-2.0).

## Not verified

- macOS, and real phones, including Safari on iOS with a 48 megapixel photo.
- That retraining reproduces `digits.bin` byte for byte.
- Photos other than those above; most development photos show one newspaper's typeface.

## Running it

```sh
npx tsx tests/scan-comparison.mts --labels photos/labels.json --negatives photos/negatives \
  --report report.json
```

Without `--labels` it runs the fixtures. `--only-new` skips the browser scanner and
`--upright` turns sideways photos first. `--web` adds the scanner as the web app runs it, in
Chromium, and lists every cell that differs from the native result. The label format is in
`tests/scan-comparison-cases.ts`.
