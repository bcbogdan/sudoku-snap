import type { PhotoReading } from './photo-reader';
import type { ScanReply, ScanRequest } from './photo-scan-protocol';
import { failedDownload, failedScan, unreadableFile } from './photo-scan-messages';

/** The scanner reduces anything larger to this, so decoding more only costs memory. */
const LONGEST_SIDE = 1800;
const SILENCE_LIMIT_MS = 60_000;

export interface RustReading extends PhotoReading {
  /** Clockwise quarter turns that make the photo match the board. */
  quarterTurns: number;
}

/** Each photo gets its own worker, because stopping the worker is what cancels the scan. */
export async function readSudoku(
  file: File,
  progress: (message: string) => void,
  { signal }: { signal?: AbortSignal } = {},
): Promise<RustReading> {
  signal?.throwIfAborted();
  if (
    typeof Worker === 'undefined' ||
    typeof OffscreenCanvas === 'undefined' ||
    typeof createImageBitmap === 'undefined'
  )
    throw new Error('This browser is too old to read photos. Update it, or enter clues by hand.');
  progress('Loading the local image reader…');
  const size = workingSize(await photoSize(file, signal));
  return scanInWorker({ file, ...size }, progress, signal);
}

/** Rounds as the scanner does, so that it has nothing left to reduce. */
export function workingSize({ width, height }: { width: number; height: number }) {
  const longest = Math.max(width, height, 1);
  const scaled = (side: number) =>
    Math.max(1, longest > LONGEST_SIDE ? Math.floor((side * LONGEST_SIDE) / longest) : side);
  return { width: scaled(width), height: scaled(height) };
}

/** Reads only the file's header, and swaps the sides if its Exif orientation says so. */
async function photoSize(
  file: File,
  signal?: AbortSignal,
): Promise<{ width: number; height: number }> {
  const url = URL.createObjectURL(file);
  const image = new Image();
  let cancel = () => {};
  try {
    return await new Promise((resolve, reject) => {
      cancel = () => reject(signal!.reason);
      signal?.addEventListener('abort', cancel);
      image.onload = () => resolve({ width: image.naturalWidth, height: image.naturalHeight });
      image.onerror = () => reject(new Error(unreadableFile));
      image.src = url;
    });
  } finally {
    signal?.removeEventListener('abort', cancel);
    URL.revokeObjectURL(url);
  }
}

function scanInWorker(
  request: ScanRequest,
  progress: (message: string) => void,
  signal?: AbortSignal,
): Promise<RustReading> {
  return new Promise((resolve, reject) => {
    const worker = new Worker(new URL('./photo-scan.worker.ts', import.meta.url), {
      type: 'module',
    });
    let timer: ReturnType<typeof setTimeout>;
    let started = false;
    const finish = (settle: () => void) => {
      clearTimeout(timer);
      worker.terminate();
      signal?.removeEventListener('abort', cancel);
      settle();
    };
    const fail = (message: string) => finish(() => reject(new Error(message)));
    const cancel = () => finish(() => reject(signal!.reason));
    const expectReply = () => {
      clearTimeout(timer);
      timer = setTimeout(
        () => fail('Photo reading took too long. Check your connection and try again.'),
        SILENCE_LIMIT_MS,
      );
    };
    signal?.addEventListener('abort', cancel);
    worker.onmessage = ({ data }: MessageEvent<ScanReply>) => {
      started = true;
      if (data.type === 'progress') {
        expectReply();
        progress(data.message);
      } else if (data.type === 'error') fail(data.message);
      else
        finish(() =>
          resolve({
            board: data.board,
            uncertain: data.uncertain,
            quarterTurns: data.quarterTurns,
          }),
        );
    };
    worker.onerror = (event) => {
      event.preventDefault();
      // Without any reply, the worker's own script is what did not arrive.
      fail(started ? failedScan : failedDownload);
    };
    worker.onmessageerror = () => fail(failedScan);
    expectReply();
    worker.postMessage(request);
  });
}
