# Reversi AI Player

## Purpose

This specification defines the Phase 2 mainline AI-player surface for
`reversi-ai-arena`.

The owner of this surface is `players/rust-reference/`. It must remain a local
consumer of the Reversi game and protocol crates while shipping through the
`wasm-wasi` runtime path used by `ai-arena`.

## Runtime Contract

- The mainline Reversi AI-player is a Rust program compiled for
  `wasm32-wasip1`.
- The sidecar manifest must declare:
  - `runtime.kind = wasm-wasi`
  - `runtime.module = ./reversi-rust-reference-player.wasm`
  - `runtime.args = ["./reversi-rust-reference-player.wasm"]`
  - `runtime.memory_limit_pages = 64` unless a future ruleset changes the
    budget explicitly
- The player must use the `stdio-jsonrpc-ndjson` transport contract and emit
  only JSON-RPC responses on `stdout`.
- Official delivery is the immutable `rust-reference-ai.wasm` bundle module;
  its technical `ai_id` is independent of a user-visible bot name.

## Match Completion Contract

- A `game_over` request carries `match_id`, `final_visible_state`,
  `summary`, and `shutdown_after_ms`.
- `final_visible_state` uses the Reversi visible-state type, including disc
  counts in `scores`. The runner forwards the game master's `current_result`
  as `summary`, with a `placements` array of `player_id` and integer `place`
  entries.
- For a valid request, the player replies with the same JSON-RPC ID and
  `result: {"ack":true}`. Malformed payloads follow the existing transport
  decode failure handling.

## Turn Contract

- `legal_action_hint.legal_actions` is the authoritative player-side move set.
- When `legal_actions` is empty, the player must respond with `pass`.
- When `legal_actions` is non-empty, the player must not respond with `pass`.
- The player must return one explicit action for every `turn` request. Forced
  pass turns are not silent skips.
- If the player has one or more legal moves and returns an illegal action or
  times out, the game-master path is expected to treat that result as an
  immediate loss for the player.

## Robustness on inconsistent turn payloads

- There is no separate Reversi-specific repair protocol for malformed JSON-RPC
  turn messages beyond normal transport decode failure.
- After a turn request has decoded successfully, the player must treat
  `visible_state.current_player`, `visible_state.legal_actions`, and
  `legal_action_hint.legal_actions` as potentially inconsistent fields rather
  than as an all-or-nothing trusted bundle.
- The player must not panic when those fields disagree.
- If the decoded turn payload is internally inconsistent, the player should
  reconstruct the legal move set it believes from the visible board and choose
  the best action from that believed legal set.
- If the player cannot justify any placement from the visible board, it may
  fall back to `pass` as its own believed legal response, even though the game
  master may later reject that action.

## Decision Quality Bar

Phase 2 is not satisfied by a first-legal or scripted completion bot.

For every supported ruleset, the Rust mainline player simulates legal
moves and evaluates leaves from the root player's color using the default
Strategic evaluator from Reversi Adventure revision
`74d4f44b47cbac3bddc9337f83210ab5534d2be9`. The locally bundled
`default-0074-v2.json` profile supplies the phase weights. The phase is
selected in five-placement buckets from the occupied square count. Phase 1
covers up to eight occupied squares, and phase 12 covers 59 or more. An explicit pass keeps the phase.
Terminal leaves use the same board evaluator. The game master still
decides match results and reports disc counts.

The game master gives the player 1,000 ms to respond. The player starts a
700 ms monotonic search budget at turn dispatch before decoding the typed
parameters.

Search starts at depth one and goes up to twice the number of empty squares
plus two plies. Each placement or explicit pass uses one ply. The player
evaluates a finished game immediately.

The player returns the result of its deepest completed iteration. An iteration
must finish before the soft deadline to supply a result.

If no iteration finishes, the player places at the smallest legal row and
column. When the believed legal set is empty, the player returns a pass
without searching.

At a given completed depth, the same turn input returns the same action
independently of earlier requests. Host scheduling can affect the completed
depth. Among equally scoring placements, the player selects the smallest row,
then the smallest column.

### Opt-in root score diagnostics

With `search-diagnostics` enabled, the player searches each believed legal
placement with a full window and reports one `reversi-search` line on stderr
per turn. The line includes the turn number, completed depth, search visits,
stop reason (`horizon`, `deadline`, or `pass`), and `root_scores`. The
`root_scores` field is a compact JSON array of objects with zero-based
`row` and `col` and a signed integer `score`. Each believed legal
placement appears once, ordered by row and then column.

