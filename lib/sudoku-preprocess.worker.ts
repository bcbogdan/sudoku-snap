/// <reference lib="webworker" />

import type CV from '@techstark/opencv-js';
import { detectGrid, extractDigitCell, orderCorners, warpToGrid } from './sudoku-image-processing';
import type { PreprocessRequest, PreprocessResponse } from './sudoku-reader-protocol';

declare const self: DedicatedWorkerGlobalScope & { cv: typeof CV };
let cvPromise: Promise<{ cv: typeof CV }> | undefined;
function loadCV(): Promise<{ cv: typeof CV }> {
  if (cvPromise) return cvPromise;
  cvPromise = new Promise((resolve, reject) => {
    const timeout = setTimeout(
      () => reject(new Error('Image reader took too long to load. Please retry.')),
      60000,
    );
    try {
      self.importScripts('/vendor/opencv.js');
      const module = self.cv;
      const ready = () => {
        clearTimeout(timeout);
        resolve({ cv: module });
      };
      // Do not resolve a Promise with the legacy Emscripten module itself: its
      // then() returns itself, causing endless Promise assimilation.
      if (module.Mat) ready();
      else module.onRuntimeInitialized = ready;
    } catch (error) {
      clearTimeout(timeout);
      reject(
        new Error(
          'Could not load the local image reader. Reload the page and retry, or enter clues by hand.',
          { cause: error },
        ),
      );
    }
  }).catch((error) => {
    cvPromise = undefined;
    throw error;
  }) as Promise<{ cv: typeof CV }>;
  return cvPromise;
}
function canvas(width: number, height: number) {
  return new OffscreenCanvas(width, height);
}
type Region = { x: number; y: number; width: number; height: number };

function regionScale({ width, height }: Region) {
  return Math.min(1, 1800 / Math.max(width, height));
}

function grayRegion(cv: typeof CV, bitmap: ImageBitmap, region: Region) {
  const scale = regionScale(region);
  const width = Math.round(region.width * scale);
  const height = Math.round(region.height * scale);
  const context = canvas(width, height).getContext('2d')!;
  context.drawImage(bitmap, region.x, region.y, region.width, region.height, 0, 0, width, height);
  const source = cv.matFromImageData(context.getImageData(0, 0, width, height));
  const image = new cv.Mat();
  cv.cvtColor(source, image, cv.COLOR_RGBA2GRAY);
  source.delete();
  return { image, scale };
}

// The grid with a margin, in full-resolution pixels.
function regionAround(
  points: readonly { x: number; y: number }[],
  scale: number,
  whole: Region,
): Region {
  const xs = points.map(({ x }) => x / scale);
  const ys = points.map(({ y }) => y / scale);
  const margin =
    Math.max(Math.max(...xs) - Math.min(...xs), Math.max(...ys) - Math.min(...ys)) / 10;
  const x = Math.max(0, Math.floor(Math.min(...xs) - margin));
  const y = Math.max(0, Math.floor(Math.min(...ys) - margin));
  return {
    x,
    y,
    width: Math.min(whole.width, Math.ceil(Math.max(...xs) + margin)) - x,
    height: Math.min(whole.height, Math.ceil(Math.max(...ys) + margin)) - y,
  };
}

