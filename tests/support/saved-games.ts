import type { Page } from '@playwright/test';
import type { Attempt, Puzzle } from '../../lib/attempts';
import { attemptSummary, puzzleSummary, timerRecord } from '../../lib/storage-records';

export type SeedPhoto = { puzzleId: string; type: string; base64: string };

/** Opens a page of the app's origin that runs none of its code. */
export async function openBlank(page: Page) {
  await page.route('**/blank-page', (route) =>
    route.fulfill({ contentType: 'text/html', body: '<title>Blank</title>' }),
  );
  await page.goto('/blank-page');
}

/** Adds records as the app saves them. The database must exist: open the library first. */
export async function seedGames(
  page: Page,
  puzzles: Puzzle[],
  attempts: Attempt[],
  photos: SeedPhoto[] = [],
) {
  const records = {
    puzzles,
    puzzleSummaries: puzzles.map(puzzleSummary),
    attempts: attempts.map(({ moves, ...fields }) => ({
      ...fields,
      moveCount: moves.length,
      historyId: `seeded-${fields.id}`,
    })),
    attemptSummaries: attempts.map(attemptSummary),
    timers: attempts.map(timerRecord),
    attemptMoves: attempts.flatMap(({ id, moves }) =>
      moves.map((move, index) => ({ attemptId: id, index, move })),
    ),
  };
  await page.evaluate(
    async ({ records, photos }) => {
      const images = new Map(
        photos.map(({ puzzleId, type, base64 }) => [
          puzzleId,
          new Blob([Uint8Array.from(atob(base64), (c) => c.charCodeAt(0))], { type }),
        ]),
      );
      const db = await new Promise<IDBDatabase>((resolve, reject) => {
        const open = indexedDB.open('sudoku-local');
        open.onsuccess = () => resolve(open.result);
        open.onerror = () => reject(open.error);
      });
      const tx = db.transaction(Object.keys(records), 'readwrite');
      for (const [name, values] of Object.entries(records))
        for (const value of values) {
          const image = name === 'puzzles' && images.get((value as { id: string }).id);
          tx.objectStore(name).put(image ? { ...value, image } : value);
        }
      await new Promise<void>((resolve, reject) => {
        tx.oncomplete = () => resolve();
        tx.onabort = () => reject(tx.error);
      });
      db.close();
    },
    { records, photos },
  );
}

/** Everything the app can read back, with photos as type, size and SHA-256. */
export async function readGames(page: Page) {
  return page.evaluate(async () => {
    const db = await new Promise<IDBDatabase>((resolve, reject) => {
      const open = indexedDB.open('sudoku-local');
      open.onsuccess = () => resolve(open.result);
      open.onerror = () => reject(open.error);
    });
    type Saved = Record<string, unknown> & { id: string };
    const names = Array.from(db.objectStoreNames);
    const tx = db.transaction(names);
    const requests = names.map((name) => tx.objectStore(name).getAll());
    await new Promise((resolve) => (tx.oncomplete = resolve));
    db.close();
    const stores = Object.fromEntries(
      names.map((name, index) => [name, requests[index].result as Saved[]]),
    );
    const puzzles = await Promise.all(
      stores.puzzles.map(async ({ image, ...puzzle }) => {
        if (!(image instanceof Blob)) return puzzle;
        const hash = await crypto.subtle.digest('SHA-256', await image.arrayBuffer());
        const sha256 = Array.from(new Uint8Array(hash), (byte) =>
          byte.toString(16).padStart(2, '0'),
        ).join('');
        return { ...puzzle, photo: { type: image.type, size: image.size, sha256 } };
      }),
    );
    // Each save makes a new historyId, and the timer replaces the times in the header.
    const attempts = stores.attempts.map(({ historyId: _, ...header }) => {
      const { fallbackMs: _fallback, ...timer } = stores.timers.find((t) => t.id === header.id)!;
      return { ...header, ...timer };
    });
    const { puzzleSummaries, attemptSummaries, attemptMoves } = stores;
    // Key order carries no meaning, and depends on which engine wrote a record.
    const sorted = (_key: string, value: unknown) =>
      value && typeof value === 'object' && !Array.isArray(value)
        ? Object.fromEntries(Object.entries(value).sort(([a], [b]) => (a < b ? -1 : 1)))
        : value;
    return JSON.stringify(
      { puzzles, puzzleSummaries, attempts, attemptSummaries, attemptMoves },
      sorted,
    );
  });
}

export async function eraseGames(page: Page) {
  await page.evaluate(
    () =>
      new Promise<void>((resolve, reject) => {
        const request = indexedDB.deleteDatabase('sudoku-local');
        request.onsuccess = () => resolve();
        request.onerror = () => reject(request.error);
        request.onblocked = () => reject(new Error('The app still has the database open.'));
      }),
  );
}
