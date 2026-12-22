//! Rust reference-player protocol helpers and heuristic move selection.

use std::time::{Duration, Instant};

use aiarena_protocol::{
    Request, Response, Transport,
    player::{GameOverResult, InitResult, Runtime, SidecarManifest, SidecarProtocol},
};
use reversi_game::{
    Action, ActionKind, Disc, GAME_ID, GAME_VERSION, LegalActionHint, PlayerColor, Position,
    RULESET_VERSION, ReversiPlayerGameOverParams, ReversiPlayerInitParams, ReversiPlayerTurnParams,
    ReversiPlayerTurnResult, VisibleState, engine::BOARD_SIZE, engine::MatchState,
};

mod transposition;
use transposition::{Key, Table};

type BoardCoordinate = (usize, usize);
type CornerAdjacency = (BoardCoordinate, &'static [BoardCoordinate]);

const CORNERS: &[(usize, usize)] = &[(0, 0), (0, 7), (7, 0), (7, 7)];
const CORNER_ADJACENT: &[CornerAdjacency] = &[
    ((0, 0), &[(0, 1), (1, 0), (1, 1)]),
    ((0, 7), &[(0, 6), (1, 7), (1, 6)]),
    ((7, 0), &[(6, 0), (7, 1), (6, 1)]),
    ((7, 7), &[(6, 7), (7, 6), (6, 6)]),
];
const EDGE_START: usize = 1;
const EDGE_END: usize = BOARD_SIZE - 1;

#[derive(Debug, Clone)]
struct BelievedTurn {
    current_player: PlayerColor,
    legal_actions: Vec<Position>,
}

/// Returns a stable placeholder name for the mainline Rust player surface.
pub fn player_name() -> &'static str {
    "rust-reference"
}

/// Builds the current sidecar manifest DTO for the Rust reference player.
pub fn sidecar_manifest() -> SidecarManifest {
    SidecarManifest {
        ai_id: Some(player_name().to_string()),
        protocol: SidecarProtocol {
            transport: Transport::StdioJsonrpcNdjson,
            game_id: GAME_ID.to_string(),
            game_version: GAME_VERSION.to_string(),
            ruleset_version: RULESET_VERSION.to_string(),
        },
        runtime: Runtime::WasmWasi {
            module: "./reversi-rust-reference-player.wasm".to_string(),
            args: vec!["./reversi-rust-reference-player.wasm".to_string()],
            memory_limit_pages: Some(64),
        },
    }
}

/// Decodes one typed `init` request from the JSON-RPC transport layer.
pub fn decode_init_request(
    request: &Request,
) -> Result<ReversiPlayerInitParams, aiarena_protocol::DecodeError> {
    request.parse_params()
}

/// Decodes one typed `turn` request from the JSON-RPC transport layer.
pub fn decode_turn_request(
    request: &Request,
) -> Result<ReversiPlayerTurnParams, aiarena_protocol::DecodeError> {
    request.parse_params()
}

/// Decodes one typed `game_over` request from the JSON-RPC transport layer.
pub fn decode_game_over_request(
    request: &Request,
) -> Result<ReversiPlayerGameOverParams, aiarena_protocol::DecodeError> {
    request.parse_params()
}

/// Encodes a successful `init` response.
pub fn init_ready_response(id: &str) -> Result<Response, serde_json::Error> {
    Response::success(id, &InitResult::ready())
}

/// Encodes a successful `turn` response with a typed Reversi action payload.
pub fn turn_action_response(id: &str, action: Action) -> Result<Response, serde_json::Error> {
    Response::success(id, &ReversiPlayerTurnResult { action })
}

/// Encodes a successful `game_over` acknowledgement.
pub fn game_over_ack_response(id: &str) -> Result<Response, serde_json::Error> {
    Response::success(id, &GameOverResult::ack())
}

const SOFT_TURN_LIMIT: Duration = Duration::from_millis(700);

/// Chooses a legal action using the reference player's soft turn budget.
pub fn choose_action(state: &VisibleState, hint: &LegalActionHint) -> Action {
    choose_action_since(state, hint, Instant::now())
}

