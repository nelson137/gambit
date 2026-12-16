use std::{collections::HashMap, error::Error, str::FromStr};

use bevy::prelude::*;
use shakmaty::{
    CastlingMode, Chess, EnPassantMode, Move, Position as _, PositionError, Setup, fen::Fen,
    uci::UciMove, zobrist::Zobrist64,
};

use crate::game::LoadGame;

use super::{PieceColor, PieceMeta, PieceType, Square};

#[derive(Resource)]
pub struct BoardState {
    board: Chess,
    piece_state_counters: HashMap<u64, u8>,
}

impl Default for BoardState {
    fn default() -> Self {
        Self::new(Chess::default())
    }
}

impl BoardState {
    /// Return the state of a game that starts from the given board, which is the first occurrence
    /// of its position in the game.
    pub fn new(board: Chess) -> Self {
        let mut board_state = Self { board, piece_state_counters: HashMap::with_capacity(300) };
        board_state.count_position();
        board_state
    }
}

/// Parse the given FEN as a board, or return an error when the FEN does not parse or its position
/// cannot become a board.
///
/// Ignore surrounding whitespace, and take `default` as the FEN of the starting position.
pub fn parse_fen(fen: &str) -> Result<Chess, Box<dyn Error>> {
    let fen = fen.trim();

    if fen == "default" {
        return Ok(Chess::default());
    }

    parse_board(fen)
}

/// Parse the position of the given FEN as a board, or return an error when the FEN does not parse
/// or its position cannot become a board.
///
/// The board holds the move counts of the FEN. A move count that is missing is defaulted.
pub fn parse_board(fen: &str) -> Result<Chess, Box<dyn Error>> {
    Ok(board_from_setup(Fen::from_str(fen)?.into_setup())?)
}

/// Convert the given setup to a board, or return an error when it cannot become one.
///
/// The conversion fails when any of these hold:
///
/// - A color does not have exactly one king.
/// - The opponent of the side to move is in check.
/// - A color has a castle right without its king and its rook on their home squares.
/// - A pawn is on the first or the last rank.
///
/// These do not fail:
///
/// - An en passant square with no pawn to capture: the board drops it.
/// - More pieces of a color than its pawns can promote to.
/// - A check that no move can produce.
pub fn board_from_setup(setup: Setup) -> Result<Chess, Box<PositionError<Chess>>> {
    setup
        .position(CastlingMode::Standard)
        .or_else(PositionError::ignore_invalid_ep_square)
        .or_else(PositionError::ignore_too_much_material)
        .map_err(Box::new)
}

pub(super) fn set_board_on_load_game(load_game: On<LoadGame>, mut board_state: ResMut<BoardState>) {
    board_state.set_board(&load_game.board);
}

//==================================================
// Getters, setters, and delegates
//==================================================

impl BoardState {
    //------------------------------
    // State
    //------------------------------

    #[cfg(feature = "stockfish-player")]
    pub fn fen(&self) -> String {
        Fen::from_position(&self.board, EnPassantMode::Legal).to_string()
    }

    pub fn side_to_move(&self) -> PieceColor {
        self.board.turn().into()
    }

    pub fn king_square(&self, color: PieceColor) -> Square {
        let square = self.board.board().king_of(color.0);
        square.unwrap_or_else(|| panic!("Failed to find the {color} king on the board")).into()
    }

    pub fn move_is_valid(&self, source: Square, dest: Square) -> bool {
        self.legal_move(source, dest).is_some()
    }

    /// Return a legal move from `from_sq` to `to_sq`, or `None` when the board has none.
    ///
    /// A pawn has one legal move to the last rank for each piece type that it can promote to.
    /// Return the first of them.
    fn legal_move(&self, from_sq: Square, to_sq: Square) -> Option<Move> {
        let moves = self.board.legal_moves();
        moves.iter().copied().find(|&m| m.from() == Some(from_sq.0) && self.move_dest(m) == to_sq)
    }

    /// Return the square that the moved piece of the given move lands on.
    ///
    /// The square of a castle is the one that the king lands on, where `Move::to` is the square of
    /// the rook that it castles with.
    fn move_dest(&self, mov: Move) -> Square {
        match mov.castling_side() {
            Some(side) => side.king_to(self.board.turn()).into(),
            None => mov.to().into(),
        }
    }

