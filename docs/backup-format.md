# Backup format

A backup is one file, `*.sudokubackup`, with every puzzle, draft, photo, attempt, move and
timer. It is made and read by `sudoku_core::backup`, so every app shares one implementation.
It is also the only way to move puzzles between the web and desktop apps.

## Why its own container

| Option               | Why not                                                                          |
| -------------------- | -------------------------------------------------------------------------------- |
| ZIP                  | Needs a dependency, and brings file names, compression bombs and several layouts |
| JSON                 | Photos grow by a third in base64, and the whole file must fit in memory          |
| SQLite               | Several hundred KB of extra Wasm, and a large surface for hostile files          |
| Signature and blocks | Chosen: about 150 lines, no dependency, one photo in memory at a time            |

Nothing is compressed. Photos already are, and moves are stored compactly instead.

## Layout

All integers are unsigned, 32-bit and little-endian. All text is UTF-8 JSON.

```text
89 53 55 44 4F 4B 55 0A   signature: 0x89 "SUDOKU" line feed
01 00 00 00               format version
block, block, ...
```

Each block:

| Bytes | Content                                                  |
| ----- | -------------------------------------------------------- |
| 1     | Kind, an ASCII letter                                    |
| 4     | Length of the JSON                                       |
| 4     | Length of the data, 0 for every kind but `I`             |
| n     | JSON                                                     |
| m     | Data: the photo, exactly as it was added                 |
| 4     | CRC-32 (as in PNG) of everything before it in this block |

| Kind | JSON                                                                           |
| ---- | ------------------------------------------------------------------------------ |
| `H`  | `{createdAt}`. Always first                                                    |
| `P`  | A valid puzzle: the saved record without its photo                             |
| `p`  | A puzzle that breaks a rule but can still be shown, as saved                   |
| `I`  | `{puzzleId, type}`, with the photo as data. At most one per puzzle             |
| `A`  | A valid attempt: `{id, puzzleId, startedAt, activeMs?, lastActiveEnd?, moves}` |
| `a`  | An attempt whose history breaks a rule but can still be replayed, as saved     |
| `U`  | `{id, saved}`. What is left of a record no app can show, as text               |
| `E`  | `{puzzles, photos, attempts, unreadable}`: how many there are. Always last     |

A puzzle comes before its photo and attempts. Times are integer milliseconds since 1970, or
durations in milliseconds. Unknown fields and unknown kinds are refused.

A move in `A` is `[kind, cell, value, at, elapsedMs]`. Kind 0 is an entry, 1 an entry counted
as a mistake, 2 a note and 3 an undo. Board positions, undo targets and completion follow from
the clues and moves, so they are rebuilt instead of stored. That makes a history about 15 times
smaller. The writer leaves positions out only after checking the attempt by the same rules.

## Versions

Any change to the layout or records raises the version. Apps refuse a higher one and ask the
player to update; they must keep reading every lower one. Files in
`benchmarks/fixtures/backup` stand for files that players already have, so a change to them
needs a new version.

## Limits

| What                          | Limit     |
| ----------------------------- | --------- |
| One photo, or one JSON record | 32 MiB    |
| Puzzles                       | 10,000    |
| Attempts                      | 50,000    |
| Moves in one attempt          | 50,000    |
| Moves in total                | 2,000,000 |
| All records without photos    | 128 MiB   |

The total size has no limit, because photos stay in the file. Writers keep to the same limits,
so an app never makes a file it would refuse.

## Files are untrusted

- Lengths are checked against the limits and the rest of the file before anything is read.
- Every record passes the rules for saved data. Attempts are replayed move by move.
- Photos must begin like a JPEG, PNG, WebP, HEIC, HEIF, AVIF, GIF, BMP, TIFF or JPEG XL file.
  SVG is refused, because it can carry scripts. Photos are not decoded.
- Checksums catch accidents, not tampering. Nothing relies on them for safety.
- There are no file names, links or compressed parts to abuse.
- One problem refuses the whole file, before anything is saved.

