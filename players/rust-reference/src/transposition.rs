use reversi_game::{Disc, PlayerColor, Position, engine::MatchState};

const SLOTS: usize = 2_048;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Key {
    black: u64,
    white: u64,
    player: PlayerColor,
    passes: u8,
}

impl Key {
    pub(super) fn new(state: &MatchState, player: PlayerColor) -> Self {
        let mut black = 0;
        let mut white = 0;
        for (index, disc) in state.board.iter().flatten().enumerate() {
            match disc {
                Disc::Black => black |= 1 << index,
                Disc::White => white |= 1 << index,
                Disc::Empty => {}
            }
        }
        Self {
            black,
            white,
            player,
            passes: state.consecutive_passes,
        }
    }

    pub(super) fn slot(self) -> usize {
        let turn = u64::from(self.passes) * 2 + u64::from(self.player == PlayerColor::White);
        let hash =
            self.black ^ self.white.rotate_left(29) ^ turn.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let hash = (hash ^ (hash >> 33)).wrapping_mul(0xff51_afd7_ed55_8ccd);
        ((hash ^ (hash >> 33)) as usize) & (SLOTS - 1)
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Bound {
    Exact,
    Lower,
    Upper,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Entry {
    key: Key,
    pub(super) depth: u8,
    pub(super) score: i32,
    pub(super) bound: Bound,
    pub(super) hint: Option<Position>,
}

impl Entry {
    pub(super) fn cutoff(self, depth: u8, alpha: i32, beta: i32) -> Option<i32> {
        if self.depth != depth {
            return None;
        }
        match self.bound {
            Bound::Exact => Some(self.score),
            Bound::Lower if self.score >= beta => Some(self.score),
            Bound::Upper if self.score <= alpha => Some(self.score),
            _ => None,
        }
    }
}

pub(super) const STORAGE_BYTES: usize = SLOTS * std::mem::size_of::<Option<Entry>>();
const _: () = assert!(STORAGE_BYTES <= 128 * 1024);

pub(super) struct Table {
    slots: Box<[Option<Entry>]>,
}

impl Table {
    pub(super) fn new() -> Self {
        Self {
            slots: vec![None; SLOTS].into_boxed_slice(),
        }
    }

    #[cfg(test)]
    pub(super) fn capacity(&self) -> usize {
        self.slots.len()
    }

    pub(super) fn get(&self, key: Key) -> Option<Entry> {
        self.slots[key.slot()].filter(|entry| entry.key == key)
    }

    pub(super) fn store(
        &mut self,
        key: Key,
        depth: u8,
        score: i32,
        (alpha, beta): (i32, i32),
        hint: Option<Position>,
    ) {
        let bound = if score <= alpha {
            Bound::Upper
        } else if score >= beta {
            Bound::Lower
        } else {
            Bound::Exact
        };
        self.slots[key.slot()] = Some(Entry {
            key,
            depth,
            score,
            bound,
            hint,
        });
    }
}
