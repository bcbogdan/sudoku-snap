import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import sharp, { type Sharp } from 'sharp';
import { readSudoku as currentScanner } from '../lib/localSudokuReader';
import { loadPhotoReader } from '../lib/photo-reader';
import { failedDownload, failedScan, unreadableFile } from '../lib/photo-scan-messages';
import type { ScanReply } from '../lib/photo-scan-protocol';
import { readSudoku as rustScanner, workingSize } from '../lib/rust-photo-reader';
import { scanFailureMessage } from '../lib/scan-failure';
import { initSync, scan, ScanFailure } from '../lib/scan-wasm/sudoku_scan_wasm.js';
import expected from './fixtures/expected.json';

initSync({
  module: readFileSync(new URL('../lib/scan-wasm/sudoku_scan_wasm_bg.wasm', import.meta.url)),
});

test('the Rust scanner reads photos unless a build selects the previous one', async (t) => {
  const original = process.env.NEXT_PUBLIC_SUDOKU_SCANNER;
  t.after(() => {
    if (original === undefined) delete process.env.NEXT_PUBLIC_SUDOKU_SCANNER;
    else process.env.NEXT_PUBLIC_SUDOKU_SCANNER = original;
  });
  process.env.NEXT_PUBLIC_SUDOKU_SCANNER = 'current';
  assert.equal(await loadPhotoReader(), currentScanner);
  for (const value of ['', 'rust', 'Current']) {
    process.env.NEXT_PUBLIC_SUDOKU_SCANNER = value;
    assert.equal(await loadPhotoReader(), rustScanner, `"${value}"`);
  }
  delete process.env.NEXT_PUBLIC_SUDOKU_SCANNER;
  assert.equal(await loadPhotoReader(), rustScanner);
});

test('every scan failure has a plain message', () => {
  const failures = Object.values(ScanFailure).filter((value) => typeof value === 'number');
  assert.equal(failures.length, 7);
  for (const failure of failures) {
    const message = scanFailureMessage(failure);
    assert.match(message, /^[A-Z].*\.$/);
    assert.doesNotMatch(message, /pixel|buffer|wasm|undefined/i);
  }
  assert.match(scanFailureMessage(ScanFailure.NoGrid), /Could not find a Sudoku grid/);
  assert.equal(scanFailureMessage(new Error('unreachable')), failedScan);
});

const noProgress = { readingDigits() {} };

async function failureOf(image: Sharp) {
  const { data, info } = await image.ensureAlpha().raw().toBuffer({ resolveWithObject: true });
  try {
    scan(data, info.width, info.height, noProgress);
  } catch (thrown) {
    return thrown;
  }
}

test('the scanner module reports each problem by its own code', async () => {
  const blank = (side: number) =>
    sharp({ create: { width: side, height: side, channels: 3, background: 'white' } });
  assert.equal(await failureOf(blank(400)), ScanFailure.NoGrid);
  assert.equal(await failureOf(blank(100)), ScanFailure.ImageTooSmall);
  const lines = Array.from({ length: 10 }, (_, i) => 50 + i * 60)
    .map((at) => `M50 ${at}H590M${at} 50V590`)
    .join('');
  const empty = Buffer.from(
    `<svg xmlns="http://www.w3.org/2000/svg" width="640" height="640"><rect width="640" height="640" fill="white"/><path d="${lines}" stroke="black" stroke-width="3"/></svg>`,
  );
  assert.equal(await failureOf(sharp(empty)), ScanFailure.NoDigits);
  assert.throws(
    () => scan(new Uint8Array(5), 200, 200, noProgress),
    (thrown) => thrown === ScanFailure.MismatchedPixels,
  );
});

test('the scanner module reads a photo and says when it starts on the digits', async () => {
  const { data, info } = await sharp('tests/fixtures/original.jpeg')
    .rotate(90)
    .ensureAlpha()
    .raw()
    .toBuffer({ resolveWithObject: true });
  let announced = 0;
  const reading = scan(data, info.width, info.height, { readingDigits: () => announced++ });
  assert.deepEqual(Array.from(reading.digits), expected);
  assert.equal(reading.quarterTurns, 3);
  assert.equal(announced, 1);
});

