'use client';

import { useEffect, useId, useRef, type ReactNode } from 'react';
import {
  backupContents,
  backupWarnings,
  changesNothing,
  fileSizeLabel,
  restoreLines,
} from '@/lib/backup-text';
import type { BackupState } from '@/lib/use-backup';
import { Alert } from './Alert';
import { Button } from './Button';
import './BackupPanel.css';

export interface BackupPanelProps {
  state: BackupState;
  /** Nothing to back up yet, so this is only a place to restore. */
  empty: boolean;
  onCreate: () => void;
  onOpen: (file: File) => void;
  onRestore: () => void;
  onCancel: () => void;
  onClose: () => void;
}

export default function BackupPanel({
  state,
  empty,
  onCreate,
  onOpen,
  onRestore,
  onCancel,
  onClose,
}: BackupPanelProps) {
  const id = useId();
  const input = useRef<HTMLInputElement>(null);
  const outcome = useRef<HTMLDivElement>(null);
  const { phase } = state;
  const working = phase === 'creating' || phase === 'opening' || phase === 'restoring';
  const deciding = phase === 'opened';

  // The outcome replaces the button that had focus, and may be below the fold.
  useEffect(() => {
    if (phase === 'idle') return;
    if (!working) outcome.current?.focus({ preventScroll: true });
    outcome.current?.scrollIntoView({ behavior: 'instant', block: 'nearest' });
  }, [phase, working]);
  const close = () => {
    onClose();
    input.current?.parentElement?.querySelector('button')?.focus();
  };

  return (
    <section className="kit-backup" id="backup" aria-labelledby={`${id}-heading`}>
      <h2 id={`${id}-heading`}>{empty ? 'Have a backup?' : 'Back up your puzzles'}</h2>
      <p>
        {empty
          ? 'Restore puzzles, photos and attempts from a file you saved earlier or on another device.'
          : 'Save every puzzle, photo and attempt in one file. Keep it somewhere safe, or restore it on another device.'}
      </p>
      <div className="kit-backup__actions">
        {empty ? null : (
          <Button
            busy={phase === 'creating'}
            disabled={(working && phase !== 'creating') || deciding}
            onClick={onCreate}
          >
            Back up
          </Button>
        )}
        <Button
          busy={phase === 'opening'}
          disabled={(working && phase !== 'opening') || deciding}
          onClick={() => input.current?.click()}
        >
          Restore from a file
        </Button>
        {/* Any file can be chosen: phones hide files whose type they do not know. */}
        <input
          ref={input}
          type="file"
          hidden
          aria-label="Backup file"
          onChange={(event) => {
            const file = event.currentTarget.files?.[0];
            event.currentTarget.value = '';
            if (file) onOpen(file);
          }}
        />
      </div>
      {phase === 'idle' ? null : (
        <div ref={outcome} className="kit-backup__outcome" tabIndex={-1}>
          <Outcome state={state} onRestore={onRestore} onCancel={onCancel} onClose={close} />
        </div>
      )}
    </section>
  );
}

function Outcome({
  state,
  onRestore,
  onCancel,
  onClose,
}: Pick<BackupPanelProps, 'state' | 'onRestore' | 'onCancel'> & { onClose: () => void }) {
  switch (state.phase) {
    case 'idle':
      return null;
    case 'creating':
    case 'opening':
    case 'restoring': {
      const { step, done, total } = state.progress;
      return (
        <>
          <p role="status">{step}</p>
          <progress aria-label={step} max={total || 1} value={total ? done : undefined} />
          <Actions>
            <Button onClick={onCancel}>Cancel</Button>
          </Actions>
        </>
      );
    }
    case 'created':
      return (
        <>
          <h3>Your backup is ready</h3>
          <p>
            {backupContents(state.report)} ({fileSizeLabel(state.size)}).
          </p>
          <Lines lines={backupWarnings(state.report)} />
          <Actions>
            <a className="kit-button" data-variant="ink" href={state.url} download={state.fileName}>
              Save backup file
            </a>
            <Button onClick={onClose}>Close</Button>
          </Actions>
        </>
      );
    case 'opened': {
      const nothing = changesNothing(state.preview.summary);
      const made = new Date(state.preview.createdAt);
      return (
        <>
          <h3>{nothing ? 'Nothing to restore' : 'Restore this backup?'}</h3>
          {state.changed ? (
            <Alert>
              Your puzzles changed in another tab, so nothing was restored. Check the new list.
            </Alert>
          ) : null}
          <p>
            Made on {made.toLocaleDateString(undefined, { dateStyle: 'long' })}.
            {nothing ? ' Everything in it is already here.' : ''}
          </p>
          <Lines lines={restoreLines(state.preview, false)} />
          <Actions>
            {nothing ? null : (
              <Button variant="ink" onClick={onRestore}>
                Restore
              </Button>
            )}
            <Button onClick={onClose}>{nothing ? 'Close' : 'Cancel'}</Button>
          </Actions>
        </>
      );
    }
    case 'restored':
      return (
        <>
          <h3>Your backup is restored</h3>
          <Lines lines={restoreLines(state.preview, true)} />
          <Actions>
            <Button onClick={onClose}>Close</Button>
          </Actions>
        </>
      );
    case 'cancelled':
      return (
        <p role="status">
          Cancelled.{' '}
          {state.during === 'backup' ? 'No backup was made.' : 'Your puzzles are as they were.'}
        </p>
      );
    case 'failed':
      return (
        <>
          <Alert>
            {state.during === 'backup' ? 'No backup was made. ' : 'Nothing was restored. '}
            {state.message}
          </Alert>
          <Actions>
            <Button onClick={onClose}>Close</Button>
          </Actions>
        </>
      );
  }
}

function Lines({ lines }: { lines: string[] }) {
  if (!lines.length) return null;
  return (
    <ul>
      {lines.map((line) => (
        <li key={line}>{line}</li>
      ))}
    </ul>
  );
}

function Actions({ children }: { children: ReactNode }) {
  return <div className="kit-backup__actions">{children}</div>;
}
