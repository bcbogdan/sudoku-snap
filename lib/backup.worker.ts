import { createBackup } from './backup-create';
import { backupFailureMessage } from './backup-failure';
import {
  backupDownloadFailed,
  type BackupReply,
  type BackupRequest,
  type Progress,
  type RestoreSummary,
} from './backup-protocol';
import { openBackup, previewRestore, restoreBackup } from './backup-restore';
import init, { type BackupContents } from './backup-wasm/sudoku_backup_wasm.js';

let opened: { file: Blob; contents: BackupContents; agreed: RestoreSummary } | undefined;
let restoring: AbortController | undefined;

const send = (reply: BackupReply) => self.postMessage(reply);

let lastProgress = { step: '', at: 0 };
function report(progress: Progress) {
  const at = performance.now();
  if (progress.step === lastProgress.step && at - lastProgress.at < 100) return;
  lastProgress = { step: progress.step, at };
  send({ type: 'progress', progress });
}

async function answer(request: Exclude<BackupRequest, { type: 'cancel' }>): Promise<BackupReply> {
  await init().catch((cause: unknown) => {
    throw new Error(backupDownloadFailed, { cause });
  });
  if (request.type === 'create')
    return { type: 'created', ...(await createBackup(request.createdAt, report)) };
  if (request.type === 'open') {
    const contents = await openBackup(request.file, report);
    const preview = await previewRestore(contents);
    opened = { file: request.file, contents, agreed: preview.summary };
    return { type: 'opened', preview };
  }
  if (!opened) throw new Error('Choose the backup file again.');
  restoring = new AbortController();
  const { file, contents, agreed } = opened;
  const { outcome, preview } = await restoreBackup(
    file,
    contents,
    agreed,
    report,
    restoring.signal,
  );
  opened.agreed = preview.summary;
  return { type: outcome, preview };
}

self.onmessage = ({ data }: MessageEvent<BackupRequest>) => {
  if (data.type === 'cancel') {
    restoring?.abort();
    return;
  }
  answer(data).then(send, (error: unknown) => {
    if (error instanceof Error && error.name === 'AbortError' && restoring?.signal.aborted) {
      send({ type: 'cancelled' });
      return;
    }
    console.error(error);
    send({ type: 'error', message: backupFailureMessage(error) });
  });
};
