# Reversi Arena iterative deepening and transposition table

> **Execution**: Use `/execute-task` to implement this plan. After implementation is complete, use `/review-task` to prepare and create the PR.

Addresses: N/A

## Outcome and dependency

Implement unit 3 of `docs/exec-plan/todo/0041-reversi-arena-engine-and-xot-leaderboard-roadmap.md` after the unit 2 alpha-beta baseline merged in PR #119. The Rust WASI reference player searches progressively deeper under a fixed work budget and returns a legal decision from the deepest completed iteration. Repeated turns with the same input and build produce the same action regardless of earlier requests. The player continues to serve the three existing rulesets under the 1,000 ms turn deadline and 64-page guest memory limit.

Keep the game master's `MatchState`, root-color heuristic, explicit pass semantics, and coordinate tie rule. A deeper completed search may change the selected action. Exact endgame solving, runtime bitboard move generation, evaluator changes, comparable per-move scores, seeded near-best selection, and competition operations belong to subsequent work. Completion requires correctness and runtime evidence. Strength adoption is a separate experiment.

## References

Arena baseline `2aba86e607748d9d99ab67621ce2e7c3af670116`.

- `players/rust-reference/src/lib.rs:91-179` covers `choose_action`, the current 2/3-ply schedule, and believed-turn recovery. `:181-281` covers coordinate-ordered root selection and `Search::alpha_beta`. `:283-309` covers `evaluate_state`, whose board-only parity term prevents treating this evaluator as antisymmetric.
- `players/rust-reference/src/search_tests.rs:29-76,113-258` contains the exhaustive oracle, saved board comparisons, and the false tie regression. Reuse `players/rust-reference/tests/data/board-cases.json` and the offline board tests.
- `games/reversi/src/engine.rs:21-30,145-178` defines the state and second-pass termination. `games/reversi/src/gamemaster.rs:226-243` supplies the deadline. `players/rust-reference/src/lib.rs:38-52` declares the player page cap. `tools/release-packager/verify.sh:7-16,29-75` pins runner v0.3.0 at `212839f537274d8874a2e29afc2bb292cd842dd0` and exercises the release artifacts.
- Adventure reference revision `c55047d696d62f81dc333487b7268ae1ee2127b7`. Use `rust/reversi-ai/src/search/negascout.rs:48-180` for the completed-iteration fallback and bound probe concepts, and `rust/reversi-ai/src/search/tt.rs:4-20,84-121` for entry fields and bounded replacement. Adapt them to Arena's fixed-root search and guest page cap.

## Search and table design for review

Use a deterministic visited-node limit shared by all iterations. Charge each recursive visit, including terminal leaves, forced-pass nodes, and table hits. Check the remaining allowance before evaluating or probing the node. Propagate exhaustion as an explicit result and discard the unfinished root iteration. Start at depth 1 and retain the first legal coordinate as a depth-zero fallback. Keep root actions in coordinate order and replace the incumbent only on strict improvement. On reconstructed turns use the believed legal set. A forced pass at the root returns immediately.

Use a maximum of four plies above 12 empties and five at 12 or fewer for this first deeper-search step. Evaluate node caps of 256, 512, 1,024, and 2,048 on the target runtime in ascending order, stopping after the first cap that meets the depth and resource criteria below. Freeze that cap in code and record the tested caps in the implementation PR. If this range cannot meet the criteria, bring the measured trade-off back to plan review. A clock cutoff can provide an additional response margin under variable host load, with search depth depending on scheduling. The node limit makes fallback reproducible and the runner deadline supplies the external time bound.

Keep one table per turn, shared across iterations. Use at most 2,048 fixed slots and 128 KiB of entry storage, with deterministic slot selection and replacement. Verify the full position identity on every hit. Key the two color masks, side to move, and consecutive pass count. Check terminal and horizon leaves before probing. Build keys from Arena state, which continues to own move generation and transitions. The per-turn lifetime fixes the root color and evaluator for all probes.

Store remaining depth, score and bound type, and an optional legal internal move hint. Reuse scores at equal remaining depth only. An exact hit can return immediately. A lower bound can cut off at beta and an upper bound at alpha. Otherwise keep the search window and use a legal cached hint to order internal moves before the existing corners-first order. Different-depth hits supply hints only. Classify completed stores against the incoming search window. A node interrupted below it supplies neither a score nor a table entry. Completed descendants may be cached until the end of the turn.

