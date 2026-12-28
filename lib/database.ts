import { forgetHistory } from './storage-history';
import { upgradeStorage } from './storage-records';

let connection: Promise<IDBDatabase> | undefined;
/** The one connection each page or worker holds. */
export function database() {
  if (connection) return connection;
  connection = new Promise<IDBDatabase>((resolve, reject) => {
    const request = indexedDB.open('sudoku-local', 3);
    let blocked = false;
    request.onupgradeneeded = (event) => {
      upgradeStorage(request.result, request.transaction!, event.oldVersion);
    };
    request.onerror = () => reject(request.error ?? new Error('Could not open local storage.'));
    request.onblocked = () => {
      blocked = true;
      reject(new Error('Close other Sudoku tabs, then reload to open storage.'));
    };
    request.onsuccess = () => {
      const db = request.result;
      if (blocked) {
        db.close();
        return;
      }
      db.onversionchange = () => {
        db.close();
        connection = undefined;
        forgetHistory();
      };
      resolve(db);
    };
  }).catch((error) => {
    connection = undefined;
    throw error;
  });
  return connection;
}
