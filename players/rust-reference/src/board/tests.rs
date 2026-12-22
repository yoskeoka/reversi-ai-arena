use std::{collections::HashSet, fmt::Debug};

use reversi_game::{LegalActionHint, engine::MatchState, opening::initial_state};
use serde_json::Value;

use super::*;
use crate::choose_at_frozen_depth;

const COLORS: [PlayerColor; 2] = [PlayerColor::Black, PlayerColor::White];
const PASS: Action = Action {
    kind: ActionKind::Pass,
    position: None,
};

type Outcome = (Option<PlayerColor>, Option<String>);

#[derive(Default)]
struct Coverage {
    placements: usize,
    passes: usize,
    skips: usize,
    placement_skips: usize,
    double_passes: usize,
    pass_resets: usize,
    corners: usize,
    edges: usize,
    multi_ray: usize,
    full_finishes: usize,
    draws: usize,
    wipeouts: usize,
}

fn check<T: Debug + PartialEq>(actual: T, expected: T, context: &str, field: &str) {
    assert_eq!(actual, expected, "{context}: {field}");
}

fn field<'a>(value: &'a Value, key: &str) -> &'a Value {
    value
        .get(key)
        .unwrap_or_else(|| panic!("missing {key}: {value}"))
}

fn mask(value: &Value) -> u64 {
    let text = value.as_str().expect("mask string");
    assert_eq!(text.len(), 16, "mask width: {text}");
    u64::from_str_radix(text, 16).expect("hex mask")
}

fn position(text: &str) -> Position {
    let [file, rank] = *text.as_bytes() else {
        panic!("invalid coordinate: {text}");
    };
    assert!((b'a'..=b'h').contains(&file) && (b'1'..=b'8').contains(&rank));
    Position {
        row: rank - b'1',
        col: file - b'a',
    }
}

fn place(position: Position) -> Action {
    Action {
        kind: ActionKind::Place,
        position: Some(position),
    }
}

fn positions(mask: u64) -> Vec<Position> {
    (0..64)
        .filter(|index| mask & (1 << index) != 0)
        .map(|index| Position {
            row: index / 8,
            col: index % 8,
        })
        .collect()
}

fn turn_from_arena(arena: &MatchState) -> Turn {
    let rows: Vec<_> = arena.board.iter().map(|row| row.to_vec()).collect();
    Turn {
        board: Board::from_rows(&rows).expect("8 by 8 board"),
        actor: arena.current_player,
        number: arena.turn,
        passes: arena.consecutive_passes,
    }
}

fn compare_state(turn: Turn, arena: &MatchState, context: &str) {
    check(
        turn,
        turn_from_arena(arena),
        context,
        "board, actor, turn and passes",
    );
    check(turn.board.rows(), arena.board, context, "board rows");
    check(turn.actor.is_none(), arena.completed, context, "completion");
    let summary = arena.summary();
    for (color, (own, opponent)) in COLORS.into_iter().zip([
        (summary.black, summary.white),
        (summary.white, summary.black),
    ]) {
        check(
            turn.board.count(color),
            i16::from(own),
            context,
            "raw count",
        );
        check(
            turn.board.difference(color),
            i16::from(own) - i16::from(opponent),
            context,
            "signed count",
        );
    }
}

fn compare_legal(turn: Turn, arena: &MatchState, context: &str) {
    for color in COLORS {
        let expected = if arena.completed {
            vec![]
        } else {
            positions(turn.board.legal(color))
        };
        let mut actual = arena.legal_actions_for(color);
        actual.sort_by_key(|p| (p.row, p.col));
        check(
            actual,
            expected,
            context,
            &format!("{color:?} legal positions"),
        );
    }
}

fn compare_rejected(turn: Turn, arena: &MatchState, action: &Action, context: &str) {
    let mut copy = arena.clone();
    assert!(
        copy.apply_valid_action(action).is_err(),
        "{context}: Arena accepted {action:?}"
    );
    check(
        copy,
        arena.clone(),
        context,
        "Arena state after rejected action",
    );
    check(
        turn.after(action),
        None,
        context,
        &format!("adapter rejection of {action:?}"),
    );
}