/// Includes time already spent dispatching and decoding the typed turn.
pub fn choose_action_since(
    state: &VisibleState,
    hint: &LegalActionHint,
    started: Instant,
) -> Action {
    choose_action_with_clock(state, hint, || started.elapsed() >= SOFT_TURN_LIMIT)
}

fn choose_action_with_clock(
    state: &VisibleState,
    hint: &LegalActionHint,
    expired: impl Fn() -> bool,
) -> Action {
    let decision = choose_turn(state, hint, expired);
    #[cfg(feature = "search-diagnostics")]
    eprintln!("{}", decision.diagnostics.line(state.turn));
    decision.action
}

struct TurnDecision {
    action: Action,
    #[cfg(feature = "search-diagnostics")]
    diagnostics: TurnDiagnostics,
}

#[cfg(feature = "search-diagnostics")]
struct TurnDiagnostics {
    depth: u8,
    visits: usize,
    stop: &'static str,
    root_scores: Vec<(Position, i32)>,
}

#[cfg(feature = "search-diagnostics")]
impl TurnDiagnostics {
    fn line(&self, turn: u32) -> String {
        let scores: Vec<_> = self
            .root_scores
            .iter()
            .map(|(position, score)| {
                serde_json::json!({"row": position.row, "col": position.col, "score": score})
            })
            .collect();
        let table = if self.stop == "pass" {
            String::new()
        } else {
            format!(" table_bytes={}", transposition::STORAGE_BYTES)
        };
        format!(
            "reversi-search turn={turn} depth={} visits={} stop={}{table} root_scores={}",
            self.depth,
            self.visits,
            self.stop,
            serde_json::Value::Array(scores),
        )
    }
}

fn choose_turn(
    state: &VisibleState,
    hint: &LegalActionHint,
    expired: impl Fn() -> bool,
) -> TurnDecision {
    let BelievedTurn {
        current_player,
        mut legal_actions,
    } = infer_believed_turn(state, hint);
    sort_coordinates(&mut legal_actions);
    let Some(&fallback) = legal_actions.first() else {
        return TurnDecision {
            action: action_for(None),
            #[cfg(feature = "search-diagnostics")]
            diagnostics: TurnDiagnostics {
                depth: 0,
                visits: 0,
                stop: "pass",
                root_scores: Vec::new(),
            },
        };
    };
    let horizon = (2 * count_empty_on_state(&match_state_from_visible_state(state)) + 2) as u8;
    let mut search = Search::new(current_player, expired, Some(Table::new()));

    #[cfg(not(feature = "search-diagnostics"))]
    {
        let (position, _) = search.deepen(state, &legal_actions, fallback, horizon);
        TurnDecision {
            action: action_for(Some(position)),
        }
    }
    #[cfg(feature = "search-diagnostics")]
    {
        let completed = search.deepen_scored(state, &legal_actions, fallback, horizon);
        TurnDecision {
            action: action_for(Some(completed.position)),
            diagnostics: TurnDiagnostics {
                depth: completed.depth,
                visits: search.visits,
                stop: if completed.depth == horizon {
                    "horizon"
                } else {
                    "deadline"
                },
                root_scores: completed.root_scores,
            },
        }
    }
}

fn action_for(position: Option<Position>) -> Action {
    Action {
        kind: if position.is_some() {
            ActionKind::Place
        } else {
            ActionKind::Pass
        },
        position,
    }
}

fn sort_coordinates(actions: &mut [Position]) {
    actions.sort_unstable_by_key(|position| (position.row, position.col));
}

#[cfg(test)]
fn search_depth(state: &VisibleState) -> u8 {
    if count_empty_cells(&state.board) <= 12 {
        3
    } else {
        2
    }
}

#[cfg(test)]
fn choose_at_frozen_depth(state: &VisibleState, hint: &LegalActionHint) -> Action {
    let BelievedTurn {
        current_player,
        mut legal_actions,
    } = infer_believed_turn(state, hint);
    sort_coordinates(&mut legal_actions);
    let result = Search::new(current_player, || false, Some(Table::new()))
        .best_move(state, &legal_actions, search_depth(state))
        .expect("unlimited search");
    action_for(result.map(|(position, _)| position))
}

