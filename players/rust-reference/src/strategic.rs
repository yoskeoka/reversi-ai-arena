//! Static Strategic evaluation ported from Reversi Adventure
//! 74d4f44b47cbac3bddc9337f83210ab5534d2be9 (strategic.rs,
//! strategic_features.rs and strategic_profile.rs under rust/reversi-ai/src/eval).

use std::sync::LazyLock;

use reversi_game::PlayerColor;
use serde_json::Value;

use crate::board::{Board, NOT_A_FILE, NOT_H_FILE};

const PHASES: usize = 12;
const MOVES_PER_PHASE: usize = 5;
const LEGACY_FEATURE_NAMES: [&str; 6] = [
    "corner_control",
    "stability",
    "mobility",
    "edge_control",
    "parity",
    "piece_count",
];
const BOARD_FEATURE_NAMES: [&str; 10] = [
    "frontier",
    "potential_mobility",
    "corner_access",
    "wing",
    "mountain",
    "block",
    "bomb",
    "edge_reserve",
    "odd_region_access",
    "even_region_access",
];
const CANDIDATE_FEATURE_NAMES: [&str; 8] = [
    "openness",
    "x_corner_reply",
    "c_corner_reply",
    "xc_underplay",
    "xc_opponent_double",
    "xc_delayed_corner",
    "reserve_preserved",
    "region_last_move",
];

#[derive(Clone, Copy)]
struct PhaseWeights {
    legacy: [i32; 6],
    board: [i32; 10],
}

static DEFAULT_PROFILE: LazyLock<[PhaseWeights; PHASES]> = LazyLock::new(|| {
    let profile: Value = serde_json::from_str(include_str!("../data/default-0074-v2.json"))
        .expect("valid bundled Strategic profile");
    assert_eq!(profile["version"].as_u64(), Some(2));
    let rows = profile["rows"].as_array().expect("Strategic phase rows");
    assert_eq!(rows.len(), PHASES);
    std::array::from_fn(|index| {
        let row = &rows[index];
        assert_eq!(row["phase"].as_u64(), Some(index as u64 + 1));
        let weight = |name: &str| {
            let value = row[name].as_i64().expect("integer Strategic weight");
            assert!(
                (-10_000..=10_000).contains(&value),
                "invalid Strategic weight for {name}"
            );
            value as i32
        };
        assert!(
            CANDIDATE_FEATURE_NAMES
                .into_iter()
                .all(|name| weight(name) == 0)
        );
        PhaseWeights {
            legacy: LEGACY_FEATURE_NAMES.map(weight),
            board: BOARD_FEATURE_NAMES.map(weight),
        }
    })
});

pub(super) fn evaluate(board: &Board, color: PlayerColor) -> i32 {
    let occupied = 64 - board.empty().count_ones();
    let move_index = occupied
        .saturating_sub(3)
        .clamp(1, (PHASES * MOVES_PER_PHASE) as u32)
        - 1;
    let weights = DEFAULT_PROFILE[move_index as usize / MOVES_PER_PHASE];
    let own_legal = board.legal(color);
    let opponent_legal = board.legal(color.opponent());
    let [corner, stability, mobility, edge, parity, piece_count] = weights.legacy;
    let legacy = eval_corners(board, color) * corner / 30
        + eval_stability(board, color) * stability
        + count_difference(own_legal, opponent_legal) * mobility
        + eval_edges(board, color) * edge
        + eval_parity(board) * parity
        + eval_piece_count(board, color, occupied) * piece_count;
    let extra = if weights.board.iter().all(|&weight| weight == 0) {
        0
    } else {
        board_features(board, color, &weights.board, own_legal, opponent_legal)
            .into_iter()
            .zip(weights.board)
            .map(|(value, weight)| value * weight)
            .sum()
    };
    legacy + extra
}

