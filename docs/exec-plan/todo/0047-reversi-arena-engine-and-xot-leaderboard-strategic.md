# reversi-arena-engine-and-xot-leaderboard-strategic

> **Execution**: Use `/execute-task` to implement this plan. After implementation is complete, use `/review-task` to prepare and create the PR.

Addresses: N/A

## Objective and completion boundary

Run the first Arena-specific Strategic evaluator trial from
[roadmap 0041](0041-reversi-arena-engine-and-xot-leaderboard-roadmap.md).
A developer can build a WASI reference player that adds one midgame feature
and compare it with the frozen Arena evaluator in the same runner. Complete
the trial when the feature, complete root scores, and resource bounds have
been verified and the paired match outcomes are recorded, including an
inconclusive or negative result.

Production adoption requires a separate reviewed decision. A follow-up
calibration plan must define and validate how depth-limited scores relate to
Arena final disc margins before Unit 5 uses a percentage or one-disc band.
The trial outputs raw Arena evaluator units.

## Evidence and proposed trial

| Candidate | Why consider it | What the trial would measure |
| --- | --- | --- |
| Midgame `frontier` | This single feature counts discs exposed to neighboring empty squares. Adventure's +10 card at placements 16–35 scored 66.5% in a 51-card exploratory sweep. Its +1 card at those placements scored 55.5% (95% pair interval 48.5–62.5%). | A distinct, inexpensive hypothesis with observed move changes. Neither result validates an Arena coefficient or establishes Arena strength. |
| Midgame `potential_mobility` | The +1 card scored 9/20 in its Standard pilot. It counts empty squares next to opposing discs, which can capture mobility beyond currently legal moves. | Tests a different definition whose effect can overlap Arena's existing mobility term. |
| Full Strategic v2 profile | It supplies phase-specific weights and more features. | Measures the aggregate effect, which makes speed and move changes difficult to attribute and introduces more runtime and score-scale variables. |

Propose one preregistered `frontier` candidate at +10 **Arena points** per
net frontier disc. Arena assigns 15 points to one net legal move and 100 to
one net corner. Ten points puts the proposed single-disc frontier increment
below either of these increments. Review the weight and phase range in this
plan. Freeze them before generating any trial outcomes. In a position with
three opponent frontier discs and one own frontier disc, the adjustment is
+20. Swapping the evaluation color changes the adjustment to −20. A
position with equal counts or outside the phase window has zero adjustment.

## Existing behavior and references

- Arena baseline `66cd58e97478e225c33caa82a3482d1c7fbe946d`.
  `players/rust-reference/src/lib.rs:162–211` dispatches a turn and its
  diagnostics. Lines 405–451 publish a completed root iteration. Lines
  454–475 use one fixed root color on depth-zero and terminal leaves. Lines
  560–585 define the frozen heuristic. The parity term is
  color-independent, so only the new feature difference must change sign
  when the evaluation color changes.
- `players/rust-reference/src/lib.rs:865–869` and
  `players/rust-reference/src/board.rs:5–109` define the test-only
  bit-mask adapter. `players/rust-reference/tests/data/board-cases.json`
  and `src/search_tests.rs:493–665` supply saved turns, exhaustive
  root-score comparisons, and deadline checks.
- Adventure reference `74d4f44b47cbac3bddc9337f83210ab5534d2be9`.
  `rust/reversi-ai/src/eval/strategic_features.rs:58–65,163–182` defines
  the masked eight-neighbor count and sign.
  `rust/reversi-ai/src/eval/strategic_profile.rs:385–391` maps board
  occupancy to the next placement. See
  `docs/references/strategic-genetic-optimization.md:179–187,270–276,293–302`
  for the historical cards and their evidence limits. The Arena build
  depends only on files in Arena.
