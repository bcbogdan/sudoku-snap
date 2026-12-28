/** Which scanner the build under test uses. Set the same variable for the build and the tests. */
export const usesRustScanner = process.env.NEXT_PUBLIC_SUDOKU_SCANNER !== 'current';

/** The largest file that a scan downloads. Holding or failing it holds or fails the scan. */
export const scannerAsset = usesRustScanner
  ? '**/sudoku_scan_wasm_bg.*.wasm'
  : '**/vendor/opencv.js';

const rustFile = /\/sudoku_scan_wasm_bg\.[^/]*\.wasm$/;
const currentFile = /\/vendor\//;
export const isScannerFile = (url: string) => (usesRustScanner ? rustFile : currentFile).test(url);
export const isOtherScannerFile = (url: string) =>
  (usesRustScanner ? currentFile : rustFile).test(url);
