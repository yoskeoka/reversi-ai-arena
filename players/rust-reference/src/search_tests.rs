use super::*;
use serde_json::Value;

#[derive(Debug, Default)]
pub(super) struct SearchStats {
    pub(super) visits: usize,
    pub(super) leaves: usize,
    max_cutoffs: usize,
    min_cutoffs: usize,
}

impl SearchStats {
    pub(super) fn record_cutoff(&mut self, maximizing: bool) {
        if maximizing {
            self.max_cutoffs += 1;
        } else {
            self.min_cutoffs += 1;
        }
    }

    fn accumulate(&mut self, other: &Self) {
        self.visits += other.visits;
        self.leaves += other.leaves;
        self.max_cutoffs += other.max_cutoffs;
        self.min_cutoffs += other.min_cutoffs;
    }
}

#[derive(Default)]
struct Oracle {
    stats: SearchStats,
    forced_passes: usize,
    early_leaves: usize,
}

impl Oracle {
    fn minimax(&mut self, state: &MatchState, depth: u8, root: PlayerColor) -> i32 {
        self.stats.visits += 1;
        if depth == 0 || state.completed || state.current_player.is_none() {
            self.stats.leaves += 1;
            self.early_leaves += usize::from(depth > 0);
            return evaluate_state(state, root);
        }

        let current = state.current_player.expect("current player");
        let actions = state.legal_actions_for(current);
        if actions.is_empty() {
            self.forced_passes += 1;
            let mut passed = state.clone();
            passed
                .apply_valid_action(&Action {
                    kind: ActionKind::Pass,
                    position: None,
                })
                .expect("forced pass");
            return self.minimax(&passed, depth - 1, root);
        }

        let mut best = if current == root { i32::MIN } else { i32::MAX };
        for position in actions {
            let mut next = state.clone();
            next.apply_valid_action(&Action {
                kind: ActionKind::Place,
                position: Some(position),
            })
            .expect("legal placement");
            let score = self.minimax(&next, depth - 1, root);
            best = if current == root {
                best.max(score)
            } else {
                best.min(score)
            };
        }
        best
    }
}

struct BoardCase {
    id: String,
    masks: [String; 2],
    actor: Option<PlayerColor>,
    turn: i32,
    passes: u8,
}

impl BoardCase {
    fn state(&self) -> MatchState {
        let [black, white] = self
            .masks
            .each_ref()
            .map(|mask| u64::from_str_radix(mask, 16).expect("board mask"));
        MatchState {
            board: board::Board::from_masks(black, white)
                .expect("disjoint masks")
                .rows(),
            current_player: self.actor,
            turn: self.turn,
            consecutive_passes: self.passes,
            completed: self.actor.is_none(),
            winner_by_forfeit: None,
        }
    }
}

#[derive(Default)]
struct Totals {
    roots: usize,
    oracle: Oracle,
    coordinate: SearchStats,
    corners: SearchStats,
}

fn check_root(name: &str, state: &MatchState, totals: &mut [Totals; 2]) {
    let root = state.current_player.expect("active board");
    let visible = state.visible_state_for(root);
    let hint = LegalActionHint {
        legal_actions: visible.legal_actions.clone(),
    };
    let mut actions = visible.legal_actions.clone();
    actions.sort_unstable_by_key(|position| (position.row, position.col));
    let empties = count_empty_cells(&visible.board);
    let depth = if empties <= 12 { 3 } else { 2 };
    assert_eq!(search_depth(&visible), depth, "{name}");

    let totals = &mut totals[usize::from(depth - 2)];
    totals.roots += 1;
    let mut expected = None;
    let mut best_ties = 0;
    for &position in &actions {
        let next = simulate_action(&visible, root, position);
        let score = totals.oracle.minimax(&next, depth - 1, root);
        if expected.is_none_or(|(_, best)| score > best) {
            expected = Some((position, score));
            best_ties = 1;
        } else if expected.is_some_and(|(_, best)| score == best) {
            best_ties += 1;
        }
    }
    if name == "standard-turn-1" {
        assert!(best_ties > 1);
    }
    if empties == 12 || name == "thirteen-empties after pass" {
        assert!(expected.is_some(), "{name}: searchable boundary root");
    }

    let mut search = Search::new(root);
    assert_eq!(
        search.best_move(&visible, actions.clone()),
        expected,
        "{name}"
    );
    totals.corners.accumulate(&search.stats);
    let mut coordinate = Search::new(root);
    coordinate.coordinate_only = true;
    assert_eq!(coordinate.best_move(&visible, actions), expected, "{name}");
    totals.coordinate.accumulate(&coordinate.stats);

    let expected_action = match expected {
        Some((position, _)) => Action {
            kind: ActionKind::Place,
            position: Some(position),
        },
        None => Action {
            kind: ActionKind::Pass,
            position: None,
        },
    };
    assert_eq!(choose_action(&visible, &hint), expected_action, "{name}");
}