- `e2e/reversi-runner/src/lib.rs:131–170` runs the actual WASI player.
  [PR #123](https://github.com/yoskeoka/reversi-ai-arena/pull/123) records
  the saved-input replay and pinned-runner comparison. The baseline and
  candidate in this trial each use the same root-search mode within each
  comparison because collecting full-window scores can itself change depth.

## Proposed observable contract

An opt-in `strategic-frontier-trial` Cargo feature adds the adjustment only
to nonterminal evaluated leaves with 19–38 occupied squares inclusive.
This corresponds to the next placement index 16–35 including XOT placements
already present on the board. Explicit passes do not change the phase.

Count each occupied square once when at least one edge- or corner-adjacent
square is empty. Adjacency stays inside the board. The feature value is
opponent count minus root-color count. Add ten times this value to the
current evaluator and keep the terminal evaluator in existing raw units.
The default build and official bundle use the current evaluator.

The trial works with the ordinary root search and optionally with
`search-diagnostics`. In the diagnostic build, `root_scores` retains its
schema, ordering, fixed-root perspective, and complete-iteration contract.
The score describes the selected build's evaluator. Matches and reports
identify that evaluator by build features and artifact digest. The trial
keeps coordinate-first ties, forced pass, first-legal fallback, the
700 ms search budget, 1,000 ms turn limit, and 64-page guest cap.

## Change map and order

1. (MODIFY) `docs/specs/reversi-ai-player.md` under Decision Quality Bar
   and Verification Expectations. Specify the feature build and score
   semantics before coding.
2. (MODIFY) `players/rust-reference/Cargo.toml` and
   `players/rust-reference/src/lib.rs`. Add the feature and implement
   frontier counting on the Arena board in the leaf evaluator. Keep
   game-master rules, search traversal, and artifact packager out of scope.
3. (MODIFY) `players/rust-reference/src/search_tests.rs`. Test the
   contribution independently of search, then compare complete root
   iterations using the existing exhaustive oracle. Runner and fixture
   preparation can proceed alongside the player change once the build
   configurations are defined.
4. (MODIFY) roadmap 0041 during execution with the trial result, budget
   evidence, and remaining calibration and adoption decisions. (DELETE)
   this child plan after verification and PR preparation.

## Verification

- Assert hand-counted contributions for diagonal-only contact, repeated
  exposure of one disc, board-edge wrap traps, equal counts, and swapped
  colors. Exercise occupied counts 18, 19, 38, and 39, a forced pass
  within the window, a terminal leaf inside it, and a saved XOT start.
  Outside the active window or at a terminal leaf the candidate and
  baseline must agree at the evaluator. Keep the frozen default tests.
- With `search-diagnostics` in both builds, compare full root sets at
  depths 1 and the former two-/three-ply schedule with exhaustive minimax
  for the corresponding evaluator using the saved corpus. Include a
  position with an active contribution and one with a forced-pass
  descendant. Preserve the table and injected-deadline checks.
- Replay the same 18 active inputs as PR #123 in both diagnostic WASI
  builds. Report per-input fixed-depth visits and live-clock completed
  depth, fallback, and wall time. Measure those with the same runner and
  WASI configuration, apart from the candidate feature. Check that every
  action is legal and on time and that each diagnostic list is complete
  at its reported depth.
- Use the ordinary root search for candidate-versus-baseline matches
  with the runner at `212839f537274d8874a2e29afc2bb292cd842dd0` and one
  frozen game artifact. Run one side-swapped pair each for Standard and
  XOT Small and 12 side-swapped pairs with distinct XOT Large starts
  (28 games total). Use the same seed and verify the same opening within
  each pair. Use `reversi-frontier-trial` for Standard and XOT Small.
  For XOT Large, enumerate `reversi-frontier-trial-01` through
  `reversi-frontier-trial-64` in order, retain the first 12 seeds with
  distinct initial boards and side to move, and record the selected
  roster before scoring any games. A shortage is incomplete evidence.
  Standard repeats the same starting board and its pair is a smoke
  result.
- Keep artifact digests, seeds, starts, colors, runner revision, toolchain,
  host, time and memory configuration, final scores, and replay evidence.
  Report wins, draws, losses, points (win + half a draw), and signed
  actual disc margins by ruleset and seat. Record maximum observed
  turn wall time, peak host runner RSS, fallbacks where observed, and
  all errors. Require complete pairs, no in-play failures or forfeits,
  and accepted decisions within the current limits. Document the
  post-match acknowledgement behavior separately if it reproduces.
  Treat the outcome as a small Arena screening trial and report XOT
  Large per-pair results even when the mean is near even.
- Run scoped player tests and Clippy for the default, diagnostic, trial,
  and combined configurations on native, plus scoped WASI library and
  binary Clippy for the changed configurations. Run `make rust-fmt`,
  `make wasm-check`, builds for both trial WASI configurations, and
  `make runner-e2e` on the default build. Run `git diff --check` and
  `./tools/workflow-lint.sh --mode=pre-push`.
