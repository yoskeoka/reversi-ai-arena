# reversi-arena-engine-and-xot-leaderboard-roadmap

> **Execution:** Do not run `/execute-task` on this parent roadmap. Review and create focused child plans in the repositories that own each change.
>
> **Parent boundary:** This plan records the current implementation gap and the intended migration sequence. It does not authorize a wholesale engine replacement or implement the viewer, tournament, or bot changes. Each child plan must define its own black-box contract, compatibility evidence, and resource limits before execution.

Addresses: N/A

`N/A - detail required before execution`: This is an intentionally non-executable cross-repository roadmap. The implementation units below must be turned into reviewed child plans before work starts.

## Purpose and completion boundary

Compare the Reversi engine and AI that `reversi-ai-arena` currently runs with the more developed implementation in `reversi-adventure`, then divide useful adaptations into small, measurable steps. The aim is to make Reversi Arena matches useful for observing real progress in the viewer while keeping the game master and platform contracts stable.

This parent is complete when the implementation differences, evidence limits, child-plan boundaries, and unresolved product choices are reviewed. It does not mean that the bot is stronger, XOT Large has a public leaderboard, the viewer polls live matches, or the local replay-fixture issue is resolved.

Both implementations share Reversi ancestry and have different board representations, search APIs, runtime limits, and evaluator score semantics. Each child plan names the source revision and the behavior it uses.

## Current implementation comparison

| Area | `reversi-ai-arena` | `reversi-adventure` | Migration status and implication |
| --- | --- | --- | --- |
| Rules and board | The game master uses `MatchState` and an 8×8 array in `games/reversi/src/engine.rs`. It owns legal actions, forced passes, and terminal rules. | The AI engine uses a bitboard representation and its own move-generation/search types. | Keep the Arena game-master contract authoritative. First define and verify an AI-side board adapter; do not replace game-master rules as part of an AI port. |
| Search | `players/rust-reference/src/lib.rs::choose_action` uses fixed-root alpha-beta with iterative deepening, a 700 ms soft deadline, and a per-turn transposition table. It orders internal moves by cached hint and corner preference and samples from coordinate-ordered near-best root moves. | `rust/reversi-ai/src/search/` has Negascout, iterative deepening, transposition tables, successor-aware move ordering, and a separate exact endgame solver. | Search has the clearest near-term porting opportunity, but the mechanisms should be introduced in independently measurable steps under WASI time and memory limits. |
| Evaluation | The Arena reference player scores leaves with Adventure’s pinned default Strategic board evaluator and bundled v2 profile. | `StrategicEvaluator` supports the v2 profile with 24 features across 12 five-move intervals. | Plan 0047 verified exact score parity and Arena WASI limits. Unit 5 uses the latest completed raw Strategic score for each candidate. |
| Strategic evidence | There is no Arena match evidence establishing the current bot as a useful strength baseline. | The source repository has phase-specific ablations and feature trials. The 0073 ablation includes both harmful and potentially helpful removals; follow-up trials 0075–0077 do not establish a general strength gain. Earlier full-profile screening was inconclusive. | Use the Adventure default evaluation as the Arena reference implementation. Independent matches are needed for any claim about a gain in Arena playing strength. |
| Search performance evidence | WASM execution limits are part of the game artifact contract. | The accepted search series reduced host wall time by 59.2% for heuristic depth 12 and 79.1% for exact 16-empty workloads, with all 80 paired results matching on outcome, score, principal variation, depth, and exactness. CPU time and peak RSS were not measured. | Strong evidence for a semantics-preserving source optimization, but not a WASM speed or memory guarantee. Re-measure after each adapted step in the Arena target runtime. |
| Rulesets | `Ruleset::ALL` and both game/AI manifests already include `standard-xot-large` and `standard-xot-small`. | XOT source data and selection work exist in Adventure. | XOT Large game support is already present. The remaining request is a separate fixed competition/ranking scope and an operational way to keep it populated, not a new ruleset implementation. |
| Competition and viewer | The Reversi repository owns its bot and viewer; `ai-arena` owns platform ranking and public state. | Adventure is a reference for AI behavior and experiments, not a required shared library. | Keep repository ownership boundaries. A public leaderboard, operator ranking, match generation, and viewer polling are separate platform/product choices and need separate child plans. |