fn infer_believed_turn(state: &VisibleState, hint: &LegalActionHint) -> BelievedTurn {
    let candidates = [
        build_turn_candidate(state, hint, PlayerColor::Black),
        build_turn_candidate(state, hint, PlayerColor::White),
    ];
    let mut preferred_index = 0usize;
    if candidates[1].score > candidates[0].score
        || (candidates[1].score == candidates[0].score
            && state.current_player == Some(PlayerColor::White))
    {
        preferred_index = 1;
    }

    BelievedTurn {
        current_player: candidates[preferred_index].current_player,
        legal_actions: candidates[preferred_index].legal_actions.clone(),
    }
}

#[derive(Debug, Clone)]
struct TurnCandidate {
    current_player: PlayerColor,
    legal_actions: Vec<Position>,
    score: i32,
}

fn build_turn_candidate(
    state: &VisibleState,
    hint: &LegalActionHint,
    current_player: PlayerColor,
) -> TurnCandidate {
    let legal_actions = legal_actions_for_color(state, current_player);
    let mut score = 0i32;
    if state.current_player == Some(current_player) {
        score += 40;
    }
    score += overlap_score(&legal_actions, &state.legal_actions) * 20;
    score += overlap_score(&legal_actions, &hint.legal_actions) * 20;
    score -= mismatch_score(&legal_actions, &state.legal_actions) * 5;
    score -= mismatch_score(&legal_actions, &hint.legal_actions) * 5;
    if !legal_actions.is_empty() {
        score += 3;
    }

    TurnCandidate {
        current_player,
        legal_actions,
        score,
    }
}

fn simulate_action(
    state: &VisibleState,
    current_player: PlayerColor,
    position: Position,
) -> MatchState {
    let mut match_state = match_state_from_visible_state(state);
    match_state.current_player = Some(current_player);
    match_state.completed = false;
    let _ = match_state.apply_valid_action(&Action {
        kind: ActionKind::Place,
        position: Some(position),
    });
    match_state
}

#[derive(Debug, PartialEq, Eq)]
struct Deadline;

#[cfg(feature = "search-diagnostics")]
struct ScoredIteration {
    position: Position,
    depth: u8,
    root_scores: Vec<(Position, i32)>,
}

struct Search<F> {
    root_player: PlayerColor,
    expired: F,
    table: Option<Table>,
    #[cfg(feature = "search-diagnostics")]
    visits: usize,
    #[cfg(test)]
    stats: search_tests::SearchStats,
    #[cfg(test)]
    coordinate_only: bool,
}

impl<F: Fn() -> bool> Search<F> {
    fn new(root_player: PlayerColor, expired: F, table: Option<Table>) -> Self {
        Self {
            root_player,
            expired,
            table,
            #[cfg(feature = "search-diagnostics")]
            visits: 0,
            #[cfg(test)]
            stats: search_tests::SearchStats::default(),
            #[cfg(test)]
            coordinate_only: false,
        }
    }

    fn check_deadline(&self) -> Result<(), Deadline> {
        if (self.expired)() {
            Err(Deadline)
        } else {
            Ok(())
        }
    }

    #[cfg(any(not(feature = "search-diagnostics"), test))]
    fn deepen(
        &mut self,
        state: &VisibleState,
        actions: &[Position],
        fallback: Position,
        horizon: u8,
    ) -> (Position, u8) {
        let mut completed = (fallback, 0);
        for depth in 1..=horizon {
            let Ok(Some((position, _))) = self.best_move(state, actions, depth) else {
                break;
            };
            completed = (position, depth);
        }
        completed
    }

    #[cfg(any(not(feature = "search-diagnostics"), test))]
    fn best_move(
        &mut self,
        state: &VisibleState,
        actions: &[Position],
        depth: u8,
    ) -> Result<Option<(Position, i32)>, Deadline> {
        self.check_deadline()?;
        let mut best = None;
        let mut best_score = i32::MIN;
        for &position in actions {
            self.check_deadline()?;
            let next = simulate_action(state, self.root_player, position);
            let score = self.alpha_beta(&next, depth - 1, best_score, i32::MAX)?;
            // A cutoff can return the incumbent as an upper bound. In
            // coordinate order, only a strict improvement can replace it.
            if score > best_score {
                best_score = score;
                best = Some((position, score));
            }
        }
        self.check_deadline()?;
        Ok(best)
    }

