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
    pub fen: Option<(Chess, u8, u16)>,
}

/// Parse the given FEN argument as a board and its move counts, or return the message of the error
/// when it does not parse or its position cannot become a board.
fn parse_fen_arg(fen: &str) -> Result<(Chess, u8, u16), String> {
    parse_fen(fen).map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use clap::error::ErrorKind;

    use crate::game::board::parse_board;

    use super::*;

    #[test]
    fn parses_fen_argument() {
        let fen = "r3k2r/8/8/8/4P3/8/8/R3K2R b Kq - 5 10";

        let cli_args = CliArgs::try_parse_from(["gambit", fen]).unwrap();

        assert_eq!(Some((parse_board(fen).unwrap(), 5, 10)), cli_args.fen);
    }

    #[test]
    fn rejects_invalid_fen_argument() {
        let cases = [
            ("not a FEN", "garbage"),
            ("no move counts", "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq -"),
            ("no kings", "8/8/8/8/8/8/8/8 w - - 0 1"),
        ];

        for (case, fen) in cases {
            let error = CliArgs::try_parse_from(["gambit", fen]).unwrap_err();

            assert_eq!(ErrorKind::ValueValidation, error.kind(), "case: {case}");
        }
    }
}