### Evidence references

- `reversi-ai-arena/docs/specs/reversi-ai-player.md` and `docs/specs/submittable-artifacts.md` define the current WASI player and supported rulesets.
- `reversi-adventure/rust/reversi-ai/src/search/` and `rust/reversi-ai/src/eval/strategic.rs` are the source implementation areas; `docs/references/reversi-ai-search-performance-0020-closeout.md` records the accepted host comparison and its limits.
- `reversi-adventure/docs/references/strategic-genetic-optimization.md` records the feature experiments and independent-result limits. In particular, the 0073 ablations include both directions of evidence; the 0075–0077 trials do not support adopting a general profile improvement.
- `ai-arena/docs/specs/platform-service-ranking-lifecycle.md` defines ranking snapshots by game, exact game version, and ruleset. The current read surface is operator-facing; a public leaderboard surface is not established by that contract.
- `ai-arena/docs/specs/platform-service-match-request-scheduling.md` describes individual match requests, not recurring tournament batches or brackets.

## Child-plan sequence

Child plans are created from the latest `main` of the repository that owns the change. They may proceed independently where the dependencies below allow it.

Unit 1 was completed in PR #116, which added the offline adapter and differential
corpus. Unit 2 implemented fixed-depth alpha-beta. The exhaustive and pruned
searches agreed on exact best scores and actions across the paired corpus.
Leaf evaluations fell from 245 to 133 at depth 2 and from 22 to 19 at depth 3.
All nine WASI match pairs agreed on the opening, full action sequence, final
board, scores, and result. Both builds completed every decision under the
1,000 ms deadline and 64-page WASI cap. The shared post-match notification
failure is tracked in `docs/issues/0004-reference-player-game-over-summary.md`.
Unit 3 added iterative deepening and a per-turn 2,048-slot table. At matched
depths, the saved-board searches agreed on exact scores and actions with the
exhaustive oracle. A pinned-runner sample of nine baseline and nine candidate
matches shared the same starts. The candidate returned 501 accepted actions,
with maximum observed turn wall time of 736.851 ms under the 800 ms sample
limit and no in-play errors or forfeits. The diagnostic build exceeded the
former scheduled depth on all 163 placements across the three preliminary
matches. Plan 0044 and its runtime and replay evidence are available through
the implementation PR and Git history.

Unit 3a implemented opt-in root scores in plan 0045. Every sampled root
score agreed with exhaustive minimax at the matched depth, including
forced-pass descendants and terminal leaves. On the same 18 saved WASI
inputs, 10 placement roots reached the baseline depth, two lost one ply,
one lost two plies, and five inputs passed in both builds. Neither build
fell back to its first legal placement in the live-clock sample. Across
the corpus, cumulative visits through depth four increased from 4,174 to
6,832. One self-play match per build and ruleset yielded 338 accepted
actions in total with no in-play runner failures. The scored build's
maximum observed turn wall time was 704.554 ms. The experiment measures
scoring cost with the frozen evaluator. See the implementation PR and Git
history for the per-input measurements and runtime evidence.

Unit 4a completed the Strategic port in plan 0047. On 48 Arena and legally
replayed positions, all 96 color-specific scores matched Adventure revision
`74d4f44b47cbac3bddc9337f83210ab5534d2be9`. The diagnostic builds were
compared on 18 saved WASI turns under the same 64-page guest cap. Strategic
matched the former evaluator's depth on ten placements and reached one
more ply on three. Both builds passed on five inputs and completed at least
one iteration for every live placement.