    #[cfg(feature = "search-diagnostics")]
    fn deepen_scored(
        &mut self,
        state: &VisibleState,
        actions: &[Position],
        fallback: Position,
        horizon: u8,
    ) -> ScoredIteration {
        let mut completed = ScoredIteration {
            position: fallback,
            depth: 0,
            root_scores: Vec::new(),
        };
        for depth in 1..=horizon {
            let Ok(iteration) = self.score_root(state, actions, fallback, depth) else {
                break;
            };
            completed = iteration;
        }
        completed
    }

    #[cfg(feature = "search-diagnostics")]
    fn score_root(
        &mut self,
        state: &VisibleState,
        actions: &[Position],
        fallback: Position,
        depth: u8,
    ) -> Result<ScoredIteration, Deadline> {
        self.check_deadline()?;
        let mut root_scores = Vec::with_capacity(actions.len());
        let mut best = (fallback, i32::MIN);
        for &position in actions {
            self.check_deadline()?;
            let next = simulate_action(state, self.root_player, position);
            let score = self.alpha_beta(&next, depth - 1, i32::MIN, i32::MAX)?;
            root_scores.push((position, score));
            if score > best.1 {
                best = (position, score);
            }
        }
        self.check_deadline()?;
        Ok(ScoredIteration {
            position: best.0,
            depth,
            root_scores,
        })
    }

    fn alpha_beta(
        &mut self,
        state: &MatchState,
        depth: u8,
        alpha: i32,
        beta: i32,
    ) -> Result<i32, Deadline> {
        self.check_deadline()?;
        #[cfg(feature = "search-diagnostics")]
        {
            self.visits += 1;
        }
        #[cfg(test)]
        {
            self.stats.visits += 1;
        }
        if depth == 0 || state.completed || state.current_player.is_none() {
            #[cfg(test)]
            {
                self.stats.leaves += 1;
            }
            return Ok(evaluate_state(state, self.root_player));
        }

        let current_player = state.current_player.expect("current player");
        let key = self.table.as_ref().map(|_| {
            #[cfg(test)]
            {
                self.stats.keys += 1;
            }
            Key::new(state, current_player)
        });
        let entry = key.and_then(|key| self.table.as_ref()?.get(key));
        if let Some(entry) = entry {
            #[cfg(test)]
            {
                self.stats.hits += 1;
            }
            if let Some(score) = entry.cutoff(depth, alpha, beta) {
                #[cfg(test)]
                {
                    self.stats.table_cutoffs += 1;
                }
                return Ok(score);
            }
        }
        let hint = entry.and_then(|entry| entry.hint);
        let (score, best_move) =
            self.search_children(state, current_player, depth, (alpha, beta), hint)?;
        if let (Some(table), Some(key)) = (&mut self.table, key) {
            table.store(key, depth, score, (alpha, beta), best_move);
        }
        Ok(score)
    }

    fn search_children(
        &mut self,
        state: &MatchState,
        current_player: PlayerColor,
        depth: u8,
        (mut alpha, mut beta): (i32, i32),
        hint: Option<Position>,
    ) -> Result<(i32, Option<Position>), Deadline> {
        let mut actions = state.legal_actions_for(current_player);
        if actions.is_empty() {
            let mut passed = state.clone();
            passed
                .apply_valid_action(&action_for(None))
                .expect("forced pass");
            return Ok((self.alpha_beta(&passed, depth - 1, alpha, beta)?, None));
        }

        actions.sort_unstable_by_key(|position| {
            let corner = CORNERS.contains(&(position.row.into(), position.col.into()));
            #[cfg(test)]
            let corner = corner && !self.coordinate_only;
            (Some(*position) != hint, !corner, position.row, position.col)
        });

        let maximizing = current_player == self.root_player;
        let mut best = if maximizing { i32::MIN } else { i32::MAX };
        let mut best_move = None;
        for position in actions {
            if alpha >= beta {
                #[cfg(test)]
                self.stats.record_cutoff(maximizing);
                break;
            }
            let mut next = state.clone();
            next.apply_valid_action(&action_for(Some(position)))
                .expect("legal action");
            let score = self.alpha_beta(&next, depth - 1, alpha, beta)?;
            if (maximizing && score > best) || (!maximizing && score < best) {
                best = score;
                best_move = Some(position);
            }
            if maximizing {
                alpha = alpha.max(best);
            } else {
                beta = beta.min(best);
            }
        }
        Ok((best, best_move))
    }
}

