import type { Attempt } from './attempts';
import { moveRange, readAttemptHistory, type AttemptHeader } from './storage-history';
import { mergeTimer, type TimerRecord } from './storage-records';

/** Keeps a transaction usable, as long as nothing but its own requests is awaited. */
export function result<T>(request: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}

/** Records with values JSON cannot hold are damaged, and only need to be told apart. */
export function toJSON(record: unknown): string {
  try {
    return JSON.stringify(record) ?? 'null';
  } catch {
    return 'null';
  }
}

/**
 * Returns the attempt as the core reads it, or undefined if nothing is saved under this ID.
 * Leftovers of a damaged attempt come back in a shape the core reports as unreadable.
 */
export async function readSavedAttempt(
  tx: IDBTransaction,
  id: string,
): Promise<string | undefined> {
  const [header, timer] = await Promise.all([
    result<AttemptHeader | undefined>(tx.objectStore('attempts').get(id)),
    result<TimerRecord | undefined>(tx.objectStore('timers').get(id)),
  ]);
  const attempt =
    header &&
    (await new Promise<Attempt | undefined>((resolve) =>
      readAttemptHistory(tx, header, resolve, () => resolve(undefined)),
    ));
  if (attempt) return toJSON(mergeTimer(attempt, timer));
  const [moves, summary] = await Promise.all([
    result(tx.objectStore('attemptMoves').getAll(moveRange(id))),
    result(tx.objectStore('attemptSummaries').get(id)),
  ]);
  if (!header && !timer && !summary && !moves.length) return undefined;
  return toJSON({ header, timer, summary, moves });
}

/** Includes attempts of which only some records are left. */
export async function savedAttemptIds(tx: IDBTransaction): Promise<string[]> {
  const ids = new Set<string>();
  for (const store of ['attempts', 'attemptSummaries', 'timers'])
    for (const key of await result(tx.objectStore(store).getAllKeys())) ids.add(String(key));
  const request = tx.objectStore('attemptMoves').openKeyCursor();
  for (let cursor = await result(request); cursor; cursor = await result(request)) {
    const [id] = cursor.key as [string, number];
    ids.add(id);
    // Arrays sort after every number, so this skips the rest of the attempt's moves.
    cursor.continue([id, []]);
  }
  return [...ids];
}
