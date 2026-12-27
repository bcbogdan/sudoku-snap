'use client';

import { useId } from 'react';
import { difficulties, type Difficulty } from '@/lib/difficulty';
import './DifficultyPicker.css';

export interface DifficultyPickerProps {
  value: Difficulty;
  onChange: (value: Difficulty) => void;
  disabled?: boolean;
}

export default function DifficultyPicker({ value, onChange, disabled }: DifficultyPickerProps) {
  const id = useId();
  return (
    <fieldset className="kit-difficulty" disabled={disabled}>
      <legend>Difficulty</legend>
      <div className="kit-difficulty__levels">
        {difficulties.map((level) => (
          <label className="kit-difficulty__level" key={level.value}>
            <input
              type="radio"
              name={id}
              value={level.value}
              checked={value === level.value}
              aria-describedby={`${id}-${level.value}`}
              onChange={() => onChange(level.value)}
            />
            {level.label}
          </label>
        ))}
      </div>
      {difficulties.map((level) => (
        <p
          className="kit-difficulty__description"
          id={`${id}-${level.value}`}
          key={level.value}
          hidden={value !== level.value}
        >
          {level.description}
        </p>
      ))}
    </fieldset>
  );
}
