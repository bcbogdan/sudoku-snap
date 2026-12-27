use crate::{
    board::Board,
    technique::{Position, Technique},
};

/// How hard a puzzle is for a person, by the techniques it cannot be solved without.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Difficulty {
    /// Scanning rows, columns and boxes for a digit's only place is enough.
    Easy,
    /// Also needs the digits that fit a cell: its only digit, or locked candidates.
    Medium,
    /// Also needs pairs, triples or quads.
    Hard,
    /// Also needs a pattern across units: X-wing, XY-wing, swordfish or XYZ-wing.
    Expert,
}

impl Difficulty {
    pub const ALL: [Self; 4] = [Self::Easy, Self::Medium, Self::Hard, Self::Expert];

    pub fn hardest_technique(self) -> Technique {
        match self {
            Self::Easy => Technique::HiddenSingle,
            Self::Medium => Technique::LockedCandidates,
            Self::Hard => Technique::HiddenQuad,
            Self::Expert => Technique::XyzWing,
        }
    }
}

impl From<Technique> for Difficulty {
    fn from(technique: Technique) -> Self {
        Self::ALL
            .into_iter()
            .find(|level| technique <= level.hardest_technique())
            .unwrap_or(Self::Expert)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rating {
    /// The hardest step taken when an easier one is always preferred.
    pub hardest: Technique,
    pub solution: Board,
}

impl Rating {
    pub fn difficulty(&self) -> Difficulty {
        self.hardest.into()
    }
}

/// Solves as a person would, always taking the easiest step available. Returns None if that
/// gets stuck: the clues conflict, allow several solutions, or need a harder technique.
pub fn rate(clues: &Board) -> Option<Rating> {
    rate_within(clues, Difficulty::Expert)
}

/// Like `rate`, but gives up as soon as the puzzle needs more than `limit` allows.
pub(crate) fn rate_within(clues: &Board, limit: Difficulty) -> Option<Rating> {
    if !clues.conflict_free() {
        return None;
    }
    let mut position = Position::new(clues.cells());
    let mut hardest = Technique::HiddenSingle;
    loop {
        if let Some(solution) = position.solution() {
            return Some(Rating { hardest, solution });
        }
        let used = Technique::ALL
            .into_iter()
            .take_while(|&technique| technique <= limit.hardest_technique())
            .find(|&technique| position.apply(technique))?;
        hardest = hardest.max(used);
    }
}
