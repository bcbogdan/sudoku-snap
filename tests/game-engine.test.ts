import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  createRustEngine,
  createTypeScriptEngine,
  getGameEngine,
  type MoveInput,
} from '../lib/game-engine';
import type { Puzzle } from '../lib/attempts';
import { GameSession } from '../lib/core-wasm/sudoku_wasm.js';
import { solve } from '../lib/sudoku';
import clues from './fixtures/expected.json';

const puzzle: Puzzle = {
  id: 'p',
  name: 'Fixture',
  createdAt: 1,
  updatedAt: 1,
  status: 'draft',
  revision: 0,
  uncertain: [],
  clues,
};
const solution = solve(clues).solution!;
const input = (overrides: Partial<MoveInput> = {}): MoveInput => ({
  cell: 0,
  value: 8,
  note: false,
  check: true,
  undo: false,
  at: 2000,
  ...overrides,
});

test('the document engine is stable and starts independent attempts without native assets', async () => {
  const engine = await getGameEngine();
  assert.equal(await getGameEngine(), engine);
  const first = engine.start(puzzle, 'first', 1000);
  const second = engine.start(first.puzzle, 'second', 1100);
  assert.equal(first.puzzle.status, 'ready');
  assert.equal(second.puzzle.revision, 2);
  assert.equal(second.attempt.id, 'second');
  assert.deepEqual(second.attempt.moves, []);
  assert.equal(first.attempt.id, 'first');
  assert.equal(puzzle.status, 'draft');
});

for (const [name, create] of [
  ['Rust', createRustEngine],
  ['TypeScript', createTypeScriptEngine],
] as const) {
  test(`${name}: preparation and discard leave committed input untouched; retry appends only once`, () => {
    const engine = create();
    const started = engine.start(puzzle, 'a', 1000);
    const original = structuredClone(started.attempt);
    const discarded = engine.prepare(started.puzzle, started.attempt, 'saved', solution, input());
    discarded.discard();
    assert.deepEqual(started.attempt, original);
    const retried = engine.prepare(started.puzzle, started.attempt, 'saved', solution, input());
    assert.deepEqual(retried.attempt, discarded.attempt);
    retried.commit('saved');
    assert.equal(retried.attempt.moves.length, 1);
    assert.deepEqual(started.attempt, original);
  });

  test(`${name}: unchanged moves preserve attempt identity while legacy normalization publishes metadata`, () => {
    const engine = create();
    const started = engine.start(puzzle, 'noop', 1000);
    for (const command of [input({ value: 0 }), input({ undo: true })]) {
      const prepared = engine.prepare(started.puzzle, started.attempt, 'saved', solution, command);
      assert.equal(prepared.attempt, started.attempt);
      prepared.commit('saved');
    }
    const { activeMs: _active, ...legacy } = started.attempt;
    const normalized = engine.prepare(
      started.puzzle,
      legacy,
      'legacy',
      null,
      input({ undo: true }),
    );
    assert.notEqual(normalized.attempt, legacy);
    assert.equal(normalized.attempt.activeMs, 0);
    assert.equal(normalized.attempt.moves.length, 0);
    normalized.commit('saved');
  });

  test(`${name}: fresh authoritative timing reaches entries and undo without charging a closed gap`, () => {
    const engine = create();
    const started = engine.start(puzzle, 'timed', 1000);
    const timed = { ...started.attempt, activeMs: 777, lastActiveEnd: 2500 };
    const entry = engine.prepare(started.puzzle, timed, 'saved', solution, input({ at: 3000 }));
    entry.commit('saved');
    assert.equal(entry.attempt.moves.at(-1)!.elapsedMs, 777);
    const undo = engine.prepare(
      started.puzzle,
      entry.attempt,
      'saved',
      null,
      input({ undo: true, at: 4000 }),
    );
    undo.commit('saved');
    assert.equal(undo.attempt.moves.at(-1)!.elapsedMs, 777);
    assert.deepEqual(undo.attempt.moves.at(-1)!.position, started.attempt.initial);
  });
}

test('Rust: a resident session is reused across moves and timer saves, and what crosses stays bounded', (t) => {
  const restore = t.mock.method(GameSession, 'restore');
  const prepare = t.mock.method(GameSession.prototype, 'prepare');
  const engine = createRustEngine();
  const started = engine.start(puzzle, 'long', 1000);
  let attempt = started.attempt;
  let historyId = 'history-0';
  for (let index = 0; index < 1000; index++) {
    attempt = { ...attempt, activeMs: index * 10, lastActiveEnd: 1000 + index * 10 };
    const prepared = engine.prepare(
      started.puzzle,
      attempt,
      historyId,
      null,
      input({ value: index % 2 ? 0 : 8, at: 1000 + index * 10 }),
    );
    historyId = `history-${index + 1}`;
    prepared.commit(historyId);
    attempt = prepared.attempt;
  }
  assert.equal(attempt.moves.length, 1000);
  assert.equal(attempt.moves.at(-1)!.elapsedMs, 9990);
  assert.equal(restore.mock.callCount(), 1);
  const sizes = prepare.mock.calls.map((call) => {
    assert.ok(call.arguments.every((value) => typeof value !== 'object'));
    return call.result!.length;
  });
  assert.ok(Math.max(...sizes) < 2000, `largest result ${Math.max(...sizes)} characters`);

  // Another tab saved a change, so the resident session no longer describes the attempt.
  engine.prepare(started.puzzle, attempt, 'elsewhere', null, input()).commit('elsewhere-2');
  assert.equal(restore.mock.callCount(), 2);
});

test('Rust: an outdated move is never accepted in place of the one that was saved', () => {
  const engine = createRustEngine();
  const { puzzle: ready, attempt } = engine.start(puzzle, 'overlap', 1000);
  const outdated = engine.prepare(ready, attempt, 'a', null, input({ value: 1 }));
  const saved = engine.prepare(ready, attempt, 'a', null, input({ value: 2 }));
  assert.throws(() => outdated.commit('b'), /newer move/);
  saved.commit('b');
  const next = engine.prepare(ready, saved.attempt, 'b', null, input({ undo: true }));
  assert.equal(next.attempt.moves.length, 2);
  assert.deepEqual(next.attempt.moves[1].position, attempt.initial);
});