A score is the exact minimax value at the reported depth from the root
player's perspective, in raw units of the pinned Strategic evaluator. The
depth includes the root placement, and each subsequent placement or explicit
pass uses one ply. Raw scores
require calibration before use as disc margins or in percentage-based move
selection.

The depth, score list, and coordinate-first maximum come from the same
iteration and become available together after its final deadline check. If
a deeper iteration is interrupted, the player reports the previous completed
iteration. If the first iteration is interrupted or the player must pass,
the depth is zero and the array is empty. The normal first-legal or pass
action is used in those cases. Stdout still carries only JSON-RPC responses.
The default build uses its ordinary root search and emits no search
diagnostics.

## Fixture Ownership

- `players/rust-reference/` owns the WASM module and its sidecar manifest shape.
- `e2e/reversi-runner/` owns helper code that builds, caches, and exposes the
  WASM fixture paths consumed by runner-based tests.
- `players/fixture-bots/` remains the local subprocess verification surface for
  deterministic scripted opponents and invalid-action fixtures.
- `players/go-reference/` remains optional and subordinate. It is not required
  for Phase 2 completion if the Rust WASM lane already covers the intended
  runner path.

## Verification Expectations

- Rust unit tests must cover deterministic move selection behavior.
- Player tests must prove:
  - pass is emitted only when `legal_actions` is empty
  - a legal placement is chosen when one or more legal moves exist
  - the heuristic path prefers a clearly stronger move in at least one
    representative board state
- Player protocol tests must decode the runner's terminal payload, verify the
  acknowledgement and its request ID, and reject a malformed summary.
- Root score diagnostics must match exhaustive minimax for every placement
  on the saved active boards at depth one and the former scheduled depth,
  plus a bounded deeper sample with both colors, forced-pass descendants,
  and terminal leaves. Compare lists with and without the transposition
  table. Controlled clocks must verify that an interrupted iteration
  cannot replace the last completed list or leak scores into another turn.
- Runner-based verification must execute the player through its cached
  `wasm-wasi` artifact rather than through a native subprocess fallback.
  Verify diagnostic actions and reported depths on saved turns and
  exercise accepted decisions for all supported rulesets within the turn
  and memory limits.

### Offline Strategic score compatibility

Compare exact signed scores for both colors with saved outputs from the
pinned Adventure evaluator. The fixture records the source revision and
profile digest. It covers the saved Arena boards, legally reached positions
in all twelve phases, Standard and XOT starts, corner and adjacent squares,
forced pass and terminal positions, and positions on either side of phase
and late piece-count boundaries.

### Offline board compatibility

One offline test checks a fixed set of named boards against the Arena game
master and saved results from a fixed Reversi Adventure commit.

The set spans standard and XOT starts, midgames, and endgames. It includes
corner and edge captures, flips in more than one direction, forced passes,
full boards, draws, and wipeouts.

- The test adapter uses one 64-bit mask per color. Square order starts at
  a1 (bit 0) and goes row by row to h8 (bit 63). The masks cannot overlap.
  The adapter rejects a board of the wrong size or a square off the board.
  Captures cannot wrap around an edge.
- The test checks legal moves for both colors. For the side to move, it
  checks which discs flip and the board after each move. An illegal move
  or a pass when a move is legal leaves the board and turn as they were.
- The test supplies the side to move and the pass count. Each accepted
  action adds one to the turn number. Arena switches sides unless play
  ends. A placement resets the pass count.
- A full board ends play at once. On a board with empty squares and no
  legal moves for either side, the second pass ends play. The test runs
  Arena's explicit passes before it compares the side to move or the
  outcome with Adventure.
- Scores count discs on the board. For each side, the signed score is its
  count minus the other side's count. These counts also decide the result
  of a normal game. When play ends, no side can act.
- A separate search test uses matching state and hints for each active
  board. With search depth fixed at the former two- or three-ply schedule, the player must
  agree with exhaustive minimax using Strategic scores, or pass on a
  forced-pass position. Controlled-clock search tests verify
  repeatability at the same completed depth and both deadline fallbacks.

The player builds and tests run with the files in this repository.
