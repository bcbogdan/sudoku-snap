// Run: npm run test:core-parity [scenarios] [seed]. Needs the Rust toolchain.
// Plays random games through the TypeScript and Rust engines and compares every step.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { epoch, solution } from '../benchmarks/data';
import { initialPosition, type Attempt, type Puzzle } from '../lib/attempts';
import { createTypeScriptEngine } from '../lib/game-engine';
import { solve } from '../lib/sudoku';

const scenarioCount = Number(process.argv[2] ?? 300);
const seed = Number(process.argv[3] ?? 20261227);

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

const engine = createTypeScriptEngine();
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
  const commands = Array.from({ length: 1 + below(150) }, () => {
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
    if (attempt.completedAt !== null) {
      expected.push('locked');
      return command;
    }
    const timed = legacy ? attempt : { ...attempt, activeMs, lastActiveEnd: at };
    const updated = engine.prepare(puzzle, timed, solution, command).attempt;
    expected.push({
      revision: updated.revision,
      completedAt: updated.completedAt,
      durationMs: updated.durationMs,
      activeMs: updated.activeMs ?? null,
      lastActiveEnd: updated.lastActiveEnd ?? null,
      move: updated.moves.length > attempt.moves.length ? updated.moves.at(-1) : null,
    });
    attempt = updated;
    return command;
  });
  return { input: { puzzle, attempt: initial, commands }, expected, final: attempt };
});

const rust = spawnSync(
  'cargo',
  ['run', '--quiet', '--release', '--locked', '-p', 'sudoku-core', '--example', 'replay'],
  {
    input: JSON.stringify(scenarios.map(({ input }) => input)),
    encoding: 'utf8',
    maxBuffer: 2 ** 30,
    stdio: ['pipe', 'pipe', 'inherit'],
  },
);
if (rust.error) throw rust.error;
assert.equal(rust.status, 0, 'The Rust engine rejected a sequence that TypeScript accepts.');
const results = rust.stdout.trimEnd().split('\n');
assert.equal(results.length, scenarios.length);
let steps = 0;
let completed = 0;
scenarios.forEach(({ input, expected, final }, index) => {
  const actual = JSON.parse(results[index]);
  expected.forEach((step, position) =>
    assert.deepEqual(
      actual.steps[position],
      step,
      `seed ${seed}, scenario ${index}, step ${position}: ${JSON.stringify(input.commands[position])}`,
    ),
  );
  assert.deepEqual(actual.record, final, `seed ${seed}, scenario ${index}, final record`);
  steps += expected.length;
  if (final.completedAt !== null) completed++;
});
console.log(`${scenarios.length} games, ${steps} steps, ${completed} completed: engines agree.`);
