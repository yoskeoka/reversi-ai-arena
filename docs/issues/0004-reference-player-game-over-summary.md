# Reference player exits during the Arena game-over notification

The Rust WASI reference player exits with code 1 after the final accepted
action when Arena Runner v0.3.0 sends `game_over`. Both seats emit the
following diagnostic.

```text
decode game_over request: malformed payload: missing field `black`
```

The runner records a `runtime_exited` event for the notification and reports
the same exit again when closing each session. The match result and replay
have already been determined.

## Reproduction

Package the frozen Reversi AI Arena baseline
`d2a4ca7ced0b8cebeb66e692a91393b4e827e360` with
`tools/release-packager/package.sh dev <output-dir>`. Run the resulting game
bundle and two copies of the reference AI bundle with Arena Runner
`212839f537274d8874a2e29afc2bb292cd842dd0` (v0.3.0). Use `--ruleset standard`,
`--rng-seed reversi-release`, `--log-output stdout`, and `--match-timeout 1m`.
Inspect the `runtime_diagnostic`, `runtime_exited`, and
`session_shutdown_failed` events after the final `turn_result`. The same
failure occurs on both XOT rulesets and with the pruning candidate.

## Payload mismatch

Arena's `shutdownSessions` sends its final match result as
`GameOverParams.summary`. The Reversi game master returns a
`MatchResult` with `placements` from `current_result`. The reference
player decodes the same field as `GameSummary`, which requires integer
`black` and `white` disc counts. The decoder reports the missing field
before the player can acknowledge the notification.

A follow-up should define the payload the reference player accepts from
supported runners and verify successful game-over acknowledgement on both
seats with a packaged WASI match. Check the acknowledgement events as well
as the final match summary.