## Damaged saved data

A backup never drops a record silently:

- A record that breaks a rule but can be shown is kept as saved (`p`, `a`) and restored the
  same way. The player is told that such an attempt can be replayed but not continued.
- A record that cannot be shown is kept as text (`U`). It is counted, not restored, and
  the player is told to keep the file.
- A photo that cannot be read, or is not a known photo format, is left out. The player is told
  how many.

## Restoring

Nothing on the device is replaced or removed.

| The device has                                  | Result                                  |
| ----------------------------------------------- | --------------------------------------- |
| Nothing with this ID                            | Added                                   |
| The puzzle with the same clues                  | Kept, with the device's name and photo  |
| The puzzle with other clues, or only as a draft | The backup's puzzle is added beside it  |
| The attempt, with the same moves or more        | Kept                                    |
| The attempt, with only the first of these moves | The later moves are added               |
| The attempt, continued differently              | The backup's attempt is added beside it |
| Something unreadable with this ID               | The backup's record is added beside it  |

If moves are equal, the longer playing time is kept.

A record added beside another gets an ID computed from its contents, up to the first difference.
Restoring the same file again therefore finds it and changes nothing, and a later backup of the
same game continues it instead of adding a third.

The player sees these numbers first and agrees to them. The plan is made again inside the
transaction that saves. If the result would differ, nothing is saved and the player sees the new
numbers. Everything is saved in that one transaction, so a failure, a cancel or a closed app
leaves the collection as it was.

## Using it from an app

`crates/sudoku-core/tests/support/collection.rs` is a complete example in about 60 lines.

To back up:

1. `Writer::start(now)` returns the first bytes. Append what each call returns.
2. `saved_puzzle(id, json)` for every puzzle, then `saved_attempt(id, json)` for every attempt.
   Both take what is stored, so damaged records are handled. Read them in one transaction.
3. `photo(id, type, bytes)` returns what goes before and after the photo.
4. `finish()` returns the last bytes. Write to a temporary file, then rename it.

To restore:

1. Give `Reader` the file's length, then the bytes it asks for with `needs()`. `finish()`
   returns the `Contents`.
2. Run a `RestorePlan` without saving: every puzzle in order, then every attempt. Tell it what
   the device has under an ID, and repeat with another ID when it answers `LookUp`. Show
   `summary()`.
3. Run a new plan inside one write transaction, saving each `Add` and `Extend`. Commit if the
   summary is still the same.
4. For an added puzzle, read `Photo::offset` and `length` again and pass them to
   `Photo::open`, which notices if the file changed.

`BackupError` displays a message meant for players.

## In the web app

`lib/backup-create.ts` and `lib/backup-restore.ts` run in a worker, with their own Wasm module
in `lib/backup-wasm`. It is downloaded the first time a backup is made or opened, and serves both
game engines.

Photos are first copied to a temporary database, `sudoku-restore`, because an IndexedDB
transaction cannot stay open while a file is read. Restoring therefore briefly needs space for
the photos twice. Slices of the file would avoid the copy, but WebKit stores wrong bytes for
those. A restore that was cut short is cleaned up the next time the library opens. A lock allows
one restore at a time across tabs.

Measured on 2026-12-28 in the Chromium of Playwright 1.63 on a busy 8-core Linux server, with 200 puzzles, 400
attempts and 40,000 moves. Memory is what the browser used at most beyond what it used before.

|                        | Without photos | With 2 MB photos |
| ---------------------- | -------------- | ---------------- |
| File                   | 1.2 MB         | 401 MB           |
| Make a backup          | 5.8 s          | 9.7 s            |
| Check and preview      | 2.1 s          | 7.5 s            |
| Restore                | 15.2 s         | 16.8 s           |
| Memory while making    | 160 MB         | 245 MB           |
| Memory while restoring | 10 MB          | 125 MB           |

A `Blob` download with the `download` attribute saves the file. Safari has supported that on iOS
since version 13. It has been checked in WebKit on Linux, not on an iPhone.