fn advance(turn: Turn, arena: &mut MatchState, action: &Action, context: &str) -> Turn {
    let next = turn
        .after(action)
        .unwrap_or_else(|| panic!("{context}: adapter rejected {action:?}"));
    arena
        .apply_valid_action(action)
        .unwrap_or_else(|err| panic!("{context}: Arena rejected {action:?}: {err}"));
    compare_state(next, arena, context);
    compare_legal(next, arena, context);
    next
}

fn normalize(
    mut turn: Turn,
    mut arena: MatchState,
    expected: Outcome,
    coverage: &mut Coverage,
    context: &str,
) -> usize {
    let exhausted = COLORS.into_iter().all(|color| turn.board.legal(color) == 0);
    check(
        exhausted,
        expected.1.is_some(),
        context,
        "Adventure board exhaustion",
    );
    let (board, start_number, start_passes) = (turn.board, turn.number, turn.passes);
    let mut passes = 0;
    while turn.actor.is_some_and(|color| turn.board.legal(color) == 0) {
        assert!(
            passes < 2,
            "{context}: forced-pass trace exceeds two actions"
        );
        let actor = turn.actor.unwrap();
        turn = advance(turn, &mut arena, &PASS, context);
        passes += 1;
        check(turn.board, board, context, "forced pass preserves discs");
        check(
            turn.number,
            start_number + passes as i32,
            context,
            "pass advances turn",
        );
        check(
            turn.passes,
            start_passes + passes as u8,
            context,
            "consecutive pass count",
        );
        let next_actor = (turn.passes < 2).then_some(actor.opponent());
        check(turn.actor, next_actor, context, "explicit pass actor");
    }

    coverage.passes += passes;
    coverage.skips += usize::from(passes == 1 && turn.actor.is_some());
    coverage.double_passes += usize::from(passes == 2);
    check(
        turn.actor,
        expected.0,
        context,
        "Adventure next playable side after Arena passes",
    );
    if let Some(winner) = expected.1 {
        assert!(arena.completed, "{context}: Arena remains active");
        let (winners, label) = match board.difference(PlayerColor::Black).cmp(&0) {
            std::cmp::Ordering::Greater => (vec![PlayerColor::Black], "black"),
            std::cmp::Ordering::Less => (vec![PlayerColor::White], "white"),
            std::cmp::Ordering::Equal => (COLORS.to_vec(), "draw"),
        };
        check(
            arena.summary().winners,
            winners,
            context,
            "Arena normal winners",
        );
        check(label, winner.as_str(), context, "Adventure normal winner");
        compare_rejected(turn, &arena, &PASS, context);
        compare_rejected(turn, &arena, &place(Position { row: 0, col: 0 }), context);
        coverage.draws += usize::from(label == "draw");
        coverage.wipeouts += usize::from(COLORS.into_iter().any(|color| board.count(color) == 0));
    }
    passes
}

fn compare_source(case: &Value, arena: &MatchState, context: &str) {
    let source = field(case, "source");
    if source.as_str() == Some("synthetic") {
        return;
    }
    let mut replay = MatchState::new_standard();
    if let Some(prefix) = source.get("prefix") {
        for step in prefix.as_array().expect("prefix array") {
            let step = step.as_str().expect("prefix step");
            let action = if step == "--" {
                PASS
            } else {
                place(position(step))
            };
            replay
                .apply_valid_action(&action)
                .unwrap_or_else(|err| panic!("{context}: prefix {step}: {err}"));
        }
    } else {
        let corpus = match field(case, "id").as_str().unwrap() {
            "xot-large-turn-9" => {
                include_str!("../../../../games/reversi/data/xot/openingslarge.txt")
            }
            "xot-small-turn-9" => {
                include_str!("../../../../games/reversi/data/xot/openingssmall.txt")
            }
            id => panic!("unexpected XOT case: {id}"),
        };
        let row = field(source, "xot_row")
            .as_u64()
            .expect("one-based XOT row") as usize;
        let coordinates = field(source, "coordinates")
            .as_str()
            .expect("XOT coordinates");
        assert!(row > 0, "{context}: XOT row is one-based");
        check(
            corpus.lines().nth(row - 1),
            Some(coordinates),
            context,
            "official XOT row",
        );
        assert_eq!(coordinates.len(), 16, "{context}: eight XOT placements");
        let moves = std::array::from_fn(|index| position(&coordinates[index * 2..index * 2 + 2]));
        replay = initial_state(Some(&moves)).expect("official opening");
        check(replay.turn, 9, context, "first XOT decision");
    }
    check(&replay, arena, context, "replayed root");
}

