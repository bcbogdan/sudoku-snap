export type ActiveInterval = { start: number; end: number };
// Checkpoint on focus/visibility transitions so hidden time never enters a slice.
export class FocusClock {
  private start: number | null = null;
  // Slices longer than maxGap are discarded: with frequent checkpoints they only occur
  // when the device slept without reporting a focus change.
  constructor(private readonly maxGap = Infinity) {}
  setFocused(focused: boolean, now: number): ActiveInterval | null {
    const interval = this.checkpoint(now);
    this.start = focused ? now : null;
    return interval;
  }
  checkpoint(now: number): ActiveInterval | null {
    if (this.start === null) return null;
    const start = this.start,
      end = Math.max(start, now);
    this.start = end;
    return end > start && end - start <= this.maxGap ? { start, end } : null;
  }
}
