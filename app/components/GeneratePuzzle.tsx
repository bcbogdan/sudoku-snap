'use client';

import { useEffect, useRef, useState } from 'react';
import type { Difficulty } from '@/lib/difficulty';
import { Alert } from './Alert';
import { Button } from './Button';
import DifficultyPicker from './DifficultyPicker';
import { Icon } from './Icon';
import './GeneratePuzzle.css';

export interface GeneratePuzzleProps {
  /** True while a puzzle is being made here. */
  generating: boolean;
  /** True while another way of adding a puzzle is running. */
  disabled: boolean;
  onGenerate: (difficulty: Difficulty) => void;
  onCancel: () => void;
  notice?: string;
  failed?: boolean;
}

export default function GeneratePuzzle({
  generating,
  disabled,
  onGenerate,
  onCancel,
  notice,
  failed = false,
}: GeneratePuzzleProps) {
  const [difficulty, setDifficulty] = useState<Difficulty>('easy');
  const progress = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (generating || failed)
      progress.current?.scrollIntoView({ behavior: 'instant', block: 'nearest' });
  }, [generating, failed, notice]);
  return (
    <section className="kit-generate" aria-labelledby="generate-heading">
      <h2 id="generate-heading">No puzzle to hand?</h2>
      <DifficultyPicker
        value={difficulty}
        onChange={setDifficulty}
        disabled={generating || disabled}
      />
      <div ref={progress} className="kit-generate__progress">
        <div className="kit-generate__actions">
          {/* Stays focusable while busy, so keyboard users are one Tab from Cancel. */}
          <Button busy={generating} disabled={disabled} onClick={() => onGenerate(difficulty)}>
            Make a puzzle <Icon name="arrow-right" />
          </Button>
          {generating && <Button onClick={onCancel}>Cancel</Button>}
        </div>
        {notice ? failed ? <Alert>{notice}</Alert> : <p role="status">{notice}</p> : null}
      </div>
    </section>
  );
}
