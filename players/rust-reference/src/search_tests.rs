use super::*;
use serde_json::Value;

#[derive(Debug, Default)]
pub(super) struct SearchStats {
    pub(super) visits: usize,
    pub(super) leaves: usize,
    pub(super) keys: usize,
    pub(super) hits: usize,
    pub(super) table_cutoffs: usize,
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
        self.keys += other.keys;
        self.hits += other.hits;
        self.table_cutoffs += other.table_cutoffs;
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

    let mut search = Search::new(root, || false, None);
    assert_eq!(
        search.best_move(&visible, &actions, depth).unwrap(),
        expected,
        "{name}"
    );
    totals.corners.accumulate(&search.stats);
    let mut coordinate = Search::new(root, || false, None);
    coordinate.coordinate_only = true;
    assert_eq!(
        coordinate.best_move(&visible, &actions, depth).unwrap(),
        expected,
        "{name}"
    );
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
    assert_eq!(
        choose_at_frozen_depth(&visible, &hint),
        expected_action,
        "{name}"
    );
}

#[test]
fn alpha_beta_matches_exhaustive_search_on_saved_boards() {
    let mut totals = [Totals::default(), Totals::default()];
    for (id, mut state) in saved_states() {
        if state.completed {
            continue;
        }
        check_root(&id, &state, &mut totals);
        if id == "thirteen-empties" {
            assert!(state.legal_actions_for(PlayerColor::Black).is_empty());
            state
                .apply_valid_action(&action_for(None))
                .expect("Black forced pass");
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
fn strategic_scores_match_pinned_adventure_on_saved_and_replayed_boards() {
    let fixture: Value = serde_json::from_str(include_str!("../tests/data/strategic-scores.json"))
        .expect("Strategic score corpus");
    let cases = fixture["cases"].as_array().expect("Strategic score cases");
    let check = |id: &str, state: &MatchState| {
        let case = cases.iter().find(|case| case["id"] == id).expect(id);
        let masks: [String; 2] = serde_json::from_value(case["masks"].clone()).expect("masks");
        let [black, white] = masks.map(|mask| u64::from_str_radix(&mask, 16).expect("board mask"));
        assert_eq!(
            board::Board::from_array(&state.board),
            board::Board::from_masks(black, white).expect("disjoint masks"),
            "{id}: fixture board"
        );
        let scores: [i32; 2] = serde_json::from_value(case["scores"].clone()).expect("scores");
        for (color, score) in [PlayerColor::Black, PlayerColor::White]
            .into_iter()
            .zip(scores)
        {
            assert_eq!(evaluate_state(state, color), score, "{id}: {color:?}");
        }
    };

    let mut checked = 0;
    for (id, state) in saved_states() {
        check(&id, &state);
        checked += 1;
    }

    let mut state = MatchState::new_standard();
    let mut occupied = 4;
    let mut passes = 0;
    for step in fixture["standard_first_legal_trace"]
        .as_array()
        .expect("legal trace")
    {
        let [file, rank] = *step.as_str().expect("action").as_bytes() else {
            panic!("expected a two-character action");
        };
        let action = if [file, rank] == *b"--" {
            passes += 1;
            check(
                &format!("standard-first-legal-forced-pass-{passes}"),
                &state,
            );
            checked += 1;
            action_for(None)
        } else {
            if occupied == 4
                || (8..=59).contains(&occupied) && occupied % 5 >= 3
                || (50..=51).contains(&occupied)
            {
                check(
                    &format!("standard-first-legal-occupied-{occupied:02}"),
                    &state,
                );
                checked += 1;
            }
            occupied += 1;
            action_for(Some(Position {
                row: rank - b'1',
                col: file - b'a',
            }))
        };
        state
            .apply_valid_action(&action)
            .expect("legal trace action");
    }
    assert!(state.completed);
    check("standard-first-legal-terminal", &state);
    assert_eq!(checked + 1, cases.len());
}

fn saved_states() -> impl Iterator<Item = (String, MatchState)> {
    let corpus: Vec<Value> =
        serde_json::from_str(include_str!("../tests/data/board-cases.json")).expect("board corpus");
    corpus.into_iter().map(|row| {
        let case = BoardCase {
            id: serde_json::from_value(row["id"].clone()).expect("case id"),
            masks: serde_json::from_value(row["masks"].clone()).expect("case masks"),
            actor: serde_json::from_value(row["actor"].clone()).expect("case actor"),
            turn: serde_json::from_value(row["turn"].clone()).expect("case turn"),
            passes: serde_json::from_value(row["passes"].clone()).expect("case passes"),
        };
        let state = case.state();
        (case.id, state)
    })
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
    // Full-window scores from the pinned Adventure evaluator at both plies.
    assert_eq!((c6_score, d6_score, g6_score), (15, 15, -5));

    let mut search = Search::new(root, || false, None);
    assert_eq!(
        search
            .alpha_beta(&g6_state, depth - 1, c6_score, i32::MAX)
            .unwrap(),
        c6_score
    );
    assert!(search.stats.min_cutoffs > 0);
    assert_eq!(
        search
            .best_move(&visible, &visible.legal_actions, depth)
            .unwrap(),
        Some((c6, c6_score))
    );
    let mut scored = Search::new(root, || false, Some(Table::new()));
    assert_eq!(
        scored.alpha_beta(&g6_state, depth - 1, c6_score, i32::MAX),
        Ok(c6_score)
    );
    let result = scored.score_candidate(&visible, g6, depth).unwrap();
    assert_eq!(result.score, g6_score);
    assert!(!is_eligible(c6_score, result.score));
    check_root(
        &case.id,
        &state,
        &mut [Totals::default(), Totals::default()],
    );
}

fn reference_move(
    visible: &VisibleState,
    root: PlayerColor,
    actions: &[Position],
    depth: u8,
) -> Option<(Position, i32)> {
    let mut oracle = Oracle::default();
    let mut best = None;
    for &position in actions {
        let score = oracle.minimax(&simulate_action(visible, root, position), depth - 1, root);
        if best.is_none_or(|(_, incumbent)| score > incumbent) {
            best = Some((position, score));
        }
    }
    best
}

#[test]
fn completed_depths_match_the_oracle_with_and_without_the_table() {
    let mut single_total = SearchStats::default();
    let mut off_total = SearchStats::default();
    let mut on_total = SearchStats::default();
    for (id, state) in saved_states() {
        let Some(root) = state.current_player else {
            continue;
        };
        let visible = state.visible_state_for(root);
        let mut actions = visible.legal_actions.clone();
        sort_coordinates(&mut actions);
        let end = match id.as_str() {
            "standard-turn-1" | "midgame-asymmetric" | "placement-forces-skip" => 5,
            "last-square" => (2 * count_empty_on_state(&state) + 2) as u8,
            _ => search_depth(&visible),
        };
        let mut off = Search::new(root, || false, None);
        let mut on = Search::new(root, || false, Some(Table::new()));
        let start = std::time::Instant::now();
        for depth in 1..=end {
            let expected = reference_move(&visible, root, &actions, depth);
            assert_eq!(
                off.best_move(&visible, &actions, depth).unwrap(),
                expected,
                "{id} {depth}"
            );
            assert_eq!(
                on.best_move(&visible, &actions, depth).unwrap(),
                expected,
                "{id} {depth}"
            );
        }
        eprintln!(
            "{id} through depth {end}: off {:?}, on {:?}, comparison {:?}",
            off.stats,
            on.stats,
            start.elapsed()
        );
        let mut single = Search::new(root, || false, None);
        assert_eq!(
            single.best_move(&visible, &actions, end).unwrap(),
            reference_move(&visible, root, &actions, end)
        );
        single_total.accumulate(&single.stats);
        off_total.accumulate(&off.stats);
        on_total.accumulate(&on.stats);

        if actions.is_empty() {
            for depth in 1..=5 {
                let expected = Oracle::default().minimax(&state, depth, root);
                assert_eq!(
                    off.alpha_beta(&state, depth, i32::MIN, i32::MAX),
                    Ok(expected)
                );
                assert_eq!(
                    on.alpha_beta(&state, depth, i32::MIN, i32::MAX),
                    Ok(expected)
                );
            }
        }
    }
    eprintln!("one-shot {single_total:?}; iterative off {off_total:?}; iterative on {on_total:?}");
}

#[test]
fn deadline_keeps_only_the_latest_published_score_per_root() {
    use std::cell::Cell;

    let (_, state) = saved_states()
        .find(|(id, _)| id == "midgame-asymmetric")
        .unwrap();
    let root = state.current_player.unwrap();
    let visible = state.visible_state_for(root);
    // A conflicting hint must not introduce a placement absent from the board.
    let hint = LegalActionHint {
        legal_actions: vec![Position { row: 8, col: 8 }],
    };
    let mut actions = visible.legal_actions.clone();
    sort_coordinates(&mut actions);
    let seed = selection_seed("mixed-depth", visible.turn);

    let ticks = Cell::new(0);
    let mut search = Search::new(
        root,
        || {
            ticks.set(ticks.get() + 1);
            false
        },
        Some(Table::new()),
    );
    let first = search.score_candidate(&visible, actions[0], 1).unwrap();
    let after_first = ticks.get();
    let mut round_one = vec![first];
    for &position in &actions[1..] {
        round_one.push(search.score_candidate(&visible, position, 1).unwrap());
    }
    let deepened = search.score_candidate(&visible, actions[0], 2).unwrap();
    let after_deepened = ticks.get();
    let mut mixed = round_one.clone();
    mixed[0] = deepened;

    let run = |state: &VisibleState, stop| {
        let ticks = Cell::new(0);
        choose_turn(state, &hint, &seed, || {
            let tick = ticks.get();
            ticks.set(tick + 1);
            tick >= stop
        })
    };
    for (stop, expected) in [
        (0, &[][..]),
        (after_first - 1, &[]),
        (after_first, &round_one[..1]),
        (after_deepened - 1, &round_one),
        (after_deepened, &mixed),
    ] {
        let decision = run(&visible, stop);
        assert_eq!(decision.latest, expected, "stop {stop}");
        assert_eq!(
            decision.action,
            action_for(sample_position(expected, &seed).or(Some(actions[0])))
        );
        for candidate in &decision.latest {
            let child = simulate_action(&visible, root, candidate.position);
            assert_eq!(
                candidate.score,
                Oracle::default().minimax(&child, candidate.depth - 1, root)
            );
        }
        #[cfg(feature = "search-diagnostics")]
        {
            let full_round = if stop < after_deepened - 1 {
                &[][..]
            } else {
                &round_one
            };
            assert_eq!(decision.diagnostics.root_scores, full_round);
            assert_eq!(decision.diagnostics.depth, u8::from(!full_round.is_empty()));
            assert_eq!(decision.diagnostics.stop, "deadline");
        }
    }

    let mut reversed = visible.clone();
    reversed.legal_actions.reverse();
    let decision = run(&reversed, after_deepened);
    assert_eq!(decision.latest, mixed);
    assert_eq!(decision.action, run(&visible, after_deepened).action);
    assert!(run(&visible, 0).latest.is_empty());
}

#[test]
fn seeded_draw_includes_the_raw_score_boundary() {
    let first = Position { row: 1, col: 2 };
    let second = Position { row: 2, col: 1 };
    for (best, boundary, outside) in [(1000, 900, 899), (-3000, -3300, -3301), (0, 0, -1)] {
        assert!(is_eligible(best, best));
        assert!(is_eligible(best, boundary));
        assert!(!is_eligible(best, outside));
        let mut scores = [
            RootScore {
                position: first,
                score: best,
                depth: 1,
            },
            RootScore {
                position: second,
                score: boundary,
                depth: 3,
            },
        ];
        let seed = selection_seed("m2", 1);
        assert_eq!(sample_position(&scores, &seed), Some(second));
        assert_eq!(
            sample_position(&scores, &selection_seed("", 1)),
            Some(first)
        );
        scores[1].score = outside;
        assert_eq!(sample_position(&scores, &seed), Some(first));
    }
    assert!(is_eligible(i32::MIN, i32::MIN));
    assert!(is_eligible(i32::MAX, i32::MAX - 214_748_364));
    assert!(!is_eligible(i32::MAX, i32::MAX - 214_748_365));
    assert!(!is_eligible(i32::MAX, i32::MIN));
    assert_eq!(
        selection_seed("mé", 0x01020304),
        b"reversi-near-best-v1\x01\x02\x03\x04m\xc3\xa9"
    );
}

#[test]
fn same_seed_draws_from_equivalent_snapshots_for_both_colors() {
    use std::cell::Cell;

    let black = MatchState::new_standard();
    let mut white = black.clone();
    for disc in white.board.iter_mut().flatten() {
        *disc = match disc {
            Disc::Black => Disc::White,
            Disc::White => Disc::Black,
            Disc::Empty => Disc::Empty,
        };
    }
    white.current_player = Some(PlayerColor::White);
    let decide = |state: &MatchState, root| {
        let visible = state.visible_state_for(root);
        let ticks = Cell::new(0);
        let stop = 3 * visible.legal_actions.len();
        choose_turn(
            &visible,
            &LegalActionHint {
                legal_actions: visible.legal_actions.clone(),
            },
            &selection_seed("same-match", visible.turn),
            || {
                let tick = ticks.get();
                ticks.set(tick + 1);
                tick >= stop
            },
        )
    };
    let first = decide(&black, PlayerColor::Black);
    let second = decide(&white, PlayerColor::White);
    assert_eq!(first.latest.len(), 4);
    assert_eq!(first.latest, second.latest);
    assert_eq!(first.action, second.action);
}

#[test]
fn all_root_scores_match_the_oracle_at_each_sampled_depth() {
    let mut deeper_colors = [false; 2];
    let mut deeper_passes = 0;
    let mut deeper_terminal_leaves = 0;
    let boards = saved_states().flat_map(|(id, state)| {
        let after_pass = (id == "thirteen-empties").then(|| {
            let mut passed = state.clone();
            passed.apply_valid_action(&action_for(None)).unwrap();
            ("thirteen-empties after pass".into(), passed)
        });
        std::iter::once((id, state)).chain(after_pass)
    });
    for (id, state) in boards {
        let Some(root) = state.current_player else {
            continue;
        };
        let visible = state.visible_state_for(root);
        let mut actions = visible.legal_actions.clone();
        sort_coordinates(&mut actions);
        if actions.is_empty() {
            continue;
        }
        let scheduled = search_depth(&visible);
        let end = match id.as_str() {
            "standard-turn-1" | "midgame-asymmetric" | "placement-forces-skip" => 5,
            "last-square" => 4,
            _ => scheduled,
        };
        let never_expired = || false;
        let mut off = Search::new(root, never_expired, None);
        let mut on = Search::new(root, never_expired, Some(Table::new()));
        for depth in 1..=end {
            let mut oracle = Oracle::default();
            let expected: Vec<_> = actions
                .iter()
                .map(|&position| {
                    let child = simulate_action(&visible, root, position);
                    (position, oracle.minimax(&child, depth - 1, root))
                })
                .collect();
            for search in [&mut off, &mut on] {
                for &(position, score) in &expected {
                    let result = search.score_candidate(&visible, position, depth).unwrap();
                    assert_eq!(
                        result,
                        RootScore {
                            position,
                            score,
                            depth
                        },
                        "{id} at depth {depth}"
                    );
                }
            }
            if depth > scheduled {
                deeper_colors[usize::from(root == PlayerColor::White)] = true;
                deeper_passes += oracle.forced_passes;
                deeper_terminal_leaves += oracle.early_leaves;
            }
        }
    }
    assert_eq!(deeper_colors, [true; 2]);
    assert!(deeper_passes > 0);
    assert!(deeper_terminal_leaves > 0);
}

#[test]
fn forced_pass_does_not_search_or_publish_scores() {
    let (_, state) = saved_states()
        .find(|(id, _)| id == "thirteen-empties")
        .unwrap();
    let visible = state.visible_state_for(state.current_player.unwrap());
    let decision = choose_turn(
        &visible,
        &LegalActionHint {
            legal_actions: Vec::new(),
        },
        &[],
        || panic!("a forced pass does not search"),
    );
    assert_eq!(decision.action, action_for(None));
    assert!(decision.latest.is_empty());
    #[cfg(feature = "search-diagnostics")]
    assert_eq!(
        decision.diagnostics.line(visible.turn),
        format!(
            "reversi-search turn={} depth=0 visits=0 stop=pass root_scores=[]",
            visible.turn
        )
    );
}

#[test]
fn equal_depth_bounds_and_full_key_control_table_reuse() {
    let state = MatchState::new_standard();
    let root = state.current_player.unwrap();
    let key = Key::new(&state, root);
    let mut table = Table::new();
    let hint = state.legal_actions_for(root)[0];
    table.store(key, 2, 10, (0, 20), Some(hint));
    assert_eq!(table.get(key).unwrap().cutoff(2, 0, 20), Some(10));
    assert_eq!(table.get(key).unwrap().cutoff(1, 0, 20), None);
    assert_eq!(table.get(key).unwrap().hint, Some(hint));
    assert!(table.get(Key::new(&state, root.opponent())).is_none());
    let mut passed = state.clone();
    passed.consecutive_passes = 1;
    assert!(table.get(Key::new(&passed, root)).is_none());

    table.store(key, 2, 10, (0, 10), Some(hint));
    assert_eq!(table.get(key).unwrap().cutoff(2, 0, 10), Some(10));
    assert_eq!(table.get(key).unwrap().cutoff(2, 0, 11), None);
    table.store(key, 2, 10, (10, 20), Some(hint));
    assert_eq!(table.get(key).unwrap().cutoff(2, 10, 20), Some(10));
    assert_eq!(table.get(key).unwrap().cutoff(2, 9, 20), None);

    let mut synthetic = state.clone();
    let collision = (1..=u16::MAX)
        .find_map(|bits| {
            for col in 0..16 {
                synthetic.board[col / 8][col % 8] = if bits & (1 << col) == 0 {
                    Disc::Empty
                } else {
                    Disc::Black
                };
            }
            let candidate = Key::new(&synthetic, root);
            (candidate.slot() == key.slot()).then_some(candidate)
        })
        .unwrap();
    assert_ne!(collision, key);
    assert!(table.get(collision).is_none());
    table.store(collision, 2, 15, (0, 20), None);
    assert!(table.get(key).is_none());
    assert_eq!(table.get(collision).unwrap().score, 15);
    assert_eq!(table.capacity(), 2_048);
}

#[test]
fn an_exact_hit_avoids_revisiting_a_subtree() {
    let state = MatchState::new_standard();
    let root = state.current_player.unwrap();
    let mut search = Search::new(root, || false, Some(Table::new()));
    let first = search.alpha_beta(&state, 3, i32::MIN, i32::MAX);
    let visits = search.stats.visits;
    eprintln!("exact subtree: {visits} visits before reuse");
    assert!(visits > 1);
    assert_eq!(search.alpha_beta(&state, 3, i32::MIN, i32::MAX), first);
    assert_eq!(search.stats.visits - visits, 1);
    assert_eq!(search.stats.table_cutoffs, 1);
}

#[test]
fn opening_search_reuses_a_transposed_position() {
    let state = MatchState::new_standard();
    let root = state.current_player.unwrap();
    let visible = state.visible_state_for(root);
    let actions = &visible.legal_actions;
    let mut on = Search::new(root, || false, Some(Table::new()));
    let mut off = Search::new(root, || false, None);
    for depth in 1..=7 {
        assert_eq!(
            on.best_move(&visible, actions, depth),
            off.best_move(&visible, actions, depth)
        );
    }
    eprintln!(
        "standard through depth 7: off {:?}, on {:?}",
        off.stats, on.stats
    );
    assert!(on.stats.table_cutoffs > 0);
}

/// Replays and checks the observed per-root scores from a diagnostic WASI run.
#[test]
#[ignore = "requires NDJSON observations from a local diagnostic WASI run"]
fn diagnostic_actions_match_candidate_snapshot() {
    let path = std::env::var_os("REVERSI_DIAGNOSTIC_REPLAY").expect("diagnostic replay path");
    let observations = std::fs::read_to_string(path).expect("read diagnostic replay");
    let mut count = 0;
    for line in observations.lines() {
        let row: Value = serde_json::from_str(line).unwrap();
        let params: ReversiPlayerTurnParams =
            serde_json::from_value(row["params"].clone()).unwrap();
        let observed: Action = serde_json::from_value(row["action"].clone()).unwrap();
        let state = &params.visible_state;
        let BelievedTurn {
            current_player,
            mut legal_actions,
        } = infer_believed_turn(state, &params.legal_action_hint);
        sort_coordinates(&mut legal_actions);
        let mut scores = Vec::new();
        let mut uncached = Search::new(current_player, || false, None);
        for (entry, &position) in row["selection"]["root_scores"]
            .as_array()
            .unwrap()
            .iter()
            .zip(&legal_actions)
        {
            let depth = serde_json::from_value(entry["depth"].clone()).unwrap();
            assert_eq!(entry["row"], position.row);
            assert_eq!(entry["col"], position.col);
            let exact = uncached.score_candidate(state, position, depth).unwrap();
            assert_eq!(entry["score"], exact.score);
            scores.push(exact);
        }
        assert_eq!(
            scores.len(),
            row["selection"]["root_scores"].as_array().unwrap().len()
        );
        let seed = selection_seed(row["match_id"].as_str().unwrap_or_default(), state.turn);
        let selected = sample_position(&scores, &seed).or_else(|| legal_actions.first().copied());
        assert_eq!(observed, action_for(selected), "turn {}", state.turn);
        count += 1;
    }
    assert!(count > 0);
    eprintln!("replayed {count} WASI decisions");
}
