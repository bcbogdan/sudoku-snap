/* tslint:disable */
/* eslint-disable */
/**
 * Blocks its thread until the photo is read; stop the worker that runs it to cancel.
 */
export function scan(rgba: Uint8Array, width: number, height: number, progress: { readingDigits(): void }): PhotoReading;
/**
 * Thrown by `scan` as a number.
 */
export enum ScanFailure {
  MismatchedPixels = 0,
  ImageTooSmall = 1,
  NoGrid = 2,
  AmbiguousRotation = 3,
  NoDigits = 4,
  Cancelled = 5,
  /**
   * A `ScanError` added after this binding was written.
   */
  Other = 6,
}
export class PhotoReading {
  private constructor();
  free(): void;
  [Symbol.dispose](): void;
  /**
   * 81 numbers, row by row with the puzzle upright, 0 for an empty cell.
   */
  digits: Uint8Array;
  /**
   * Indices of cells the player should check.
   */
  uncertain: Uint8Array;
  /**
   * Clockwise quarter turns that make the photo match `digits`.
   */
  quarterTurns: number;
}

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
  readonly memory: WebAssembly.Memory;
  readonly __wbg_get_photoreading_digits: (a: number, b: number) => void;
  readonly __wbg_get_photoreading_quarterTurns: (a: number) => number;
  readonly __wbg_get_photoreading_uncertain: (a: number, b: number) => void;
  readonly __wbg_photoreading_free: (a: number, b: number) => void;
  readonly __wbg_set_photoreading_digits: (a: number, b: number, c: number) => void;
  readonly __wbg_set_photoreading_quarterTurns: (a: number, b: number) => void;
  readonly __wbg_set_photoreading_uncertain: (a: number, b: number, c: number) => void;
  readonly scan: (a: number, b: number, c: number, d: number, e: number, f: number) => void;
  readonly __wbindgen_add_to_stack_pointer: (a: number) => number;
  readonly __wbindgen_export_0: (a: number, b: number, c: number) => void;
  readonly __wbindgen_export_1: (a: number, b: number) => number;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;
/**
* Instantiates the given `module`, which can either be bytes or
* a precompiled `WebAssembly.Module`.
*
* @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
*
* @returns {InitOutput}
*/
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
* If `module_or_path` is {RequestInfo} or {URL}, makes a request and
* for everything else, calls `WebAssembly.instantiate` directly.
*
* @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
*
* @returns {Promise<InitOutput>}
*/
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
