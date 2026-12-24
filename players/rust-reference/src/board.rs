use reversi_game::{Disc, PlayerColor, engine::BOARD_SIZE};

#[cfg(test)]
use reversi_game::{Action, ActionKind, Position};

#[cfg(test)]
mod tests;

pub(super) const NOT_A_FILE: u64 = 0xfefe_fefe_fefe_fefe;
pub(super) const NOT_H_FILE: u64 = 0x7f7f_7f7f_7f7f_7f7f;

const SHIFTS: [fn(u64) -> u64; 8] = [
    |bits| bits >> 8,
    |bits| bits << 8,
    |bits| (bits & NOT_H_FILE) << 1,
    |bits| (bits & NOT_A_FILE) >> 1,
    |bits| (bits & NOT_H_FILE) >> 7,
    |bits| (bits & NOT_A_FILE) >> 9,
    |bits| (bits & NOT_H_FILE) << 9,
    |bits| (bits & NOT_A_FILE) << 7,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Board {
    black: u64,
    white: u64,
}

#[cfg(test)]
fn square(position: Position) -> Option<u64> {
    let row = usize::from(position.row);
    let col = usize::from(position.col);
    (row < BOARD_SIZE && col < BOARD_SIZE).then(|| 1 << (row * BOARD_SIZE + col))
}

impl Board {
    #[cfg(test)]
    pub(super) fn from_masks(black: u64, white: u64) -> Option<Self> {
        (black & white == 0).then_some(Self { black, white })
    }

    #[cfg(test)]
    fn from_rows(rows: &[Vec<Disc>]) -> Option<Self> {
        if rows.len() != BOARD_SIZE || rows.iter().any(|row| row.len() != BOARD_SIZE) {
            return None;
        }
        Some(Self::from_discs(rows.iter().flatten()))
    }

    pub(super) fn from_array(rows: &[[Disc; BOARD_SIZE]; BOARD_SIZE]) -> Self {
        Self::from_discs(rows.iter().flatten())
    }

    fn from_discs<'a>(discs: impl Iterator<Item = &'a Disc>) -> Self {
        let mut board = Self { black: 0, white: 0 };
        for (index, disc) in discs.enumerate() {
            match disc {
                Disc::Black => board.black |= 1 << index,
                Disc::White => board.white |= 1 << index,
                Disc::Empty => {}
            }
        }
        board
    }

    pub(super) fn color_at(self, index: u8) -> Option<PlayerColor> {
        let bit = 1 << index;
        if self.black & bit != 0 {
            Some(PlayerColor::Black)
        } else if self.white & bit != 0 {
            Some(PlayerColor::White)
        } else {
            None
        }
    }

    #[cfg(test)]
    pub(super) fn rows(self) -> [[Disc; BOARD_SIZE]; BOARD_SIZE] {
        std::array::from_fn(|row| {
            std::array::from_fn(|col| {
                let bit = 1 << (row * BOARD_SIZE + col);
                if self.black & bit != 0 {
                    Disc::Black
                } else if self.white & bit != 0 {
                    Disc::White
                } else {
                    Disc::Empty
                }
            })
        })
    }

    pub(super) fn pieces(self, color: PlayerColor) -> u64 {
        match color {
            PlayerColor::Black => self.black,
            PlayerColor::White => self.white,
        }
    }

    pub(super) fn empty(self) -> u64 {
        !(self.black | self.white)
    }

    #[cfg(test)]
    fn count(self, color: PlayerColor) -> i16 {
        self.pieces(color).count_ones() as i16
    }

    #[cfg(test)]
    fn difference(self, color: PlayerColor) -> i16 {
        self.count(color) - self.count(color.opponent())
    }

    pub(super) fn legal(self, color: PlayerColor) -> u64 {
        let own = self.pieces(color);
        let opponent = self.pieces(color.opponent());
        SHIFTS.into_iter().fold(0, |legal, shift| {
            legal | (shift(capture_ray(own, opponent, shift)) & self.empty())
        })
    }

    #[cfg(test)]
    fn flips(self, color: PlayerColor, position: Position) -> Option<u64> {
        let place = square(position)?;
        if self.empty() & place == 0 {
            return None;
        }
        let own = self.pieces(color);
        let opponent = self.pieces(color.opponent());
        let flips = SHIFTS.into_iter().fold(0, |flips, shift| {
            let ray = capture_ray(place, opponent, shift);
            if shift(ray) & own != 0 {
                flips | ray
            } else {
                flips
            }
        });
        (flips != 0).then_some(flips)
    }
}

fn capture_ray(origin: u64, opponent: u64, shift: fn(u64) -> u64) -> u64 {
    let mut ray = shift(origin) & opponent;
    // A legal ray can contain at most six captured discs between its endpoints.
    for _ in 0..5 {
        ray |= shift(ray) & opponent;
    }
    ray
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Turn {
    board: Board,
    actor: Option<PlayerColor>,
    number: i32,
    passes: u8,
}

#[cfg(test)]
impl Turn {
    fn after(self, action: &Action) -> Option<Self> {
        let color = self.actor?;
        let (board, passes) = match (action.kind, action.position) {
            (ActionKind::Place, Some(position)) => {
                let flips = self.board.flips(color, position)?;
                let own = self.board.pieces(color) | square(position)? | flips;
                let opponent = self.board.pieces(color.opponent()) & !flips;
                let board = match color {
                    PlayerColor::Black => Board::from_masks(own, opponent)?,
                    PlayerColor::White => Board::from_masks(opponent, own)?,
                };
                (board, 0)
            }
            (ActionKind::Pass, None) if self.board.legal(color) == 0 => {
                (self.board, self.passes + 1)
            }
            _ => return None,
        };
        Some(Self {
            board,
            actor: (board.empty() != 0 && passes < 2).then_some(color.opponent()),
            number: self.number + 1,
            passes,
        })
    }
}
