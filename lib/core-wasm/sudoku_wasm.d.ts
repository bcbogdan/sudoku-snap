/* tslint:disable */
/* eslint-disable */
/**
 * Returns the solution count (0, 1, or 2 for several) followed by the first solution.
 */
export function solve(clues: Uint8Array): Uint8Array;
/**
 * Returns the 81 clues. The same level and seed always give the same puzzle.
 */
export function generate(level: Level, seed: bigint): Uint8Array;
/**
 * Returns the JSON record of a new attempt.
 */
export function startAttempt(puzzle_id: string, clues: Uint8Array, id: string, at: number): string;
export enum Level {
  Easy = 0,
  Medium = 1,
  Hard = 2,
  Expert = 3,
}
export enum MoveKind {
  Entry = 0,
  Note = 1,
  Undo = 2,
}
export class GameSession {
  private constructor();
  free(): void;
  [Symbol.dispose](): void;
  /**
   * Call only after the prepared move is durably saved.
   */
  commit(): void;
  /**
   * Returns `{ header, move }`, or undefined when there is nothing to save. The result
   * becomes session state only on `commit`; preparing again discards it.
   */
  prepare(kind: MoveKind, cell: number, value: number, check: boolean, at: number, active_ms?: number | null, last_active_end?: number | null): string | undefined;
  /**
   * Validates the whole saved history once; the only call whose cost grows with it.
   */
  static restore(puzzle_id: string, clues: Uint8Array, attempt: string): GameSession;
}

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
  readonly memory: WebAssembly.Memory;
  readonly __wbg_gamesession_free: (a: number, b: number) => void;
  readonly gamesession_commit: (a: number, b: number) => void;
  readonly gamesession_prepare: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number) => void;
  readonly gamesession_restore: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => void;
  readonly generate: (a: number, b: number, c: bigint) => void;
  readonly solve: (a: number, b: number, c: number) => void;
  readonly startAttempt: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number) => void;
  readonly __wbindgen_add_to_stack_pointer: (a: number) => number;
  readonly __wbindgen_export_0: (a: number, b: number) => number;
  readonly __wbindgen_export_1: (a: number, b: number, c: number) => void;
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
