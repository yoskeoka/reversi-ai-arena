# The player exits after the last move

Both WASI players exit with code 1 when Arena Runner v0.3.0 sends
`game_over`. By then the runner has the scores and all moves. The runner
logs the same exit again when it closes each player session.

```text
decode game_over request: malformed payload: missing field `black`
```

## How to reproduce

- Build the game and player from the baseline commit
  `d2a4ca7ced0b8cebeb66e692a91393b4e827e360` with
  `tools/release-packager/package.sh dev <output-dir>`.
- Use Arena Runner v0.3.0 at commit
  `212839f537274d8874a2e29afc2bb292cd842dd0`. Run the game with the same
  player bundle in both seats.
- Pass `--ruleset standard`, `--rng-seed reversi-release`,
  `--log-output stdout`, and `--match-timeout 1m`.
- Read `runtime_diagnostic` and `runtime_exited` after the last
  `turn_result`.

Both XOT rulesets show the same fault. It also occurs with the pruning
change from plan 0043.

## Why it fails

Arena sends `current_result` as the `game_over` summary. That result holds
`placements`. The player reads the summary as `GameSummary`, which needs
disc counts in `black` and `white`.

The decode fails before the player can reply.

Define which summary shape the player must accept. Check that both seats
reply to `game_over` in a match with the WASI bundles.
