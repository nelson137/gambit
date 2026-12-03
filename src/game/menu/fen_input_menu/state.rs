use std::{
    fmt::{self, Write},
    num::ParseIntError,
    str::FromStr,
};

use bevy::prelude::*;

use crate::game::consts;

pub(super) const DEFAULT_HALFMOVE_CLOCK: u8 = 0;
pub(super) const DEFAULT_FULLMOVE_COUNT: u16 = 1;

pub(super) const MAX_HALFMOVE_CLOCK: u8 = u8::MAX;
pub(super) const MAX_FULLMOVE_COUNT: u16 = u16::MAX;

/// The state of the FEN input menu.
///
/// The state holds:
///
/// - The game position that the menu loads: the pieces, the side to move, the castle rights, the en
///   passant square, and both move counts.
/// - Whether the state is valid.
/// - The value of the FEN text input as last committed and as last checked, so that the same value
///   is not parsed twice.
///
/// The position is the one from the last valid commit of the FEN text input, or from the last
/// control edit. Uncommitted changes do not touch the position: a live check parses them, but only
/// updates whether the state is valid.
///
/// The state is valid when the last commit, live check, or control edit produced a position that
/// can become a `chess::Board`. A value that does not parse is invalid.
///
/// An invalid commit leaves the position as it was, so a control edit that follows builds on the
/// position from before that commit, not on the invalid value. A control edit always changes the
/// position, and can produce one that cannot become a board, such as a castle right without its
/// rook. The state is then invalid until a later edit or commit produces a position that can.
#[derive(Resource, Clone)]
pub struct FenInputMenuState {
    board_builder: chess::BoardBuilder,
    is_checked_fen_valid: bool,
    halfmove_clock: u8,
    fullmove_count: u16,
    /// The value of the FEN text input as of the last commit, or as last written by the menu.
    ///
    /// A commit of this value is skipped when it is also `checked_fen`.
    committed_fen: String,
    /// The value that `is_checked_fen_valid` describes.
    ///
    /// A check of this value is skipped.
    checked_fen: String,
}

/// The outcome of a commit or a check of the value of the FEN text input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FenOutcome {
    /// The value is the same as the last check or commit, so it is not parsed again.
    Unchanged,
    /// The value is parsed and is a valid FEN.
    Valid,
    /// The value is parsed and is not a valid FEN.
    Invalid,
}

impl FenOutcome {
    /// Return `Valid` when given `true`, and `Invalid` when given `false`.
    pub(super) fn from_valid(valid: bool) -> Self {
        if valid { Self::Valid } else { Self::Invalid }
    }
}

impl Default for FenInputMenuState {
    fn default() -> Self {
        Self {
            board_builder: chess::BoardBuilder::default(),
            is_checked_fen_valid: true,
            halfmove_clock: DEFAULT_HALFMOVE_CLOCK,
            fullmove_count: DEFAULT_FULLMOVE_COUNT,
            committed_fen: String::new(),
            checked_fen: String::new(),
        }
    }
}

impl fmt::Debug for FenInputMenuState {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("FenInputMenuState")
            .field("board_builder", &self.board_builder.to_string())
            .field("is_checked_fen_valid", &self.is_checked_fen_valid)
            .field("halfmove_clock", &self.halfmove_clock)
            .field("fullmove_count", &self.fullmove_count)
            .field("committed_fen", &self.committed_fen)
            .field("checked_fen", &self.checked_fen)
            .finish()
    }
}

/// Compare the position through its FEN, because `chess::BoardBuilder` has no `PartialEq`.
impl PartialEq for FenInputMenuState {
    fn eq(&self, other: &Self) -> bool {
        self.is_checked_fen_valid == other.is_checked_fen_valid
            && self.fen() == other.fen()
            && self.committed_fen == other.committed_fen
            && self.checked_fen == other.checked_fen
    }
}

impl Eq for FenInputMenuState {}

impl FenInputMenuState {
    /// Return whether the state is valid.
    ///
    /// The state is valid when the last `commit_fen`, `check_fen`, or setter produced a position
    /// that can become a `chess::Board`.
    pub(super) fn is_checked_fen_valid(&self) -> bool {
        self.is_checked_fen_valid
    }

    pub(super) fn halfmove_clock(&self) -> u8 {
        self.halfmove_clock
    }

    pub(super) fn fullmove_count(&self) -> u16 {
        self.fullmove_count
    }

    /// Return the state's position as a FEN in canonical form.
    ///
    /// The canonical form has its castle rights ordered `KQkq` and both move counts present.
    pub(super) fn fen(&self) -> String {
        let mut fen = self.board_builder.to_string();

        truncate_trailing_whitespace(&mut fen);

        // Remove the fullmove count.
        let i = fen.rfind(' ').unwrap_or(fen.len());
        fen.truncate(i);

        truncate_trailing_whitespace(&mut fen);

        // Remove the halfmove clock.
        let i = fen.rfind(' ').unwrap_or(fen.len());
        fen.truncate(i);

        truncate_trailing_whitespace(&mut fen);

        write!(&mut fen, " {} {}", self.halfmove_clock, self.fullmove_count).unwrap();

        fen
    }

    pub(super) fn side_to_move(&self) -> chess::Color {
        self.board_builder.get_side_to_move()
    }

    pub(super) fn en_passant_file(&self) -> Option<chess::File> {
        self.board_builder.get_en_passant().map(|sq| sq.get_file())
    }

    pub(super) fn castle_rights_white(&self) -> chess::CastleRights {
        self.board_builder.get_castle_rights(chess::Color::White)
    }

    pub(super) fn castle_rights_black(&self) -> chess::CastleRights {
        self.board_builder.get_castle_rights(chess::Color::Black)
    }

    /// Return the state's position as a board, or an error if it cannot become one.
    pub(super) fn try_board(&self) -> Result<chess::Board, chess::Error> {
        try_board(&self.board_builder)
    }
}