fn compare_placement(
    root: Turn,
    arena: &MatchState,
    position: Position,
    frozen_flips: u64,
    outcome: Outcome,
    coverage: &mut Coverage,
    context: &str,
) {
    let color = root.actor.expect("active placement");
    let placed = square(position).unwrap();
    let flips = root.board.flips(color, position).expect("adapter flips");
    check(flips, frozen_flips, context, "Adventure flip mask");
    let mut arena = arena.clone();
    let next = advance(root, &mut arena, &place(position), context);
    // Recover Arena's flips from its changed cells, excluding the placed disc.
    let changed = root
        .board
        .rows()
        .iter()
        .flatten()
        .zip(arena.board.iter().flatten())
        .enumerate()
        .fold(0, |mask, (index, (before, after))| {
            if before == after {
                mask
            } else {
                mask | (1 << index)
            }
        });
    check(changed & !placed, frozen_flips, context, "Arena flip mask");
    let expected_own = root.board.pieces(color) | placed | frozen_flips;
    let expected_opponent = root.board.pieces(color.opponent()) & !frozen_flips;
    check(
        next.board.pieces(color),
        expected_own,
        context,
        "Adventure successor own mask",
    );
    check(
        next.board.pieces(color.opponent()),
        expected_opponent,
        context,
        "Adventure successor opponent mask",
    );
    check(next.passes, 0, context, "placement resets passes");
    check(
        next.number,
        root.number + 1,
        context,
        "placement advances turn",
    );
    check(
        next.actor,
        (next.board.empty() != 0).then_some(color.opponent()),
        context,
        "Arena placement actor",
    );
    coverage.placements += 1;
    coverage.pass_resets += usize::from(root.passes != 0);
    coverage.full_finishes += usize::from(next.board.empty() == 0);
    let outer_row = [0, 7].contains(&position.row);
    let outer_col = [0, 7].contains(&position.col);
    coverage.corners += usize::from(outer_row && outer_col);
    coverage.edges += usize::from(outer_row ^ outer_col);
    let rays: HashSet<_> = positions(flips)
        .into_iter()
        .map(|flip| {
            (
                (i16::from(flip.row) - i16::from(position.row)).signum(),
                (i16::from(flip.col) - i16::from(position.col)).signum(),
            )
        })
        .collect();
    coverage.multi_ray += usize::from(rays.len() > 1);
    let resumes_mover = outcome.0 == Some(color);
    let passes = normalize(next, arena, outcome, coverage, context);
    if resumes_mover {
        check(
            passes,
            1,
            context,
            "Adventure implicit skip uses one Arena pass",
        );
        coverage.placement_skips += 1;
    }
}

