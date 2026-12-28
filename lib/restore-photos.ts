// Photos wait here until every record can be saved in one transaction, which cannot stay
// open while a file is read. Storing slices of the backup file instead would avoid this
// copy, but Safari then stores bytes from the start of the file, not from the slice.
import { result } from './saved-attempt';

const name = 'sudoku-restore';

/** Runs alone across tabs. Leftovers of a restore that was cut short are removed first. */
export async function withPhotoStore<T>(use: (store: PhotoStore) => Promise<T>): Promise<T> {
  return exclusively(
    async () => {
      await remove();
      const store = await PhotoStore.open();
      try {
        return await use(store);
      } finally {
        store.close();
        await remove();
      }
    },
    () => {
      throw new Error('A backup is being restored in another tab. Wait for it to finish.');
    },
  );
}

/** Frees the space of a restore that was cut short by closing the tab. */
export async function removeInterruptedRestore(): Promise<void> {
  try {
    await exclusively(remove, () => {});
  } catch {
    // The next restore tries again.
  }
}

export class PhotoStore {
  private constructor(private readonly db: IDBDatabase) {}

  static async open(): Promise<PhotoStore> {
    const request = indexedDB.open(name, 1);
    request.onupgradeneeded = () => request.result.createObjectStore('photos');
    return new PhotoStore(await result(request));
  }

  /** Returns a photo the browser keeps on disk, unlike the one passed in. */
  async keep(key: number, photo: Blob): Promise<Blob> {
    const tx = this.db.transaction('photos', 'readwrite');
    tx.objectStore('photos').put(photo, key);
    await finished(tx);
    return result(this.db.transaction('photos').objectStore('photos').get(key));
  }

  close() {
    this.db.close();
  }
}

export function finished(tx: IDBTransaction): Promise<void> {
  return new Promise((resolve, reject) => {
    tx.oncomplete = () => resolve();
    tx.onabort = () => reject(tx.error ?? new DOMException('Cancelled.', 'AbortError'));
  });
}

function remove(): Promise<unknown> {
  return result(indexedDB.deleteDatabase(name));
}

async function exclusively<T>(work: () => Promise<T>, unavailable: () => T): Promise<T> {
  if (typeof navigator === 'undefined' || !navigator.locks) return work();
  return navigator.locks.request(name, { ifAvailable: true }, async (lock) =>
    lock ? work() : unavailable(),
  );
}