impl FenInputMenuState {
    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }

    /// Commit the value of the FEN text input and return the outcome.
    ///
    /// - `Unchanged`: leave the state alone. The value is the one that the state remembers as both
    ///   committed and checked.
    /// - `Valid`: take the position of the FEN and mark the state as valid. Default a move count
    ///   that is missing, and cap a move count that exceeds its max. Remember the state's own FEN
    ///   as committed and checked, because the menu writes it to the FEN text input in place of the
    ///   committed value.
    /// - `Invalid`: mark the state as invalid and keep its position. Remember the value as
    ///   committed and checked.
    pub(super) fn commit_fen(&mut self, fen: &str) -> FenOutcome {
        if fen == self.committed_fen && fen == self.checked_fen {
            return FenOutcome::Unchanged;
        }

        match parse_fen(fen) {
            Some((board_builder, halfmove_clock, fullmove_count)) => {
                self.board_builder = board_builder;
                self.halfmove_clock = halfmove_clock;
                self.fullmove_count = fullmove_count;
                self.is_checked_fen_valid = true;
                self.remember_own_fen();
                FenOutcome::Valid
            }
            None => {
                self.is_checked_fen_valid = false;
                self.committed_fen = fen.to_string();
                self.checked_fen = fen.to_string();
                FenOutcome::Invalid
            }
        }
    }

    /// Check the value of the FEN text input without committing it, and return the outcome.
    ///
    /// - `Unchanged`: leave the state alone. The value is the one that the state remembers as
    ///   checked.
    /// - `Valid`: mark the state as valid, and remember the value as checked.
    /// - `Invalid`: mark the state as invalid, and remember the value as checked.
    ///
    /// Leave the position alone in every case, so a valid FEN is parsed again when it is committed.
    pub(super) fn check_fen(&mut self, fen: &str) -> FenOutcome {
        if fen == self.checked_fen {
            return FenOutcome::Unchanged;
        }

        self.is_checked_fen_valid = parse_fen(fen).is_some();
        self.checked_fen = fen.to_string();

        FenOutcome::from_valid(self.is_checked_fen_valid)
    }

    /// Remember the state's own FEN as committed and checked, and return it.
    ///
    /// The menu writes that FEN to the FEN text input after every change to the position, so a
    /// commit or a check of it is `Unchanged`.
    fn remember_own_fen(&mut self) -> String {
        let fen = self.fen();
        self.committed_fen.clone_from(&fen);
        self.checked_fen.clone_from(&fen);
        fen
    }
}

// Control Edits
//
// Each setter does three things: it applies a control's change to the position, updates whether
// the state is valid, and returns the state's new FEN. Every setter updates the validity, even
// the move count setters: the state is valid when the new position can become a board, and
// invalid otherwise.
impl FenInputMenuState {
    pub(super) fn set_side_to_move(&mut self, color: chess::Color) -> String {
        self.board_builder.side_to_move(color);
        self.finish_control_edit()
    }

    pub(super) fn set_en_passant_file(&mut self, file: Option<chess::File>) -> String {
        self.board_builder.en_passant(file);
        self.finish_control_edit()
    }

    pub(super) fn add_castle_rights(
        &mut self,
        color: chess::Color,
        rights: chess::CastleRights,
    ) -> String {
        let castle_rights = self.board_builder.get_castle_rights(color);
        self.board_builder.castle_rights(color, castle_rights.add(rights));
        self.finish_control_edit()
    }

    pub(super) fn remove_castle_rights(
        &mut self,
        color: chess::Color,
        rights: chess::CastleRights,
    ) -> String {
        let castle_rights = self.board_builder.get_castle_rights(color);
        self.board_builder.castle_rights(color, castle_rights.remove(rights));
        self.finish_control_edit()
    }

    /// Set the halfmove clock to `halfmove` capped at its max, or to its default when given `None`.
    ///
    /// The max is the max of the clock's unsigned integer type, and the default is
    /// `DEFAULT_HALFMOVE_CLOCK`.
    pub(super) fn set_halfmove_clock(&mut self, halfmove: Option<u64>) -> String {
        self.halfmove_clock = Self::halfmove_clock_from(halfmove);
        self.finish_control_edit()
    }

    /// Set the fullmove count to `fullmoves` capped at its max, or to its default when given
    /// `None`.
    ///
    /// The max is the max of the count's unsigned integer type, and the default is
    /// `DEFAULT_FULLMOVE_COUNT`.
    pub(super) fn set_fullmove_count(&mut self, fullmoves: Option<u64>) -> String {
        self.fullmove_count = Self::fullmove_count_from(fullmoves);
        self.finish_control_edit()
    }

    /// Return `halfmove` as a halfmove clock: capped at its max, or the default when given `None`.
    fn halfmove_clock_from(halfmove: Option<u64>) -> u8 {
        halfmove.map_or(DEFAULT_HALFMOVE_CLOCK, |halfmove| {
            halfmove.min(MAX_HALFMOVE_CLOCK as u64) as u8
        })
    }

    /// Return `fullmoves` as a fullmove count: capped at its max, or the default when given `None`.
    fn fullmove_count_from(fullmoves: Option<u64>) -> u16 {
        fullmoves.map_or(DEFAULT_FULLMOVE_COUNT, |fullmoves| {
            fullmoves.min(MAX_FULLMOVE_COUNT as u64) as u16
        })
    }

    /// Mark the state as valid when its position can become a board, and as invalid otherwise. Then
    /// remember the state's own FEN and return it.
    fn finish_control_edit(&mut self) -> String {
        self.is_checked_fen_valid = self.try_board().is_ok();
        self.remember_own_fen()
    }
}

/// Parse the position of the given FEN, return `None` if it is not valid.
///
/// Return the two move counts apart from the `chess::BoardBuilder`, which does not hold them.
/// Default a move count that is missing, and cap a move count that exceeds its max. Ignore
/// surrounding whitespace, and treat an empty string as the default FEN.
///
/// A FEN is valid when all of these hold:
///
/// - The `chess` crate parses it.
/// - The position can become a board.
/// - Every move count that is present parses as a `u64`.
fn parse_fen(fen: &str) -> Option<(chess::BoardBuilder, u8, u16)> {
    let fen = fen.trim();
    let fen = if fen.is_empty() { consts::DEFAULT_FEN } else { fen };

    let board_builder = chess::BoardBuilder::from_str(fen).ok()?;
    try_board(&board_builder).ok()?;
    let (halfmove_clock, fullmove_count) = parse_move_counts(fen).ok()?;
    Some((board_builder, halfmove_clock, fullmove_count))
}

