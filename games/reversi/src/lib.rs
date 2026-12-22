//! Reversi game-surface DTOs, rules logic, and game-master state machine.

pub mod engine;
pub mod gamemaster;
pub mod kifu;
pub mod opening;

use aiarena_protocol::{GameMetadata, gamemaster as gm, player};
use serde::{Deserialize, Serialize};

pub const GAME_ID: &str = "reversi";
pub const GAME_VERSION: &str = "1.2.0";
pub const RULESET_VERSION: &str = "standard";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Disc {
    Empty,
    Black,
    White,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayerColor {
    Black,
    White,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Position {
    pub row: u8,
    pub col: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscPlacement {
    pub position: Position,
    pub disc: Disc,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScoreSummary {
    pub black: u8,
    pub white: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InitState {
    pub you_are: PlayerColor,
    pub board_size: u8,
    pub opening: Vec<DiscPlacement>,
    pub ruleset: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial_turn: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisibleState {
    pub turn: u32,
    pub board: Vec<Vec<Disc>>,
    pub current_player: Option<PlayerColor>,
    pub legal_actions: Vec<Position>,
    pub scores: ScoreSummary,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegalActionHint {
    pub legal_actions: Vec<Position>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    Place,
    Pass,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Action {
    pub kind: ActionKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<Position>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicState {
    pub turn: u32,
    pub board: Vec<Vec<Disc>>,
    pub current_player: Option<PlayerColor>,
    pub scores: ScoreSummary,
    pub completed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameSummary {
    pub black: u8,
    pub white: u8,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub winners: Vec<PlayerColor>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicReplayTurn {
    pub player_id: String,
    pub color: PlayerColor,
    pub action: Action,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicReplayPayload {
    pub board_size: u8,
    pub opening: Vec<DiscPlacement>,
    pub ruleset: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opening_moves: Option<opening::OpeningMoves>,
    pub turns: Vec<PublicReplayTurn>,
}

pub type ReversiGameMasterInitState = gm::InitState<InitState>;
pub type ReversiDecisionStep = gm::DecisionStep<VisibleState, LegalActionHint>;
pub type ReversiActionStatus = gm::ActionStatus<Action>;
pub type ReversiExportedSnapshot = gm::ExportedSnapshot<PublicState, Action>;
pub type ReversiPlayerInitParams = player::InitParams<InitState>;
pub type ReversiPlayerTurnParams = player::TurnParams<VisibleState, LegalActionHint>;
pub type ReversiPlayerTurnResult = player::TurnResult<Action>;
pub type ReversiPlayerGameOverParams = player::GameOverParams<VisibleState, gm::MatchResult>;

pub use kifu::{Transcript, TranscriptEntry, load_artifact_transcript};

pub fn game_metadata() -> GameMetadata {
    game_metadata_for(opening::Ruleset::Standard)
}

pub fn game_metadata_for(ruleset: opening::Ruleset) -> GameMetadata {
    GameMetadata {
        game_id: GAME_ID.to_string(),
        game_version: GAME_VERSION.to_string(),
        ruleset_version: ruleset.id().to_string(),
    }
}

pub fn sample_visible_state() -> VisibleState {
    VisibleState {
        turn: 1,
        board: vec![
            vec![Disc::Empty, Disc::Empty, Disc::Empty, Disc::Empty],
            vec![Disc::Empty, Disc::White, Disc::Black, Disc::Empty],
            vec![Disc::Empty, Disc::Black, Disc::White, Disc::Empty],
            vec![Disc::Empty, Disc::Empty, Disc::Empty, Disc::Empty],
        ],
        current_player: Some(PlayerColor::Black),
        legal_actions: vec![Position { row: 0, col: 1 }, Position { row: 1, col: 0 }],
        scores: ScoreSummary { black: 2, white: 2 },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_turn_payload_round_trips_through_protocol_shape() {
        let params = ReversiPlayerTurnParams {
            turn: 3,
            visible_state: sample_visible_state(),
            legal_action_hint: LegalActionHint {
                legal_actions: vec![Position { row: 2, col: 3 }],
            },
            deadline_ms: 1_500,
        };

        let json = serde_json::to_string(&params).expect("serialize");
        let decoded: ReversiPlayerTurnParams = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(decoded.turn, 3);
        assert_eq!(decoded.visible_state.scores.black, 2);
        assert_eq!(decoded.legal_action_hint.legal_actions.len(), 1);
    }

    #[test]
    fn game_master_action_status_uses_reversi_action_payload() {
        let status = ReversiActionStatus {
            player_id: "p1".to_string(),
            action_status: gm::ActionDecision::Accepted,
            failure_reason: None,
            action: Some(Action {
                kind: ActionKind::Place,
                position: Some(Position { row: 2, col: 3 }),
            }),
        };

        let json = serde_json::to_value(status).expect("serialize");
        assert_eq!(json["action"]["kind"], "place");
        assert_eq!(json["action"]["position"]["row"], 2);
    }
}
