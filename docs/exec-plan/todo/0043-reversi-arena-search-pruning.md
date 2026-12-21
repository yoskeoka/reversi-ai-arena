# reversi-arena-search-pruning

> **Execution**: Use `/execute-task` to implement this plan. After implementation is complete, use `/review-task` to prepare and create the PR.

Addresses: N/A

## Outcome and boundary

Implement unit 2 of `docs/exec-plan/todo/0041-reversi-arena-engine-and-xot-leaderboard-roadmap.md`. The Rust WASI reference player returns the same deterministic placement or explicit pass as the current player while evaluating fewer leaves across a fixed set of positions. Complete the same search depth and verify paired matches through the pinned Arena WASI runner within the existing per-turn deadline and memory cap.

The offline adapter and differential corpus from PR #116 are ready. Reuse the corpus and keep `MatchState` in the live search so the comparison isolates pruning and ordering. Use the same leaf evaluator, depth schedule, legal-turn inference, and game-master rules for both versions. Runtime bitboards, deeper search, principal variation search with null-window re-search, iterative deepening, transposition tables, exact endgame solving, Strategic features, randomized selection, and live competitions are separate work. This child has no platform or viewer prerequisite.

## References

Arena baseline `d2a4ca7ced0b8cebeb66e692a91393b4e827e360`.

- `players/rust-reference/src/lib.rs:91-132,134-198` covers `choose_action`, depth selection, coordinate tie-breaking, believed-turn recovery and simulation. `:200-240` covers exhaustive `minimax` and forced-pass depth. `:243-269` covers `evaluate_state`, whose board-only parity term has the same sign for both evaluation colors. `:413-477` has existing turn-behavior tests.
- `players/rust-reference/src/board/tests.rs:455-529` checks frozen actions and legal successors. Reuse `players/rust-reference/tests/data/board-cases.json` for the paired search checks.
- `docs/specs/reversi-ai-player.md:12-90,92-123` covers the production player and offline adapter. `games/reversi/src/gamemaster.rs:17,226-243` sets the 1,000 ms turn deadline. `players/rust-reference/src/lib.rs:38-52` sets the 64-page player cap.
- `tools/release-packager/verify.sh:7-16,29-65` pins and builds the Arena runner and runs the three rulesets with release bundles. At the pin `212839f537274d8874a2e29afc2bb292cd842dd0` (v0.3.0), `ai-arena/internal/platform/runtime/wasm_wasi.go:35-61` configures wazero's page cap and `ai-arena/internal/platform/match/match.go:44-57,473-524` defines turn events and applies the deadline.

Adventure source `c55047d696d62f81dc333487b7268ae1ee2127b7`.

- `rust/reversi-ai/src/search/negascout.rs:182-278` shows the bounds and cutoffs. Adapt the bound updates to Arena's fixed-root max/min search. Arena counts a forced pass against depth and evaluates leaves, including terminal ones, in the original root-color perspective.
- `rust/reversi-ai/src/search/ordering.rs:5-20,30-110` motivates trying corners early. Use corners first at internal nodes, with row then column within each group. Limit ordering to the coordinates so it needs no successor simulations or additional evaluations.
- Adventure's evidence record at `9a9454d90475b70e624872f110dd14b120f77bd6`, `docs/references/reversi-ai-search-performance-0020-closeout.md:9-51`, records the native host measurements for the Adventure search series. Arena must measure its own WASI artifacts.

## Change map and order

1. (MODIFY) `docs/specs/reversi-ai-player.md` first. Specify fixed shallow search (depth 2 above 12 empties and depth 3 at 12 or fewer), counting each explicit simulated pass as one ply, and smallest row then column among best-scoring moves. Retain the transport, inconsistent-input recovery and runtime contracts.
2. (MODIFY) `players/rust-reference/src/lib.rs`. Replace the exhaustive production traversal with alpha-beta. Keep roots in coordinate order and carry the incumbent score as alpha into the next child. Update the selected root only on strict improvement. A bounded child search can return an upper bound equal to the incumbent even when its exact value is lower. Coordinate order makes retaining the incumbent correct for both an actual tie and that cutoff case. Keep the original evaluator, depth and termination conditions. Do not publish root bounds as exact per-move scores.
3. (NEW) `players/rust-reference/src/search_tests.rs` and (MODIFY) the test module declaration in `players/rust-reference/src/lib.rs`. Retain a test-only exhaustive oracle from the baseline, sharing the unchanged rules and evaluator with the candidate. Reuse the saved boards and retain the existing frozen-action and inconsistent-input tests. Add test-only visit, leaf and cutoff counts.
4. (DELETE) this plan after verification and implementation PR preparation. Leave roadmap 0041 active and update its unit 2 status with the completed evidence at handoff.

After the spec, the oracle/corpus preparation and search implementation can proceed independently. Run the paired search tests before spending time on the WASI comparison. The release verification and paired runtime comparison depend on the same candidate and pinned runner.

## Acceptance and verification

- Test the fixed board corpus at production depth, including both colors, the 12/13-empty boundary, ties, forced passes in the tree, and early terminal leaves. Add small targeted cases if required to exercise both max and min cutoffs and an upper bound equal to the incumbent. Assert identical chosen moves or passes and exact best scores on searchable roots. Prove equality at the scheduled depth, allowing earlier evaluation at terminal leaves. Check that actual cutoffs occur at both production depths and that aggregate evaluation calls are lower than the exhaustive oracle. Report per-depth counts. For diagnosis, measure coordinate-only alpha-beta with test instrumentation on the same positions to show the separate effect of ordering.
- Build the baseline and candidate independently with `tools/release-packager/package.sh dev <output-dir>` and build the pinned `arena-runner` once. Use one fixed game bundle for both sides of the comparison. Use both baseline bots in each baseline match and both candidate bots in each corresponding candidate match, with identical ruleset and seed. Run `standard`, `standard-xot-large`, and `standard-xot-small` with seed `reversi-release`, three alternating baseline/candidate pairs per ruleset on one machine (18 matches). Use the existing 1-minute match timeout as the outer bound.
- Compare the opening, complete action sequence, final board, scores, and outcome. Check accepted actions and zero timeout, protocol error, runtime exit, or forfeit. A completed summary alone can include a forfeit. The 1,000 ms decision deadline and enforced 64 Wasm pages (4 MiB) apply throughout.
- Record median and maximum paired match elapsed times and peak runner RSS using GNU `time -f '%e %M'`. Run with `--log-output stdout` and capture observed turn wall time with a local monotonic observer pairing the live `turn_requested` and `turn_result` events by turn and player. Use the same observer and log settings for both builds and report median and maximum by ruleset. Saved history has no timing fields. Report runner RSS as host-process memory and successful completion under the page cap as guest-budget evidence. Report the spread across repeats. A reproducible paired slowdown requires investigation before proposing the candidate for adoption. Report inconclusive timing as such. Report the exact invocation, toolchain, artifact digests, host details and sample counts in the implementation PR. Keep timing tools and raw match records local.
- Run `cargo test -p reversi-rust-reference-player`, `make rust-fmt`, `make rust-clippy-local CLIPPY_PACKAGES=reversi-rust-reference-player CLIPPY_ALL_TARGETS=1`, `make wasm-check`, `make runner-e2e`, and `AI_ARENA_DIR=<pinned-checkout> make verify-release-artifacts` sequentially. Run `git diff --check` and `./tools/workflow-lint.sh --mode=pre-push`. Full workspace verification runs in CI.
