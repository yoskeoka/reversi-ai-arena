# Board differential cases

`board-cases.json` is generated from the exact commits in the recipe below.
Rows and columns are zero-based in the APIs. In the JSON, a1 is bit 0 and
h8 is bit 63. Masks use 16 hexadecimal digits. A placement entry contains the
coordinate, flipped mask, and Adventure's normalized outcome after the move.
The latter records the next playable color and winner (including a draw).
A null player and null winner indicate no respective value.

Official XOT coordinates are from row 2 (one-based) of each Arena corpus.
The standard prefixes extend the same deterministic game by taking the first
legal Arena placement and recording explicit passes as `--`. Synthetic cases
specify board and turn state directly.

Regenerate from the Arena repository root with Bash, Git, Rust 1.98.1 and Cargo.
The commands use the sibling Adventure checkout only to extract pinned
sources into a temporary directory. Set `ADVENTURE_REPO` to its absolute
path and optionally set `BOARD_CASE_OUTPUT` to an alternate output file.
The ordinary test reads the checked-in JSON offline.

Fixture SHA-256

`4d29431e9b69801f50e5379f94dd4fc40f8349ecda4a2b064de28e85cf0294e7`

```bash
set -euo pipefail
adventure_sha=e46a2487a939e533941fe8e1c162c299631d93fd
arena_sha=24149a8cd3d1a919120a24e552490ba134fdfff5
data_dir=players/rust-reference/tests/data
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp"/{arena,adventure,src}
git archive "$arena_sha" | tar -x -C "$tmp/arena"
git -C "${ADVENTURE_REPO:?set ADVENTURE_REPO}" archive "$adventure_sha" rust/reversi-engine |
  tar -x -C "$tmp/adventure"
awk '/^```rust$/{in_code=1; next} /^```$/{in_code=0} in_code' "$data_dir/README.md" > "$tmp/src/main.rs"
cat > "$tmp/Cargo.toml" <<'TOML'
[package]
name = "board-case-exporter"
version = "0.0.0"
edition = "2024"

[dependencies]
reversi-engine = { path = "adventure/rust/reversi-engine" }
reversi-game = { path = "arena/games/reversi" }
reversi-rust-reference-player = { path = "arena/players/rust-reference" }
serde_json = "1"
TOML
cargo +1.98.1 run --quiet --manifest-path "$tmp/Cargo.toml" > "$tmp/board-cases.json"
cp "$tmp/board-cases.json" "${BOARD_CASE_OUTPUT:-$data_dir/board-cases.json}"
```

The temporary exporter calls the original Adventure move and game APIs and
the original Arena player.