/// Evaluate corner control. Corners are permanent and extremely valuable.
/// Also penalizes C-squares and X-squares adjacent to empty corners.
fn eval_corners(board: &Board, color: PlayerColor) -> i32 {
    let own = board.pieces(color);
    let opp = board.pieces(color.opponent());

    let corners: [u8; 4] = [0, 7, 56, 63]; // A1, H1, A8, H8

    // C-squares: adjacent to corners along edges
    // X-squares: diagonally adjacent to corners
    let c_squares: [(u8, &[u8]); 4] = [
        (0, &[1, 8]),    // C-squares for corner A1
        (7, &[6, 15]),   // C-squares for corner H1
        (56, &[48, 57]), // C-squares for corner A8
        (63, &[55, 62]), // C-squares for corner H8
    ];
    let x_squares: [(u8, u8); 4] = [
        (0, 9),   // X-square for corner A1
        (7, 14),  // X-square for corner H1
        (56, 49), // X-square for corner A8
        (63, 54), // X-square for corner H8
    ];

    let mut score = 0i32;

    // Corner ownership
    for &corner in &corners {
        let bit = 1u64 << corner;
        if own & bit != 0 {
            score += 30;
        } else if opp & bit != 0 {
            score -= 30;
        }
    }

    // Penalize C-squares and X-squares when adjacent corner is empty
    for &(corner, c_sqs) in &c_squares {
        let corner_bit = 1u64 << corner;
        if (own | opp) & corner_bit == 0 {
            // Corner is empty — penalize owning C-squares
            for &sq in c_sqs {
                let bit = 1u64 << sq;
                if own & bit != 0 {
                    score -= 12;
                } else if opp & bit != 0 {
                    score += 12;
                }
            }
        }
    }

    for &(corner, x_sq) in &x_squares {
        let corner_bit = 1u64 << corner;
        if (own | opp) & corner_bit == 0 {
            let bit = 1u64 << x_sq;
            if own & bit != 0 {
                score -= 15;
            } else if opp & bit != 0 {
                score += 15;
            }
        }
    }

    score
}

/// Evaluate stability: count discs that can never be flipped.
/// Simplified version: only counts corner-anchored stable discs along edges.
fn eval_stability(board: &Board, color: PlayerColor) -> i32 {
    let own = board.pieces(color);
    let opp = board.pieces(color.opponent());
    let mut own_stable = 0i32;
    let mut opp_stable = 0i32;

    // Check each corner and propagate stability along edges
    let corner_edges: [(u8, &[(i8, i8)]); 4] = [
        (0, &[(0, 1), (1, 0)]),    // A1: right and down
        (7, &[(0, -1), (1, 0)]),   // H1: left and down
        (56, &[(0, 1), (-1, 0)]),  // A8: right and up
        (63, &[(0, -1), (-1, 0)]), // H8: left and up
    ];

    for &(corner, directions) in &corner_edges {
        let corner_bit = 1u64 << corner;
        // Check if corner is owned
        let corner_color = if own & corner_bit != 0 {
            Some(true) // own
        } else if opp & corner_bit != 0 {
            Some(false) // opponent
        } else {
            None
        };

        if let Some(is_own) = corner_color {
            if is_own {
                own_stable += 1;
            } else {
                opp_stable += 1;
            }

            // Propagate along each edge direction from the corner
            for &(dr, dc) in directions {
                let corner_row = corner / 8;
                let corner_col = corner % 8;
                let mut r = corner_row as i8 + dr;
                let mut c = corner_col as i8 + dc;

                let pieces = if is_own { own } else { opp };

                while (0..8).contains(&r) && (0..8).contains(&c) {
                    let bit = 1u64 << (r as u8 * 8 + c as u8);
                    if pieces & bit != 0 {
                        if is_own {
                            own_stable += 1;
                        } else {
                            opp_stable += 1;
                        }
                    } else {
                        break;
                    }
                    r += dr;
                    c += dc;
                }
            }
        }
    }

    own_stable - opp_stable
}

/// Evaluate edge control: count edge discs.
fn eval_edges(board: &Board, color: PlayerColor) -> i32 {
    let own = board.pieces(color);
    let opp = board.pieces(color.opponent());

    // Edge masks (excluding corners which are counted separately)
    let top_edge: u64 = 0b0111_1110; // bits 1-6
    let bottom_edge: u64 = 0b0111_1110 << 56; // bits 57-62
    let left_edge: u64 =
        (1u64 << 8) | (1u64 << 16) | (1u64 << 24) | (1u64 << 32) | (1u64 << 40) | (1u64 << 48); // bits 8,16,24,32,40,48
    let right_edge: u64 =
        (1u64 << 15) | (1u64 << 23) | (1u64 << 31) | (1u64 << 39) | (1u64 << 47) | (1u64 << 55); // bits 15,23,31,39,47,55

    let edges = top_edge | bottom_edge | left_edge | right_edge;

    let own_edges = (own & edges).count_ones() as i32;
    let opp_edges = (opp & edges).count_ones() as i32;
    own_edges - opp_edges
}

/// Evaluate parity: the player who moves last in a region has advantage.
/// Use empty-square parity as in the source evaluator.
fn eval_parity(board: &Board) -> i32 {
    let empty_count = board.empty().count_ones() as i32;
    if empty_count % 2 == 1 { 1 } else { -1 }
}

/// Evaluate piece count differential.
fn eval_piece_count(board: &Board, color: PlayerColor, stone_count: u32) -> i32 {
    // Piece count only matters in endgame (>50 stones)
    if stone_count > 50 {
        count_difference(board.pieces(color), board.pieces(color.opponent()))
    } else {
        0
    }
}

