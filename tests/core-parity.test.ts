// Plays random games through both engines and compares every step. PARITY_GAMES and
// PARITY_SEED widen the search. Delete this with the TypeScript engine.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { epoch, solution } from '../benchmarks/data';
import { initialPosition, type Attempt, type Puzzle } from '../lib/attempts';
import { solveWithCore } from '../lib/core';
import { createRustEngine, createTypeScriptEngine } from '../lib/game-engine';
import { solve } from '../lib/sudoku';

const scenarioCount = Number(process.env.PARITY_GAMES ?? 150);
const seed = Number(process.env.PARITY_SEED ?? 20261227);

// mulberry32: small, seedable, good enough to vary commands reproducibly.
let state = seed;
function random() {
  state = (state + 0x6d2b79f5) | 0;
  let mixed = Math.imul(state ^ (state >>> 15), 1 | state);
  mixed = (mixed + Math.imul(mixed ^ (mixed >>> 7), 61 | mixed)) ^ mixed;
  return ((mixed ^ (mixed >>> 14)) >>> 0) / 2 ** 32;
}
const below = (limit: number) => Math.floor(random() * limit);

function makeClues(blanks: number) {
  const clues = solution.slice();
  for (let tries = 0; tries < 200 && clues.filter((value) => !value).length < blanks; tries++) {
    const cell = below(81);
    const removed = clues[cell];
    clues[cell] = 0;
    if (solve(clues).count !== 1) clues[cell] = removed;
  }
  return clues;
}

const typescript = createTypeScriptEngine();
const scenarios = Array.from({ length: scenarioCount }, (_, id) => {
  const clues = makeClues(1 + below(50));
  const empty = clues.flatMap((value, cell) => (value ? [] : [cell]));
  const puzzle: Puzzle = {
    id: `puzzle-${id}`,
    name: `Parity ${id}`,
    createdAt: epoch,
    updatedAt: epoch,
    clues,
    status: 'ready',
    uncertain: [],
    revision: 1,
  };
  const legacy = random() < 0.2;
  const initial: Attempt = {
    id: `attempt-${id}`,
    puzzleId: puzzle.id,
    startedAt: epoch,
    completedAt: null,
    durationMs: null,
    ...(legacy ? {} : { activeMs: 0 }),
    initial: initialPosition(clues),
    moves: [],
    revision: 0,
  };
  let attempt = initial;
  let at = epoch;
  let activeMs = 0;
  const expected: unknown[] = [];
  const commands = [];
  for (let step = below(150); step >= 0 && attempt.completedAt === null; step--) {
    at += below(5000) - 500;
    if (!legacy) activeMs += below(3000);
    const cell = random() < 0.05 ? below(81) : empty[below(empty.length)];
    const command = {
      undo: random() < 0.15,
      note: random() < 0.25,
      check: random() < 0.7,
      cell,
      // Lean towards correct digits so that many games reach completion.
      value: random() < 0.6 ? solution[cell] : below(10),
      at,
      ...(legacy ? {} : { activeMs, lastActiveEnd: at }),
    };
    commands.push(command);
    const timed = legacy ? attempt : { ...attempt, activeMs, lastActiveEnd: at };
    attempt = typescript.prepare(puzzle, timed, '', solution, command).attempt;
    const { moves, ...header } = attempt;
    expected.push({ header, count: moves.length, last: moves.at(-1) });
  }
  return { puzzle, initial, commands, expected };
});

test(`${scenarioCount} random games play identically in Rust and TypeScript (seed ${seed})`, () => {
  const rust = createRustEngine();
  let completed = 0;
  scenarios.forEach(({ puzzle, initial, commands, expected }, index) => {
    let attempt = initial;
    let historyId = 'start';
    commands.forEach((command, position) => {
      const { activeMs, lastActiveEnd, ...input } = command;
      const timed = activeMs === undefined ? attempt : { ...attempt, activeMs, lastActiveEnd };
      const prepared = rust.prepare(puzzle, timed, historyId, null, input);
      historyId = `${index}-${position}`;
      prepared.commit(historyId);
      attempt = prepared.attempt;
      const { moves, ...header } = attempt;
      assert.deepEqual(
        { header, count: moves.length, last: moves.at(-1) },
        expected[position],
        `scenario ${index}, step ${position}: ${JSON.stringify(command)}`,
      );
    });
    if (attempt.completedAt !== null) completed++;
  });
  assert.ok(completed > 0, 'No game reached completion, so completion was not compared.');
});

test('both solvers agree on uniqueness and solutions', async () => {
  for (let index = 0; index < 60; index++) {
    const clues = makeClues(20 + below(35));
    // Removing or altering a clue covers ambiguous, conflicting and unsolvable boards.
    if (index % 3) clues[below(81)] = index % 3 === 1 ? 0 : 1 + below(9);
    const expected = solve(clues);
    const actual = await solveWithCore(clues);
    assert.equal(actual.count, expected.count);
    if (expected.count < 2) assert.deepEqual(actual.solution, expected.solution);
  }
});

test('a board too ambiguous to check fails with an explanation instead of hanging', async () => {
  const clues = Array.from(
    '.....5.8....6.1.43..........1.5........1.6...3.......553.....61........4.........',
    (digit) => Number(digit) || 0,
  );
  await assert.rejects(solveWithCore(clues), /could not be checked/);
});
