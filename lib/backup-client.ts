import {
  backupDownloadFailed,
  type BackupReply,
  type BackupReport,
  type BackupRequest,
  type Progress,
  type RestorePreview,
} from './backup-protocol';

type Report = (progress: Progress) => void;

/** One worker per backup or restore, which keeps the page responsive and frees its memory. */
class BackupWorker {
  private readonly worker = new Worker(new URL('./backup.worker.ts', import.meta.url), {
    type: 'module',
  });
  private started = false;

  /** `cancel` decides how to stop, because only a restore must first undo its changes. */
  ask(
    request: BackupRequest,
    progress: Report,
    signal: AbortSignal,
    cancel: (reject: (reason: unknown) => void) => void,
  ): Promise<Exclude<BackupReply, { type: 'progress' | 'error' | 'cancelled' }>> {
    return new Promise((resolve, reject) => {
      signal.throwIfAborted();
      const stop = () => cancel(reject);
      const settle = (finish: () => void) => {
        signal.removeEventListener('abort', stop);
        finish();
      };
      signal.addEventListener('abort', stop);
      this.worker.onmessage = ({ data }: MessageEvent<BackupReply>) => {
        this.started = true;
        if (data.type === 'progress') progress(data.progress);
        else if (data.type === 'error') settle(() => reject(new Error(data.message)));
        else if (data.type === 'cancelled') settle(() => reject(signal.reason));
        else settle(() => resolve(data));
      };
      this.worker.onerror = (event) => {
        event.preventDefault();
        // Without any reply, the worker's own script is what did not arrive.
        const message = this.started
          ? 'Something went wrong. Reload the page and try again.'
          : backupDownloadFailed;
        settle(() => reject(new Error(message)));
      };
      this.worker.postMessage(request);
    });
  }

  send(request: BackupRequest) {
    this.worker.postMessage(request);
  }

  stop() {
    this.worker.terminate();
  }
}

export async function createBackupFile(
  progress: Report,
  signal: AbortSignal,
): Promise<{ file: Blob; report: BackupReport }> {
  const worker = new BackupWorker();
  try {
    const reply = await worker.ask(
      { type: 'create', createdAt: Date.now() },
      progress,
      signal,
      (reject) => reject(signal.reason),
    );
    if (reply.type !== 'created') throw new Error(`Unexpected reply: ${reply.type}`);
    return { file: reply.file, report: reply.report };
  } finally {
    worker.stop();
  }
}

export interface OpenedBackup {
  preview: RestorePreview;
  /** Resolves with `changed`, having saved nothing, if the preview was out of date. */
  restore(
    progress: Report,
    signal: AbortSignal,
  ): Promise<{ outcome: 'restored' | 'changed'; preview: RestorePreview }>;
  close(): void;
}

export async function openBackupFile(
  file: Blob,
  progress: Report,
  signal: AbortSignal,
): Promise<OpenedBackup> {
  const worker = new BackupWorker();
  try {
    const reply = await worker.ask({ type: 'open', file }, progress, signal, (reject) =>
      reject(signal.reason),
    );
    if (reply.type !== 'opened') throw new Error(`Unexpected reply: ${reply.type}`);
    return {
      preview: reply.preview,
      async restore(progress, signal) {
        // The worker answers when it knows whether the cancel came before the save.
        const reply = await worker.ask({ type: 'restore' }, progress, signal, () =>
          worker.send({ type: 'cancel' }),
        );
        if (reply.type !== 'restored' && reply.type !== 'changed')
          throw new Error(`Unexpected reply: ${reply.type}`);
        return { outcome: reply.type, preview: reply.preview };
      },
      close: () => worker.stop(),
    };
  } catch (error) {
    worker.stop();
    throw error;
  }
}