const CORNERS: u64 = 0x8100_0000_0000_0081;
const EDGES: u64 = 0xff81_8181_8181_81ff;
const EDGE_POSITIONS: [[u8; 8]; 4] = [
    [0, 1, 2, 3, 4, 5, 6, 7],
    [7, 15, 23, 31, 39, 47, 55, 63],
    [63, 62, 61, 60, 59, 58, 57, 56],
    [56, 48, 40, 32, 24, 16, 8, 0],
];

fn orthogonal(bits: u64) -> u64 {
    (bits << 8) | (bits >> 8) | ((bits & NOT_H_FILE) << 1) | ((bits & NOT_A_FILE) >> 1)
}

fn surrounding(bits: u64) -> u64 {
    let horizontal = ((bits & NOT_H_FILE) << 1) | ((bits & NOT_A_FILE) >> 1);
    let row = bits | horizontal;
    horizontal | (row << 8) | (row >> 8)
}

fn count_difference(own: u64, opponent: u64) -> i32 {
    own.count_ones() as i32 - opponent.count_ones() as i32
}

fn potential(board: &Board, color: PlayerColor) -> u64 {
    surrounding(board.pieces(color.opponent())) & board.empty()
}

#[derive(Clone, Copy)]
enum EdgeShape {
    Wing,
    Mountain,
    Block,
    Bomb,
}

fn edge_shape(board: &Board, edge: [u8; 8]) -> Option<(EdgeShape, PlayerColor)> {
    use EdgeShape::*;
    let [None, c1, Some(a1), Some(b1), Some(b2), Some(a2), c2, None] =
        edge.map(|square| board.color_at(square))
    else {
        return None;
    };
    if a1 != a2 {
        return None;
    }
    let shape = match (c1, c2) {
        (None, None) if b1 == b2 && b1 != a1 => Bomb,
        _ if b1 != a1 || b2 != a1 => return None,
        (None, None) => Block,
        (Some(left), Some(right)) if left == a1 && right == a1 => Mountain,
        (None, Some(end)) | (Some(end), None) if end == a1 => Wing,
        _ => return None,
    };
    Some((shape, a1))
}

fn regions(empty: u64, own_legal: u64, opponent_legal: u64) -> [i32; 2] {
    let mut unseen = empty;
    let mut access = [0; 2];
    while unseen != 0 {
        let mut region = 1 << unseen.trailing_zeros();
        loop {
            let next = region | (orthogonal(region) & unseen);
            if next == region {
                break;
            }
            region = next;
        }
        unseen &= !region;
        // A region contributes only when exactly one color can enter it.
        access[(region.count_ones() % 2) as usize] +=
            i32::from(own_legal & region != 0) - i32::from(opponent_legal & region != 0);
    }
    access
}

fn board_features(
    board: &Board,
    color: PlayerColor,
    active: &[i32; 10],
    own_legal: u64,
    opponent_legal: u64,
) -> [i32; 10] {
    let [
        frontier,
        potential_mobility,
        _corner_access,
        wing,
        mountain,
        block,
        bomb,
        _edge_reserve,
        odd_region,
        even_region,
    ] = active.map(|weight| weight != 0);
    let opponent = color.opponent();
    let empty = board.empty();

    let frontier = if frontier {
        let near_empty = surrounding(empty);
        count_difference(
            board.pieces(opponent) & near_empty,
            board.pieces(color) & near_empty,
        )
    } else {
        0
    };
    let mut wing_value = 0;
    let mut mountain_value = 0;
    let mut block_value = 0;
    let mut bomb_value = 0;
    if wing || mountain || block || bomb {
        for edge in EDGE_POSITIONS {
            if let Some((shape, owner)) = edge_shape(board, edge) {
                let sign = if owner == color { 1 } else { -1 };
                match shape {
                    EdgeShape::Wing => wing_value += sign,
                    EdgeShape::Mountain => mountain_value += sign,
                    EdgeShape::Block => block_value += sign,
                    EdgeShape::Bomb => bomb_value += sign,
                }
            }
        }
    }

    let potential_value = if potential_mobility {
        count_difference(
            potential(board, color) & !own_legal,
            potential(board, opponent) & !opponent_legal,
        )
    } else {
        0
    };
    let [even, odd] = if odd_region || even_region {
        regions(empty, own_legal, opponent_legal)
    } else {
        [0; 2]
    };

    [
        frontier,
        potential_value,
        count_difference(own_legal & CORNERS, opponent_legal & CORNERS),
        wing_value,
        mountain_value,
        block_value,
        bomb_value,
        count_difference(
            own_legal & !opponent_legal & EDGES,
            opponent_legal & !own_legal & EDGES,
        ),
        odd,
        even,
    ]
}