```rust
use reversi_engine::{
    board::Board,
    game::Game,
    moves,
    types::{Color, GameResult, GameStatus, Position as AdventurePosition},
};
use reversi_game::{
    Action, ActionKind, Disc, LegalActionHint, PlayerColor, Position, engine::MatchState,
    opening::initial_state,
};
use reversi_rust_reference_player::choose_action;
use serde_json::{Value, json};

const PASS: Action = Action {
    kind: ActionKind::Pass,
    position: None,
};

fn hex(mask: u64) -> String {
    format!("{mask:016x}")
}

fn notation(position: Position) -> String {
    format!("{}{}", char::from(b'a' + position.col), position.row + 1)
}

fn outcome(game: &Game) -> Value {
    match game.status() {
        GameStatus::GameOver(result) => {
            let winner = match result {
                GameResult::Win(Color::Black) => "black",
                GameResult::Win(Color::White) => "white",
                GameResult::Draw => "draw",
            };
            json!([null, winner])
        }
        _ => json!([
            if game.current_turn() == Color::Black {
                "black"
            } else {
                "white"
            },
            null
        ]),
    }
}

fn export(id: &str, source: Value, state: &MatchState) -> Value {
    let mut board = Board::empty();
    for (index, disc) in state.board.iter().flatten().enumerate() {
        let position = AdventurePosition::from_bit_index(index as u8);
        match disc {
            Disc::Black => board.set(position, Color::Black),
            Disc::White => board.set(position, Color::White),
            Disc::Empty => {}
        }
    }
    let color = match state.current_player {
        Some(PlayerColor::White) => Color::White,
        _ => Color::Black,
    };
    let mut game = Game::from_board(board, color);
    let placements: Vec<_> = moves::generated_moves(&board, color)
        .into_iter()
        .map(|mv| {
            let mut next = game.clone();
            next.play(mv.position).unwrap();
            json!([
                notation(Position {
                    row: mv.position.row,
                    col: mv.position.col
                }),
                hex(mv.flips),
                outcome(&next),
            ])
        })
        .collect();
    if game.legal_moves() == 0 {
        game.pass_turn().unwrap();
    }
    let action = state.current_player.map(|actor| {
        let visible = state.visible_state_for(actor);
        let hint = LegalActionHint {
            legal_actions: visible.legal_actions.clone(),
        };
        choose_action(&visible, &hint)
    });
    json!({
        "id": id,
        "source": source,
        "masks": [hex(board.black), hex(board.white)],
        "turn": state.turn,
        "actor": state.current_player,
        "passes": state.consecutive_passes,
        "counts": game.score(),
        "legal": [hex(moves::legal_moves(&board, Color::Black)), hex(moves::legal_moves(&board, Color::White))],
        "placements": placements,
        "outcome": outcome(&game),
        "action": action,
    })
}

fn synthetic(rows: [&str; 8], actor: Option<PlayerColor>, turn: i32, passes: u8) -> MatchState {
    MatchState {
        board: rows.map(|row| {
            let bytes: [u8; 8] = row.as_bytes().try_into().unwrap();
            bytes.map(|cell| match cell {
                b'B' => Disc::Black,
                b'W' => Disc::White,
                b'.' => Disc::Empty,
                _ => panic!("bad disc"),
            })
        }),
        current_player: actor,
        turn,
        consecutive_passes: passes,
        completed: actor.is_none(),
        winner_by_forfeit: None,
    }
}

fn main() {
    use PlayerColor::{Black, White};
    const EMPTY: &str = "........";
    let mut state = MatchState::new_standard();
    let mut cases = vec![export("standard-turn-1", json!({"prefix": []}), &state)];
    for (id, rows) in [
        (
            "xot-large-turn-9",
            include_str!("../arena/games/reversi/data/xot/openingslarge.txt"),
        ),
        (
            "xot-small-turn-9",
            include_str!("../arena/games/reversi/data/xot/openingssmall.txt"),
        ),
    ] {
        let coordinates = rows.lines().nth(1).unwrap();
        let moves: [Position; 8] = std::array::from_fn(|index| {
            let bytes = coordinates.as_bytes();
            Position {
                row: bytes[index * 2 + 1] - b'1',
                col: bytes[index * 2] - b'a',
            }
        });
        cases.push(export(
            id,
            json!({"xot_row": 2, "coordinates": coordinates}),
            &initial_state(Some(&moves)).unwrap(),
        ));
    }

    let mut prefix = Vec::new();
    for (placements, id) in [
        (15, "early-asymmetric"),
        (26, "midgame-asymmetric"),
        (47, "thirteen-empties"),
        (48, "twelve-empties"),
    ] {
        while state.placements().len() < placements + 4 {
            let actor = state.current_player.unwrap();
            let action = state
                .legal_actions_for(actor)
                .first()
                .map_or(PASS, |&position| Action {
                    kind: ActionKind::Place,
                    position: Some(position),
                });
            prefix.push(action.position.map_or_else(|| "--".into(), notation));
            state.apply_valid_action(&action).unwrap();
        }
        cases.push(export(id, json!({"prefix": prefix}), &state));
    }

    let corner = [
        ".WB.....", "WW......", "B.B.....", EMPTY, EMPTY, EMPTY, EMPTY, EMPTY,
    ];
    let forced = ["BW......", EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY];
    let last_square = [
        ".WBBBBBB", "BBBBBBBB", "BBBBBBBB", "BBBBBBBB", "BBBBBBBB", "BBBBBBBB", "BBBBBBBB",
        "BBBBBBBB",
    ];
    let draw = [
        "BBBBBBBB", "BBBBBBBB", "BBBBBBBB", "BBBBBBBB", "WWWWWWWW", "WWWWWWWW", "WWWWWWWW",
        "WWWWWWWW",
    ];
    let skip = [
        "BW......", EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, "BW......",
    ];
    for (id, board, actor, turn, passes) in [
        ("placement-forces-skip", skip, Some(Black), 18, 0),
        ("corner-three-rays", corner, Some(Black), 10, 0),
        (
            "white-edge",
            ["WB......", EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY],
            Some(White),
            11,
            0,
        ),
        ("single-forced-pass", forced, Some(White), 20, 0),
        ("placement-after-pass", forced, Some(Black), 21, 1),
        (
            "exhausted-zero-passes",
            ["B......W", EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY],
            Some(Black),
            30,
            0,
        ),
        (
            "exhausted-one-pass",
            ["B......W", EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY],
            Some(White),
            31,
            1,
        ),
        ("last-square", last_square, Some(Black), 60, 0),
        ("full-draw", draw, None, 61, 0),
        (
            "horizontal-wrap-trap",
            [
                ".WB.....", "......BW", EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY,
            ],
            Some(Black),
            12,
            0,
        ),
        (
            "diagonal-wrap-trap",
            [
                ".B......", "W.......", ".......B", EMPTY, EMPTY, EMPTY, EMPTY, EMPTY,
            ],
            Some(White),
            13,
            0,
        ),
    ] {
        cases.push(export(
            id,
            json!("synthetic"),
            &synthetic(board, actor, turn, passes),
        ));
    }

    println!("[");
    for (index, case) in cases.iter().enumerate() {
        let comma = if index + 1 == cases.len() { "" } else { "," };
        println!("  {case}{comma}");
    }
    println!("]");
}
```
