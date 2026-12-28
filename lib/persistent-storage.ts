// Browsers may delete saved puzzles when space runs low, or after weeks without a visit,
// unless storage is marked as persistent. Some decide by how much the site is used, so an
// early refusal is not final. Firefox asks the player, which must not happen on every visit.
const ASK_AGAIN_AFTER_MS = 30 * 24 * 60 * 60 * 1000;
const askedKey = 'sudoku-snap-storage-asked';
/** Many saves open another page at once, and a page that is closing gets no answer. */
const SETTLE_MS = 2000;

let requested = false;

/** Call after a save. Never rejects, and nothing should wait for it. */
export async function requestPersistentStorage(): Promise<void> {
  if (requested || typeof navigator === 'undefined' || !navigator.storage?.persist) return;
  requested = true;
  await new Promise((resolve) => setTimeout(resolve, SETTLE_MS));
  try {
    if (await navigator.storage.persisted()) return;
    const asked = Number(localStorage.getItem(askedKey));
    if (Date.now() - asked < ASK_AGAIN_AFTER_MS) return;
    // Noted first, so that ignoring the question also counts as an answer.
    localStorage.setItem(askedKey, String(Date.now()));
    await navigator.storage.persist();
  } catch {
    // Saving works the same without it.
  }
}
