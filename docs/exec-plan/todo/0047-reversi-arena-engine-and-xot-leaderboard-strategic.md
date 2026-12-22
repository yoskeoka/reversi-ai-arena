# reversi-arena-engine-and-xot-leaderboard-strategic

> **Execution**: Use `/execute-task` to implement this plan. After implementation is complete, use `/review-task` to prepare and create the PR.

Addresses: N/A

## Objective and completion boundary

Make Reversi Adventure's default Strategic board evaluator the Arena Rust
reference player's evaluator for all supported rulesets. Copy the default
profile and preserve the source arithmetic, feature definitions, and
occupancy-based phase lookup. Complete the port when the Arena evaluator
matches pinned Adventure scores for the same board and evaluation color
and the player passes the existing WASI limits through the runner.

Use the existing Arena search and game rules. Its root diagnostics report
raw Strategic values. Final-disc-margin calibration and seeded near-best
selection remain follow-ups in
[roadmap 0041](0041-reversi-arena-engine-and-xot-leaderboard-roadmap.md).

## Source and integration points

Pin Adventure revision `74d4f44b47cbac3bddc9337f83210ab5534d2be9`.

- `rust/reversi-ai/src/eval/strategic.rs:119–346` implements the legacy
  board terms and the weighted extended terms in
  `StrategicEvaluator::evaluate`. Preserve integer operations and their
  order, including corner normalization, stability counting, mobility,
  parity, and the late piece-count cutoff.
- `rust/reversi-ai/src/eval/strategic_features.rs:54–70,163–239` and its
  helpers define the extended board terms. Copy the static evaluation
  path and adapt its board access to Arena. The default profile has zero
  candidate-move coefficients in all 12 rows, so the default evaluator
  applies entirely through static board scoring. Candidate-adjusted
  search, user-selectable profiles, and source-only explanation APIs are
  outside this port.
- `rust/reversi-ai/src/eval/strategic_profile.rs:189–195,385–391`
  loads the bundled default and computes the five-placement phase from
  occupancy. The file loaded by the source constructor is
  `models/strategic/default-0074-v2.json`. Copy that file verbatim as
  the single source of Arena weights. Use the profile throughout each
  search without reparsing it at each evaluated leaf.
- Arena `66cd58e97478e225c33caa82a3482d1c7fbe946d`,
  `players/rust-reference/src/lib.rs:454–475,560–585` evaluates depth-zero
  and terminal leaves using a fixed root player color. Pass that color
  through the adapter for both leaf types. The Arena game master still
  computes the match result and actual stone counts.
- `players/rust-reference/src/board.rs:5–109` defines the tested a1-bit-0
  row-major mapping. Use that mapping for any translated board masks.
  `players/rust-reference/tests/data/board-cases.json` supplies saved
  Arena states. `players/rust-reference/src/search_tests.rs:493–665` covers
  the exhaustive root-score and injected-clock checks.
  `e2e/reversi-runner/src/lib.rs:131–170` exercises the packaged WASI
  player. [PR #123](https://github.com/yoskeoka/reversi-ai-arena/pull/123)
  records the pinned-runner saved-turn methodology.

## Observable contract

The default WASI player and the `search-diagnostics` build evaluate each
leaf with the pinned Strategic default profile from the root player's
color. An explicit pass leaves the board occupancy and phase unchanged.
The diagnostic `root_scores` array reports the depth-limited minimax
values in raw Strategic units. Retain the schema, coordinate order,
complete-iteration publication, and coordinate-first ties.

The Arena player keeps its legal-action interface and pass and deadline
fallbacks. The implementation continues to use the 700 ms search budget,
1,000 ms turn limit, and 64-page guest cap. The Arena build uses local
sources and the bundled profile.

## Change map and order

1. (MODIFY) `docs/specs/reversi-ai-player.md`. Specify the default
   evaluator, pinned profile, diagnostic units, and verification contract
   before modifying the player.
2. (NEW) `players/rust-reference/src/strategic.rs` and
   `players/rust-reference/data/default-0074-v2.json`. Import the default
   static board evaluation and profile with source provenance. Adapt board
   access or use private feature modules where it keeps the copied scoring
   code readable. (MODIFY) `players/rust-reference/src/lib.rs` to call the
   evaluator in the normal leaf path and remove legacy scoring helpers that
   lose their callers. Update the crate manifest and lockfile only if the
   local profile loader needs a dependency.
3. (NEW) `players/rust-reference/tests/data/strategic-scores.json`.
   Freeze the source-oracle revision, inputs, and expected scores.
   (MODIFY) `players/rust-reference/src/search_tests.rs` to verify score
   parity and use the new evaluator in existing search equivalence checks.
   Source-oracle fixture generation and the independent runner preparation
   can proceed alongside the port.
4. (MODIFY) roadmap 0041 during execution with the port result, resource
   observations, and remaining score calibration. (DELETE) this child plan
   after verification and implementation PR preparation.

## Verification

- Generate expected scores by calling the pinned Adventure
  `StrategicEvaluator::new().evaluate` directly. Compare them exactly
  in Arena for both colors across the saved boards and at least one
  legally reached board in each of the 12 profile phases. Include Standard
  and XOT starts, corners and adjacent squares, a forced-pass board and a
  terminal board. Include boards immediately before and after a phase
  boundary and the late piece-count cutoff. Record the source revision and
  profile digest with the fixture.
- Reuse the exhaustive minimax checks for all legal root moves and both
  builds. Assert old heuristic scores only in fixtures that use the frozen
  legacy baseline. Where tests use literal scores from the former evaluator,
  preserve the underlying search regression with expectations derived from
  the new independent oracle or a fixed test evaluator. Verify deadline
  interruption, coordinate-first ties, and the first-legal/pass paths.
- Compare both diagnostic builds on the same 18 saved inputs as PR #123,
  with the same guest limit and host. Record completed depth, stop reason,
  fallbacks and wall time, since an evaluator can change both the cost and
  order of search. Run one color-swapped baseline-versus-Strategic match
  pair per supported ruleset through runner
  `212839f537274d8874a2e29afc2bb292cd842dd0`, using the same seed
  `reversi-release` and game bundle within each pair. Require legal accepted
  turns within the current limits, no in-play failures or forfeits, and a
  complete match record. Report wall time, peak host RSS, outcomes, and
  artifact digests. Record post-match acknowledgement behavior separately
  if it reproduces. These six games are runtime smoke coverage.
- Run scoped player tests and Clippy with and without `search-diagnostics`
  on native, scoped WASI library and binary Clippy for both configurations,
  `make rust-fmt`, `make wasm-check`, the diagnostic WASI build, and
  `make runner-e2e`. Run `git diff --check` and
  `./tools/workflow-lint.sh --mode=pre-push`.
