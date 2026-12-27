export type Difficulty = 'easy' | 'medium' | 'hard' | 'expert';

/** The rules behind each level live in `crates/sudoku-core/src/difficulty.rs`. */
export const difficulties: readonly { value: Difficulty; label: string; description: string }[] = [
  {
    value: 'easy',
    label: 'Easy',
    description: 'Scan rows, columns and boxes to find where each number goes.',
  },
  {
    value: 'medium',
    label: 'Medium',
    description: 'Also work out which numbers can still fit a square.',
  },
  {
    value: 'hard',
    label: 'Hard',
    description: 'Pencil notes needed: look for pairs and triples.',
  },
  {
    value: 'expert',
    label: 'Expert',
    description: 'Look for advanced patterns. You never have to guess.',
  },
];

export function difficultyLabel(difficulty: Difficulty): string {
  return difficulties.find((level) => level.value === difficulty)!.label;
}
