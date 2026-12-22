# reversi-arena-engine-and-xot-leaderboard-root-scores

> **Execution**: Use `/execute-task` to implement this plan. After implementation is complete, use `/review-task` to prepare and create the PR.

Addresses: N/A

## Objective and completion boundary

Give developers a WASI diagnostic that reports a comparable score for every
legal root placement at the deepest fully scored iteration. This supplies the
search prerequisite in [roadmap 0041](0041-reversi-arena-engine-and-xot-leaderboard-roadmap.md)
for Strategic evaluation and seeded near-best selection. Complete the work when
an exhaustive oracle verifies every reported score and a bounded WASI comparison
shows how collecting them affects reached depth and resource use. The release
build continues to select moves through the current search path. Evaluator
features and weights, final-score calibration, seeded selection, and a dedicated
exact endgame solver remain separate roadmap work.

## Existing behavior and references

Use Arena baseline `142af27c8bd5885f2e7170d05df77d08d0183301` (PR #121).
In `players/rust-reference/src/lib.rs:290–329`, `Search::deepen` commits
one best move and `Search::best_move` searches later candidates with the
incumbent as alpha. A rejected candidate can return the incumbent as an upper
bound even when its exact score is lower. Reusing those values could include
inferior moves in a future near-best pool. The saved false-tie case returns
`-1` for g6 under a root cutoff, while exhaustive minimax gives g6 `-29`.

- `lib.rs:96–147,186–204` sets up the turn budget, believed legal set, and
  diagnostic output. `src/main.rs:46–56` starts the clock before typed turn
  decoding and sends the action response.
- `lib.rs:331–463` handles bound-aware table reuse, pass plies, and the
  existing evaluator. The evaluation uses one fixed root player throughout.
  `src/transposition.rs:58–75,94–116` controls cutoffs and bounded writes.
- `players/rust-reference/src/search_tests.rs:236–468` contains the
  false-tie regression, exhaustive minimax comparison, and controlled-clock
  interruption checks. Extend those checks and reuse the saved active corpus.
- Reversi Adventure `e46a2487a939e533941fe8e1c162c299631d93fd`,
  `rust/reversi-ai/src/search/negascout.rs:38–125`, provides a reference
  for full-window candidate analysis and complete-iteration publication.
  Reuse the approach with Arena's root perspective and explicit pass rules.

## Proposed diagnostic contract

In the existing opt-in `search-diagnostics` build, each turn reports the root
score list through stderr alongside the completed depth, visit count and stop
reason. Each entry identifies the placement by row and column and carries a
signed integer in current raw evaluator units. List each believed legal
placement once in row/column order. A score is the exact minimax value for
that depth and the frozen Arena evaluator, including on a terminal leaf. These
units cannot be used as disc margins or with the roadmap's ten-percent rule.

Each root placement consumes one ply. Internal placements and explicit passes
also consume one ply. Within an iteration, evaluate every placement with a full
window at the child root and reuse the existing internal alpha-beta search and
turn-local table. Publish the depth, full list, and coordinate-first maximum as
one result only after the final deadline check. If a deeper iteration is
interrupted, report the previous completed result. A forced pass or interruption
before the first completion has no scores and retains the existing pass or
first-legal fallback. Stdout continues to carry the ordinary JSON-RPC action.

Full windows give a direct oracle check and a baseline for the cost of collecting
all scores. Searching first with the incumbent window and widening rejected
candidates can repeat work while still requiring all scores to finish. Defer
that optimization and release activation until the matched-input measurements
show which budget trade-offs matter.

## Change map and order

1. (MODIFY) `docs/specs/reversi-ai-player.md` (Decision Quality Bar and
   Verification Expectations). Define the opt-in output, score meaning,
   coordinate order and deadline behavior before implementation.
2. (MODIFY) `players/rust-reference/src/lib.rs`. Introduce diagnostic
   root-score collection and complete-iteration publication using the current
   search, evaluator and stderr path. Keep score collection outside the default
   build. Keep the 700 ms soft deadline, 1,000 ms turn limit and 64-page WASI
   cap. Retain the production tie rule and both fallback actions.
3. (MODIFY) `players/rust-reference/src/search_tests.rs`. Extend the frozen
   oracle and injected-clock cases once the diagnostic result shape is defined.
   Corpus and pinned-runner preparation can proceed alongside the implementation.
4. (MODIFY) `docs/exec-plan/todo/0041-reversi-arena-engine-and-xot-leaderboard-roadmap.md`
   during execution. Replace the child-plan link with a completion record
   covering verification and the measured depth cost. (DELETE) this child plan after verification and PR
   preparation.

## Verification

- At depths 1 and the former two-/three-ply schedule, compare every legal
  root score with the exhaustive oracle on the saved placement corpus.
  Repeat on a bounded deeper sample covering both colors, a forced-pass
  descendant, and terminal leaves. Compare table-on and table-off lists,
  the maximum and its coordinate-first action. The false-tie regression must
  show the earlier bound and the actual lower score as distinct values.
- Inject a deadline before depth 1, during a deeper iteration's final
  candidate, and at its final deadline check. Verify that only complete
  lists are reported, with no stale scores leaking into a subsequent turn.
  Check forced pass and inconsistent hints through the existing turn entry
  point. Validate stderr fields and one valid stdout action per request.
- Compare baseline `search-diagnostics` against the scored build with
  the same runner revision as #121
  (`212839f537274d8874a2e29afc2bb292cd842dd0`), same WASI limits, and
  identical recorded inputs from the active board corpus. Measure visits at
  matched fixed depths and completed depth, fallbacks and turn wall time
  with the real clock. Report results per input, including interrupted and
  pass cases. Run one baseline and one candidate self-play smoke match per
  supported ruleset with seed `reversi-release`. Share the game artifact and
  report toolchain, host, artifact digests, accepted actions, maximum turn
  wall time and peak host RSS. Require legal on-time decisions with no in-play
  runner failures. Report the post-match notification issue separately if it
  reproduces. Depth loss is evidence for a later adoption decision. Live
  time-limited moves may vary with completed depth.
- Run `cargo test -p reversi-rust-reference-player` with and without
  `--features search-diagnostics`, `make rust-fmt`,
  `make rust-clippy-local CLIPPY_PACKAGES=reversi-rust-reference-player CLIPPY_ALL_TARGETS=1`,
  and scoped Clippy for `search-diagnostics` on native and WASI (WASI binary
  and library targets). Run `make wasm-check`, build the diagnostic WASI
  player with the feature enabled, and run `make runner-e2e` against the
  default build. Run `git diff --check` and
  `./tools/workflow-lint.sh --mode=pre-push`.
