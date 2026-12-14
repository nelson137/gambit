use std::{
    collections::{HashMap, hash_map::Entry},
    error::Error,
    str::FromStr,
};

use bevy::prelude::*;
use shakmaty::{
    CastlingMode, CastlingSide, Chess, EnPassantMode, Move, Position as _, PositionError, Setup,
    fen::{Fen, ParseFenError},
    uci::UciMove,
    zobrist::Zobrist64,
};

use crate::{cli::CliArgs, game::LoadGame};

use super::{PieceColor, PieceMeta, PieceType, PiecesMap, Square};

#[derive(Resource)]
pub struct BoardState {
    board: Chess,
    half_move_clock: u8,
    full_move_count: u16,
    piece_state_counters: HashMap<u64, u8>,
}

impl FromWorld for BoardState {
    fn from_world(world: &mut World) -> Self {
        let fen = world.get_resource::<CliArgs>().and_then(|cli| cli.fen.as_deref());
        let (board, half_move_clock, full_move_count) = match fen {
            Some(fen) => match parse_fen(fen) {
                Ok(data) => data,
                Err(err) => {
                    warn!("{err}");
                    warn!("Using default board");
                    (Chess::default(), 0, 1)
                }
            },
            None => (Chess::default(), 0, 1),
        };

        let mut piece_state_counters = HashMap::with_capacity(300);
        let hash = board.zobrist_hash::<Zobrist64>(EnPassantMode::Legal).0;
        *piece_state_counters.entry(hash).or_default() = 1;

        Self { board, half_move_clock, full_move_count, piece_state_counters }
    }
}

pub fn parse_fen(fen: &str) -> Result<(Chess, u8, u16), Box<dyn Error>> {
    let fen = fen.trim();

    if fen == "default" {
        return Ok((Chess::default(), 0, 1));
    }

    let board = parse_board(fen)?;

    let mut fen_iter = fen.split(' ').skip(4);
    match (fen_iter.next(), fen_iter.next()) {
        (Some(half_move_raw), Some(full_move_raw)) => Ok((
            board,
            half_move_raw.parse().map_err(|_| ParseFenError::InvalidHalfmoveClock)?,
            full_move_raw.parse().map_err(|_| ParseFenError::InvalidFullmoves)?,
        )),
        _ => Err(ParseFenError::InvalidFen.into()),
    }
}

/// Parse the position of the given FEN as a board, or return an error when the FEN does not parse
/// or its position cannot become a board.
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
    board_state.set_board(&load_game.board, load_game.half_move_clock, load_game.full_move_count);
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
        let position = shakmaty::fen::Epd::from_position(&self.board, EnPassantMode::Legal);
        let half_move = self.half_move_clock;
        let full_move = self.full_move_count;
        format!("{position} {half_move} {full_move}")
    }

    pub fn side_to_move(&self) -> PieceColor {
        self.board.turn().into()
    }

    pub fn my_castle_rights(&self) -> CastleRights {
        let castles = self.board.castles();
        let color = self.board.turn();
        CastleRights::new(
            castles.has(color, CastlingSide::KingSide),
            castles.has(color, CastlingSide::QueenSide),
        )
    }

    pub fn king_square(&self, color: PieceColor) -> Square {
        let square = self.board.board().king_of(color.0);
        square.unwrap_or_else(|| panic!("Failed to find the {color} king on the board")).into()
    }

    pub fn move_is_valid(&self, source: Square, dest: Square) -> bool {
        // Return whether any of the legal moves is from the source to the destination.
        let legal_moves = self.board.legal_moves();
        legal_moves.iter().any(|&m| m.from() == Some(source.0) && self.move_dest(m) == dest)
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

    pub fn set_board(&mut self, board: &Chess, half_move_clock: u8, full_move_count: u16) {
        self.board.clone_from(board);
        self.half_move_clock = half_move_clock;
        self.full_move_count = full_move_count;
    }
}

//==================================================
// Core game logic
//==================================================

impl BoardState {
    //------------------------------
    // Status
    //------------------------------

    pub fn game_status(&mut self) -> GameStatus {
        if self.board.is_checkmate() {
            GameStatus::GameOverCheckmate
        } else if self.board.is_stalemate() {
            GameStatus::GameOverStalemate
        } else if self.is_game_over_50_moves() {
            GameStatus::GameOver50Moves
        } else if self.is_game_over_repetition() {
            GameStatus::GameOverRepetition
        } else {
            GameStatus::Ongoing
        }
    }

    /// Internal helper. **Only to be used by `Self::game_status`**.
    fn is_game_over_50_moves(&self) -> bool {
        self.half_move_clock >= 100
    }

    /// Internal helper. **Only to be used by `Self::game_status`**.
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

