use bevy::prelude::*;
use clap::Parser;
use shakmaty::Chess;

use crate::game::board::parse_fen;

pub struct CliPlugin;

impl Plugin for CliPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(CliArgs::parse());
    }
}

#[derive(Parser, Resource, Clone, Debug, Default)]
#[command(author, version, about, long_about = None)]
pub struct CliArgs {
    /// Load into game with the provided FEN
    #[arg(value_parser = parse_fen_arg)]
    pub fen: Option<Chess>,
}

/// Parse the given FEN argument as a board, or return the message of the error when it does not
/// parse or its position cannot become a board.
fn parse_fen_arg(fen: &str) -> Result<Chess, String> {
    parse_fen(fen).map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use clap::error::ErrorKind;
    use shakmaty::Position as _;

    use crate::game::board::parse_board;

    use super::*;

    #[test]
    fn parses_fen_argument() {
        let fen = "r3k2r/8/8/8/4P3/8/8/R3K2R b Kq - 5 10";

        let cli_args = CliArgs::try_parse_from(["gambit", fen]).unwrap();

        // The equality of boards ignores the move counts.
        let board = cli_args.fen.unwrap();
        assert_eq!(parse_board(fen).unwrap(), board);
        assert_eq!(5, board.halfmoves());
        assert_eq!(10, board.fullmoves().get());
    }

    #[test]
    fn defaults_move_counts_missing_from_fen_argument() {
        let fen = "r3k2r/8/8/8/4P3/8/8/R3K2R b Kq -";

        let cli_args = CliArgs::try_parse_from(["gambit", fen]).unwrap();

        let board = cli_args.fen.unwrap();
        assert_eq!(parse_board(fen).unwrap(), board);
        assert_eq!(0, board.halfmoves());
        assert_eq!(1, board.fullmoves().get());
    }

    #[test]
    fn rejects_invalid_fen_argument() {
        let cases = [
            ("not a FEN", "garbage"),
            ("move count that is not a number", "4k3/8/8/8/8/8/8/4K3 w - - 0 x"),
            ("no kings", "8/8/8/8/8/8/8/8 w - - 0 1"),
        ];

        for (case, fen) in cases {
            let error = CliArgs::try_parse_from(["gambit", fen]).unwrap_err();

            assert_eq!(ErrorKind::ValueValidation, error.kind(), "case: {case}");
        }
    }
}
