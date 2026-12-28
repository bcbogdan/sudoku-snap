import type { Puzzle } from './attempts';
import type { BackupReport, Progress } from './backup-protocol';
import { BackupWriter, Kept } from './backup-wasm/sudoku_backup_wasm.js';
import { database } from './database';
import { readSavedAttempt, result, savedAttemptIds, toJSON } from './saved-attempt';

export async function createBackup(
  createdAt: number,
  progress: (progress: Progress) => void,
): Promise<{ file: Blob; report: BackupReport }> {
  const writer = new BackupWriter(createdAt);
  const report: BackupReport = {
    puzzles: 0,
    attempts: 0,
    photos: 0,
    damaged: 0,
    unreadable: 0,
    photosLeftOut: 0,
  };
  const photos = await addRecords(writer, report, progress);
  // Photos stay on disk: the file refers to them, and each is read once for its checksum.
  const parts: BlobPart[] = [];
  for (const [index, { puzzleId, image }] of photos.entries()) {
    progress({ step: 'Adding your photos…', done: index, total: photos.length });
    try {
      const bytes = new Uint8Array(await image.arrayBuffer());
      parts.push(bytesPart(writer.addPhoto(puzzleId, image.type, bytes)), image);
      report.photos++;
    } catch (error) {
      if (error instanceof WebAssembly.RuntimeError) throw error;
      // One photo the browser lost must not cost the player the whole backup.
      console.warn('A photo is not in the backup.', error);
      report.photosLeftOut++;
    }
  }
  parts.push(bytesPart(writer.finish()));
  // An unknown type keeps browsers from opening or unpacking the file instead of saving it.
  return { file: new Blob(parts, { type: 'application/octet-stream' }), report };
}

const bytesPart = (bytes: Uint8Array) => bytes as Uint8Array<ArrayBuffer>;

/** Reads in one transaction, so moves made meanwhile are either all there or not at all. */
async function addRecords(
  writer: BackupWriter,
  report: BackupReport,
  progress: (progress: Progress) => void,
) {
  const db = await database();
  const tx = db.transaction(
    ['puzzles', 'puzzleSummaries', 'attempts', 'attemptMoves', 'attemptSummaries', 'timers'],
    'readonly',
  );
  const photos: { puzzleId: string; image: Blob }[] = [];
  const puzzleIds = new Set<string>();
  for (const store of ['puzzles', 'puzzleSummaries'])
    for (const key of await result(tx.objectStore(store).getAllKeys())) puzzleIds.add(String(key));
  const attemptIds = await savedAttemptIds(tx);
  const total = puzzleIds.size + attemptIds.length;
  let done = 0;
  const advance = () => progress({ step: 'Reading your puzzles…', done: done++, total });

  for (const id of puzzleIds) {
    advance();
    const puzzle = await result<Puzzle | undefined>(tx.objectStore('puzzles').get(id));
    const { image, ...record } = puzzle ?? {
      summary: await result(tx.objectStore('puzzleSummaries').get(id)),
      image: undefined,
    };
    if (writer.addPuzzle(id, toJSON(record)) === Kept.Unreadable) report.unreadable++;
    else report.puzzles++;
    if (image) photos.push({ puzzleId: id, image });
  }
  for (const id of attemptIds) {
    advance();
    const saved = await readSavedAttempt(tx, id);
    if (saved === undefined) continue;
    const kept = writer.addAttempt(id, saved);
    if (kept === Kept.Unreadable) report.unreadable++;
    else report.attempts++;
    if (kept === Kept.AsSaved) report.damaged++;
  }
  return photos;
}
