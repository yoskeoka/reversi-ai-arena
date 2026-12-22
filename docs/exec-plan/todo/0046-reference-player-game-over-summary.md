# Acknowledge match completion in the Rust reference player

> **Execution**: Use `/execute-task` to implement this plan. After implementation is complete, use `/review-task` to prepare and create the PR.

Addresses: `docs/issues/0004-reference-player-game-over-summary.md`

## Outcome

When Arena Runner v0.3.0 finishes a match with the official Reversi WASI
bundles, each reference-player seat accepts the runner's `game_over` request,
returns `{"ack":true}` with the request ID, and closes without a shutdown
failure. Verify this in fresh matches using `standard`, `standard-xot-large`,
and `standard-xot-small`. Completed match artifacts alone do not prove that
the players replied.

The runner forwards the game master's `current_result` as
`game_over.params.summary`. Its `placements` array has entries with
`player_id` and integer `place`. The player currently decodes that field as
`GameSummary`, which requires disc counts, so it exits before it can reply.
The existing typed platform result and Reversi final visible state cover the
wire payload. Game rules, search, and result and replay formats are outside
this fix.

## References

| Location | Existing behavior |
| --- | --- |
| `games/reversi/src/lib.rs:58–65,95–101,120–127` | `VisibleState`, engine `GameSummary`, and the `ReversiPlayerGameOverParams` alias. |
| `games/reversi/src/gamemaster.rs:382–410` | `ReversiGameMaster::current_result` renders the final placements, including ties. |
| `internal/aiarena-protocol/src/gamemaster.rs:110–119`, `internal/aiarena-protocol/src/player.rs:37–47,63–66,115–119` | Shared `MatchResult`, `Placement`, `GameOverParams`, and `GameOverResult`. |
| `players/rust-reference/src/lib.rs:74–94,801–807`, `players/rust-reference/src/main.rs:58–66` | Typed decode, response helper and ID check, and the running player's decode/ack branch. |
| `tools/release-packager/verify.sh:1–16,44–75`, `.github/workflows/rust-ci.yml:83–96` | Pinned WASI runner, fresh matches for all three rulesets, existing resume check, and the CI entry point. |
| AI Arena commit `212839f537274d8874a2e29afc2bb292cd842dd0`, `internal/platform/match/match.go:325–371,550–565`, `internal/platform/session/session.go:93–96,154–171` | The host forwards `CurrentResult`. A successful response with the matching ID yields `game_over_sent`, and a successful close yields `session_shutdown_completed`. The runner does not inspect `result.ack`. |

## Changes

| Operation | Path | Scope |
| --- | --- | --- |
| (MODIFY) | `docs/specs/reversi-ai-player.md` | Define the terminal request and acknowledgement in the runtime contract and add terminal regression coverage to verification expectations. |
| (MODIFY) | `docs/specs/rust-protocol-compatibility.md` | Document the platform-owned result in the player request and keep the Reversi DTO list consistent. |
| (MODIFY) | `docs/specs/tagged-runner-consumption.md` | Require both WASI seats to reply and close cleanly in official fresh-match verification. |
| (MODIFY) | `games/reversi/src/lib.rs` | Use `gm::MatchResult` for the summary generic in `ReversiPlayerGameOverParams`. Keep `VisibleState` for the final state and retain the engine's `GameSummary`. |
| (MODIFY) | `players/rust-reference/src/lib.rs` | Add an independent runner-shaped JSON regression to the protocol tests and assert the acknowledgement result and ID. |
| (MODIFY) | `tools/release-packager/verify.sh` | Check per-seat terminal events in the existing official fresh-match loop. |
| (DELETE) | `docs/issues/0004-reference-player-game-over-summary.md`, `docs/exec-plan/todo/0046-reference-player-game-over-summary.md` | Remove the resolved local issue and this plan after verification and implementation PR preparation. |

## Spec changes

- A Reversi `game_over` request carries `match_id`, typed
  `final_visible_state`, `summary` from `current_result`, and
  `shutdown_after_ms`. The summary contains `placements`. Disc counts
  are available in `final_visible_state.scores`.
- The Rust reference player replies to a valid request with the same
  JSON-RPC ID and `result: {"ack":true}`. Existing decode failure handling
  applies to malformed payloads.
- Official bundle verification requires one accepted terminal reply and
  successful session close for each seat of every fresh match.

## Implementation order

1. Update the three specifications.
2. Add a player regression using a literal runner-shaped summary with
   `placements` and no disc counts in that field. Check that the current
   decoder fails on it. Switch the summary alias to the existing
   `MatchResult` and verify that the final state and placements decode.
   Assert the exact acknowledgement result and matching ID. Cover malformed
   summary input through the existing decode path.
3. Extend release verification after the spec update. This can be prepared
   independently of the alias change. Read the fresh match's
   `structured-log.ndjson` and count by `kind` and `player_id`. For
   `black` and `white`, require exactly one `game_over_sent` followed by
   one `session_shutdown_completed`, and reject per-seat
   `session_shutdown_failed`. Report the ruleset and seat on failure.
   Reuse the current bundle build, runner pin, and matches.
4. Run verification after the Rust change and bundle assertions are in place.
   Remove the issue and plan after verification and implementation PR preparation.

## Verification

- Run `make rust-fmt`, then scoped Clippy with
  `make rust-clippy-local CLIPPY_PACKAGES="reversi-game reversi-rust-reference-player" CLIPPY_ALL_TARGETS=1`.
- Run `cargo test -p reversi-game -p reversi-rust-reference-player`,
  `make wasm-check`, and `bash -n tools/release-packager/verify.sh`.
- Run `make verify-release-artifacts` with `AI_ARENA_DIR` pointing to an
  AI Arena checkout at the pinned commit and `RELEASE_OUTPUT_DIR` pointing
  to a temporary directory. Confirm the shutdown assertions for both seats in
  all three rulesets and keep the existing artifact and resume assertions.
  Record the ruleset and per-seat results in the implementation PR.
- Use the existing CI gates for the full workspace checks and pinned
  bundle verification.
