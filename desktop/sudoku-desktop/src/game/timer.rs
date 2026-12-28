//! Decides when play time counts, and holds measured time until it is saved.

use std::collections::VecDeque;

use sudoku_core::{
    error::Result,
    time::{ActiveInterval, FocusClock},
};

/// The app checkpoints every second, so a longer slice means the machine slept without
/// telling us. The web app uses the same limit.
const MAX_GAP_MS: u64 = 10_000;

/// Reasons the player cannot be playing even though the window still has focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Suspension {
    Asleep,
    Locked,
}

#[derive(Debug)]
pub struct PlayTimer {
    clock: FocusClock,
    focused: bool,
    asleep: bool,
    locked: bool,
    unsaved: VecDeque<ActiveInterval>,
}

impl PlayTimer {
    pub fn new() -> Self {
        Self {
            clock: FocusClock::with_max_gap(MAX_GAP_MS),
            focused: false,
            asleep: false,
            locked: false,
            unsaved: VecDeque::new(),
        }
    }

    pub fn running(&self) -> bool {
        self.focused && !self.asleep && !self.locked
    }

    pub fn set_focused(&mut self, focused: bool, now: u64) -> Result<()> {
        self.focused = focused;
        // A window can only gain focus on an awake, unlocked machine. This also recovers from
        // a wake or unlock report that never arrived.
        self.asleep &= !focused;
        self.locked &= !focused;
        self.apply(now)
    }

    pub fn set_suspended(&mut self, reason: Suspension, active: bool, now: u64) -> Result<()> {
        match reason {
            Suspension::Asleep => self.asleep = active,
            Suspension::Locked => self.locked = active,
        }
        self.apply(now)
    }

    pub fn checkpoint(&mut self, now: u64) -> Result<()> {
        let interval = self.clock.checkpoint(now)?;
        self.queue(interval)
    }

    pub fn next_unsaved(&self) -> Option<ActiveInterval> {
        self.unsaved.front().copied()
    }

    pub fn unsaved_count(&self) -> usize {
        self.unsaved.len()
    }

    pub fn unsaved_ms(&self) -> u64 {
        self.unsaved
            .iter()
            .map(|stretch| stretch.end() - stretch.start())
            .sum()
    }

    pub fn mark_saved(&mut self) {
        self.unsaved.pop_front();
    }

    fn apply(&mut self, now: u64) -> Result<()> {
        let interval = self.clock.set_focused(self.running(), now)?;
        self.queue(interval)
    }

    fn queue(&mut self, interval: Option<ActiveInterval>) -> Result<()> {
        let Some(interval) = interval else {
            return Ok(());
        };
        match self.unsaved.back_mut() {
            Some(last) if last.end() == interval.start() => {
                *last = ActiveInterval::new(last.start(), interval.end())?;
            }
            _ => self.unsaved.push_back(interval),
        }
        Ok(())
    }
}
