export interface ScanRequest {
  file: File;
  /** Size to decode to, after the photo's Exif orientation has been applied. */
  width: number;
  height: number;
}

export type ScanReply =
  | { type: 'progress'; message: string }
  | { type: 'result'; board: number[]; uncertain: number[]; quarterTurns: number }
  | { type: 'error'; message: string };
