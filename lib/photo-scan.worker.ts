import type { ScanReply, ScanRequest } from './photo-scan-protocol';
import { failedDownload, failedScan, unreadableFile } from './photo-scan-messages';
import { scanFailureMessage } from './scan-failure';
import init, { scan } from './scan-wasm/sudoku_scan_wasm.js';

const send = (reply: ScanReply) => self.postMessage(reply);

async function decode({ file, width, height }: ScanRequest): Promise<ImageData> {
  // Safari needs far less memory for a large photo when it is resized while decoding.
  const bitmap = await createImageBitmap(file, {
    resizeWidth: width,
    resizeHeight: height,
    resizeQuality: 'high',
  });
  const context = new OffscreenCanvas(width, height).getContext('2d', {
    willReadFrequently: true,
  })!;
  // Browsers that ignore the resize options return the full photo, which this reduces.
  context.imageSmoothingQuality = 'high';
  context.drawImage(bitmap, 0, 0, width, height);
  bitmap.close();
  return context.getImageData(0, 0, width, height);
}

function explain(message: string) {
  return (cause: unknown) => {
    throw new Error(message, { cause });
  };
}

async function read(request: ScanRequest) {
  const [pixels] = await Promise.all([
    decode(request).catch(explain(unreadableFile)),
    init().catch(explain(failedDownload)),
  ]);
  send({ type: 'progress', message: 'Finding the Sudoku grid…' });
  const { data, width, height } = pixels;
  try {
    const reading = scan(new Uint8Array(data.buffer), width, height, {
      readingDigits: () => send({ type: 'progress', message: 'Reading the clues…' }),
    });
    send({
      type: 'result',
      board: Array.from(reading.digits),
      uncertain: Array.from(reading.uncertain),
      quarterTurns: reading.quarterTurns,
    });
  } catch (thrown) {
    send({ type: 'error', message: scanFailureMessage(thrown) });
  }
}

self.onmessage = ({ data }: MessageEvent<ScanRequest>) =>
  read(data).catch((error: unknown) =>
    send({ type: 'error', message: error instanceof Error ? error.message : failedScan }),
  );