async function preprocess(
  file: File,
  progress: (message: string, stage?: 'processing') => void,
): Promise<{
  cells: { index: number; image: Uint8Array; deslanted: Uint8Array; condensed: Uint8Array }[];
  uncertain: number[];
}> {
  progress('Loading the local image reader…');
  if (typeof OffscreenCanvas === 'undefined' || typeof createImageBitmap === 'undefined')
    throw new Error(
      'Photo reading needs OffscreenCanvas and ImageBitmap support. Update your browser, or enter clues by hand.',
    );
  const { cv } = await loadCV();
  const bitmap = await createImageBitmap(file).catch((cause: unknown) => {
    throw new Error('This image could not be opened. Try a JPEG or PNG.', { cause });
  });
  const mats: { delete(): void }[] = [];
  const own = <T extends { delete(): void }>(m: T): T => {
    mats.push(m);
    return m;
  };
  try {
    progress('Finding the Sudoku grid…', 'processing');
    const whole = { x: 0, y: 0, width: bitmap.width, height: bitmap.height };
    let { image, scale } = grayRegion(cv, bitmap, whole);
    let gray = own(image);
    let points = detectGrid(cv, gray);
    const closer = points.length === 4 ? regionAround(points, scale, whole) : null;
    // Shrinking a large photo costs a small grid its detail, so read that part again.
    if (closer && regionScale(closer) > scale * 1.25) {
      ({ image, scale } = grayRegion(cv, bitmap, closer));
      own(image);
      const found = detectGrid(cv, image);
      if (found.length === 4) {
        gray = image;
        points = found;
      }
    }
    if (points.length !== 4)
      throw new Error('Could not find a Sudoku grid. Try a clear photo of the whole board.');
    const corners = orderCorners(points);
    if (!corners) throw new Error('Please rotate the photo so the board is upright.');
    const flat = own(new cv.Mat()),
      ink = own(new cv.Mat());
    warpToGrid(cv, gray, flat, corners);
    cv.adaptiveThreshold(
      flat,
      ink,
      255,
      cv.ADAPTIVE_THRESH_GAUSSIAN_C,
      cv.THRESH_BINARY_INV,
      31,
      12,
    );
    const cells: {
      index: number;
      image: Uint8Array;
      deslanted: Uint8Array;
      condensed: Uint8Array;
    }[] = [];
    const uncertain: number[] = [];
    let recoveryInk: CV.Mat | undefined;
    const recoverInk = () => {
      if (!recoveryInk) {
        recoveryInk = own(new cv.Mat());
        cv.adaptiveThreshold(
          flat,
          recoveryInk,
          255,
          cv.ADAPTIVE_THRESH_GAUSSIAN_C,
          cv.THRESH_BINARY_INV,
          31,
          8,
        );
      }
      return recoveryInk;
    };
    for (let index = 0; index < 81; index++) {
      const { digit: extracted, uncertain: partial } = extractDigitCell(cv, ink, index, recoverInk);
      if (partial) uncertain.push(index);
      if (!extracted) continue;
      const { width: w, height: h, pixels } = extracted;
      const digit = canvas(w, h),
        ctx = digit.getContext('2d')!,
        data = new ImageData(pixels, w, h);
      ctx.putImageData(data, 0, 0);
      const normalized = canvas(160, 160),
        nctx = normalized.getContext('2d')!;
      nctx.fillStyle = 'white';
      nctx.fillRect(0, 0, 160, 160);
      const factor = 110 / Math.max(w, h);
      nctx.drawImage(digit, (160 - w * factor) / 2, (160 - h * factor) / 2, w * factor, h * factor);
      const blob = await normalized.convertToBlob({ type: 'image/png' });
      // A bounded alternate view counteracts a modest right-leaning italic
      // stroke. OCR uses it only when the unchanged primary read is weak.
      const deslanted = canvas(160, 160),
        dctx = deslanted.getContext('2d')!;
      dctx.fillStyle = 'white';
      dctx.fillRect(0, 0, 160, 160);
      dctx.translate(80, 80);
      dctx.transform(1, 0, -0.2, 1, 0, 0);
      dctx.drawImage(normalized, -80, -80);
      const alternate = await deslanted.convertToBlob({ type: 'image/png' });
      // Preserve the accepted de-slanted read; modest width normalization is
      // only a final fallback when both earlier OCR views remain weak.
      dctx.resetTransform();
      dctx.fillRect(0, 0, 160, 160);
      dctx.setTransform(0.8, 0, -0.2, 1, 80, 80);
      dctx.drawImage(normalized, -80, -80);
      const condensed = await deslanted.convertToBlob({ type: 'image/png' });
      cells.push({
        index,
        image: new Uint8Array(await blob.arrayBuffer()),
        deslanted: new Uint8Array(await alternate.arrayBuffer()),
        condensed: new Uint8Array(await condensed.arrayBuffer()),
      });
    }
    return { cells, uncertain };
  } finally {
    bitmap.close();
    for (const mat of mats.reverse()) mat.delete();
  }
}

self.onmessage = async ({ data }: MessageEvent<PreprocessRequest>) => {
  const send = (message: PreprocessResponse, transfer: Transferable[] = []) =>
    self.postMessage(message, transfer);
  try {
    const result = await preprocess(data.file, (message, stage) =>
      send({ type: 'progress', message, stage }),
    );
    send(
      { type: 'result', ...result },
      result.cells.flatMap(({ image, deslanted, condensed }) => [
        image.buffer as ArrayBuffer,
        deslanted.buffer as ArrayBuffer,
        condensed.buffer as ArrayBuffer,
      ]),
    );
  } catch (error) {
    send({ type: 'error', message: error instanceof Error ? error.message : String(error) });
  }
};