    //------------------------------
    // Board
    //------------------------------

    pub fn board(&self) -> &Chess {
        &self.board
    }

    /// Set the board to the given one, which holds its own move counts, and restart the repetition
    /// counts.
    ///
    /// The repetition counts belong to one game, so the positions of the earlier game no longer
    /// count toward a three-fold repetition. The given board is the first occurrence of its
    /// position in the new game.
    pub fn set_board(&mut self, board: &Chess) {
        self.board.clone_from(board);

        self.piece_state_counters.clear();
        self.count_position();
    }
}

//==================================================
// Core game logic
//==================================================

impl BoardState {
    //------------------------------
    // Status
    //------------------------------

    /// Return the way that the game is over, or `None` while it is still going.
    pub fn game_over(&self) -> Option<GameOverKind> {
        if self.board.is_checkmate() {
            Some(GameOverKind::Checkmate)
        } else if self.board.is_stalemate() {
            Some(GameOverKind::Draw(DrawReason::Stalemate))
        } else if self.is_game_over_50_moves() {
            Some(GameOverKind::Draw(DrawReason::FiftyMoves))
        } else if self.is_game_over_repetition() {
            Some(GameOverKind::Draw(DrawReason::Repetition))
        } else {
            None
        }
    }

    /// Internal helper. **Only to be used by `Self::game_over`**.
    fn is_game_over_50_moves(&self) -> bool {
        self.board.halfmoves() >= 100
    }

    /// Internal helper. **Only to be used by `Self::game_over`**.
    fn is_game_over_repetition(&self) -> bool {
        self.piece_state_counters.values().copied().any(|count| count >= 3)
    }

    //------------------------------
    // Move
    //------------------------------

    /// Return the squares that the piece on the given square can legally move to, as a pair of the
    /// moves and the captures, in that order.
    ///
    /// A square is a capture when it holds a piece of the opponent, and a move otherwise, so the
    /// square of an en passant capture is a move. Both lists are empty when the given square does
    /// not hold a piece of the side to move.
    #[must_use]
    pub fn calculate_valid_moves(&self, source: Square) -> (Vec<Square>, Vec<Square>) {
        let legal_moves = self.board.legal_moves();
        let mut moves = Vec::with_capacity(legal_moves.len());
        let mut captures = Vec::with_capacity(legal_moves.len());

        for &mov in &legal_moves {
            if mov.from() != Some(source.0) {
                continue;
            }
            if mov.is_capture() && !mov.is_en_passant() {
                captures.push(self.move_dest(mov));
            } else {
                moves.push(self.move_dest(mov));
            }
        }

        (moves, captures)
    }

    pub fn make_board_move(
        &mut self,
        from_sq: Square,
        to_sq: Square,
        promotion: Option<PieceType>,
    ) {
        let mov =
            UciMove::Normal { from: from_sq.0, to: to_sq.0, promotion: promotion.map(|p| p.0) }
                .to_move(&self.board)
                .unwrap_or_else(|err| {
                    panic!("Failed to make board move from {from_sq} to {to_sq}: {err}")
                });
        self.board.play_unchecked(mov);

        self.count_position();
    }

    /// Count one occurrence of the board's position toward a three-fold repetition.
    fn count_position(&mut self) {
        let hash = self.board.zobrist_hash::<Zobrist64>(EnPassantMode::Legal).0;
        *self.piece_state_counters.entry(hash).or_default() += 1;
    }

    /// Return what the legal move from `from_sq` to `to_sq` does besides taking its piece to
    /// `to_sq`, or `None` when the board has no legal move from `from_sq` to `to_sq`.
    ///
    /// The destination of a castle is the square that the king lands on. A pawn has one legal move
    /// to the last rank for each piece type that it can promote to, and all of them produce the
    /// same description.
    pub fn describe_move(&self, from_sq: Square, to_sq: Square) -> Option<MoveDescription> {
        let mov = self.legal_move(from_sq, to_sq)?;

        let captured_sq = match mov {
            Move::EnPassant { from, to } => Some(Square::from_coords(from.rank(), to.file())),
            _ if mov.is_capture() => Some(mov.to().into()),
            _ => None,
        };
        // `Move::to` is the square of the rook that a castle moves.
        let castle_rook_move = mov
            .castling_side()
            .map(|side| (mov.to().into(), side.rook_to(self.board.turn()).into()));

        Some(MoveDescription { captured_sq, castle_rook_move, is_promotion: mov.is_promotion() })
    }
}

