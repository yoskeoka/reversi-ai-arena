# reversi-arena-board-adapter

> **Execution**: Use `/execute-task` to implement this plan. After implementation is complete, use `/review-task` to prepare and create the PR.

Addresses: N/A

## Outcome and boundary

Implement unit 1 of `docs/exec-plan/todo/0041-reversi-arena-engine-and-xot-leaderboard-roadmap.md` (Child-plan sequence). A maintainer can run one offline player test to verify a private bitboard adapter against both the authoritative Arena rules and frozen Adventure results. A submitted player continues to return the same deterministic placements and explicit passes. Require zero unexplained differences and zero failed comparisons before planning search integration.

Keep the adapter under test configuration until a search consumer exists. This lets us exercise independent bit operations without shipping duplicate move generation or changing the 64-page WASI budget. No dependency on the replay fixture, platform, ranking or viewer. Leave the parent active. Search, evaluator changes, near-best selection, speed and strength claims are outside this step.

## References

Arena base `24149a8cd3d1a919120a24e552490ba134fdfff5`

- `docs/specs/reversi-ai-player.md:12-54` covers runtime, hints and inconsistent turns. `docs/specs/reversi-game-master.md:46-90,117-129` defines openings, explicit passes and completion.
- `games/reversi/src/engine.rs:21-47,71-143,145-185,205-221` defines MatchState, legal_actions_for, visible_state_for, summary, apply_valid_action, forfeit and scores. VisibleState omits consecutive_passes.
- `games/reversi/src/opening.rs:57-91` maps file/rank and applies eight placements in initial_state.
- `players/rust-reference/src/lib.rs:91-179,206-254` covers choose_action, infer_believed_turn, minimax pass depth and evaluate_state. Preserve all four.

Adventure reference `yoskeoka/reversi-adventure@e46a2487a939e533941fe8e1c162c299631d93fd`, under `rust/reversi-engine/src/`

- `board.rs:4-18` Board and `types.rs:26-53` Position::bit_index define the two masks and square order.
- `moves.rs:11-110` shifts, legal_moves and flipped_pieces supply the independent reference. Adapt only these board operations.
- `game.rs:26-33,52-63,105-143` Game::from_board initializes InProgress, score counts actual discs, and advance_turn can skip a blocked opponent or end play immediately. Do not copy that turn policy.

## Change map and execution order

1. (MODIFY) `docs/specs/reversi-ai-player.md` first. Specify the observable compatibility checks below for well-formed turns and offline fixtures. Keep existing inconsistent-input recovery, JSON-RPC schema, game-master rules and runtime limits unchanged.
2. After the spec, A and B can proceed independently.
   - A (NEW) `players/rust-reference/src/board.rs` for private conversion, legal masks, flips, successor and signed counts. (MODIFY) `players/rust-reference/src/lib.rs` only to declare the test-only module.
   - B (NEW) `players/rust-reference/tests/data/board-cases.json` and `players/rust-reference/tests/data/README.md` for fixed inputs, reference outputs and reproduction. Include a runnable temporary exporter recipe against the exact Adventure revision, invocation, coordinate convention and fixture digest. Generate from source APIs independently of A. Keep sibling checkouts, network access and generation out of normal tests and builds.
3. After A and B, (NEW) `players/rust-reference/src/board/tests.rs` for the differential harness and player compatibility assertions. Use the existing serde_json dependency. Keep production manifests and public exports unchanged.
4. (DELETE) `docs/exec-plan/todo/0042-reversi-arena-board-adapter.md` after verification and implementation PR preparation.

## Compatibility checks

- Encode each 8×8 board as disjoint Black and White u64 masks. Bit 0 is a1, bit 63 is h8, index is 8 * row + col. Round-trip every square and both colors. Reject malformed dimensions, overlapping masks and out-of-range coordinates before shifting. Test horizontal and diagonal wraparound traps.
- Supply side and pass history explicitly from the harness. Never infer prior passes from a visible board. Compare both colors' legal sets as sorted unique coordinates. For every legal placement compare flip set, board, counts and next turn against an independent clone of MatchState. Reject occupied and non-flipping placements and voluntary passes without mutation. The adapter must compute moves independently of MatchState.
- Compare Adventure board exhaustion (both legal masks empty) separately from Arena completion. After a placement always switch sides in Arena unless full. A blocked active side emits one pass, preserves discs, increments turn and pass count, then switches side unless this was the second consecutive pass. Placement resets the count. Compare Adventure's implicit skip with the next playable side after Arena's explicit pass. On a non-full exhausted board trace both passes through completion. Full boards finish immediately. Completed states have no actor or further actions. Forfeit is outside board inference.
- Compare raw counts and signed own minus opponent for each named color using widened integers in [-64,64]. Expect opposite signs, zero on draws and no empty-square award. Compare normal terminal winners with summary. Keep heuristic scores separate.
- Freeze choose_action outputs from the unmodified Arena base for each active case using consistent visible state and hints. Check exact action equality on repeat calls, including forced pass. Never call the player on completed cases. Retain existing malformed-turn regression tests.

## Corpus and acceptance

Use 16–32 named roots, at most 64 placement successors per root and two additional forced passes per successor. No recursive search corpus or random sampling. Include standard turn 1, turn 9 from one identified official row per XOT list (record coordinates and row index), asymmetric midgames, both seats, corner and edge captures, multi-direction flips, 12 and 13 empties, a single forced pass followed by placement, non-full exhaustion with zero and one prior pass, last-square completion, a full draw and a wipeout. Label synthetic cases separately from replayed prefixes.

Freeze Adventure masks for both sides, counts, and flip masks for every legal action of the active side as fixed-width hex or exact integers. Derive expected successors from those flips and check against Arena and A. Compare normalized outcomes at matching boundaries. Fail on missing coverage, duplicates, drift or any mismatch. Report case ID, side, board, action, expected and actual values. Investigate differences before refreshing fixtures.

Run sequentially from the repo root and record counts by category, placements and passes checked, discrepancies and the source SHA in the implementation PR.

- Regenerate twice from the pinned sources and compare with the tracked fixture. Temporarily corrupt one flip mask and verify a localized failure, then restore and rerun.
- `cargo test -p reversi-rust-reference-player --lib board::tests -- --nocapture` and `cargo test -p reversi-rust-reference-player`. Confirm a nonzero case count.
- `make rust-fmt`, `make rust-clippy-local CLIPPY_PACKAGES=reversi-rust-reference-player CLIPPY_ALL_TARGETS=1`, `make wasm-check` and `make runner-e2e`. Verify manifest-backed WASI play under existing limits and no fixture data in the release build.
- `git diff --check` and `./tools/workflow-lint.sh --mode=pre-push`. Leave full workspace verification to CI.