fn evaluate_state(state: &MatchState, root_player: PlayerColor) -> i32 {
    let opponent = root_player.opponent();
    let own_disc = root_player.disc();
    let opponent_disc = opponent.disc();

    let corner_diff = count_corners(state, own_disc) - count_corners(state, opponent_disc);
    let mobility_diff = state.legal_actions_for(root_player).len() as i32
        - state.legal_actions_for(opponent).len() as i32;
    let edge_diff = count_edges(state, own_disc) - count_edges(state, opponent_disc);
    let disc_diff = count_discs(state, own_disc) - count_discs(state, opponent_disc);
    let corner_risk =
        corner_adjacent_penalty(state, own_disc) - corner_adjacent_penalty(state, opponent_disc);
    let parity = if count_empty_on_state(state).is_multiple_of(2) {
        -1
    } else {
        1
    };
    let endgame_weight = if count_empty_on_state(state) <= 10 {
        3
    } else {
        1
    };

    corner_diff * 100 + mobility_diff * 15 + edge_diff * 8 + disc_diff * endgame_weight
        - corner_risk * 12
        + parity * 4
}

fn count_corners(state: &MatchState, disc: Disc) -> i32 {
    CORNERS
        .iter()
        .filter(|&&(row, col)| state.board[row][col] == disc)
        .count() as i32
}

fn count_edges(state: &MatchState, disc: Disc) -> i32 {
    let mut count = 0i32;
    for index in EDGE_START..EDGE_END {
        if state.board[0][index] == disc {
            count += 1;
        }
        if state.board[BOARD_SIZE - 1][index] == disc {
            count += 1;
        }
        if state.board[index][0] == disc {
            count += 1;
        }
        if state.board[index][BOARD_SIZE - 1] == disc {
            count += 1;
        }
    }
    count
}

fn count_discs(state: &MatchState, disc: Disc) -> i32 {
    state
        .board
        .iter()
        .flatten()
        .filter(|candidate| **candidate == disc)
        .count() as i32
}

fn corner_adjacent_penalty(state: &MatchState, disc: Disc) -> i32 {
    let mut penalty = 0i32;
    for &((corner_row, corner_col), adjacent) in CORNER_ADJACENT {
        if state.board[corner_row][corner_col] != Disc::Empty {
            continue;
        }
        penalty += adjacent
            .iter()
            .filter(|&&(row, col)| state.board[row][col] == disc)
            .count() as i32;
    }
    penalty
}

#[cfg(test)]
fn count_empty_cells(board: &[Vec<Disc>]) -> usize {
    board
        .iter()
        .flatten()
        .filter(|disc| **disc == Disc::Empty)
        .count()
}

fn count_empty_on_state(state: &MatchState) -> usize {
    state
        .board
        .iter()
        .flatten()
        .filter(|disc| **disc == Disc::Empty)
        .count()
}

fn legal_actions_for_color(state: &VisibleState, current_player: PlayerColor) -> Vec<Position> {
    let mut match_state = match_state_from_visible_state(state);
    match_state.current_player = Some(current_player);
    match_state.completed = false;
    match_state.legal_actions_for(current_player)
}

fn overlap_score(left: &[Position], right: &[Position]) -> i32 {
    left.iter()
        .filter(|position| right.contains(position))
        .count() as i32
}