/// What a legal move does besides taking its piece to the destination.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MoveDescription {
    /// The square of the piece that the move captures.
    ///
    /// The square is the destination of the move, except for an en passant capture. That one takes
    /// the pawn that is one square behind the destination, as seen from the color that moves.
    pub captured_sq: Option<Square>,
    /// The squares that the rook moves from and to when the move is a castle, in that order.
    pub castle_rook_move: Option<(Square, Square)>,
    /// Whether the move takes a pawn to the last rank, where the pawn promotes.
    pub is_promotion: bool,
}

/// The way that a game is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameOverKind {
    Checkmate,
    Draw(DrawReason),
}

/// The reason that a game is a draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawReason {
    Stalemate,
    FiftyMoves,
    Repetition,
}

/// The castle rights of one color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CastleRights {
    NoRights,
    KingSide,
    QueenSide,
    Both,
}

impl CastleRights {
    /// Return the castle rights that hold the kingside right when `kingside` is `true`, and the
    /// queenside right when `queenside` is `true`.
    pub fn new(kingside: bool, queenside: bool) -> Self {
        match (kingside, queenside) {
            (false, false) => Self::NoRights,
            (true, false) => Self::KingSide,
            (false, true) => Self::QueenSide,
            (true, true) => Self::Both,
        }
    }

    pub fn has_kingside(self) -> bool {
        matches!(self, Self::KingSide | Self::Both)
    }

    pub fn has_queenside(self) -> bool {
        matches!(self, Self::QueenSide | Self::Both)
    }

    /// Return the letters of a FEN for these castle rights when given the color that has them.
    ///
    /// The letters are `K` and `Q` for White, and `k` and `q` for Black, kingside first. A right
    /// that is missing has no letter, so `NoRights` produces an empty string.
    pub fn to_fen_letters(self, color: shakmaty::Color) -> &'static str {
        match (color, self) {
            (_, Self::NoRights) => "",
            (shakmaty::Color::White, Self::KingSide) => "K",
            (shakmaty::Color::White, Self::QueenSide) => "Q",
            (shakmaty::Color::White, Self::Both) => "KQ",
            (shakmaty::Color::Black, Self::KingSide) => "k",
            (shakmaty::Color::Black, Self::QueenSide) => "q",
            (shakmaty::Color::Black, Self::Both) => "kq",
        }
    }
}

pub trait ChessBoardExts {
    fn get_piece_meta(&self, square: Square) -> Option<PieceMeta>;
}

impl ChessBoardExts for Chess {
    fn get_piece_meta(&self, square: Square) -> Option<PieceMeta> {
        let piece = self.board().piece_at(square.0)?;
        Some(PieceMeta::new(PieceColor(piece.color), PieceType(piece.role)))
    }
}

#[allow(dead_code)]
pub trait ChessBoardExtsDebug {
    #[cfg(debug_assertions)]
    fn to_pretty_string(&self) -> String;

    #[cfg(debug_assertions)]
    fn log(&self) {
        let pretty = self.to_pretty_string();
        for line in pretty.lines() {
            info!("{line}");
        }
    }
}

#[cfg(debug_assertions)]
impl ChessBoardExtsDebug for shakmaty::Bitboard {
    fn to_pretty_string(&self) -> String {
        let output = String::with_capacity(127);
        shakmaty::Square::ALL.chunks(8).rev().flatten().copied().fold(output, |mut acc, sq| {
            if !acc.is_empty() && sq.to_usize().is_multiple_of(8) {
                acc.push('\n');
            }

            acc.push(if self.contains(sq) { 'X' } else { '.' });

            if !(sq.to_usize() + 1).is_multiple_of(8) {
                acc.push(' ');
            }

            acc
        })
    }
}

#[cfg(debug_assertions)]
impl ChessBoardExtsDebug for Chess {
    fn to_pretty_string(&self) -> String {
        self.board().to_pretty_string()
    }
}

