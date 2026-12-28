/** Every failure happens before anything is saved, or undoes what was. */
export function backupFailureMessage(error: unknown): string {
  const name = error instanceof Error || error instanceof DOMException ? error.name : '';
  if (name === 'QuotaExceededError')
    return 'There is not enough space on this device, so nothing was changed. Free some space, then try again.';
  if (name === 'NotReadableError' || name === 'NotFoundError')
    return 'This file could not be read. If it is stored online, download it to this device first.';
  // Plain errors carry messages written for players, here and in the core.
  if (error instanceof Error && name === 'Error') return error.message;
  return 'Something went wrong, so nothing was changed. Reload the page and try again.';
}
