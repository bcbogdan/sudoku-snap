# Game engine and storage contract

Game rules run in the shared Rust core through `lib/core-wasm`. Building with
`NEXT_PUBLIC_SUDOKU_ENGINE=typescript` selects the previous TypeScript engine, which
stays only until the Rust one has proven itself. Both use the same saved records.

`lib/game-engine.ts` defines the prepare/commit/discard interface both engines implement.
Storage owns durable publication. The Rust engine keeps one attempt's history resident in
Wasm, identified by its saved `historyId`, and receives focused time with each command. A
history that contradicts itself stays readable but cannot be continued.

## Saving a move

1. Obtain the cached immutable-clue solution, or solve in a worker before opening
   the write transaction. Undo does not require solving.
2. Read current puzzle, bounded attempt header and authoritative timer inside the
   transaction. Reject stale revisions; never trust caller-supplied history.
3. Reuse immutable history only when the fresh complete header matches its cache
   identity; otherwise reconstruct indexed move records.
4. Merge timing, prepare the command, append at most one move and atomically
   update header/history identity, timer and summaries. No-op commands avoid
   rewriting attempt history/summaries.
5. Resolve and publish only after transaction completion. Abort discards the
   prepared result. If publication fails after commit, reload the durable move
   once; never replay the command.

Schema 3 migration atomically converts schema-1/2 histories while retaining
photos, sharing keys and authoritative timer checkpoints. Cold reconstruction
and migration remain O(N); warm storage avoids transferring historical snapshots.
All authorized history changes must update the header identity in the same
transaction. Out-of-band history corruption without invalidation is not detected
by bounded warm reads.

Restoring a backup writes many records in one transaction through the same
`lib/storage-records.ts` functions, giving each changed history a new `historyId`. A game open in
another tab then reports the change instead of saving over it. See
[the backup format](backup-format.md).

## Regression coverage

- `tests/storage-incremental.test.ts`: migration/rollback, bounded appends,
  immutable histories, fresh metadata, stale tabs, abort/discard, post-commit
  recovery, timer overlap and cold corruption.
- `tests/storage-performance.test.ts`: legacy migration, timer checkpoints,
  completion and bounded storage paths.
- `tests/game-persistence.spec.ts`: production timer/stale-revision behavior,
  aborted move/reload, no-op writes and a failed engine download.
- `tests/backup.test.ts` and `tests/backup.spec.ts`: round trips, conflicts, refused
  files, full storage, cancelled restores and several tabs.
- `tests/core-parity.test.ts`: random games through both engines.
- `benchmarks/storage-browser-check.ts`: standalone real Chromium storage/worker
  checks, including schema-3 migration and bounded I/O.

Run `npm test`, `npm run typecheck`, `npm run build`, `npm run test:e2e`.
See [current verification and historical measurements](core-correctness-performance.md).