A color-swapped match pair per ruleset produced 338 accepted turns across
Standard, XOT Large, and XOT Small. The maximum turn wall time was
716.179 ms, and peak host runner RSS ranged from 33,356 to 37,104 KiB.
All six matches completed without in-play errors or forfeits. The
post-match acknowledgement decode failure reproduced and remains tracked in
`docs/issues/0004-reference-player-game-over-summary.md`. Strategic won all
six runtime smoke games on the fixed seed. Playing strength still requires
independent evidence across more starts.

| Order | Owning repository | Child-plan unit | Completion evidence |
| --- | --- | --- | --- |
| 0 | `ai-arena` | Advance `ai-arena/docs/issues/0122-phase8-reversi-public-replay-fixture-contract.md`: define and publish the versioned public replay/final-state fixture pair and its anonymous endpoint compatibility check. Keep the platform payload opaque and Reversi decoding in the game repository. | A fixture generated from public game-master transport is consumed by the viewer contract check; private `record.json` and `history.json` are not inputs. |
| 1 | `reversi-ai-arena` | Define an AI-facing board adapter and differential correctness corpus between Arena rules and the selected Adventure source behavior. | Legal moves, pass handling, terminal detection, and score conversion agree on the bounded corpus before search changes are measured. |
| 2 | `reversi-ai-arena` | Port a first search improvement with the current evaluator held fixed, beginning with alpha-beta/Negascout-compatible pruning and explicit move ordering. | Same-position output and completed-depth evidence, plus WASI time/memory measurements under the registered runtime budget. |
| 3 | `reversi-ai-arena` | Add iterative deepening and a transposition table as a separately reviewable step; assess the exact endgame solver in its own follow-up if its resource profile warrants it. | Legal fallback at the soft deadline, deterministic choices at a given completed depth, table lifecycle correctness, and target-runtime bounds. Exact search is not assumed to fit merely because native results did. |
| 3a | `reversi-ai-arena` | Completed in plan 0045. Measure comparable root-move scores in an opt-in diagnostic build with the former Arena evaluator. | Exhaustive score agreement, complete-iteration publication, and the matched WASI cost comparison recorded above. |
| 4a | `reversi-ai-arena` | Completed in plan 0047. Adventure’s default Strategic board evaluator and profile are the Arena reference player default. | Exact score parity with the pinned Adventure source and accepted WASI decisions within the Arena runtime limits. |
| 5 | `reversi-ai-arena` | Completed in plan 0048. The reference player samples using each candidate’s latest completed raw Strategic score. | A reproducible draw among scored legal placements within 10% of the best available score, with per-candidate depth and accepted WASI decisions within the Arena runtime limits. |
| 6 | `ai-arena` with `reversi-ai-arena` as game owner | Operate separate Standard and XOT Large competitions. Reuse the existing XOT Large artifact/ruleset and platform ruleset-scoped ranking; define how recurring match batches are created and whether the requested second leaderboard is operator-facing or public. | Each competition has one fixed ruleset, separate ranking scope, documented bot roster and match-generation policy, and no per-match ruleset switching. |
| 7 | `reversi-ai-arena` and `ai-arena` | Connect the viewer to the public in-progress state polling contract and demonstrate it with generated matches after the fixture and polling contracts are ready. | Browser-visible turn progression from public exported state, terminal stop behavior, and a bounded polling/load record. This does not imply an event stream. |

## Near-best selection

At decision time, a scored legal placement is eligible when
`10 * (best - candidate) <= abs(best)` in raw Strategic units. The best
value and each candidate value come from the latest completed score
available for each move, and depths can differ. The
[AI player spec](../../specs/reversi-ai-player.md) defines the seed,
search schedule, deadline, and diagnostic records.

Plan 0048 compared both diagnostic builds on the 18 saved WASI turns
from PR #127 under the 64-page guest cap. Both scored all legal roots on
13 placement turns and passed on five. The candidate used mixed depths
on six turns. Maximum measured response time was 704.570 ms for the
baseline and 704.809 ms for the candidate. Injected expiry verified 13
first-legal fallbacks and five passes.

