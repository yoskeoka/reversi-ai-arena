#![cfg(feature = "search-diagnostics")]

use std::{
    io::Write,
    process::{Command, Stdio},
};

use serde_json::{Value, json};

#[test]
fn turn_only_and_reinitialized_sessions_use_the_current_match_id() {
    let mut player = Command::new(env!("CARGO_BIN_EXE_reversi-rust-reference-player"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = player.stdin.take().unwrap();
    let turn = |id| {
        json!({
            "jsonrpc": "2.0", "method": "turn", "id": id,
            "params": {
                "turn": 1, "deadline_ms": 1000,
                "visible_state": {
                    "turn": 16909060,
                    "board": vec![vec!["black"; 8]; 8],
                    "current_player": "black", "legal_actions": [],
                    "scores": {"black": 64, "white": 0}
                },
                "legal_action_hint": {"legal_actions": []}
            }
        })
    };
    let init = |id, match_id, seat| {
        json!({
            "jsonrpc": "2.0", "method": "init", "id": id,
            "params": {
                "match_id": match_id, "player_id": seat, "game_id": "reversi",
                "game_version": "1.2.0", "ruleset_version": "standard", "deadline_ms": 1000,
                "state": {"you_are": seat, "board_size": 8, "opening": [], "ruleset": "standard"}
            }
        })
    };
    for request in [
        turn("standalone"),
        init("init-black", "mé", "black"),
        turn("first-match"),
        init("init-white", "new", "white"),
        turn("second-match"),
    ] {
        writeln!(input, "{request}").unwrap();
    }
    drop(input);
    let output = player.wait_with_output().unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{stderr}");
    let replies: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(
        replies
            .iter()
            .map(|reply| reply["id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [
            "standalone",
            "init-black",
            "first-match",
            "init-white",
            "second-match"
        ]
    );
    let selections: Vec<Value> = stderr
        .lines()
        .filter_map(|line| line.strip_prefix("reversi-selection "))
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(selections.len(), 3);
    for (selection, suffix) in selections.iter().zip(["", "6dc3a9", "6e6577"]) {
        assert_eq!(
            selection["seed"],
            format!("726576657273692d6e6561722d626573742d763101020304{suffix}")
        );
        assert_eq!(selection["reason"], "pass");
        assert_eq!(selection["action"], json!({"kind": "pass"}));
        assert_eq!(selection["root_scores"], json!([]));
    }
}