## Change map and order

1. (MODIFY) `docs/specs/reversi-ai-player.md:54-73,86-125` before code. Describe increasing-depth legal choice, deterministic budget exhaustion, the zero-depth and last-completed-depth fallbacks, coordinate ties, and the existing runtime limits. Replace the production requirement to reproduce pinned shallow actions on every saved board with frozen-depth compatibility and repeated production-call determinism.
2. (MODIFY) `players/rust-reference/src/lib.rs` and (NEW) `players/rust-reference/src/transposition.rs`. Keep the `choose_action` entry point. Implement the budgeted iteration and bounded table. Keep diagnostics and table-off comparisons in the test or local verification path. Production stdout continues to carry JSON-RPC responses.
3. (MODIFY) `players/rust-reference/src/search_tests.rs` and the action assertions in `players/rust-reference/src/board/tests.rs`. Keep the existing shallow action oracle, test forced exhaustion and table behavior, and record matched-depth results.
4. (MODIFY) roadmap 0041 with unit 3 evidence and (DELETE) this child plan after verification and implementation PR preparation.

After the spec, oracle and fixture preparation can run in parallel with implementation. Run the correctness checks before selecting the production cap. Run the final WASI comparison and release checks on the selected artifact.

## Acceptance and verification

- On the saved corpus, compare exact best scores and legal actions with the existing exhaustive oracle at the former production depths. On a bounded representative subset spanning both colors, openings, midgame, forced passes and terminal leaves, also compare all depths through the proposed ceilings. Compare table enabled and disabled at the same depth with sufficient budget. Include the existing false tie case and the 12/13-empty boundary.
- Force exhaustion before any iteration completes and after a shallower iteration completes, including partway through the final root child. Check zero-depth fallback, exact preservation of the last completed result, propagation without a partial cache store, and the visit cap across iterations. Test repeated and interleaved requests for turn-local table isolation and reproducible responses.
- Exercise exact, fail-high and fail-low hits, a non-cutting bound, depth mismatch, slot collisions, same-board side/pass-count differences, and table capacity. Add a fixed position with real same-depth reuse. Compare visits, leaves, cutoffs and table hits at matched depth for one-shot alpha-beta, iterative table-off and iterative table-on. Show that a real reuse avoids a subtree and report aggregate iteration and key costs.
- Build baseline and candidate release bundles through `tools/release-packager/package.sh dev <output-dir>`. Use one game bundle and the pinned Arena Runner for baseline and candidate self-play. Reuse PR #119's nine paired runs: three repeats of seed `reversi-release` for each of `standard`, `standard-xot-large`, and `standard-xot-small`, with `--match-timeout 1m`. Check matching starts and repeatable candidate action traces within each ruleset. Compare baseline and candidate actions at matched depths in the oracle checks.
- Calibrate with one run per ruleset per candidate cap. Verify depth counts on the same positions by replaying observed turns offline through the production search settings. Require the candidate to reach at least the former scheduled depth on the searchable saved roots and to exceed it on at least one observed decision per ruleset with a placement. Use live `turn_requested` and `turn_result` observations as in PR #119 and require zero decision timeout, illegal action, runtime exit during play, or forfeit. Require a maximum observed turn wall time of 800 ms in the calibration and final sample to preserve measured margin below the 1,000 ms deadline. Report the known separate post-match notification behavior from `docs/issues/0004-reference-player-game-over-summary.md` if reproduced.
- Record node cap, completed depths, fallbacks, table storage bytes, turn wall time median and maximum, and peak runner RSS with host/toolchain, artifact digests, commands and sample counts. The runner enforces the 64-page guest limit. RSS measures the host process. Report runtime evidence as a bounded sample, with calibration or timing variability visible in the results.
- Run `cargo test -p reversi-rust-reference-player`, `make rust-fmt`, `make rust-clippy-local CLIPPY_PACKAGES=reversi-rust-reference-player CLIPPY_ALL_TARGETS=1`, `make wasm-check`, `make runner-e2e`, and `AI_ARENA_DIR=<pinned-checkout> make verify-release-artifacts` sequentially. Run `git diff --check` and `./tools/workflow-lint.sh --mode=pre-push`.
