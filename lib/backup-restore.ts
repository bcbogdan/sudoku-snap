import type { Attempt, Puzzle } from './attempts';
import type { Progress, RestorePreview, RestoreSummary } from './backup-protocol';
import { BackupReader, type BackupContents } from './backup-wasm/sudoku_backup_wasm.js';
import { database } from './database';
import { finished, withPhotoStore, type PhotoStore } from './restore-photos';
import { readSavedAttempt, result, toJSON } from './saved-attempt';
import { moveRange } from './storage-history';
import { putAttempt, putPuzzle } from './storage-records';

type Report = (progress: Progress) => void;
type Placement<T> =
  | { action: 'add'; value: T }
  | { action: 'extend'; value: T }
  | { action: 'keep' }
  | { action: 'lookUp'; value: string };

/** What saving does with each placed record. Left out for a preview. */
interface Changes {
  addPuzzle(index: number, puzzle: Puzzle): void;
  putAttempt(attempt: Attempt, savedMoves: number): void;
}

const allStores = [
  'puzzles',
  'puzzleSummaries',
  'attempts',
  'attemptMoves',
  'attemptSummaries',
  'timers',
];

/** Checks the whole file. Reads ahead, because most records are far smaller than a read. */
export async function openBackup(file: Blob, progress: Report): Promise<BackupContents> {
  const chunkSize = 1024 * 1024;
  const reader = new BackupReader(file.size);
  let chunk = new Uint8Array();
  let chunkStart = 0;
  let offset = 0;
  for (let count = reader.needs(); count !== undefined; count = reader.needs()) {
    if (offset + count > chunkStart + chunk.length) {
      progress({ step: 'Checking the backup…', done: offset, total: file.size });
      const end = offset + Math.max(count, chunkSize);
      chunk = new Uint8Array(await file.slice(offset, end).arrayBuffer());
      chunkStart = offset;
    }
    const start = offset - chunkStart;
    reader.supply(chunk.subarray(start, start + count));
    offset += count;
  }
  return reader.finish();
}

export async function previewRestore(contents: BackupContents): Promise<RestorePreview> {
  const db = await database();
  await place(db.transaction(allStores, 'readonly'), contents);
  return describe(contents);
}

/**
 * Saves everything or nothing. Reports `changed`, having saved nothing, if this would now do
 * something other than what the player agreed to.
 */
export async function restoreBackup(
  file: Blob,
  contents: BackupContents,
  agreed: RestoreSummary,
  progress: Report,
  signal: AbortSignal,
): Promise<{ outcome: 'restored' | 'changed'; preview: RestorePreview }> {
  const db = await database();
  return withPhotoStore(async (store) => {
    const added: number[] = [];
    await place(db.transaction(allStores, 'readonly'), contents, {
      addPuzzle: (index) => added.push(index),
      putAttempt() {},
    });
    const photos = await keepPhotos(file, contents, added, store, progress, signal);

    signal.throwIfAborted();
    const tx = db.transaction(allStores, 'readwrite');
    const saved = finished(tx);
    // Awaited below. Without this, an earlier failure would also be reported as unhandled.
    saved.catch(() => {});
    const cancel = () => abort(tx);
    signal.addEventListener('abort', cancel);
    try {
      let missingPhoto = false;
      await place(
        tx,
        contents,
        {
          addPuzzle(index, puzzle) {
            const image = photos.get(index);
            missingPhoto ||= !image && contents.photoType(index) !== undefined;
            putPuzzle(tx, image ? { ...puzzle, image } : puzzle);
          },
          putAttempt: (attempt, savedMoves) => putAttempt(tx, attempt, savedMoves),
        },
        progress,
      );
      const preview = describe(contents);
      if (missingPhoto || toJSON(preview.summary) !== toJSON(agreed)) {
        abort(tx);
        return { outcome: 'changed' as const, preview };
      }
      await saved;
      return { outcome: 'restored' as const, preview };
    } catch (error) {
      abort(tx);
      await saved.catch(() => {});
      signal.throwIfAborted();
      // A failed write also fails the requests after it, so the first cause is the useful one.
      throw tx.error ?? error;
    } finally {
      signal.removeEventListener('abort', cancel);
    }
  });
}

async function keepPhotos(
  file: Blob,
  contents: BackupContents,
  added: readonly number[],
  store: PhotoStore,
  progress: Report,
  signal: AbortSignal,
): Promise<Map<number, Blob>> {
  const photos = new Map<number, Blob>();
  const withPhoto = added.filter((index) => contents.photoType(index) !== undefined);
  for (const [done, index] of withPhoto.entries()) {
    signal.throwIfAborted();
    progress({ step: 'Copying your photos…', done, total: withPhoto.length });
    const { offset, length } = contents.photoRange(index)!;
    const range = new Uint8Array(await file.slice(offset, offset + length).arrayBuffer());
    const bytes = contents.openPhoto(index, range) as Uint8Array<ArrayBuffer>;
    const photo = new Blob([bytes], { type: contents.photoType(index) });
    photos.set(index, await store.keep(index, photo));
  }
  return photos;
}

/** Follows the core's plan. Awaits only this transaction's requests, which keeps it open. */
async function place(
  tx: IDBTransaction,
  contents: BackupContents,
  changes?: Changes,
  progress?: Report,
) {
  contents.startPlan();
  const total = contents.puzzleCount + contents.attemptCount;
  for (let index = 0; index < contents.puzzleCount; index++) {
    progress?.({ step: 'Saving your puzzles…', done: index, total });
    let id = contents.puzzleId(index);
    for (;;) {
      const local = await readSavedPuzzle(tx, id);
      const placed = JSON.parse(contents.placePuzzle(index, id, local)) as Placement<Puzzle>;
      if (placed.action === 'add') changes?.addPuzzle(index, placed.value);
      if (placed.action !== 'lookUp') break;
      id = placed.value;
    }
  }
  for (let index = 0; index < contents.attemptCount; index++) {
    progress?.({ step: 'Saving your attempts…', done: contents.puzzleCount + index, total });
    let id = contents.attemptId(index);
    for (;;) {
      const local = await readSavedAttempt(tx, id);
      const placed = JSON.parse(contents.placeAttempt(index, id, local)) as Placement<Attempt>;
      if (placed.action === 'add') changes?.putAttempt(placed.value, 0);
      if (placed.action === 'extend') {
        const savedMoves = await result(tx.objectStore('attemptMoves').count(moveRange(id)));
        changes?.putAttempt(placed.value, savedMoves);
      }
      if (placed.action !== 'lookUp') break;
      id = placed.value;
    }
  }
}

async function readSavedPuzzle(tx: IDBTransaction, id: string): Promise<string | undefined> {
  const puzzle = await result<Puzzle | undefined>(tx.objectStore('puzzles').get(id));
  if (puzzle) {
    const { image: _image, ...record } = puzzle;
    return toJSON(record);
  }
  const summary = await result(tx.objectStore('puzzleSummaries').get(id));
  return summary && toJSON({ summary });
}

function describe(contents: BackupContents): RestorePreview {
  return {
    createdAt: contents.createdAt,
    damaged: contents.damagedCount,
    unreadable: contents.unreadableCount,
    summary: JSON.parse(contents.summary()) as RestoreSummary,
  };
}

function abort(tx: IDBTransaction) {
  try {
    tx.abort();
  } catch {
    // Already finished, so there is nothing left to undo.
  }
}
