import type { Meta, StoryObj } from '@storybook/react-vite';
import { useState } from 'react';
import { expect, fn, userEvent, waitFor, within } from 'storybook/test';
import type { RestoreSummary } from '@/lib/backup-protocol';
import type { BackupState } from '@/lib/use-backup';
import BackupPanel from './BackupPanel';
import StoryFrame from './StoryFrame';

const report = { puzzles: 24, attempts: 61, photos: 18, damaged: 0, unreadable: 0 };
const nothing: RestoreSummary = {
  puzzlesAdded: 0,
  puzzlesBeside: 0,
  puzzlesPresent: 0,
  puzzlesRenamed: 0,
  attemptsAdded: 0,
  attemptsBeside: 0,
  attemptsExtended: 0,
  attemptsPresent: 0,
};
const preview = {
  createdAt: Date.UTC(2026, 11, 20, 12),
  damaged: 0,
  unreadable: 0,
  summary: { ...nothing, puzzlesAdded: 24, attemptsAdded: 61 },
};
const mixed = {
  ...preview,
  damaged: 1,
  unreadable: 2,
  summary: {
    puzzlesAdded: 3,
    puzzlesBeside: 1,
    puzzlesPresent: 20,
    puzzlesRenamed: 2,
    attemptsAdded: 5,
    attemptsBeside: 1,
    attemptsExtended: 2,
    attemptsPresent: 53,
  },
};

const meta = {
  title: 'Library/BackupPanel',
  component: BackupPanel,
  decorators: [
    (Story, context) => (
      <StoryFrame width={context.parameters.frameWidth ?? 640}>
        <Story />
      </StoryFrame>
    ),
  ],
  args: {
    state: { phase: 'idle' },
    empty: false,
    onCreate: fn(),
    onOpen: fn(),
    onRestore: fn(),
    onCancel: fn(),
    onClose: fn(),
  },
} satisfies Meta<typeof BackupPanel>;
export default meta;
type Story = StoryObj<typeof meta>;

export const Idle: Story = {
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement);
    await userEvent.click(canvas.getByRole('button', { name: 'Back up' }));
    await expect(args.onCreate).toHaveBeenCalledOnce();
    const input = canvasElement.querySelector<HTMLInputElement>('input[type="file"]')!;
    const file = new File(['fixture'], 'sudoku-snap-2026-12-20.sudokubackup');
    await userEvent.upload(input, file);
    await expect(args.onOpen).toHaveBeenCalledWith(file);
    // Choosing the same file again must work after fixing or copying it.
    await expect(input).toHaveValue('');
  },
};

export const EmptyLibrary: Story = {
  args: { empty: true },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await expect(canvas.getByRole('button', { name: 'Restore from a file' })).toBeEnabled();
    await expect(canvas.queryByRole('button', { name: 'Back up' })).not.toBeInTheDocument();
  },
};

export const Creating: Story = {
  args: {
    state: {
      phase: 'creating',
      progress: { step: 'Adding your photos…', done: 7, total: 18 },
    },
  },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement);
    await expect(canvas.getByRole('status')).toHaveTextContent('Adding your photos…');
    await expect(canvas.getByRole('progressbar')).toHaveAttribute('value', '7');
    await userEvent.click(canvas.getByRole('button', { name: 'Back up' }));
    await expect(args.onCreate).not.toHaveBeenCalled();
    await userEvent.click(canvas.getByRole('button', { name: 'Cancel' }));
    await expect(args.onCancel).toHaveBeenCalledOnce();
  },
};

const created = {
  phase: 'created',
  url: 'blob:story',
  fileName: 'sudoku-snap-2026-12-20.sudokubackup',
  size: 38_400_000,
} as const;

export const Ready: Story = {
  args: { state: { ...created, report: { ...report, photosLeftOut: 0 } } },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement);
    await expect(canvas.getByText('24 puzzles, 61 attempts, 18 photos (38 MB).')).toBeVisible();
    const link = canvas.getByRole('link', { name: 'Save backup file' });
    await expect(link).toHaveAttribute('download', created.fileName);
    await userEvent.click(canvas.getByRole('button', { name: 'Close' }));
    await expect(args.onClose).toHaveBeenCalledOnce();
  },
};

