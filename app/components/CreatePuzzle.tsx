import { useEffect, useRef } from 'react';
import type { Difficulty } from '@/lib/difficulty';
import { Button } from './Button';
import GeneratePuzzle from './GeneratePuzzle';
import { Icon } from './Icon';
import { PhotoDropZone } from './PhotoDropZone';
import { ScanTips } from './ScanTips';
import { Alert } from './Alert';

export interface CreatePuzzleProps {
  busy: boolean;
  /** Which part of the screen `busy`, `notice` and `failed` describe. */
  task?: 'add' | 'generate';
  onUpload: (file: File) => void;
  onPasteImage: () => void;
  onCreateManual: () => void;
  onGenerate: (difficulty: Difficulty) => void;
  onCancel?: () => void;
  notice?: string;
  failed?: boolean;
}

export default function CreatePuzzle({
  busy,
  task = 'add',
  onUpload,
  onPasteImage,
  onCreateManual,
  onGenerate,
  onCancel,
  notice,
  failed = false,
}: CreatePuzzleProps) {
  const adding = task === 'add';
  const progress = useRef<HTMLDivElement>(null);
  // The photo buttons push this below the fold on short screens.
  useEffect(() => {
    if (adding && (busy || failed))
      progress.current?.scrollIntoView({ behavior: 'instant', block: 'nearest' });
  }, [adding, busy, failed, notice]);
  return (
    <section className="create-screen">
      <p className="eyebrow">ADD TO YOUR COLLECTION</p>
      <h1>A new puzzle.</h1>
      <p>Start with a photo, enter the clues yourself, or have one made.</p>
      <PhotoDropZone
        busy={busy && adding}
        disabled={busy}
        onUpload={onUpload}
        invalid={failed && adding}
      />
      <div ref={progress} className="create-progress">
        <div className="create-actions">
          {busy && adding && onCancel && <Button onClick={onCancel}>Cancel reading</Button>}
          <Button disabled={busy} onClick={onPasteImage}>
            <Icon name="copy" /> Paste image
          </Button>
          <Button disabled={busy} onClick={onCreateManual}>
            <Icon name="pencil" /> Enter clues by hand
          </Button>
        </div>
        {notice && adding ? failed ? <Alert>{notice}</Alert> : <p role="status">{notice}</p> : null}
      </div>
      <p className="storage-note">Photos are processed and saved on your device.</p>
      <GeneratePuzzle
        generating={busy && !adding}
        disabled={busy && adding}
        onGenerate={onGenerate}
        onCancel={() => onCancel?.()}
        notice={adding ? undefined : notice}
        failed={failed}
      />
      <ScanTips />
    </section>
  );
}
