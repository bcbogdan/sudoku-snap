/* tslint:disable */
/* eslint-disable */
export enum Kept {
  Whole = 0,
  AsSaved = 1,
  Unreadable = 2,
}
export class BackupContents {
  private constructor();
  free(): void;
  [Symbol.dispose](): void;
  attemptId(index: number): string;
  /**
   * Returns the photo in the bytes of its range, or fails if the file changed.
   */
  openPhoto(index: number, range: Uint8Array): Uint8Array;
  photoType(index: number): string | undefined;
  /**
   * Forgets earlier placements. Place every puzzle, then every attempt, in order.
   */
  startPlan(): void;
  photoRange(index: number): PhotoRange | undefined;
  /**
   * `local` is the JSON saved on this device under `id`, or undefined if there is none.
   */
  placePuzzle(index: number, id: string, local?: string | null): string;
  placeAttempt(index: number, id: string, local?: string | null): string;
  summary(): string;
  puzzleId(index: number): string;
  readonly createdAt: number;
  readonly puzzleCount: number;
  readonly attemptCount: number;
  /**
   * Attempts that were already damaged when they were backed up.
   */
  readonly damagedCount: number;
  readonly unreadableCount: number;
}
export class BackupReader {
  free(): void;
  [Symbol.dispose](): void;
  constructor(length: number);
  /**
   * How many bytes `supply` expects next, or undefined at the end of the backup.
   */
  needs(): number | undefined;
  finish(): BackupContents;
  supply(bytes: Uint8Array): void;
}
/**
 * Collects the file's bytes until `take`. Call `take` before each photo's own bytes.
 */
export class BackupWriter {
  free(): void;
  [Symbol.dispose](): void;
  addPuzzle(id: string, json: string): Kept;
  addAttempt(id: string, json: string): Kept;
  constructor(created_at: number);
  finish(): Uint8Array;
  /**
   * Returns everything that goes before the photo. What follows it is in the next `take`.
   */
  addPhoto(puzzle_id: string, media_type: string, photo: Uint8Array): Uint8Array;
}
/**
 * The part of the file to read again for a photo.
 */
export class PhotoRange {
  private constructor();
  free(): void;
  [Symbol.dispose](): void;
  offset: number;
  length: number;
}

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
  readonly memory: WebAssembly.Memory;
  readonly __wbg_backupcontents_free: (a: number, b: number) => void;
  readonly __wbg_backupreader_free: (a: number, b: number) => void;
  readonly __wbg_backupwriter_free: (a: number, b: number) => void;
  readonly __wbg_get_photorange_length: (a: number) => number;
  readonly __wbg_get_photorange_offset: (a: number) => number;
  readonly __wbg_photorange_free: (a: number, b: number) => void;
  readonly __wbg_set_photorange_length: (a: number, b: number) => void;
  readonly __wbg_set_photorange_offset: (a: number, b: number) => void;
  readonly backupcontents_attemptCount: (a: number) => number;
  readonly backupcontents_attemptId: (a: number, b: number, c: number) => void;
  readonly backupcontents_createdAt: (a: number) => number;
  readonly backupcontents_damagedCount: (a: number) => number;
  readonly backupcontents_openPhoto: (a: number, b: number, c: number, d: number, e: number) => void;
  readonly backupcontents_photoRange: (a: number, b: number) => number;
  readonly backupcontents_photoType: (a: number, b: number, c: number) => void;
  readonly backupcontents_placeAttempt: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => void;
  readonly backupcontents_placePuzzle: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => void;
  readonly backupcontents_puzzleCount: (a: number) => number;
  readonly backupcontents_puzzleId: (a: number, b: number, c: number) => void;
  readonly backupcontents_startPlan: (a: number) => void;
  readonly backupcontents_summary: (a: number, b: number) => void;
  readonly backupcontents_unreadableCount: (a: number) => number;
  readonly backupreader_finish: (a: number, b: number) => void;
  readonly backupreader_needs: (a: number) => number;
  readonly backupreader_new: (a: number) => number;
  readonly backupreader_supply: (a: number, b: number, c: number, d: number) => void;
  readonly backupwriter_addAttempt: (a: number, b: number, c: number, d: number, e: number, f: number) => void;
  readonly backupwriter_addPhoto: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number) => void;
  readonly backupwriter_addPuzzle: (a: number, b: number, c: number, d: number, e: number, f: number) => void;
  readonly backupwriter_finish: (a: number, b: number) => void;
  readonly backupwriter_new: (a: number, b: number) => void;
  readonly __wbindgen_add_to_stack_pointer: (a: number) => number;
  readonly __wbindgen_export_0: (a: number, b: number, c: number) => void;
  readonly __wbindgen_export_1: (a: number, b: number) => number;
  readonly __wbindgen_export_2: (a: number, b: number, c: number, d: number) => number;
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