export const ReadyWithWarnings: Story = {
  args: {
    state: { ...created, report: { ...report, damaged: 1, unreadable: 2, photosLeftOut: 1 } },
  },
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getAllByRole('listitem')).toHaveLength(3);
  },
};

export const Preview: Story = {
  args: { state: { phase: 'opened', preview, changed: false } },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement);
    await expect(canvas.getByText('24 puzzles and 61 attempts will be added.')).toBeVisible();
    await userEvent.click(canvas.getByRole('button', { name: 'Restore' }));
    await expect(args.onRestore).toHaveBeenCalledOnce();
    await userEvent.click(canvas.getByRole('button', { name: 'Cancel' }));
    await expect(args.onClose).toHaveBeenCalledOnce();
  },
};

export const PreviewWithConflicts: Story = {
  args: { state: { phase: 'opened', preview: mixed, changed: true } },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await expect(canvas.getByRole('alert')).toHaveTextContent('nothing was restored');
    await expect(canvas.getAllByRole('listitem')).toHaveLength(8);
  },
};

export const NothingToRestore: Story = {
  args: {
    state: {
      phase: 'opened',
      changed: false,
      preview: { ...preview, summary: { ...nothing, puzzlesPresent: 1 } },
    },
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await expect(canvas.getByText('1 puzzle already here will stay as it is.')).toBeVisible();
    await expect(canvas.queryByRole('button', { name: 'Restore' })).not.toBeInTheDocument();
  },
};

export const Restored: Story = {
  args: { state: { phase: 'restored', preview: mixed } },
  play: async ({ canvasElement }) => {
    await expect(
      within(canvasElement).getByText('3 puzzles and 5 attempts were added.'),
    ).toBeVisible();
  },
};

export const Failed: Story = {
  args: {
    state: {
      phase: 'failed',
      during: 'restore',
      message: 'This backup is damaged and cannot be restored.',
    },
  },
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByRole('alert')).toHaveTextContent(
      'Nothing was restored. This backup is damaged',
    );
  },
};

const huge = 9_999_999;
const worstCases: Record<string, BackupState> = {
  Demo: { phase: 'opened', preview: mixed, changed: true },
  Backup: {
    ...created,
    size: 98_765_432_100,
    report: {
      puzzles: huge,
      attempts: huge,
      photos: huge,
      damaged: huge,
      unreadable: huge,
      photosLeftOut: huge,
    },
  },
  Preview: {
    phase: 'opened',
    changed: true,
    preview: {
      createdAt: 9_007_199_254_740_991,
      damaged: huge,
      unreadable: huge,
      summary: Object.fromEntries(
        Object.keys(nothing).map((key) => [key, huge]),
      ) as unknown as RestoreSummary,
    },
  },
  Empty: { phase: 'opened', changed: false, preview: { ...preview, summary: nothing } },
  Failure: { phase: 'failed', during: 'backup', message: 'Unbroken'.repeat(40) },
};

function StressPanel() {
  const [name, setName] = useState('Demo');
  return (
    <>
      <div role="group" aria-label="Test dataset">
        {Object.keys(worstCases).map((label) => (
          <button key={label} aria-pressed={name === label} onClick={() => setName(label)}>
            {label}
          </button>
        ))}
      </div>
      <BackupPanel {...meta.args} state={worstCases[name]} />
    </>
  );
}

export const WorstCases: Story = {
  parameters: { frameWidth: 320 },
  render: () => <StressPanel />,
  play: async ({ canvasElement }) => {
    const panel = canvasElement.querySelector<HTMLElement>('.kit-backup')!;
    for (const name of Object.keys(worstCases)) {
      await userEvent.click(within(canvasElement).getByRole('button', { name }));
      await waitFor(() => expect(panel.scrollWidth).toBeLessThanOrEqual(panel.clientWidth));
    }
  },
};
