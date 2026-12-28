import 'fake-indexeddb/auto';
import assert from 'node:assert/strict';
import { test } from 'node:test';
import fixtures from '../benchmarks/fixtures/generator.json';
import { generateWithCore } from '../lib/core';
import { difficulties, type Difficulty } from '../lib/difficulty';
import { generatePuzzle } from '../lib/generator-client';
import { createGame, getAttempt, getPuzzle, listPuzzleSummaries } from '../lib/storage';
import { solve, validBoard } from '../lib/sudoku';

test('Wasm makes the same puzzles as native Rust for the same seeds', async () => {
  assert.deepEqual(
    fixtures.map((fixture) => fixture.difficulty),
    difficulties.map((level) => level.value),
  );
  for (const { difficulty, seed, clues } of fixtures) {
    const made = await generateWithCore(difficulty as Difficulty, BigInt(seed));
    assert.equal(made.join(''), clues);
    assert.ok(validBoard(made));
    assert.equal(solve(made).count, 1);
  }
});

const clues = Array.from(fixtures[0].clues, Number);

test('a generated game is saved ready to play and named after its level', async () => {
  const { puzzle, attempt } = await createGame(clues, 'Easy', new AbortController().signal);
  assert.match(puzzle.name, /^Easy · \w+ \w+ [0-9A-F]{4}$/);
  assert.equal(puzzle.status, 'ready');
  assert.deepEqual(await getPuzzle(puzzle.id), puzzle);
  assert.deepEqual((await getAttempt(attempt.id))!.initial.board, clues);
  assert.deepEqual(Object.keys(puzzle).sort(), [
    'clues',
    'createdAt',
    'id',
    'name',
    'revision',
    'status',
    'uncertain',
    'updatedAt',
  ]);
});

test('cancelling at any point before the save leaves nothing behind', async () => {
  const before = (await listPuzzleSummaries()).length;
  const early = AbortSignal.abort();
  await assert.rejects(createGame(clues, 'Easy', early), { name: 'AbortError' });
  const during = new AbortController();
  const saving = createGame(clues, 'Easy', during.signal);
  during.abort();
  await assert.rejects(saving, { name: 'AbortError' });
  const transaction = IDBDatabase.prototype.transaction;
  const late = new AbortController();
  IDBDatabase.prototype.transaction = function (...args: Parameters<IDBDatabase['transaction']>) {
    IDBDatabase.prototype.transaction = transaction;
    const tx = transaction.apply(this, args);
    queueMicrotask(() => late.abort());
    return tx;
  };
  try {
    await assert.rejects(createGame(clues, 'Easy', late.signal), { name: 'AbortError' });
  } finally {
    IDBDatabase.prototype.transaction = transaction;
  }
  assert.equal((await listPuzzleSummaries()).length, before);
});

test('every way a generation ends stops its worker', async () => {
  const workers: FakeWorker[] = [];
  class FakeWorker {
    onmessage?: (event: { data: unknown }) => void;
    onerror?: () => void;
    request?: { difficulty: Difficulty; seed: bigint };
    stopped = false;
    constructor() {
      workers.push(this);
    }
    postMessage(request: { difficulty: Difficulty; seed: bigint }) {
      this.request = request;
    }
    terminate() {
      this.stopped = true;
    }
  }
  const original = Object.getOwnPropertyDescriptor(globalThis, 'Worker');
  Object.defineProperty(globalThis, 'Worker', { configurable: true, value: FakeWorker });
  try {
    const { signal } = new AbortController();
    const made = generatePuzzle('hard', signal);
    workers[0].onmessage!({ data: { clues } });
    assert.deepEqual(await made, clues);
    assert.equal(workers[0].request!.difficulty, 'hard');

    const refused = generatePuzzle('hard', signal);
    workers[1].onmessage!({ data: { error: 'Explained.' } });
    await assert.rejects(refused, /Explained\./);
    assert.notEqual(workers[0].request!.seed, workers[1].request!.seed);

    const crashed = generatePuzzle('hard', signal);
    workers[2].onerror!();
    await assert.rejects(crashed, /Could not make a puzzle/);

    const controller = new AbortController();
    const cancelled = generatePuzzle('hard', controller.signal);
    controller.abort();
    await assert.rejects(cancelled, { name: 'AbortError' });
    assert.deepEqual(
      workers.map((worker) => worker.stopped),
      [true, true, true, true],
    );
    await assert.rejects(generatePuzzle('hard', controller.signal), { name: 'AbortError' });
    assert.equal(workers.length, 4);
  } finally {
    if (original) Object.defineProperty(globalThis, 'Worker', original);
    else Reflect.deleteProperty(globalThis, 'Worker');
  }
});