#[test]
fn frozen_board_differential() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("../../tests/data/board-cases.json"))
        .expect("frozen board cases");
    assert!((16..=32).contains(&cases.len()));
    let mut ids = HashSet::new();
    let mut roots = HashSet::new();
    let mut empties = HashSet::new();
    let mut seats = [0; 2];
    let mut categories = [0; 3];
    let mut coverage = Coverage::default();
    for case in &cases {
        let id = field(case, "id").as_str().expect("case ID");
        assert!(ids.insert(id), "duplicate case ID {id}");
        let masks = field(case, "masks").as_array().expect("masks");
        assert_eq!(masks.len(), 2, "{id}: two masks");
        let board = Board::from_masks(mask(&masks[0]), mask(&masks[1])).expect("disjoint masks");
        let actor: Option<PlayerColor> =
            serde_json::from_value(field(case, "actor").clone()).expect("actor");
        let number = serde_json::from_value(field(case, "turn").clone()).expect("turn");
        let passes = serde_json::from_value(field(case, "passes").clone()).expect("pass count");
        let context = format!("{id} actor={actor:?} passes={passes} board={board:?}");
        assert!(
            roots.insert((
                board.black,
                board.white,
                actor.map(|a| a == PlayerColor::Black),
                passes
            )),
            "{context}: duplicate state"
        );
        assert!(
            passes <= 1 && (actor.is_none() == (board.empty() == 0)),
            "{context}: invalid root turn"
        );
        let root = Turn {
            board,
            actor,
            number,
            passes,
        };
        let arena = MatchState {
            board: board.rows(),
            current_player: actor,
            turn: number,
            consecutive_passes: passes,
            completed: actor.is_none(),
            winner_by_forfeit: None,
        };
        let source = field(case, "source");
        categories[if source.as_str() == Some("synthetic") {
            2
        } else if source.get("prefix").is_some() {
            0
        } else {
            1
        }] += 1;
        compare_source(case, &arena, &context);
        compare_state(root, &arena, &context);
        compare_legal(root, &arena, &context);
        empties.insert(board.empty().count_ones());

        let counts: [i16; 2] =
            serde_json::from_value(field(case, "counts").clone()).expect("counts");
        check(
            COLORS.map(|color| board.count(color)),
            counts,
            &context,
            "Adventure counts",
        );
        let legal = field(case, "legal").as_array().expect("legal masks");
        assert_eq!(legal.len(), 2, "{context}: two legal masks");
        for (color, expected) in COLORS.into_iter().zip(legal) {
            check(
                board.legal(color),
                mask(expected),
                &context,
                &format!("Adventure {color:?} legal mask"),
            );
        }
        let outcome = serde_json::from_value(field(case, "outcome").clone()).expect("root outcome");
        normalize(root, arena.clone(), outcome, &mut coverage, &context);

        let frozen_action: Option<Action> =
            serde_json::from_value(field(case, "action").clone()).expect("player action");
        if let Some(color) = actor {
            seats[usize::from(color == PlayerColor::White)] += 1;
            let visible = arena.visible_state_for(color);
            let hint = LegalActionHint {
                legal_actions: visible.legal_actions.clone(),
            };
            let expected = frozen_action.expect("active root has a player action");
            for _ in 0..2 {
                check(
                    choose_at_frozen_depth(&visible, &hint),
                    expected.clone(),
                    &context,
                    "Arena base player action",
                );
            }
            assert!(
                root.after(&expected).is_some(),
                "{context}: frozen action is illegal"
            );
            for invalid in positions(!board.legal(color)) {
                compare_rejected(root, &arena, &place(invalid), &context);
            }
            if board.legal(color) != 0 {
                compare_rejected(root, &arena, &PASS, &context);
            }
            compare_rejected(
                root,
                &arena,
                &place(Position { row: 255, col: 0 }),
                &context,
            );
        } else {
            check(
                frozen_action,
                None,
                &context,
                "no player call on completed case",
            );
        }

        let entries = field(case, "placements")
            .as_array()
            .expect("placement entries");
        let expected_positions = actor.map_or_else(Vec::new, |color| positions(board.legal(color)));
        assert_eq!(
            entries.len(),
            expected_positions.len(),
            "{context}: complete active placement coverage"
        );
        assert!(entries.len() <= 64, "{context}: bounded successors");
        for (entry, expected) in entries.iter().zip(expected_positions) {
            let [coordinate, flips, outcome] =
                entry.as_array().expect("placement tuple").as_slice()
            else {
                panic!("{context}: invalid placement tuple");
            };
            let position = position(coordinate.as_str().expect("coordinate"));
            let context = format!("{context} action={coordinate}");
            check(position, expected, &context, "sorted unique placement");
            let outcome = serde_json::from_value(outcome.clone()).expect("successor outcome");
            compare_placement(
                root,
                &arena,
                position,
                mask(flips),
                outcome,
                &mut coverage,
                &context,
            );
        }
    }
    for id in ["standard-turn-1", "xot-large-turn-9", "xot-small-turn-9"] {
        assert!(ids.contains(id), "missing opening {id}");
    }
    assert!(categories[0] >= 5 && categories[1] == 2 && categories[2] >= 9);
    assert!(empties.contains(&12) && empties.contains(&13) && seats.iter().all(|&count| count > 0));
    assert!(coverage.corners > 0 && coverage.edges > 0 && coverage.multi_ray > 0);
    assert!(coverage.skips > 0 && coverage.placement_skips > 0);
    assert!(coverage.double_passes > 0 && coverage.pass_resets > 0);
    assert!(coverage.full_finishes > 0 && coverage.draws > 0 && coverage.wipeouts > 0);
    println!(
        "{} roots ({} standard/prefix, {} XOT, {} synthetic; {} Black, {} White, {} completed), {} placements, {} passes, {} discrepancies",
        cases.len(),
        categories[0],
        categories[1],
        categories[2],
        seats[0],
        seats[1],
        cases.len() - seats[0] - seats[1],
        coverage.placements,
        coverage.passes,
        0,
    );
    println!(
        "{} corner, {} edge, {} multi-ray, {} skip ({} after placement), {} double-pass, {} pass-reset, {} full finish, {} draw, {} wipeout",
        coverage.corners,
        coverage.edges,
        coverage.multi_ray,
        coverage.skips,
        coverage.placement_skips,
        coverage.double_passes,
        coverage.pass_resets,
        coverage.full_finishes,
        coverage.draws,
        coverage.wipeouts,
    );
}