#[cfg(debug_assertions)]
impl ChessBoardExtsDebug for shakmaty::Board {
    fn to_pretty_string(&self) -> String {
        let output = String::with_capacity(127);
        shakmaty::Square::ALL.chunks(8).rev().flatten().copied().fold(output, |mut acc, sq| {
            let sq_char = self.piece_at(sq).map_or('.', shakmaty::Piece::char);

            if !acc.is_empty() && sq.to_usize().is_multiple_of(8) {
                acc.push('\n');
            }

            acc.push(sq_char);

            if !(sq.to_usize() + 1).is_multiple_of(8) {
                acc.push(' ');
            }

            acc
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Knight moves that return both players to the position that they start from.
    const KNIGHT_ROUND_TRIP: [(Square, Square); 4] = [
        (Square::G1, Square::F3),
        (Square::G8, Square::F6),
        (Square::F3, Square::G1),
        (Square::F6, Square::G8),
    ];

    fn build_board_state(fen: &str) -> BoardState {
        BoardState::new(parse_fen(fen).unwrap())
    }

    mod describe_move {
        use super::*;

        #[test]
        fn is_none_when_move_is_not_legal() {
            let board_state = build_board_state("4k3/8/8/8/8/8/4P3/4K3 w - - 0 1");
            let cases = [
                ("no piece on the source", Square::A1, Square::A2),
                ("destination that the piece cannot reach", Square::E2, Square::E5),
                ("piece of the side that does not move", Square::E8, Square::E7),
            ];

            for (case, from_sq, to_sq) in cases {
                assert_eq!(None, board_state.describe_move(from_sq, to_sq), "case: {case}");
            }
        }

        #[test]
        fn move_to_empty_square_changes_no_other_piece() {
            let board_state = build_board_state("4k3/8/8/8/8/8/4P3/4K3 w - - 0 1");

            let description = board_state.describe_move(Square::E2, Square::E4);

            assert_eq!(Some(MoveDescription::default()), description);
        }

        #[test]
        fn capture_takes_piece_on_destination() {
            let board_state = build_board_state("3rk3/8/8/8/8/8/8/3QK3 w - - 0 1");

            let description = board_state.describe_move(Square::D1, Square::D8);

            let expected = MoveDescription { captured_sq: Some(Square::D8), ..default() };
            assert_eq!(Some(expected), description);
        }

        #[test]
        fn en_passant_takes_pawn_behind_destination() {
            let cases = [
                ("white", "4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 2", Square::E5, Square::D6, Square::D5),
                ("black", "4k3/8/8/8/3pP3/8/8/4K3 b - e3 0 1", Square::D4, Square::E3, Square::E4),
            ];

            for (case, fen, from_sq, to_sq, expected_sq) in cases {
                let board_state = build_board_state(fen);

                let description = board_state.describe_move(from_sq, to_sq);

                let expected = MoveDescription { captured_sq: Some(expected_sq), ..default() };
                assert_eq!(Some(expected), description, "case: {case}");
            }
        }

        #[test]
        fn en_passant_square_after_double_push_is_captured_en_passant() {
            let mut board_state = build_board_state("k7/3p4/8/2P5/8/8/8/K7 b - - 0 1");
            board_state.make_board_move(Square::D7, Square::D5, None);

            let description = board_state.describe_move(Square::C5, Square::D6);

            let expected = MoveDescription { captured_sq: Some(Square::D5), ..default() };
            assert_eq!(Some(expected), description);
        }

        #[test]
        fn piece_that_lands_on_en_passant_square_captures_nothing() {
            // The knight on `e4` and the pawn on `e5` can both move to the en passant square.
            let board_state = build_board_state("4k3/8/8/3pP3/4N3/8/8/4K3 w - d6 0 2");

            let description = board_state.describe_move(Square::E4, Square::D6);

            assert_eq!(Some(MoveDescription::default()), description);
        }

        #[test]
        fn castle_moves_rook() {
            const WHITE: &str = "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1";
            const BLACK: &str = "r3k2r/8/8/8/8/8/8/R3K2R b KQkq - 0 1";
            let cases = [
                ("white kingside", WHITE, Square::E1, Square::G1, (Square::H1, Square::F1)),
                ("white queenside", WHITE, Square::E1, Square::C1, (Square::A1, Square::D1)),
                ("black kingside", BLACK, Square::E8, Square::G8, (Square::H8, Square::F8)),
                ("black queenside", BLACK, Square::E8, Square::C8, (Square::A8, Square::D8)),
            ];

            for (case, fen, from_sq, to_sq, expected_rook_move) in cases {
                let board_state = build_board_state(fen);

                let description = board_state.describe_move(from_sq, to_sq);

                let expected =
                    MoveDescription { castle_rook_move: Some(expected_rook_move), ..default() };
                assert_eq!(Some(expected), description, "case: {case}");
            }
        }

        #[test]
        fn king_step_moves_no_rook() {
            // The king has both castle rights, and steps one square toward each rook.
            let board_state = build_board_state("4k3/8/8/8/8/8/8/R3K2R w KQ - 0 1");

            for to_sq in [Square::F1, Square::D1] {
                let description = board_state.describe_move(Square::E1, to_sq);

                assert_eq!(Some(MoveDescription::default()), description, "to: {to_sq}");
            }
        }

        #[test]
        fn pawn_move_to_last_rank_is_promotion() {
            let cases = [
                ("white push", "8/P7/8/8/8/8/8/k6K w - - 0 1", Square::A7, Square::A8, None),
                (
                    "white capture",
                    "1r6/P7/8/8/8/8/8/k6K w - - 0 1",
                    Square::A7,
                    Square::B8,
                    Some(Square::B8),
                ),
                ("black push", "K6k/8/8/8/8/8/p7/8 b - - 0 1", Square::A2, Square::A1, None),
            ];

            for (case, fen, from_sq, to_sq, expected_captured_sq) in cases {
                let board_state = build_board_state(fen);

                let description = board_state.describe_move(from_sq, to_sq);

                let expected = MoveDescription {
                    captured_sq: expected_captured_sq,
                    is_promotion: true,
                    ..default()
                };
                assert_eq!(Some(expected), description, "case: {case}");
            }
        }

        #[test]
        fn piece_move_along_last_rank_is_not_promotion() {
            let board_state = build_board_state("Q7/8/8/8/8/8/1k6/7K w - - 0 1");

            let description = board_state.describe_move(Square::A8, Square::B8);

            assert_eq!(Some(MoveDescription::default()), description);
        }
    }

    #[test]
    fn castle_rights_to_fen_letters() {
        use shakmaty::Color::{Black, White};

        // The castle rights, the color that has them, then the letters they produce.
        let cases = [
            (CastleRights::NoRights, White, ""),
            (CastleRights::KingSide, White, "K"),
            (CastleRights::QueenSide, White, "Q"),
            (CastleRights::Both, White, "KQ"),
            (CastleRights::NoRights, Black, ""),
            (CastleRights::KingSide, Black, "k"),
            (CastleRights::QueenSide, Black, "q"),
            (CastleRights::Both, Black, "kq"),
        ];

        for (rights, color, expected) in cases {
            assert_eq!(expected, rights.to_fen_letters(color), "{rights:?} of {color:?}");
        }
    }

    mod new {
        use super::*;

        #[test]
        fn counts_given_board_as_first_occurrence() {
            let mut board_state = BoardState::new(Chess::default());

            for (from_sq, to_sq) in KNIGHT_ROUND_TRIP {
                board_state.make_board_move(from_sq, to_sq, None);
            }
            assert_eq!(None, board_state.game_over());
            for (from_sq, to_sq) in KNIGHT_ROUND_TRIP {
                board_state.make_board_move(from_sq, to_sq, None);
            }
            let expected = Some(GameOverKind::Draw(DrawReason::Repetition));
            assert_eq!(expected, board_state.game_over());
        }
    }

    mod set_board {
        use super::*;

        #[test]
        fn restarts_repetition_counts() {
            let mut board_state = build_board_state("default");
            for (from_sq, to_sq) in KNIGHT_ROUND_TRIP {
                board_state.make_board_move(from_sq, to_sq, None);
            }

            board_state.set_board(&Chess::default());

            // The round trip is the second occurrence of the starting position in the new game. It
            // would be the third if the two of the earlier game still counted.
            for (from_sq, to_sq) in KNIGHT_ROUND_TRIP {
                board_state.make_board_move(from_sq, to_sq, None);
            }
            assert_eq!(None, board_state.game_over());
        }

        #[test]
        fn counts_given_board_as_first_occurrence() {
            // The board state starts from another position, so only `set_board` can count the
            // starting position.
            let mut board_state = build_board_state("4k3/8/8/8/8/8/8/4K3 w - - 0 1");

            board_state.set_board(&Chess::default());

            for (from_sq, to_sq) in KNIGHT_ROUND_TRIP {
                board_state.make_board_move(from_sq, to_sq, None);
            }
            assert_eq!(None, board_state.game_over());
            for (from_sq, to_sq) in KNIGHT_ROUND_TRIP {
                board_state.make_board_move(from_sq, to_sq, None);
            }
            let expected = Some(GameOverKind::Draw(DrawReason::Repetition));
            assert_eq!(expected, board_state.game_over());
        }
    }

    mod game_over {
        use super::*;

        #[test]
        fn is_checkmate_when_side_to_move_is_mated() {
            // The king protects the queen that gives check.
            let board_state = build_board_state("7k/6Q1/6K1/8/8/8/8/8 b - - 0 1");

            assert_eq!(Some(GameOverKind::Checkmate), board_state.game_over());
        }

        #[test]
        fn is_stalemate_when_side_to_move_has_no_move_and_no_check() {
            let board_state = build_board_state("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1");

            let expected = Some(GameOverKind::Draw(DrawReason::Stalemate));
            assert_eq!(expected, board_state.game_over());
        }

        #[test]
        fn is_fifty_move_draw_at_hundred_halfmoves() {
            let mut board_state = build_board_state("4k3/8/8/8/8/8/8/3QK3 w - - 99 50");

            board_state.make_board_move(Square::D1, Square::D2, None);

            let expected = Some(GameOverKind::Draw(DrawReason::FiftyMoves));
            assert_eq!(expected, board_state.game_over());
        }

        #[test]
        fn capture_restarts_halfmove_clock() {
            let mut board_state = build_board_state("3rk3/8/8/8/8/8/8/3QK3 w - - 99 50");

            board_state.make_board_move(Square::D1, Square::D8, None);

            assert_eq!(None, board_state.game_over());
        }

        #[test]
        fn pawn_move_restarts_halfmove_clock() {
            let mut board_state = build_board_state("4k3/8/8/8/8/8/4P3/4K3 w - - 99 50");

            board_state.make_board_move(Square::E2, Square::E3, None);

            assert_eq!(None, board_state.game_over());
        }
    }

    mod board_from_setup {
        use crate::game::consts;

        use super::*;

        #[test]
        fn accepts_position_with_valid_kings() {
            let cases = [
                consts::DEFAULT_FEN,
                "r3k2r/8/8/8/4P3/8/8/R3K2R b Kq - 5 10",
                // White is in check, which a board only allows with White to move.
                "4k3/8/8/8/4r3/8/8/4K3 w - - 0 1",
            ];

            for fen in cases {
                let setup = Fen::from_str(fen).unwrap().into_setup();

                assert!(board_from_setup(setup).is_ok(), "FEN: {fen:?}");
            }
        }

        #[test]
        fn rejects_position_without_king() {
            let cases = [
                ("no kings", "8/8/8/8/8/8/8/8 w - - 0 1"),
                ("no white king, white to move", "4k3/8/8/8/8/8/8/8 w - - 0 1"),
                ("no black king, black to move", "8/8/8/8/8/8/8/4K3 b - - 0 1"),
                ("no white king, black to move", "4k3/8/8/8/8/8/8/8 b - - 0 1"),
            ];

            for (case, fen) in cases {
                let setup = Fen::from_str(fen).unwrap().into_setup();

                assert!(board_from_setup(setup).is_err(), "case: {case}");
            }
        }

        #[test]
        fn rejects_position_with_extra_king() {
            let cases = [
                ("two white kings", "4k3/8/8/8/8/8/8/2K1K3 w - - 0 1"),
                ("two black kings", "2k1k3/8/8/8/8/8/8/4K3 w - - 0 1"),
                ("two white kings, black to move", "4k3/8/8/8/4K3/8/8/4K3 b - - 0 1"),
                ("two kings of each color", "4k3/4K3/8/8/8/8/4k3/4K3 w - - 0 1"),
            ];

            for (case, fen) in cases {
                let setup = Fen::from_str(fen).unwrap().into_setup();

                assert!(board_from_setup(setup).is_err(), "case: {case}");
            }
        }
    }
}
