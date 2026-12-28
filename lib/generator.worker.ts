import { generateWithCore } from './core';
import type { Difficulty } from './difficulty';

self.onmessage = async (event: MessageEvent<{ difficulty: Difficulty; seed: bigint }>) => {
  const { difficulty, seed } = event.data;
  try {
    self.postMessage({ clues: await generateWithCore(difficulty, seed) });
  } catch (error) {
    self.postMessage({ error: error instanceof Error ? error.message : String(error) });
  }
};