/// Convert the given position to a board, or return an error if it cannot become one.
///
/// The conversion fails when any of these hold:
///
/// - A color does not have exactly one king.
/// - The opponent of the side to move is in check.
/// - A color has a castle right without its king and its rook on their home squares.
///
/// An en passant square with no pawn to capture does not fail: the board drops it.
///
/// Count the kings before the `chess` crate's conversion, which reads out of bounds when the side
/// to move has no king.
fn try_board(board_builder: &chess::BoardBuilder) -> Result<chess::Board, chess::Error> {
    if !has_valid_kings(board_builder) {
        return Err(chess::Error::InvalidBoard);
    }

    board_builder.try_into()
}

/// Return whether the given position has exactly one king of each color.
fn has_valid_kings(bb: &chess::BoardBuilder) -> bool {
    let mut kings = [0u8; chess::NUM_COLORS];
    for sq in chess::ALL_SQUARES {
        if let Some((chess::Piece::King, color)) = bb[sq] {
            kings[color.to_index()] += 1;
        }
    }
    kings == [1; chess::NUM_COLORS]
}

/// Parse the move counts of the given FEN.
///
/// Default a move count that is missing, and cap a move count that exceeds its max. A count that is
/// present but does not parse as a `u64` is an error, which includes the empty count that a double
/// space leaves.
fn parse_move_counts(fen: &str) -> Result<(u8, u16), ParseIntError> {
    let mut counts = fen.split(' ').skip(4).map(str::parse::<u64>);
    let halfmove = counts.next().transpose()?;
    let fullmove = counts.next().transpose()?;
    Ok((
        FenInputMenuState::halfmove_clock_from(halfmove),
        FenInputMenuState::fullmove_count_from(fullmove),
    ))
}