        let hash = self.board.zobrist_hash::<Zobrist64>(EnPassantMode::Legal).0;
        *self.piece_state_counters.entry(hash).or_default() += 1;
    }

    pub fn inc_half_move_clock(&mut self) {
        self.half_move_clock += 1;
    }

    pub fn reset_half_move_clock(&mut self) {
        self.half_move_clock = 0;
    }

    pub fn inc_full_move_count(&mut self) {
        self.full_move_count += 1;
    }

    /// Return whether the legal move from `from_sq` to `to_sq` is an en passant capture.
    ///
    /// Return `false` when the board has no legal move from `from_sq` to `to_sq`. Only a pawn
    /// captures en passant, so the move of another piece to the en passant square is not one.
    pub fn move_is_en_passant(&self, from_sq: Square, to_sq: Square) -> bool {
        let en_passant_moves = self.board.en_passant_moves();
        en_passant_moves.iter().any(|m| m.from() == Some(from_sq.0) && m.to() == to_sq.0)
    }

    #[must_use]
    pub fn update_piece(
        &mut self,
        pieces_map: &mut PiecesMap,
        color: PieceColor,
        from_sq: Square,
        to_sq: Square,
    ) -> Option<Entity> {
        let piece = pieces_map.remove(from_sq).unwrap_or_else(|| {
            panic!("Failed to move board state piece: no piece found at source square {from_sq}")
        });

        // An en passant capture takes the pawn that is one square behind the destination of the
        // move, as seen from the given color.
        let en_passant_captured_sq =
            if self.move_is_en_passant(from_sq, to_sq) { to_sq.backward(color) } else { None };

        match en_passant_captured_sq {
            Some(captured_sq) => pieces_map.move_en_passant(to_sq, piece, captured_sq),
            None => match pieces_map.entry(to_sq) {
                // Capture
                Entry::Occupied(mut entry) => {
                    let value = entry.get_mut();
                    let old_piece = *value;
                    *value = piece;
                    Some(old_piece)
                }
                // Move
                Entry::Vacant(entry) => {
                    entry.insert(piece);
                    None
                }
            },
        }
    }
}

#[derive(Resource, Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum GameStatus {
    #[default]
    Ongoing,
    GameOverCheckmate,
    GameOverStalemate,
    GameOver50Moves,
    GameOverRepetition,
}

impl GameStatus {
    pub fn is_game_over(self) -> bool {
        matches!(
            self,
            Self::GameOverCheckmate
                | Self::GameOverStalemate
                | Self::GameOverRepetition
                | Self::GameOver50Moves
        )
    }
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
    use crate::utils::EntityRegistry as _;

    fn build_board_state(fen: &str) -> BoardState {
        let mut world = World::new();
        world.insert_resource(CliArgs { fen: Some(fen.into()) });
        world.init_resource::<BoardState>();
        world.remove_resource().unwrap()
    }

    #[test]
    fn move_is_en_passant() {
        let mut board_state = build_board_state("k7/3p4/8/2P5/8/8/8/K7 b - - 0 1");
        board_state.make_board_move(Square::D7, Square::D5, None);
        assert!(board_state.move_is_en_passant(Square::C5, Square::D6));
    }

    #[test]
    fn move_isnt_en_passant() {
        let mut board_state = build_board_state("k7/3p4/8/4N3/8/8/8/K7 b - - 0 1");
        board_state.make_board_move(Square::D7, Square::D5, None);
        assert!(!board_state.move_is_en_passant(Square::E5, Square::D6));
    }

    #[test]
    fn move_isnt_en_passant_when_knight_lands_on_en_passant_square() {
        let mut board_state = build_board_state("4k3/3p4/8/4P3/4N3/8/8/4K3 b - - 0 1");
        board_state.make_board_move(Square::D7, Square::D5, None);
        assert!(board_state.move_is_en_passant(Square::E5, Square::D6));
        assert!(!board_state.move_is_en_passant(Square::E4, Square::D6));
    }

    #[test]
    fn move_isnt_en_passant_when_there_is_no_ep() {
        let board_state = build_board_state("k7/8/8/8/8/5N2/8/K7 w - - 0 1");
        assert!(!board_state.move_is_en_passant(Square::F3, Square::G1));
    }

    #[test]
    fn update_piece_captures_en_passant() {
        let mut board_state = build_board_state("k7/3p4/8/2P5/8/8/8/K7 b - - 0 1");
        board_state.make_board_move(Square::D7, Square::D5, None);

        let mut world = World::new();
        let white_pawn = world.spawn_empty().id();
        let black_pawn = world.spawn_empty().id();
        let mut pieces_map = PiecesMap::default();
        pieces_map.insert(Square::C5, white_pawn);
        pieces_map.insert(Square::D5, black_pawn);

        let captured =
            board_state.update_piece(&mut pieces_map, PieceColor::WHITE, Square::C5, Square::D6);

        assert_eq!(Some(black_pawn), captured);
        assert_eq!(white_pawn, pieces_map.at(Square::D6));
        assert!(!pieces_map.has(Square::C5));
        assert!(!pieces_map.has(Square::D5));
    }

    #[test]
    fn update_piece_captures_nothing_when_knight_lands_on_en_passant_square() {
        let mut board_state = build_board_state("4k3/3p4/8/4P3/4N3/8/8/4K3 b - - 0 1");
        board_state.make_board_move(Square::D7, Square::D5, None);

        let mut world = World::new();
        let white_knight = world.spawn_empty().id();
        let black_pawn = world.spawn_empty().id();
        let mut pieces_map = PiecesMap::default();
        pieces_map.insert(Square::E4, white_knight);
        pieces_map.insert(Square::D5, black_pawn);

        let captured =
            board_state.update_piece(&mut pieces_map, PieceColor::WHITE, Square::E4, Square::D6);

        assert_eq!(None, captured);
        assert_eq!(white_knight, pieces_map.at(Square::D6));
        assert_eq!(black_pawn, pieces_map.at(Square::D5));
        assert!(!pieces_map.has(Square::E4));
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