test('large photos are decoded at the scanner’s size, small ones at their own', () => {
  assert.deepEqual(workingSize({ width: 6048, height: 8064 }), { width: 1350, height: 1800 });
  assert.deepEqual(workingSize({ width: 1801, height: 1000 }), { width: 1800, height: 999 });
  assert.deepEqual(workingSize({ width: 640, height: 480 }), { width: 640, height: 480 });
  assert.deepEqual(workingSize({ width: 20000, height: 3 }), { width: 1800, height: 1 });
});

test('one worker reads one photo and is always stopped', async (t) => {
  const original = Object.getOwnPropertyDescriptors(globalThis);
  const names = ['Worker', 'OffscreenCanvas', 'createImageBitmap', 'Image'];
  const workers: FakeWorker[] = [];
  let respond: (worker: FakeWorker) => void = () => {};
  let imageLoads = true;
  class FakeWorker {
    onmessage?: (event: { data: ScanReply }) => void;
    onerror?: (event: { preventDefault(): void }) => void;
    terminated = false;
    request: unknown;
    constructor() {
      workers.push(this);
    }
    terminate() {
      this.terminated = true;
    }
    postMessage(request: unknown) {
      this.request = request;
      queueMicrotask(() => respond(this));
    }
    reply(data: ScanReply) {
      this.onmessage?.({ data });
    }
  }
  class FakeImage {
    naturalWidth = 3600;
    naturalHeight = 2700;
    onload = () => {};
    onerror = () => {};
    set src(_: string) {
      queueMicrotask(() => (imageLoads ? this.onload() : this.onerror()));
    }
  }
  const fakes = { Worker: FakeWorker, OffscreenCanvas: class {}, createImageBitmap() {} };
  for (const [key, value] of Object.entries({ ...fakes, Image: FakeImage }))
    Object.defineProperty(globalThis, key, { configurable: true, writable: true, value });
  t.after(() => {
    for (const key of names) {
      if (original[key]) Object.defineProperty(globalThis, key, original[key]);
      else Reflect.deleteProperty(globalThis, key);
    }
  });
  t.beforeEach(() => {
    workers.length = 0;
    imageLoads = true;
  });
  const file = new File(['photo'], 'photo.jpg');
  const reading = { board: expected, uncertain: [4], quarterTurns: 1 };
  const result: ScanReply = { type: 'result', ...reading };
  const allStopped = () => assert.ok(workers.every((worker) => worker.terminated));

  await t.test('success', async () => {
    const progress: string[] = [];
    respond = (worker) => {
      worker.reply({ type: 'progress', message: 'Finding' });
      worker.reply(result);
    };
    assert.deepEqual(await rustScanner(file, (message) => progress.push(message)), reading);
    assert.deepEqual(workers[0].request, { file, width: 1800, height: 1350 });
    assert.deepEqual(progress, ['Loading the local image reader…', 'Finding']);
    allStopped();
  });

  await t.test('cancelled before, while reading the size, and while scanning', async () => {
    const early = new AbortController();
    early.abort();
    await assert.rejects(
      rustScanner(file, () => {}, { signal: early.signal }),
      {
        name: 'AbortError',
      },
    );
    const sizing = new AbortController();
    const cancelled = rustScanner(file, () => {}, { signal: sizing.signal });
    sizing.abort();
    await assert.rejects(cancelled, { name: 'AbortError' });
    assert.equal(workers.length, 0);
    const scanning = new AbortController();
    respond = (worker) => {
      scanning.abort();
      worker.reply(result);
    };
    await assert.rejects(
      rustScanner(file, () => {}, { signal: scanning.signal }),
      {
        name: 'AbortError',
      },
    );
    assert.equal(workers.length, 1);
    allStopped();
  });

  await t.test('failures', async () => {
    imageLoads = false;
    await assert.rejects(
      rustScanner(file, () => {}),
      { message: unreadableFile },
    );
    assert.equal(workers.length, 0);
    imageLoads = true;
    respond = (worker) => worker.reply({ type: 'error', message: 'No grid.' });
    await assert.rejects(
      rustScanner(file, () => {}),
      { message: 'No grid.' },
    );
    const crash = (worker: FakeWorker) => worker.onerror?.({ preventDefault() {} });
    respond = crash;
    await assert.rejects(
      rustScanner(file, () => {}),
      { message: failedDownload },
    );
    respond = (worker) => {
      worker.reply({ type: 'progress', message: 'Finding' });
      crash(worker);
    };
    await assert.rejects(
      rustScanner(file, () => {}),
      { message: failedScan },
    );
    allStopped();
  });
});