fn truncate_trailing_whitespace(s: &mut String) {
    let trailing_len = s.len() - s.trim_end().len();
    s.truncate(s.len() - trailing_len);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A FEN that differs from the default FEN in the pieces, the side to move, the castle rights,
    /// and both move counts.
    ///
    /// It has no en passant square: the `chess` crate does not print the square that a FEN holds,
    /// and these tests do not pin the one it prints.
    const NON_DEFAULT_FEN: &str = "r3k2r/8/8/8/4P3/8/8/R3K2R b Kq - 5 10";

    /// A FEN with White in check, which a board only allows with White to move.
    const WHITE_IN_CHECK_FEN: &str = "4k3/8/8/8/4r3/8/8/4K3 w - - 0 1";

    /// Return the default state after a commit of the given FEN, which does not have to be valid.
    fn state_with(fen: &str) -> FenInputMenuState {
        let mut state = FenInputMenuState::default();
        state.commit_fen(fen);
        state
    }

    mod default {
        use chess::{CastleRights, Color};

        use super::*;

        #[test]
        fn is_default_position() {
            let state = FenInputMenuState::default();

            assert!(state.is_checked_fen_valid());
            assert_eq!(consts::DEFAULT_FEN, state.fen());
            assert_eq!(Color::White, state.side_to_move());
            assert_eq!(None, state.en_passant_file());
            assert_eq!(CastleRights::Both, state.castle_rights_white());
            assert_eq!(CastleRights::Both, state.castle_rights_black());
            assert_eq!(0, state.halfmove_clock());
            assert_eq!(1, state.fullmove_count());
            assert_eq!(chess::Board::default(), state.try_board().unwrap());
        }
    }

    mod fen {
        use super::*;

        #[test]
        fn is_canonical() {
            let cases = [
                (
                    "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w qkQK - 5 10",
                    "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 5 10",
                ),
                ("r3k2r/8/8/8/8/8/8/R3K2R b qK - 0 1", "r3k2r/8/8/8/8/8/8/R3K2R b Kq - 0 1"),
                ("4k3/8/8/8/8/8/8/4K3 b - - 255 65535", "4k3/8/8/8/8/8/8/4K3 b - - 255 65535"),
            ];

            for (fen, expected) in cases {
                let state = state_with(fen);

                assert_eq!(expected, state.fen(), "FEN: {fen:?}");
            }
        }
    }

    mod reset {
        use super::*;

        #[test]
        fn restores_default_state() {
            // A non-default position and move counts, with an invalid FEN committed last.
            let mut state = state_with(NON_DEFAULT_FEN);
            state.commit_fen("abc");

            state.reset();

            assert_eq!(FenInputMenuState::default(), state);
        }
    }

    mod commit_fen {
        use chess::{CastleRights, Color, File};

        use super::*;

        #[test]
        fn returns_outcome() {
            let mut state = FenInputMenuState::default();

            // The default state's committed value is empty.
            assert_eq!(FenOutcome::Unchanged, state.commit_fen(""));
            assert_eq!(FenInputMenuState::default(), state);

            assert_eq!(FenOutcome::Valid, state.commit_fen(NON_DEFAULT_FEN));
            assert!(state.is_checked_fen_valid());
            assert_eq!(NON_DEFAULT_FEN, state.fen());

            assert_eq!(FenOutcome::Unchanged, state.commit_fen(NON_DEFAULT_FEN));
            assert!(state.is_checked_fen_valid());
            assert_eq!(NON_DEFAULT_FEN, state.fen());

            // Only a valid FEN changes the position.
            assert_eq!(FenOutcome::Invalid, state.commit_fen("abc"));
            assert!(!state.is_checked_fen_valid());
            assert_eq!(NON_DEFAULT_FEN, state.fen());

            assert_eq!(FenOutcome::Unchanged, state.commit_fen("abc"));
            assert!(!state.is_checked_fen_valid());
            assert_eq!(NON_DEFAULT_FEN, state.fen());
        }

        #[test]
        fn remembers_canonical_form() {
            let given = "  r3k2r/8/8/8/4P3/8/8/R3K2R b qK - 300 70000  ";
            let canonical = "r3k2r/8/8/8/4P3/8/8/R3K2R b Kq - 255 65535";
            let mut state = FenInputMenuState::default();

            assert_eq!(FenOutcome::Valid, state.commit_fen(given));
            assert_eq!(canonical, state.fen());

            // The state remembers its own FEN as committed and checked, not the value it was given.
            assert_eq!(FenOutcome::Unchanged, state.commit_fen(canonical));
            assert_eq!(FenOutcome::Unchanged, state.check_fen(canonical));

            // The value it was given is not the remembered value, so it is parsed again.
            assert_eq!(FenOutcome::Valid, state.commit_fen(given));
        }

        #[test]
        fn skips_committed_text_once_checked_again() {
            let mut state = FenInputMenuState::default();
            assert_eq!(FenOutcome::Invalid, state.commit_fen("abc"));

            assert_eq!(FenOutcome::Valid, state.check_fen(NON_DEFAULT_FEN));
            assert_eq!(FenOutcome::Invalid, state.check_fen("abc"));

            // The committed value is the checked value again, so `is_checked_fen_valid` describes
            // it.
            assert_eq!(FenOutcome::Unchanged, state.commit_fen("abc"));
            assert!(!state.is_checked_fen_valid());
            assert_eq!(consts::DEFAULT_FEN, state.fen());
        }

        #[test]
        fn parses_invalid_committed_text_after_check_of_other_text() {
            let mut state = state_with("abc");

            assert_eq!(FenOutcome::Valid, state.check_fen(NON_DEFAULT_FEN));
            assert!(state.is_checked_fen_valid());

            // `is_checked_fen_valid` describes the checked value, so the committed value is not
            // skipped.
            assert_eq!(FenOutcome::Invalid, state.commit_fen("abc"));
            assert!(!state.is_checked_fen_valid());
            assert_eq!(consts::DEFAULT_FEN, state.fen());

            assert_eq!(FenOutcome::Unchanged, state.commit_fen("abc"));
        }

        #[test]
        fn parses_valid_committed_text_after_check_of_other_text() {
            let mut state = state_with(NON_DEFAULT_FEN);

            assert_eq!(FenOutcome::Invalid, state.check_fen("abc"));
            assert!(!state.is_checked_fen_valid());

            // `is_checked_fen_valid` describes the checked value, so the committed value is not
            // skipped.
            assert_eq!(FenOutcome::Valid, state.commit_fen(NON_DEFAULT_FEN));
            assert!(state.is_checked_fen_valid());
            assert_eq!(NON_DEFAULT_FEN, state.fen());

            assert_eq!(FenOutcome::Unchanged, state.commit_fen(NON_DEFAULT_FEN));
        }

        #[test]
        fn valid_fen_sets_position_and_counts() {
            let state = state_with(NON_DEFAULT_FEN);

            assert!(state.is_checked_fen_valid());
            assert_eq!(NON_DEFAULT_FEN, state.fen());
            assert_eq!(Color::Black, state.side_to_move());
            assert_eq!(None, state.en_passant_file());
            assert_eq!(CastleRights::KingSide, state.castle_rights_white());
            assert_eq!(CastleRights::QueenSide, state.castle_rights_black());
            assert_eq!(5, state.halfmove_clock());
            assert_eq!(10, state.fullmove_count());
            assert_eq!(
                chess::Board::from_str(NON_DEFAULT_FEN).unwrap(),
                state.try_board().unwrap()
            );
        }

        #[test]
        fn valid_fen_sets_en_passant_file() {
            let cases = [
                ("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq e6 0 1", Some(File::E)),
                ("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR b KQkq a3 0 1", Some(File::A)),
                ("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1", None),
            ];

            for (fen, expected) in cases {
                let state = state_with(fen);

                assert!(state.is_checked_fen_valid(), "FEN: {fen:?}");
                assert_eq!(expected, state.en_passant_file(), "FEN: {fen:?}");
            }
        }

        #[test]
        fn invalid_fen_keeps_position_and_counts() {
            let cases = [
                ("not a FEN", "abc"),
                ("fewer than four fields", "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq"),
                ("not a piece", "xnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1"),
                ("not a side to move", "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR x KQkq - 0 1"),
            ];

            for (case, fen) in cases {
                let mut state = state_with(NON_DEFAULT_FEN);

                state.commit_fen(fen);

                assert!(!state.is_checked_fen_valid(), "case: {case}");
                assert_eq!(NON_DEFAULT_FEN, state.fen(), "case: {case}");
                assert_eq!(5, state.halfmove_clock(), "case: {case}");
                assert_eq!(10, state.fullmove_count(), "case: {case}");
            }
        }

        #[test]
        fn missing_counts_are_default() {
            // A FEN, then the halfmove clock and the fullmove count it produces.
            let cases = [
                ("r3k2r/8/8/8/4P3/8/8/R3K2R b Kq -", 0, 1),
                ("r3k2r/8/8/8/4P3/8/8/R3K2R b Kq - 7", 7, 1),
            ];

            for (fen, expected_halfmove, expected_fullmove) in cases {
                let state = state_with(fen);

                assert!(state.is_checked_fen_valid(), "FEN: {fen:?}");
                assert_eq!(expected_halfmove, state.halfmove_clock(), "FEN: {fen:?}");
                assert_eq!(expected_fullmove, state.fullmove_count(), "FEN: {fen:?}");
            }
        }

        #[test]
        fn unparseable_count_is_invalid() {
            let cases = [
                (
                    "halfmove is not a number",
                    "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - abc 30",
                ),
                (
                    "fullmove is not a number",
                    "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 50 abc",
                ),
                (
                    "halfmove is not a number, no fullmove",
                    "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - abc",
                ),
                ("negative halfmove", "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - -5 30"),
                ("negative fullmove", "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 50 -5"),
                (
                    "halfmove above u64::MAX",
                    "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 18446744073709551616 30",
                ),
                (
                    "fullmove above u64::MAX",
                    "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 50 18446744073709551616",
                ),
                (
                    "empty halfmove from a double space",
                    "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq -  50 30",
                ),
                (
                    "empty fullmove from a double space",
                    "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 50  30",
                ),
            ];

            for (case, fen) in cases {
                let mut state = state_with(NON_DEFAULT_FEN);
                state.commit_fen(fen);

                assert!(!state.is_checked_fen_valid(), "case: {case}");
                assert_eq!(NON_DEFAULT_FEN, state.fen(), "case: {case}");
                assert_eq!(5, state.halfmove_clock(), "case: {case}");
                assert_eq!(10, state.fullmove_count(), "case: {case}");
            }
        }

        /// FENs that the `chess` crate parses, with positions that cannot become a board.
        const UNLOADABLE_FENS: [(&str, &str); 5] = [
            ("no kings", "8/8/8/8/8/8/8/8 w - - 0 1"),
            ("no king for the side to move", "4k3/8/8/8/8/8/8/8 w - - 0 1"),
            ("two kings of one color", "4k3/8/8/8/8/8/8/2K1K3 w - - 0 1"),
            ("opponent of the side to move in check", "4k3/8/8/8/4R3/8/8/4K3 w - - 0 1"),
            (
                "castle right missing rook",
                "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBN1 w KQkq - 0 1",
            ),
        ];

        #[test]
        fn fen_that_cannot_become_board_is_invalid() {
            for (case, fen) in UNLOADABLE_FENS {
                let mut state = state_with(NON_DEFAULT_FEN);

                assert_eq!(FenOutcome::Invalid, state.check_fen(fen), "case: {case}");
                assert_eq!(FenOutcome::Invalid, state.commit_fen(fen), "case: {case}");

                assert!(!state.is_checked_fen_valid(), "case: {case}");
                assert_eq!(NON_DEFAULT_FEN, state.fen(), "case: {case}");
            }
        }

        #[test]
        fn uncapturable_en_passant_is_valid() {
            let fen = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq e6 0 1";
            let mut state = FenInputMenuState::default();

            assert_eq!(FenOutcome::Valid, state.commit_fen(fen));

            assert!(state.is_checked_fen_valid());
            assert_eq!(Some(File::E), state.en_passant_file());
            // The board drops an en passant square that has no pawn to capture.
            assert_eq!(None, state.try_board().unwrap().en_passant());
        }

        #[test]
        fn valid_fen_after_invalid_is_valid() {
            let mut state = state_with("abc");
            assert!(!state.is_checked_fen_valid());

            state.commit_fen(NON_DEFAULT_FEN);

            assert!(state.is_checked_fen_valid());
            assert_eq!(NON_DEFAULT_FEN, state.fen());
        }

        #[test]
        fn empty_fen_is_default_position() {
            for fen in ["", " ", " \t\n "] {
                let state = state_with(fen);

                assert!(state.is_checked_fen_valid(), "FEN: {fen:?}");
                assert_eq!(consts::DEFAULT_FEN, state.fen(), "FEN: {fen:?}");
            }
        }

        #[test]
        fn trims_surrounding_whitespace() {
            let cases = [
                format!("  {NON_DEFAULT_FEN}"),
                format!("{NON_DEFAULT_FEN}  "),
                format!(" \t{NON_DEFAULT_FEN}\n "),
            ];

            for fen in cases {
                let state = state_with(&fen);

                assert!(state.is_checked_fen_valid(), "FEN: {fen:?}");
                assert_eq!(NON_DEFAULT_FEN, state.fen(), "FEN: {fen:?}");
            }
        }

        /// Return the default FEN with the given move counts, which do not have to fit their
        /// backing types.
        fn default_fen_with_counts(halfmove: u64, fullmove: u64) -> String {
            let position = consts::DEFAULT_FEN.strip_suffix(" 0 1").unwrap();
            format!("{position} {halfmove} {fullmove}")
        }

        #[test]
        fn caps_counts_over_max() {
            // The halfmove and fullmove counts of a FEN, then the counts they are capped at.
            let cases: [((u64, u64), (u8, u16)); 5] = [
                ((255, 65535), (u8::MAX, u16::MAX)),
                ((256, 1), (u8::MAX, 1)),
                ((0, 65536), (0, u16::MAX)),
                ((300, 70000), (u8::MAX, u16::MAX)),
                ((u64::MAX, u64::MAX), (u8::MAX, u16::MAX)),
            ];

            for ((halfmove, fullmove), (expected_halfmove, expected_fullmove)) in cases {
                let fen = default_fen_with_counts(halfmove, fullmove);
                let expected_fen =
                    default_fen_with_counts(expected_halfmove.into(), expected_fullmove.into());
                let state = state_with(&fen);

                assert!(state.is_checked_fen_valid(), "FEN: {fen:?}");
                assert_eq!(expected_halfmove, state.halfmove_clock(), "FEN: {fen:?}");
                assert_eq!(expected_fullmove, state.fullmove_count(), "FEN: {fen:?}");
                assert_eq!(expected_fen, state.fen(), "FEN: {fen:?}");
            }
        }
    }

    mod check_fen {
        use chess::{CastleRights, Color};

        use super::*;

        #[test]
        fn only_changes_validity() {
            let mut state = state_with(NON_DEFAULT_FEN);

            for (fen, expected_valid) in [("abc", false), (consts::DEFAULT_FEN, true)] {
                assert_eq!(
                    FenOutcome::from_valid(expected_valid),
                    state.check_fen(fen),
                    "FEN: {fen:?}"
                );
                assert_eq!(expected_valid, state.is_checked_fen_valid(), "FEN: {fen:?}");

                // Assert that the state holds the position and the move counts of
                // `NON_DEFAULT_FEN`.
                assert_eq!(NON_DEFAULT_FEN, state.fen(), "FEN: {fen:?}");
                assert_eq!(Color::Black, state.side_to_move(), "FEN: {fen:?}");
                assert_eq!(None, state.en_passant_file(), "FEN: {fen:?}");
                assert_eq!(CastleRights::KingSide, state.castle_rights_white(), "FEN: {fen:?}");
                assert_eq!(CastleRights::QueenSide, state.castle_rights_black(), "FEN: {fen:?}");
                assert_eq!(5, state.halfmove_clock(), "FEN: {fen:?}");
                assert_eq!(10, state.fullmove_count(), "FEN: {fen:?}");
            }
        }

        #[test]
        fn skips_checked_text() {
            let mut state = state_with(NON_DEFAULT_FEN);

            assert_eq!(FenOutcome::Unchanged, state.check_fen(NON_DEFAULT_FEN));

            assert_eq!(FenOutcome::Invalid, state.check_fen("abc"));
            assert!(!state.is_checked_fen_valid());
            assert_eq!(FenOutcome::Unchanged, state.check_fen("abc"));

            assert_eq!(FenOutcome::Valid, state.check_fen(NON_DEFAULT_FEN));
            assert!(state.is_checked_fen_valid());
            assert_eq!(FenOutcome::Unchanged, state.check_fen(NON_DEFAULT_FEN));
        }

        #[test]
        fn does_not_commit() {
            let mut state = FenInputMenuState::default();

            assert_eq!(FenOutcome::Valid, state.check_fen(NON_DEFAULT_FEN));
            assert_eq!(consts::DEFAULT_FEN, state.fen());

            // The check above should not commit the value, so committing that same value should
            // result in `Valid` or `Invalid`, but not `Unchanged`.
            assert_eq!(FenOutcome::Valid, state.commit_fen(NON_DEFAULT_FEN));
        }

        #[test]
        fn returns_validity_of_text() {
            // A case, its value, then whether the value is a valid FEN.
            let cases = [
                ("empty", "", true),
                ("only whitespace", " \t\n ", true),
                ("surrounded by whitespace", " \tr3k2r/8/8/8/4P3/8/8/R3K2R b Kq - 5 10\n ", true),
                ("no move counts", "r3k2r/8/8/8/4P3/8/8/R3K2R b Kq -", true),
                ("no fullmove", "r3k2r/8/8/8/4P3/8/8/R3K2R b Kq - 7", true),
                ("move counts over their max", "r3k2r/8/8/8/4P3/8/8/R3K2R b Kq - 300 70000", true),
                ("halfmove is not a number", "r3k2r/8/8/8/4P3/8/8/R3K2R b Kq - abc 30", false),
                ("negative fullmove", "r3k2r/8/8/8/4P3/8/8/R3K2R b Kq - 50 -5", false),
                (
                    "halfmove above u64::MAX",
                    "r3k2r/8/8/8/4P3/8/8/R3K2R b Kq - 18446744073709551616 30",
                    false,
                ),
                (
                    "empty halfmove from a double space",
                    "r3k2r/8/8/8/4P3/8/8/R3K2R b Kq -  50 30",
                    false,
                ),
                ("not a FEN", "abc", false),
                ("fewer than four fields", "r3k2r/8/8/8/4P3/8/8/R3K2R b Kq", false),
            ];

            for (case, fen, expected_valid) in cases {
                let mut state = state_with(NON_DEFAULT_FEN);

                assert_eq!(
                    FenOutcome::from_valid(expected_valid),
                    state.check_fen(fen),
                    "case: {case}"
                );
                assert_eq!(expected_valid, state.is_checked_fen_valid(), "case: {case}");
            }
        }

        #[test]
        fn follows_text_while_position_cannot_become_board() {
            let mut state = state_with(WHITE_IN_CHECK_FEN);
            let unloadable_fen = state.set_side_to_move(Color::Black);
            assert!(!state.is_checked_fen_valid());

            // The last case is the position's own FEN, which is no longer the checked value.
            let cases = [(NON_DEFAULT_FEN, true), ("abc", false), (unloadable_fen.as_str(), false)];

            for (fen, expected_valid) in cases {
                assert_eq!(
                    FenOutcome::from_valid(expected_valid),
                    state.check_fen(fen),
                    "FEN: {fen:?}"
                );
                assert_eq!(expected_valid, state.is_checked_fen_valid(), "FEN: {fen:?}");

                // The check does not change the position, which still cannot become a board.
                assert_eq!(unloadable_fen, state.fen(), "FEN: {fen:?}");
                assert!(state.try_board().is_err(), "FEN: {fen:?}");
            }
        }
    }

    mod setters {
        use chess::{CastleRights, Color, File};

        use super::*;

        #[test]
        fn set_side_to_move_returns_rewritten_fen() {
            let mut state = state_with(NON_DEFAULT_FEN);

            let fen = state.set_side_to_move(Color::White);

            assert_eq!("r3k2r/8/8/8/4P3/8/8/R3K2R w Kq - 5 10", fen);
            assert_eq!(fen, state.fen());
            assert_eq!(Color::White, state.side_to_move());

            let fen = state.set_side_to_move(Color::Black);

            assert_eq!(NON_DEFAULT_FEN, fen);
            assert_eq!(fen, state.fen());
            assert_eq!(Color::Black, state.side_to_move());
        }

        #[test]
        fn set_en_passant_file_returns_rewritten_fen() {
            let mut state = state_with(NON_DEFAULT_FEN);

            let fen = state.set_en_passant_file(Some(File::E));

            // Only the file is asserted: the rank is the `chess` crate's, which is not pinned.
            let fields = fen.split(' ').collect::<Vec<_>>();
            assert_eq!(["r3k2r/8/8/8/4P3/8/8/R3K2R", "b", "Kq"], fields[..3]);
            assert!(fields[3].starts_with('e'), "FEN: {fen:?}");
            assert_eq!(["5", "10"], fields[4..]);
            assert_eq!(fen, state.fen());
            assert_eq!(Some(File::E), state.en_passant_file());

            let fen = state.set_en_passant_file(None);

            assert_eq!(NON_DEFAULT_FEN, fen);
            assert_eq!(fen, state.fen());
            assert_eq!(None, state.en_passant_file());
        }

        #[test]
        fn add_castle_rights_returns_rewritten_fen() {
            let mut state = state_with(NON_DEFAULT_FEN);

            let fen = state.add_castle_rights(Color::White, CastleRights::QueenSide);

            assert_eq!("r3k2r/8/8/8/4P3/8/8/R3K2R b KQq - 5 10", fen);
            assert_eq!(fen, state.fen());
            assert_eq!(CastleRights::Both, state.castle_rights_white());
            assert_eq!(CastleRights::QueenSide, state.castle_rights_black());

            let fen = state.add_castle_rights(Color::Black, CastleRights::KingSide);

            assert_eq!("r3k2r/8/8/8/4P3/8/8/R3K2R b KQkq - 5 10", fen);
            assert_eq!(fen, state.fen());
            assert_eq!(CastleRights::Both, state.castle_rights_white());
            assert_eq!(CastleRights::Both, state.castle_rights_black());
        }

        #[test]
        fn remove_castle_rights_returns_rewritten_fen() {
            let mut state = state_with(NON_DEFAULT_FEN);

            let fen = state.remove_castle_rights(Color::White, CastleRights::KingSide);

            assert_eq!("r3k2r/8/8/8/4P3/8/8/R3K2R b q - 5 10", fen);
            assert_eq!(fen, state.fen());
            assert_eq!(CastleRights::NoRights, state.castle_rights_white());
            assert_eq!(CastleRights::QueenSide, state.castle_rights_black());

            let fen = state.remove_castle_rights(Color::Black, CastleRights::QueenSide);

            assert_eq!("r3k2r/8/8/8/4P3/8/8/R3K2R b - - 5 10", fen);
            assert_eq!(fen, state.fen());
            assert_eq!(CastleRights::NoRights, state.castle_rights_white());
            assert_eq!(CastleRights::NoRights, state.castle_rights_black());
        }

        #[test]
        fn set_halfmove_clock_returns_rewritten_fen() {
            // A halfmove clock, then the count it is capped at or defaults to.
            let cases: [(Option<u64>, u8); 5] = [
                (Some(0), 0),
                (Some(50), 50),
                (Some(300), u8::MAX),
                (Some(u64::MAX), u8::MAX),
                (None, 0),
            ];

            for (halfmove, expected) in cases {
                let mut state = state_with(NON_DEFAULT_FEN);

                let fen = state.set_halfmove_clock(halfmove);

                assert_eq!(
                    format!("r3k2r/8/8/8/4P3/8/8/R3K2R b Kq - {expected} 10"),
                    fen,
                    "halfmove: {halfmove:?}"
                );
                assert_eq!(fen, state.fen(), "halfmove: {halfmove:?}");
                assert_eq!(expected, state.halfmove_clock(), "halfmove: {halfmove:?}");
                assert_eq!(10, state.fullmove_count(), "halfmove: {halfmove:?}");
            }
        }

        #[test]
        fn set_fullmove_count_returns_rewritten_fen() {
            // A fullmove count, then the count it is capped at or defaults to.
            let cases: [(Option<u64>, u16); 5] = [
                (Some(1), 1),
                (Some(100), 100),
                (Some(70000), u16::MAX),
                (Some(u64::MAX), u16::MAX),
                (None, 1),
            ];

            for (fullmove, expected) in cases {
                let mut state = state_with(NON_DEFAULT_FEN);

                let fen = state.set_fullmove_count(fullmove);

                assert_eq!(
                    format!("r3k2r/8/8/8/4P3/8/8/R3K2R b Kq - 5 {expected}"),
                    fen,
                    "fullmove: {fullmove:?}"
                );
                assert_eq!(fen, state.fen(), "fullmove: {fullmove:?}");
                assert_eq!(5, state.halfmove_clock(), "fullmove: {fullmove:?}");
                assert_eq!(expected, state.fullmove_count(), "fullmove: {fullmove:?}");
            }
        }

        /// Every setter, each with arguments that change the state of `NON_DEFAULT_FEN`.
        const SETTERS: [(&str, fn(&mut FenInputMenuState) -> String); 6] = [
            ("side to move", |s| s.set_side_to_move(Color::White)),
            ("en passant", |s| s.set_en_passant_file(Some(File::E))),
            ("add castle rights", |s| s.add_castle_rights(Color::White, CastleRights::QueenSide)),
            ("remove castle rights", |s| {
                s.remove_castle_rights(Color::White, CastleRights::KingSide)
            }),
            ("halfmove clock", |s| s.set_halfmove_clock(Some(50))),
            ("fullmove count", |s| s.set_fullmove_count(Some(100))),
        ];

        #[test]
        fn make_state_valid_after_invalid_fen() {
            for (setter, set) in SETTERS {
                let mut state = state_with("abc");
                assert!(!state.is_checked_fen_valid(), "setter: {setter}");

                set(&mut state);

                assert!(state.is_checked_fen_valid(), "setter: {setter}");
            }
        }

        #[test]
        fn edit_last_valid_position_after_invalid_fen() {
            for (setter, set) in SETTERS {
                let mut expected = state_with(NON_DEFAULT_FEN);
                let expected_fen = set(&mut expected);

                let mut state = state_with(NON_DEFAULT_FEN);
                assert_eq!(FenOutcome::Invalid, state.commit_fen("abc"), "setter: {setter}");

                let fen = set(&mut state);

                // The setter produces the same state as it does without the invalid FEN.
                assert_eq!(expected_fen, fen, "setter: {setter}");
                assert_eq!(expected, state, "setter: {setter}");
            }
        }

        #[test]
        fn castle_right_without_rook_is_invalid() {
            let mut state = state_with("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBN1 w Qkq - 0 1");
            assert!(state.is_checked_fen_valid());

            // The edit applies, but the position cannot become a board.
            let fen = state.add_castle_rights(Color::White, CastleRights::KingSide);

            assert_eq!("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBN1 w KQkq - 0 1", fen);
            assert_eq!(CastleRights::Both, state.castle_rights_white());
            assert!(!state.is_checked_fen_valid());
            assert!(state.try_board().is_err());

            // The FEN that the setter returns is remembered as committed and checked.
            assert_eq!(FenOutcome::Unchanged, state.commit_fen(&fen));
            assert_eq!(FenOutcome::Unchanged, state.check_fen(&fen));
            assert!(!state.is_checked_fen_valid());

            let fen = state.remove_castle_rights(Color::White, CastleRights::KingSide);

            assert_eq!("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBN1 w Qkq - 0 1", fen);
            assert!(state.is_checked_fen_valid());
            assert!(state.try_board().is_ok());
        }

        #[test]
        fn side_to_move_that_leaves_check_is_invalid() {
            let mut state = state_with(WHITE_IN_CHECK_FEN);
            assert!(state.is_checked_fen_valid());

            let fen = state.set_side_to_move(Color::Black);

            assert_eq!("4k3/8/8/8/4r3/8/8/4K3 b - - 0 1", fen);
            assert!(!state.is_checked_fen_valid());
            assert!(state.try_board().is_err());

            let fen = state.set_side_to_move(Color::White);

            assert_eq!(WHITE_IN_CHECK_FEN, fen);
            assert!(state.is_checked_fen_valid());
            assert!(state.try_board().is_ok());
        }

        #[test]
        fn keep_state_invalid_while_position_cannot_become_board() {
            let cases: [(&str, fn(&mut FenInputMenuState) -> String); 4] = [
                ("en passant", |s| s.set_en_passant_file(Some(File::E))),
                ("add castle rights", |s| {
                    s.add_castle_rights(Color::Black, CastleRights::KingSide)
                }),
                ("halfmove clock", |s| s.set_halfmove_clock(Some(50))),
                ("fullmove count", |s| s.set_fullmove_count(Some(100))),
            ];

            for (setter, set) in cases {
                let mut state = state_with(WHITE_IN_CHECK_FEN);
                state.set_side_to_move(Color::Black);
                assert!(!state.is_checked_fen_valid(), "setter: {setter}");

                set(&mut state);

                assert!(!state.is_checked_fen_valid(), "setter: {setter}");
            }
        }

        #[test]
        fn remember_rewritten_fen() {
            for (setter, set) in SETTERS {
                let mut state = state_with("abc");

                let fen = set(&mut state);

                // The FEN that the setter returns is remembered as committed and checked.
                assert_eq!(FenOutcome::Unchanged, state.commit_fen(&fen), "setter: {setter}");
                assert_eq!(FenOutcome::Unchanged, state.check_fen(&fen), "setter: {setter}");
            }
        }
    }

    mod try_board {
        use super::*;

        #[test]
        fn accepts_position_with_valid_kings() {
            for fen in [consts::DEFAULT_FEN, NON_DEFAULT_FEN, WHITE_IN_CHECK_FEN] {
                let board_builder = chess::BoardBuilder::from_str(fen).unwrap();

                assert_eq!(
                    chess::Board::from_str(fen).ok(),
                    try_board(&board_builder).ok(),
                    "FEN: {fen:?}"
                );
            }
        }

        #[test]
        fn rejects_position_without_king() {
            // The `chess` crate's conversion would read out of bounds on the first three, where the
            // side to move has no king, and abort the test run.
            let cases = [
                ("no kings", "8/8/8/8/8/8/8/8 w - - 0 1"),
                ("no white king, white to move", "4k3/8/8/8/8/8/8/8 w - - 0 1"),
                ("no black king, black to move", "8/8/8/8/8/8/8/4K3 b - - 0 1"),
                ("no white king, black to move", "4k3/8/8/8/8/8/8/8 b - - 0 1"),
            ];

            for (case, fen) in cases {
                let board_builder = chess::BoardBuilder::from_str(fen).unwrap();

                assert!(try_board(&board_builder).is_err(), "case: {case}");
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
                let board_builder = chess::BoardBuilder::from_str(fen).unwrap();

                assert!(
                    matches!(try_board(&board_builder), Err(chess::Error::InvalidBoard)),
                    "case: {case}"
                );
            }
        }
    }

    mod has_valid_kings {
        use super::*;

        fn fen_has_valid_kings(fen: &str) -> bool {
            has_valid_kings(&chess::BoardBuilder::from_str(fen).unwrap())
        }

        #[test]
        fn accepts_one_king_of_each_color() {
            let cases = [
                ("default position", consts::DEFAULT_FEN),
                ("non-default position", NON_DEFAULT_FEN),
                ("kings only", "4k3/8/8/8/8/8/8/4K3 w - - 0 1"),
                ("kings only, colors swapped", "4K3/8/8/8/8/8/8/4k3 w - - 0 1"),
                ("kings on the first and the last square", "7k/8/8/8/8/8/8/K7 w - - 0 1"),
                (
                    "kings on the first and the last square, colors swapped",
                    "7K/8/8/8/8/8/8/k7 w - - 0 1",
                ),
                // Only the kings are counted: these positions cannot become a board.
                ("adjacent kings", "8/8/8/8/8/8/8/3kK3 w - - 0 1"),
                ("opponent of the side to move in check", "4k3/8/8/8/4R3/8/8/4K3 w - - 0 1"),
            ];

            for (case, fen) in cases {
                assert!(fen_has_valid_kings(fen), "case: {case}");
            }
        }

        #[test]
        fn rejects_missing_king() {
            let cases = [
                ("no pieces", "8/8/8/8/8/8/8/8 w - - 0 1"),
                ("no kings", "rnbq1bnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQ1BNR w - - 0 1"),
                ("white king only", "K7/8/8/8/8/8/8/8 w - - 0 1"),
                ("black king only", "k7/8/8/8/8/8/8/8 w - - 0 1"),
                ("no black king", "rnbq1bnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQ - 0 1"),
                ("no white king", "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQ1BNR w kq - 0 1"),
            ];

            for (case, fen) in cases {
                assert!(!fen_has_valid_kings(fen), "case: {case}");
            }
        }

        #[test]
        fn rejects_two_kings_of_one_color() {
            let cases = [
                ("two white kings", "8/8/8/8/8/8/8/2K1K3 w - - 0 1"),
                ("two black kings", "2k1k3/8/8/8/8/8/8/8 w - - 0 1"),
                ("two white kings, separated", "7K/8/8/8/8/8/8/K7 w - - 0 1"),
                ("two black kings, separated", "7k/8/8/8/8/8/8/k7 w - - 0 1"),
            ];

            for (case, fen) in cases {
                assert!(!fen_has_valid_kings(fen), "case: {case}");
            }
        }

        #[test]
        fn rejects_extra_king() {
            // Three kings on e1, e4 and e8 in every coloring.
            let kings = ['K', 'k'];
            for e8 in kings {
                for e4 in kings {
                    for e1 in kings {
                        let fen = format!("4{e8}3/8/8/8/4{e4}3/8/8/4{e1}3 w - - 0 1");

                        assert!(!fen_has_valid_kings(&fen), "FEN: {fen:?}");
                    }
                }
            }

            let cases = [
                ("extra white king on the last square", "7K/8/8/8/8/8/8/K6k w - - 0 1"),
                ("extra black king on the last square", "7k/8/8/8/8/8/8/k6K w - - 0 1"),
                ("two kings of each color", "4k3/4K3/8/8/8/8/4k3/4K3 w - - 0 1"),
                ("two kings of each color, by color", "8/8/8/8/8/8/8/KK4kk w - - 0 1"),
                (
                    "extra white king in the start position",
                    "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKKBNR w KQkq - 0 1",
                ),
                (
                    "extra black king in the start position",
                    "rnbkkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
                ),
            ];

            for (case, fen) in cases {
                assert!(!fen_has_valid_kings(fen), "case: {case}");
            }
        }
    }
}
