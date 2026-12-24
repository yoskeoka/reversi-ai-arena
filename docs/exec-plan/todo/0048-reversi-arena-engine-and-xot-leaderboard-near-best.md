# reversi-arena-engine-and-xot-leaderboard-near-best

> **Execution**: Use `/execute-task` to implement this plan. After implementation is complete, use `/review-task` to prepare and create the PR.

Addresses: N/A

## Objective and completion boundary

Deliver Unit 5 of [roadmap 0041](0041-reversi-arena-engine-and-xot-leaderboard-roadmap.md)
in the packaged Rust reference player for Standard, XOT Large, and XOT Small.
At decision time, choose a legal placement reproducibly from the candidates
within 10% of the best available raw Strategic score. Complete the unit when the
selection can be reproduced from its inputs and the WASI player accepts the
existing time and memory limits. The pinned Strategic profile and the game and
runner transport contracts are the basis for this plan.

## Observable contract

- Maintain the latest completed score and depth for each legal root placement.
  Start all candidates at one ply in coordinate order, then deepen them in
  coordinate-ordered rounds. Publish each score individually after its root
  search and final deadline check succeed. A cutoff during the next root
  search leaves that candidate's previous score available. At the cutoff,
  include scored legal candidates even when their depths differ. Depth is
  diagnostic information. A score is an exact minimax value for that depth
  from the root player's perspective, in raw Strategic units.
- Apply `10 * (best - score) <= abs(best)` to the available scores using widened
  integer arithmetic. The boundary is inclusive. A best score of `1000`
  admits `900`, a best score of `-3000` admits `-3300`, and a best score of
  zero admits only exact ties. Both the gap and its tolerance use raw evaluation
  points.
- Select uniformly from eligible placements in row and column order. Derive
  the draw on both seats from a versioned seed encoding of the existing
  `init.match_id` and visible turn number. Use the UTF-8 bytes of
  `reversi-near-best-v1`, followed by the turn as four big-endian bytes and
  the UTF-8 match ID. Reuse the current SHA-256 counter and rejection sampler.
  An identical seed and candidate snapshot produce the same action. A live
  rerun can reach different scores under the wall-clock deadline. Use an
  empty match ID for direct library calls and turn-only fixture sessions
  without an init.
- Keep the 700 ms search budget, 1,000 ms response limit, 64-page WASI cap,
  and current horizon. When the deadline falls in the first round, choose
  among the scored roots. If no score is available, return the first legal
  placement in coordinate order. A forced pass returns a pass without search.
  Use the existing legal-action inference for inconsistent inputs.
- Both builds execute the same selection path. Preserve the existing opt-in
  `reversi-search` summary of the last full round, and emit a separate opt-in
  stderr record with the versioned selection seed, latest score and depth per
  scored coordinate, selected action, and reason (sampled, first-legal
  fallback, or pass). The two records come from one search. The selection
  record supplies the inputs for reproducing the draw privately.

## Source and integration points

- `players/rust-reference/src/lib.rs:87–112,153–201` defines the turn budget
  and dispatches the normal and diagnostic paths. `:352–443` defines the
  root searches. The incumbent-alpha path can return a fail-low bound equal
  to the incumbent. Use the full-window root call for eligible candidates
  and reuse the existing recursive alpha-beta and Strategic leaf path at
  `:445–553`. Keep one per-turn table with the same-depth cutoff rule in
  `players/rust-reference/src/transposition.rs:57–68`.
- `players/rust-reference/src/main.rs:22–66` dispatches init, turn, and
  game over. `internal/aiarena-protocol/src/player.rs:15–35` carries the
  match ID at init. Capture it for the current session and replace it on
  the next init. `games/reversi/src/opening.rs:116–137` supplies the existing
  sampling arithmetic used for XOT openings.
- `players/rust-reference/src/search_tests.rs:308–368,458–729` contains the
  false-tie case, exhaustive per-root oracle, and controlled-clock checks.
  `e2e/reversi-runner/src/lib.rs:130–169` exercises the packaged WASI player.
  PRs #123 and #127 record the saved-turn workload and pinned-runner method.

## Change map and order

1. (MODIFY) `docs/specs/reversi-ai-player.md` before code. Update the decision,
   deadline, seed, fallback, and opt-in diagnostics contracts.
2. (MODIFY) `players/rust-reference/src/lib.rs`. Share the root scoring loop
   across the packaged and diagnostic builds. Keep one latest score per
   legal root and preserve the completed-round summary in the diagnostic
   build. Apply the gap and sampling policy after search stops.
3. (MODIFY) `players/rust-reference/src/main.rs` to pass the init match ID to
   the selector. (MODIFY) `games/reversi/src/opening.rs` to expose its existing
   uniform index sampler for reuse with the versioned player seed. Preserve
   the XOT sampler inputs and outputs. The sampling and protocol wiring can
   be tested independently of the root search changes after step 1.
4. (MODIFY) `players/rust-reference/src/search_tests.rs` and add focused
   protocol and sampler cases alongside their owning code. Adapt the existing
   deterministic and exhaustive checks to distinguish sampled actions from
   search values. Run the pinned-runner comparison after integrating steps
   2 and 3. (MODIFY) roadmap 0041 with the result and resource observations.
   (DELETE) this plan after verification and implementation PR preparation.

## Verification

- Verify inclusive boundaries for positive, negative, and zero best values,
  tied maxima, integer limits, one eligible move, and a fixed seed that
  selects an eligible lower-scored move. Reproduce the selected index from
  captured inputs, and verify coordinate-order independence and the same
  selection rules for both seats. Cover match ID replacement and the
  turn-only fallback.
- At each reported candidate depth, compare stored scores to exhaustive
  minimax on a bounded saved-board set for both colors, including passes,
  terminal descendants, and the false-tie fixture. Use injected clocks to
  exercise a partial first round, a partial later round with mixed depths,
  a root whose post-search check expires, a turn with no scored roots,
  and a forced pass. Verify that the previous score survives an interrupted
  root and that the next turn starts with an empty snapshot.
- Reuse the 18 saved WASI inputs from PR #127 and compare the current player
  with the candidate on the same runner, inputs, and guest cap. Run a
  color-swapped baseline-versus-candidate pair for each of the three
  supported rulesets with the same opening seed and game bundle per pair.
  Require legal accepted actions within 1,000 ms and 64 guest pages,
  completed match records, and zero in-play failures or forfeits. Record
  per-turn wall time, availability and depth distribution of candidate
  scores, eligible counts, fallbacks, selected score gaps, and artifact
  revisions. Treat the six games as runtime smoke coverage.
- Run scoped game and player tests, including player tests with
  `search-diagnostics`. Run scoped native and WASI Clippy for the affected
  packages and player configurations, `make rust-fmt`, `make wasm-check`,
  the diagnostic WASI build, and `make runner-e2e`. Run `git diff --check`
  and `./tools/workflow-lint.sh --mode=pre-push`.
