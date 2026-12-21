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

## Turn Contract

- `legal_action_hint.legal_actions` is the authoritative player-side move set.
- When `legal_actions` is empty, the player must respond with `pass`.
- When `legal_actions` is non-empty, the player must not respond with `pass`.
- The player must return one explicit action for every `turn` request. Forced
  pass turns are not silent skips.
- If the player has one or more legal moves and returns an illegal action or
  times out, the game-master path is expected to treat that result as an
  immediate loss for the player.

## Robustness On Inconsistent Turn Payloads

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

The Rust mainline player must exceed the Phase 1 fixture bots by applying
non-trivial move selection logic that combines:

- legal-move simulation on the current visible board
- corner preference
- corner-adjacent risk penalties when the corner is still empty
- mobility pressure on the opponent
- edge and disc-balance heuristics as tie-break support

A shallow search is acceptable for Phase 2 as long as it is deterministic and
clearly more selective than the fixture bots.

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
- Runner-based verification must execute the player through its cached
  `wasm-wasi` artifact rather than through a native subprocess fallback.

### Offline Board Compatibility

One offline player test checks a bounded, named corpus against the Arena
game master and frozen results from a pinned Reversi Adventure revision.
It checks standard and official XOT starts, midgames, and endgames,
including corner and edge captures, multi-direction flips, forced passes,
exhaustion with empty squares, last-square completion, draws, and wipeouts.

- The private test adapter represents Black and White as disjoint 64-bit
  masks in row-major order from a1 (bit 0) to h8 (bit 63). It rejects
  malformed boards and out-of-range coordinates. Captures cannot wrap
  across an edge.
- For well-formed turns, legal placements for both colors, active-side
  flips and placement successors must agree with the references. Illegal
  placements and voluntary passes leave the state unchanged.
- The harness supplies the acting color and consecutive pass count
  explicitly. Arena switches sides after each accepted action, advances
  the turn by one, and resets the pass count after a placement. A full
  board ends immediately. A non-full exhausted board ends only after two
  consecutive explicit passes. The harness compares Adventure's next
  playable side or terminal outcome after accounting for those passes.
- Disc counts include occupied squares only. Signed disc differences use
  own minus opponent, and normal winners follow the final raw counts.
  Completed states have no actor and accept no further actions.
- With consistent visible state and hints, repeated player calls on each
  active fixture must return the exact action captured from the pinned
  Arena player, including explicit passes.

The adapter and frozen corpus are compiled only for tests. Ordinary player
builds and tests require no Adventure checkout or fixture generation.
