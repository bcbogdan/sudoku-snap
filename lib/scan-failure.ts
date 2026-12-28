import { failedScan } from './photo-scan-messages';
import { ScanFailure } from './scan-wasm/sudoku_scan_wasm.js';

const messages: Record<ScanFailure, string> = {
  [ScanFailure.MismatchedPixels]: failedScan,
  [ScanFailure.ImageTooSmall]: 'This image is too small to read. Choose a larger one.',
  [ScanFailure.NoGrid]: 'Could not find a Sudoku grid. Try a clear photo of the whole board.',
  [ScanFailure.AmbiguousRotation]:
    'Could not tell which way up the puzzle is. Turn the photo upright and try again.',
  [ScanFailure.NoDigits]: 'No digits were recognized. Try a sharper photo.',
  [ScanFailure.Cancelled]: 'Photo reading cancelled.',
  [ScanFailure.Other]: failedScan,
};

/** Anything but a `ScanFailure` is a crash, such as running out of memory. */
export function scanFailureMessage(thrown: unknown): string {
  return messages[thrown as ScanFailure] ?? failedScan;
}