Six color-swapped smoke games used the same game bundle and opening seed
for each pair. Standard, XOT Large, and XOT Small recorded 120, 105, and
106 accepted turns respectively. The maximum observed response time across
both players was 749.611 ms, and host runner peak RSS was 36,780 to
38,904 KiB. All six completed with zero in-play failures or forfeits. Of
165 candidate turns, 162 sampled placements and three passed. All legal
roots had a score on each placement. Of the placements, 114 used mixed
depths, 37 had multiple eligible moves, and nine selected a move below the
highest score. The largest selected gap was 18 raw points. These games
serve as runtime smoke coverage. The known post-match decode failure
remains tracked in `docs/issues/0004-reference-player-game-over-summary.md`.

## XOT Large competition boundary

`standard-xot-large` is already a declared Reversi ruleset in the game and AI bundles. The new work should therefore focus on match production and ranking presentation. `ai-arena` already partitions ranking snapshots by exact game ID, game version, and ruleset version, but its existing contracts do not establish a public leaderboard UI/API or recurring tournament scheduling.

Before implementation, the child plan must choose between an operator-only XOT Large ranking and a public second leaderboard, and state who starts match batches, how the participating bot versions are frozen, and how each ruleset's results are interpreted. Standard and XOT Large remain separate fixed competitions.

## Viewer and local fixture issue relationship

`ai-arena/docs/issues/0122-phase8-reversi-public-replay-fixture-contract.md` concerns the shared terminal replay/final-state fixture boundary. It is useful for verifying the viewer's replay decoder, but it does not block engine adaptation, near-best selection, or creation of ranking scopes. Finish that fixture contract before calling the viewer's replay path verified. The in-progress polling integration is a separate consumer of the public latest-state contract; live match visibility must not be inferred from a terminal fixture alone.

## Dependencies and ordering

```text
AI board adapter and correctness corpus
  └──> staged search changes ──> comparable root-move scores
                                  └──> StrategicEvaluator adaptation ──> near-best move selection

existing XOT Large ruleset ──> separate XOT Large match generation/ranking

local replay-fixture contract ──> viewer replay verification
public latest-state polling ──> viewer live progression ──> polling evidence
```

Search and ranking work can proceed independently after the parent is reviewed. Viewer validation depends on the relevant public-state and fixture contracts, but it does not gate bot or ranking implementation. Event streaming is outside this roadmap; reconsider it only from measured polling evidence.

## Non-goals

- Replacing the Arena game master or creating a shared live library with `reversi-adventure`.
- Importing every source search optimization, Strategic feature, coefficient, or opening policy at once.
- Treating faster native search, feature exposure, or completed experiments as proof of stronger Arena play.
- Implementing a public leaderboard, recurring tournament service, viewer polling, event streaming, or completing the local replay-fixture issue within this parent-plan change.
- Combining Standard and XOT Large into one ranking or changing ruleset between matches in a competition.

## Parent-plan review criteria

- The implementation matrix distinguishes current code, source evidence, adaptation work, and claims that still need Arena measurement.
- Each child plan has one owning repository, a bounded change, a prerequisite, and observable correctness/strength/resource evidence.
- The near-best rule uses the latest available Strategic score for each candidate and has a reviewed deadline and sampling contract.
- XOT Large is treated as existing game support with a separate tournament/ranking scope.
- The local replay-fixture issue and viewer polling are connected to the replay demonstration without becoming prerequisites for engine or ranking work.

## Change map and verification

- `(NEW) docs/exec-plan/todo/0041-reversi-arena-engine-and-xot-leaderboard-roadmap.md` — this intentional parent roadmap.
- Black-box spec changes: N/A for this parent-plan PR because it changes no runtime behavior. Each implementation child must update its owning repository's observable contract before code.
- Structural verification: `git diff --check`, `./tools/workflow-lint.sh --mode=pre-push`, and review that the cited files/symbols and cross-repository boundaries match the current main branches.