fn mismatch_score(left: &[Position], right: &[Position]) -> i32 {
    right
        .iter()
        .filter(|position| !left.contains(position))
        .count() as i32
}

fn match_state_from_visible_state(state: &VisibleState) -> MatchState {
    let mut board = [[Disc::Empty; BOARD_SIZE]; BOARD_SIZE];
    for (row_index, row) in state.board.iter().enumerate().take(BOARD_SIZE) {
        for (col_index, disc) in row.iter().enumerate().take(BOARD_SIZE) {
            board[row_index][col_index] = *disc;
        }
    }

    MatchState {
        board,
        current_player: state.current_player,
        turn: state.turn as i32,
        consecutive_passes: 0,
        completed: state.current_player.is_none(),
        winner_by_forfeit: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aiarena_protocol::{
        match_response_id,
        player::{METHOD_GAME_OVER, METHOD_INIT, METHOD_TURN},
    };
    use reversi_game::{InitState, ScoreSummary};

    #[test]
    fn manifest_uses_expected_transport_contract() {
        let manifest = sidecar_manifest();
        assert_eq!(manifest.protocol.transport.as_str(), "stdio-jsonrpc-ndjson");
        assert_eq!(manifest.protocol.game_id, "reversi");
    }

    #[test]
    fn typed_turn_request_decodes_from_transport_request() {
        let params = ReversiPlayerTurnParams {
            turn: 7,
            visible_state: VisibleState {
                turn: 7,
                board: vec![vec![reversi_game::Disc::Empty; 8]; 8],
                current_player: Some(PlayerColor::Black),
                legal_actions: vec![Position { row: 0, col: 0 }],
                scores: ScoreSummary { black: 2, white: 2 },
            },
            legal_action_hint: LegalActionHint {
                legal_actions: vec![Position { row: 0, col: 0 }],
            },
            deadline_ms: 500,
        };
        let request = Request::new("turn-7", METHOD_TURN, &params).expect("request");
        let decoded = decode_turn_request(&request).expect("decode");
        assert_eq!(decoded.turn, 7);
        assert_eq!(decoded.legal_action_hint.legal_actions[0].row, 0);
    }

    #[test]
    fn choose_action_prefers_corner_over_interior_move() {
        let state = strategic_corner_test_state();
        let hint = LegalActionHint {
            legal_actions: match_state_from_visible_state(&state)
                .legal_actions_for(PlayerColor::Black),
        };
        let action = choose_at_frozen_depth(&state, &hint);
        assert_eq!(action.kind, ActionKind::Place);
        assert_eq!(action.position, Some(Position { row: 0, col: 0 }));
    }

    #[test]
    fn choose_action_passes_only_when_no_believed_legal_action_exists() {
        let mut state = reversi_game::sample_visible_state();
        state.board = vec![vec![Disc::Black; 8]; 8];
        state.current_player = None;
        state.legal_actions = Vec::new();
        state.scores = ScoreSummary {
            black: 64,
            white: 0,
        };
        let action = choose_action(
            &state,
            &LegalActionHint {
                legal_actions: Vec::new(),
            },
        );
        assert_eq!(action.kind, ActionKind::Pass);
        assert_eq!(action.position, None);
    }

    #[test]
    fn choose_action_recovers_when_hint_is_empty_but_board_shows_legal_moves() {
        let mut state = strategic_corner_test_state();
        state.current_player = None;
        state.legal_actions = vec![Position { row: 0, col: 0 }, Position { row: 3, col: 5 }];

        let action = choose_action(
            &state,
            &LegalActionHint {
                legal_actions: Vec::new(),
            },
        );

        assert_eq!(action.kind, ActionKind::Place);
        assert!(
            legal_actions_for_color(&state, PlayerColor::Black).contains(&action.position.unwrap())
        );
    }

    #[test]
    fn choose_action_ignores_inconsistent_hint_and_uses_believed_legal_moves() {
        let mut state = strategic_corner_test_state();
        state.current_player = Some(PlayerColor::Black);
        state.legal_actions = vec![Position { row: 0, col: 0 }, Position { row: 3, col: 5 }];

        let action = choose_action(
            &state,
            &LegalActionHint {
                legal_actions: vec![Position { row: 7, col: 7 }],
            },
        );

        assert_eq!(action.kind, ActionKind::Place);
        assert!(
            legal_actions_for_color(&state, PlayerColor::Black).contains(&action.position.unwrap())
        );
    }

    #[test]
    fn init_response_keeps_request_id() {
        let init = init_ready_response("init-1").expect("init");
        match_response_id("init-1", &init).expect("id");
    }

    #[test]
    fn game_over_decodes_runner_summary_and_acknowledges_request() {
        use serde_json::json;

        let mut params = json!({
            "match_id": "m1",
            "final_visible_state": {
                "turn": 60,
                "board": vec![vec!["black"; 8]; 8],
                "current_player": null,
                "legal_actions": [],
                "scores": {"black": 64, "white": 0}
            },
            "summary": {
                "placements": [
                    {"player_id": "black", "place": 1},
                    {"player_id": "white", "place": 2}
                ]
            },
            "shutdown_after_ms": 1000
        });
        let request = Request::new("game-over", METHOD_GAME_OVER, &params).expect("request");
        let decoded = decode_game_over_request(&request).expect("decode game_over");
        assert_eq!(decoded.match_id, "m1");
        assert_eq!(decoded.shutdown_after_ms, 1000);
        assert_eq!(decoded.final_visible_state.turn, 60);
        assert_eq!(decoded.final_visible_state.current_player, None);
        assert_eq!(
            decoded.final_visible_state.scores,
            ScoreSummary {
                black: 64,
                white: 0
            }
        );
        assert_eq!(
            serde_json::to_value(&decoded.summary).expect("serialize summary"),
            params["summary"]
        );

        let request_id = request.id.as_deref().expect("request ID");
        let response = game_over_ack_response(request_id).expect("game_over response");
        match_response_id(request_id, &response).expect("matching ID");
        assert_eq!(response.result, Some(json!({"ack": true})));

        params["summary"]["placements"][0]["place"] = json!("first");
        let malformed = Request::new("game-over", METHOD_GAME_OVER, &params).expect("request");
        assert!(matches!(
            decode_game_over_request(&malformed),
            Err(aiarena_protocol::DecodeError::MalformedPayload(_))
        ));
    }

    #[test]
    fn method_constants_match_public_contract() {
        assert_eq!(METHOD_INIT, "init");
        assert_eq!(METHOD_TURN, "turn");
        assert_eq!(METHOD_GAME_OVER, "game_over");
    }

    #[test]
    fn init_payload_reuses_reversi_dto() {
        let request = Request::new(
            "init-1",
            METHOD_INIT,
            &ReversiPlayerInitParams {
                match_id: "m1".to_string(),
                player_id: "p1".to_string(),
                game_id: GAME_ID.to_string(),
                game_version: GAME_VERSION.to_string(),
                ruleset_version: RULESET_VERSION.to_string(),
                deadline_ms: 1_000,
                state: InitState {
                    you_are: PlayerColor::Black,
                    board_size: 8,
                    opening: Vec::new(),
                    ruleset: RULESET_VERSION.to_string(),
                    initial_turn: None,
                },
            },
        )
        .expect("request");

        let decoded = decode_init_request(&request).expect("decode");
        assert_eq!(decoded.state.board_size, 8);
    }

    fn strategic_corner_test_state() -> VisibleState {
        let mut board = vec![vec![Disc::Empty; 8]; 8];
        board[0][1] = Disc::White;
        board[0][2] = Disc::Black;
        board[1][0] = Disc::White;
        board[1][1] = Disc::White;
        board[1][2] = Disc::White;
        board[2][0] = Disc::Black;
        board[2][2] = Disc::Black;
        board[2][3] = Disc::White;
        board[2][4] = Disc::Black;

        VisibleState {
            turn: 12,
            board,
            current_player: Some(PlayerColor::Black),
            legal_actions: Vec::new(),
            scores: ScoreSummary { black: 4, white: 4 },
        }
    }
}

#[cfg(test)]
mod board;

#[cfg(test)]
mod search_tests;