#[test]
fn board_encoding_checks_all_squares_and_dimensions() {
    for (color, disc) in [
        (PlayerColor::Black, Disc::Black),
        (PlayerColor::White, Disc::White),
    ] {
        for index in 0..64 {
            let row = index / 8;
            let col = index % 8;
            let mut cells = vec![vec![Disc::Empty; 8]; 8];
            cells[row][col] = disc;
            let board = Board::from_rows(&cells).unwrap();
            assert_eq!(board.pieces(color), 1 << index);
            assert_eq!(board.pieces(color.opponent()), 0);
            assert_eq!(board.rows().map(Vec::from).to_vec(), cells);
            assert_eq!(
                square(Position {
                    row: row as u8,
                    col: col as u8
                }),
                Some(1 << index)
            );
        }
    }
    for invalid in [
        vec![],
        vec![vec![Disc::Empty; 8]; 9],
        vec![vec![Disc::Empty; 7]; 8],
        vec![vec![Disc::Empty; 9]; 8],
    ] {
        assert_eq!(Board::from_rows(&invalid), None);
    }
    assert_eq!(Board::from_masks(1, 1), None);
    for invalid in [
        Position { row: 8, col: 0 },
        Position { row: 0, col: 8 },
        Position { row: 255, col: 255 },
    ] {
        assert_eq!(square(invalid), None);
    }
    let white = Board::from_masks(0, u64::MAX).unwrap();
    assert_eq!(white.difference(PlayerColor::Black), -64);
    assert_eq!(white.difference(PlayerColor::White), 64);
}

#[test]
fn captures_cannot_wrap_horizontally_or_diagonally() {
    let h1 = position("h1");
    for (opponent, own) in [("a2", "b2"), ("a3", "b4")] {
        let board = Board::from_masks(
            square(position(own)).unwrap(),
            square(position(opponent)).unwrap(),
        )
        .unwrap();
        assert_eq!(board.flips(PlayerColor::Black, h1), None);
        assert_eq!(board.legal(PlayerColor::Black), 0);
    }
}
