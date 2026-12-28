'use client';

import { useCallback, useEffect, useRef, useState } from 'react';
import { createBackupFile, openBackupFile, type OpenedBackup } from './backup-client';
import type { BackupReport, Progress, RestorePreview } from './backup-protocol';
import { requestPersistentStorage } from './persistent-storage';
import { removeInterruptedRestore } from './restore-photos';

export type BackupState =
  | { phase: 'idle' }
  | { phase: 'creating' | 'opening' | 'restoring'; progress: Progress }
  | { phase: 'created'; url: string; fileName: string; size: number; report: BackupReport }
  /** `changed` means that an earlier preview was out of date and nothing was saved. */
  | { phase: 'opened'; preview: RestorePreview; changed: boolean }
  | { phase: 'restored'; preview: RestorePreview }
  | { phase: 'cancelled'; during: 'backup' | 'restore' }
  | { phase: 'failed'; during: 'backup' | 'restore'; message: string };

const starting: Progress = { step: 'Getting ready…', done: 0, total: 0 };

/** Uses the player's own date, which is the one they will look for. */
export function backupFileName(date: Date): string {
  const pad = (value: number) => String(value).padStart(2, '0');
  const day = `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
  return `sudoku-snap-${day}.sudokubackup`;
}

export function useBackup(onRestored: () => Promise<void>) {
  const [state, setState] = useState<BackupState>({ phase: 'idle' });
  const task = useRef<AbortController | null>(null);
  const opened = useRef<OpenedBackup | null>(null);
  const url = useRef('');

  const release = useCallback(() => {
    opened.current?.close();
    opened.current = null;
    if (url.current) URL.revokeObjectURL(url.current);
    url.current = '';
  }, []);
  useEffect(() => {
    void removeInterruptedRestore();
    return () => {
      task.current?.abort();
      release();
    };
  }, [release]);

  async function run(during: 'backup' | 'restore', work: (signal: AbortSignal) => Promise<void>) {
    if (task.current) return;
    const controller = new AbortController();
    task.current = controller;
    try {
      await work(controller.signal);
    } catch (error) {
      release();
      if (controller.signal.aborted) setState({ phase: 'cancelled', during });
      else
        setState({
          phase: 'failed',
          during,
          message: error instanceof Error ? error.message : 'Something went wrong. Try again.',
        });
    } finally {
      task.current = null;
    }
  }

  return {
    state,
    create: () =>
      run('backup', async (signal) => {
        release();
        const show = (progress: Progress) => setState({ phase: 'creating', progress });
        show(starting);
        const fileName = backupFileName(new Date());
        const { file, report } = await createBackupFile(show, signal);
        url.current = URL.createObjectURL(file);
        setState({ phase: 'created', url: url.current, fileName, size: file.size, report });
      }),
    open: (file: File) =>
      run('restore', async (signal) => {
        release();
        const show = (progress: Progress) => setState({ phase: 'opening', progress });
        show(starting);
        opened.current = await openBackupFile(file, show, signal);
        setState({ phase: 'opened', preview: opened.current.preview, changed: false });
      }),
    restore: () =>
      run('restore', async (signal) => {
        if (!opened.current) return;
        const show = (progress: Progress) => setState({ phase: 'restoring', progress });
        show(starting);
        const { outcome, preview } = await opened.current.restore(show, signal);
        if (outcome === 'changed') {
          setState({ phase: 'opened', preview, changed: true });
          return;
        }
        release();
        void requestPersistentStorage();
        // The restore is saved whatever happens here, so this must not be reported as its failure.
        // The list goes first, because updating it later would push the outcome out of view.
        await onRestored().catch(() => window.location.reload());
        setState({ phase: 'restored', preview });
      }),
    cancel: () => task.current?.abort(),
    close: () => {
      if (task.current) return;
      release();
      setState({ phase: 'idle' });
    },
  };
}
