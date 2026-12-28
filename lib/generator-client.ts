import type { Difficulty } from './difficulty';
import type { Board } from './sudoku';

/** Each puzzle gets its own worker, because stopping the worker is what cancels the work. */
export function generatePuzzle(difficulty: Difficulty, signal: AbortSignal): Promise<Board> {
  return new Promise<Board>((resolve, reject) => {
    signal.throwIfAborted();
    const worker = new Worker(new URL('./generator.worker.ts', import.meta.url), {
      type: 'module',
    });
    const finish = (settle: () => void) => {
      worker.terminate();
      signal.removeEventListener('abort', cancel);
      settle();
    };
    const cancel = () => finish(() => reject(signal.reason));
    const fail = () =>
      finish(() => reject(new Error('Could not make a puzzle. Check your connection and retry.')));
    signal.addEventListener('abort', cancel);
    worker.onmessage = (event: MessageEvent<{ clues: Board } | { error: string }>) => {
      const reply = event.data;
      finish(() => ('error' in reply ? reject(new Error(reply.error)) : resolve(reply.clues)));
    };
    worker.onerror = fail;
    worker.onmessageerror = fail;
    const [seed] = crypto.getRandomValues(new BigUint64Array(1));
    worker.postMessage({ difficulty, seed });
  });
}
