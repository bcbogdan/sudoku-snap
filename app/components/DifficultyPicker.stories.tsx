import { useState } from 'react';
import type { Meta, StoryObj } from '@storybook/react-vite';
import { expect, fn, userEvent, within } from 'storybook/test';
import DifficultyPicker from './DifficultyPicker';
import StoryFrame from './StoryFrame';

const meta = {
  title: 'Create/DifficultyPicker',
  component: DifficultyPicker,
  decorators: [
    (Story, context) => (
      <StoryFrame width={context.parameters.frameWidth}>
        <Story />
      </StoryFrame>
    ),
  ],
  args: { value: 'easy', onChange: fn() },
  render: function Interactive(args) {
    const [value, setValue] = useState(args.value);
    return (
      <DifficultyPicker
        {...args}
        value={value}
        onChange={(next) => {
          setValue(next);
          args.onChange(next);
        }}
      />
    );
  },
} satisfies Meta<typeof DifficultyPicker>;
export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement);
    await expect(canvas.getByRole('group', { name: 'Difficulty' })).toBeVisible();
    await expect(canvas.getAllByRole('radio')).toHaveLength(4);
    await userEvent.tab();
    await expect(canvas.getByRole('radio', { name: 'Easy' })).toHaveFocus();
    await userEvent.keyboard('{ArrowRight}');
    await expect(args.onChange).toHaveBeenLastCalledWith('medium');
    await userEvent.click(canvas.getByText('Expert'));
    const expert = canvas.getByRole('radio', { name: 'Expert' });
    await expect(expert).toBeChecked();
    await expect(expert).toHaveAccessibleDescription(/advanced patterns/);
    await expect(canvas.getByText(/advanced patterns/)).toBeVisible();
    await expect(canvas.getByText(/^Scan rows/)).not.toBeVisible();
  },
};
export const Disabled: Story = {
  args: { value: 'hard', disabled: true },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement);
    for (const level of canvas.getAllByRole('radio')) await expect(level).toBeDisabled();
    await userEvent.click(canvas.getByText('Easy'), { pointerEventsCheck: 0 });
    await expect(args.onChange).not.toHaveBeenCalled();
  },
};
export const Narrow: Story = { parameters: { frameWidth: 320 } };
