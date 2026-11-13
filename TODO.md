# ToDo

## Backlog

### Features

- Press any key during game over reset countdown to stay on the board
- Improve the syncing of the FEN text input with the en passant control
  - More FEN input menu tests
    - Invalid en passant file
    - Invalid en passant rank
    - Changing en passant rank to other color (should update side to move)
  - A typed square with a valid file and an invalid rank has its rank corrected
  - A typed square with neither part valid makes the whole FEN invalid
  - Current preference: an invalid file with a valid rank also makes the whole FEN invalid
  - Undecided: whether the side to move or the rank wins when a typed FEN has them disagree
    - Investigate comparing against the last valid state to determine which wins (the one that changed)

### Bugs

- Fix the promotions of the engine (found by reading the code, not reproduced)
  - `stockfish_update` always passes `None` as the promotion of the engine's move, so an engine pawn that reaches the back rank would open the promoter
  - `parse_bestmove` drops the piece type of the promotion from a move such as `a7a8q`
- Do not panic on a `bestmove (none)` response
  - Stockfish sends it for a position without a legal move, and `SfProtocol::advance` panics on it when the search is to make its best move
  - The game only asks for the best move while the game is not over, so it takes the response of a search sent through the debug inspector to arrive while the game waits for its own search (not reproduced)
- Evaluate a loaded position (seen in a temporary test with the engine)
  - Stockfish is only asked to search a position when a move has been made, so the eval bar does not show the evaluation of a loaded position until the first move
- Update the installed Stockfish when the bundled one changes (found by reading the code and comparing the two files)
  - `ensure_stockfish_executable` only writes the bundled executable when the config directory has none, so an installed copy is never replaced
- Ensure automatic game over
  - Draws:
    - Dead position:
      - Bare kings
      - Insufficient material: `KBk` or `KNk` (and opposites), `KBkb` with same-color bishops
      - Trapped kings (wall of pawns)

### Internal

- Switch from the `chess` crate to `shakmaty`
  - Rename struct to match `shakmaty`: "role" instead of "piece type", "piece" instead of "piece meta"
  - Is there any benefit to redefining `CastleRights`?
  - Make better use of move counts in `shakmaty::Setup`?
- Refactor any `On<LoadGame>` logic into separate plugins

## Notes

| Name                    | Winner | FEN                                                                    | Next Move(s)
| ----------------------- | ------ | ---------------------------------------------------------------------- | -------------
| Default                 |        | `rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1`             |
| Castles                 |        | `r3k2r/ppp1bppp/n2qp2n/3p1b2/3P1B2/N2QP2N/PPP1BPPP/R3K2R w KQkq - 0 1` | `O-O(-O)`
| Bishop Wins             | W      | `r4bkr/ppp3pp/2n1b3/3Bp3/8/8/PPPP1PPP/RNB1K2R w KQ - 0 1`              | `Bxe6#`
| Queen Wins              | W      | `r1b2r1k/1p1n2b1/1np1pN1p/p7/3P4/qP2B3/2Q2PPP/2RR2K1 w - - 0 1`        | `Qh7#`
| Queen Wins              | B      | `2k5/ppp2p2/7q/6p1/2Nb1p2/1B3Kn1/PP2Q1P1/8 b - - 0 1`                  | `qh5#`
| Knight Wins             | B      | `8/8/P7/8/8/7k/7p/4n2K b - - 0 1`                                      | `nd3, a7, nf2#`
| Scholar's Mate          | W      | `r1bqkb1r/pppp1ppp/2n2n2/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w KQkq - 0 4`  | `Qxf7#`
| Stalemate               | W      | `8/8/8/8/8/4K3/5Q2/7k w - - 0 1`                                       | `K*`
| Stalemate               | W      | `8/8/8/2K4k/8/4N3/6R1/8 w - - 0 1`                                     | `Nf5`
| Draw: 3-move repetition | †      | `8/5Q1k/6pp/8/8/8/1K6/8 b - - 0 1`                                     | (`kh8, Qf8, kh7, Qf7`) x2
| Draw: 50-move rule      | †      | `8/5k2/3p4/1p1Pp2p/pP2Pp1P/P4P1K/8/8 b - - 99 50`                      | `k*`
| Promotion               |        | `8/3P4/8/2K5/5k2/8/4p3/8 w - - 0 1`                                    | `d8=Q`
| Promotion + Capture     |        | `4n3/3P4/8/2K5/5k2/8/4p3/3N4 w - - 0 1`                                | `dxe8=Q`
| Promotion to Knight     |        | `7k/7p/7B/8/8/8/2K1p1Q1/8 w - - 0 1`                                   | `*, e2e1n`