#[test]
fn alpha_beta_matches_exhaustive_search_on_saved_boards() {
    let corpus: Vec<Value> =
        serde_json::from_str(include_str!("../tests/data/board-cases.json")).expect("board corpus");
    let mut totals = [Totals::default(), Totals::default()];
    for row in corpus {
        let case = BoardCase {
            id: serde_json::from_value(row["id"].clone()).expect("case id"),
            masks: serde_json::from_value(row["masks"].clone()).expect("case masks"),
            actor: serde_json::from_value(row["actor"].clone()).expect("case actor"),
            turn: serde_json::from_value(row["turn"].clone()).expect("case turn"),
            passes: serde_json::from_value(row["passes"].clone()).expect("case passes"),
        };
        let mut state = case.state();
        if state.completed {
            continue;
        }
        check_root(&case.id, &state, &mut totals);
        if case.id == "thirteen-empties" {
            assert!(state.legal_actions_for(PlayerColor::Black).is_empty());
            state
                .apply_valid_action(&Action {
                    kind: ActionKind::Pass,
                    position: None,
                })
                .expect("Black's forced pass at 13 empties");
            check_root("thirteen-empties after pass", &state, &mut totals);
        }
    }

    for (index, totals) in totals.iter().enumerate() {
        eprintln!(
            "depth {} ({} roots): exhaustive {:?}, coordinate {:?}, corners {:?}",
            index + 2,
            totals.roots,
            totals.oracle.stats,
            totals.coordinate,
            totals.corners
        );
        assert!(totals.corners.leaves < totals.oracle.stats.leaves);
        assert!(totals.corners.max_cutoffs + totals.corners.min_cutoffs > 0);
    }
    assert!(totals[0].corners.min_cutoffs > 0);
    assert!(totals[1].corners.max_cutoffs > 0);
    assert!(totals[0].oracle.forced_passes > 0);
    assert!(totals[1].oracle.early_leaves > 0);
}

#[test]
fn later_root_cutoff_equal_to_incumbent_does_not_replace_it() {
    let case = BoardCase {
        id: "false tie after f5 f4 g3".into(),
        masks: ["0000003820400000".into(), "0000000018000000".into()],
        actor: Some(PlayerColor::White),
        turn: 4,
        passes: 0,
    };
    let state = case.state();
    let root = PlayerColor::White;
    let visible = state.visible_state_for(root);
    let depth = search_depth(&visible);
    assert_eq!(depth, 2);
    let c6 = Position { row: 5, col: 2 };
    let d6 = Position { row: 5, col: 3 };
    let g6 = Position { row: 5, col: 6 };
    let mut oracle = Oracle::default();
    let c6_score = oracle.minimax(&simulate_action(&visible, root, c6), depth - 1, root);
    let d6_score = oracle.minimax(&simulate_action(&visible, root, d6), depth - 1, root);
    let g6_state = simulate_action(&visible, root, g6);
    let g6_score = oracle.minimax(&g6_state, depth - 1, root);
    assert_eq!((c6_score, d6_score, g6_score), (-1, -1, -29));

    let mut search = Search::new(root);
    assert_eq!(
        search.alpha_beta(&g6_state, depth - 1, c6_score, i32::MAX),
        c6_score
    );
    assert!(search.stats.min_cutoffs > 0);
    assert_eq!(
        search.best_move(&visible, visible.legal_actions.clone()),
        Some((c6, c6_score))
    );
    check_root(
        &case.id,
        &state,
        &mut [Totals::default(), Totals::default()],
    );
}
