use std::ops::{Index, IndexMut};

use bevy::prelude::*;
use shakmaty::{Chess, Position as _};

use crate::game::board::{PieceColor, PieceType};

use super::{BoardPlugin, BoardState, PieceMeta};

#[derive(Debug)]
pub struct CapturePlugin;

impl Plugin for CapturePlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<BoardPlugin>() {
            panic!("Attempted to add plugin without required dependency: {BoardPlugin:?}");
        }

        // Resources
        app.init_resource::<CaptureState>();
        // Systems
        app.add_systems(
            PostUpdate,
            sync_capture_state.run_if(resource_changed::<BoardState>).in_set(CaptureSystems),
        );
    }
}

/// The systems that keep the capture state in sync with the board state.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CaptureSystems;

pub const CAPTURABLE_PIECES: [PieceType; shakmaty::Role::ALL.len() - 1] =
    [PieceType::PAWN, PieceType::KNIGHT, PieceType::BISHOP, PieceType::ROOK, PieceType::QUEEN];

/// The captures of both players.
///
/// The capture state only depends on the pieces on the board, not on the moves that led to them. A
/// player has captured the pieces that the opponent is missing from the set that it started with.
/// A promotion therefore adds a pawn to the captures of the opponent, and removes a piece of the
/// type that the pawn promotes to when the opponent has captured one. A piece beyond the starting
/// set is not a capture, even after it is taken.
///
/// The captures are indexed by the color of the player who made them, then by the type of the
/// captured pieces.
#[derive(Resource, Clone, Default, PartialEq, Eq, Deref, DerefMut)]
pub struct CaptureState([ColorCaptureState; 2]);

impl CaptureState {
    /// Return the capture state of the given board.
    pub fn from_board(board: &Chess) -> Self {
        let mut capture_state = Self::default();

        for color in shakmaty::Color::ALL {
            let color_bb = board.board().by_color(color);
            let color = PieceColor(color);

            for typ in CAPTURABLE_PIECES {
                let piece_bb = board.board().by_role(typ.into());
                let count = (color_bb & piece_bb).count() as u8;
                // The opponent has captured the pieces that are missing from the starting set. No
                // piece is missing when there are more pieces than the starting set.
                capture_state[!color][typ].count = typ.num_pieces().saturating_sub(count);
                capture_state[color].score += typ.value() as u16 * count as u16;
            }
        }

        capture_state
    }

    /// Return the color of the player whose score is higher and the difference of the scores, or
    /// `None` when the scores are equal.
    pub fn get_advantage(&self) -> Option<(PieceColor, u16)> {
        match self[PieceColor::WHITE].score as i32 - self[PieceColor::BLACK].score as i32 {
            adv if adv > 0 => Some((PieceColor::WHITE, adv as u16)),
            adv if adv < 0 => Some((PieceColor::BLACK, -adv as u16)),
            _ => None,
        }
    }

    #[cfg(debug_assertions)]
    #[allow(dead_code)]
    pub fn log_counts(&self) {
        fn log(color: &str, caps: &ColorCaptureState) {
            info!(
                pawns = caps[PieceType::PAWN].count,
                bishops = caps[PieceType::BISHOP].count,
                knights = caps[PieceType::KNIGHT].count,
                rooks = caps[PieceType::ROOK].count,
                queens = caps[PieceType::QUEEN].count,
                "{color} :"
            );
        }
        info!("");
        info!("================== Capture Counts ==================");
        log("White", &self[PieceColor::WHITE]);
        log("Black", &self[PieceColor::BLACK]);
    }
}

impl Index<PieceColor> for CaptureState {
    type Output = ColorCaptureState;

    fn index(&self, index: PieceColor) -> &Self::Output {
        self.0.index(index.0 as usize)
    }
}

impl IndexMut<PieceColor> for CaptureState {
    fn index_mut(&mut self, index: PieceColor) -> &mut Self::Output {
        self.0.index_mut(index.0 as usize)
    }
}

/// The captures and the score of one player. The captures are indexed by the type of the captured
/// pieces.
#[derive(Clone, Default, PartialEq, Eq, Deref, DerefMut)]
pub struct ColorCaptureState {
    /// The captures of each capturable piece type.
    #[deref]
    piece_captures: [PieceCaptureState; CAPTURABLE_PIECES.len()],
    /// The sum of the values of the player's own pieces on the board.
    score: u16,
}

impl Index<PieceType> for ColorCaptureState {
    type Output = PieceCaptureState;

    fn index(&self, index: PieceType) -> &Self::Output {
        self.piece_captures.index(index.to_index())
    }
}

impl IndexMut<PieceType> for ColorCaptureState {
    fn index_mut(&mut self, index: PieceType) -> &mut Self::Output {
        self.piece_captures.index_mut(index.to_index())
    }
}

/// The captures of one piece type by one player.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct PieceCaptureState {
    /// The count of the captured pieces.
    pub count: u8,
}

/// Set the capture state to that of the board, unless it already is. Run when the board state has
/// changed.
fn sync_capture_state(board_state: Res<BoardState>, mut capture_state: ResMut<CaptureState>) {
    capture_state.set_if_neq(CaptureState::from_board(board_state.board()));
}

#[derive(EntityEvent)]
pub struct Captured(pub Entity);

pub fn on_piece_captured(captured: On<Captured>, mut q_data: Query<(&PieceMeta, &mut Visibility)>) {
    let Ok((&PieceMeta { color, typ }, mut vis)) = q_data.get_mut(captured.0) else { return };
    trace!(?color, ?typ, "Capture piece");

    *vis = Visibility::Hidden;
}

#[cfg(test)]
mod tests {
    use crate::game::board::parse_board;

    use super::*;

    mod from_board {
        use super::*;

        /// Test cases for the capture state of a board.
        ///
        /// Each case holds:
        ///
        /// 1. A label.
        /// 2. The expected counts of White's captures, in the order of `CAPTURABLE_PIECES`.
        /// 3. The expected counts of Black's captures, in the order of `CAPTURABLE_PIECES`.
        /// 4. The expected advantage.
        /// 5. The FEN of the board.
        const CASES: [(&str, [u8; 5], [u8; 5], Option<(PieceColor, u16)>, &str); 12] = [
            (
                "Starting position",
                [0, 0, 0, 0, 0],
                [0, 0, 0, 0, 0],
                None,
                "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            ),
            (
                "White is missing a pawn",
                [0, 0, 0, 0, 0],
                [1, 0, 0, 0, 0],
                Some((PieceColor::BLACK, 1)),
                "rnbqkbnr/pppppppp/8/8/8/8/1PPPPPPP/RNBQKBNR w - - 0 1",
            ),
            (
                "White has promoted to a second queen",
                [0, 0, 0, 0, 0],
                [1, 0, 0, 0, 0],
                Some((PieceColor::WHITE, 8)),
                "rnbqkbnr/pppppppp/8/8/8/Q7/1PPPPPPP/RNBQKBNR w - - 0 1",
            ),
            (
                "White has promoted to a third knight",
                [0, 0, 0, 0, 0],
                [1, 0, 0, 0, 0],
                Some((PieceColor::WHITE, 2)),
                "rnbqkbnr/pppppppp/8/8/8/N7/1PPPPPPP/RNBQKBNR w - - 0 1",
            ),
            (
                "White has promoted to a second and a third queen",
                [0, 0, 0, 0, 0],
                [2, 0, 0, 0, 0],
                Some((PieceColor::WHITE, 16)),
                "rnbqkbnr/pppppppp/8/8/8/QQ6/2PPPPPP/RNBQKBNR w - - 0 1",
            ),
            (
                "White has promoted to a third rook after losing its queen",
                [0, 0, 0, 0, 0],
                [1, 0, 0, 0, 1],
                Some((PieceColor::BLACK, 5)),
                "rnbqkbnr/pppppppp/8/8/8/R7/1PPPPPPP/RNB1KBNR w - - 0 1",
            ),
            (
                "White has a second queen and is missing a rook",
                [0, 0, 0, 0, 0],
                [0, 0, 0, 1, 0],
                Some((PieceColor::WHITE, 4)),
                "rnbqkbnr/pppppppp/8/8/8/Q7/PPPPPPPP/1NBQKBNR w - - 0 1",
            ),
            (
                "White has promoted to a second queen and Black is missing a rook",
                [0, 0, 0, 1, 0],
                [1, 0, 0, 0, 0],
                Some((PieceColor::WHITE, 13)),
                "1nbqkbnr/pppppppp/8/8/8/Q7/1PPPPPPP/RNBQKBNR w - - 0 1",
            ),
            (
                "Both players have promoted to a second queen",
                [1, 0, 0, 0, 0],
                [1, 0, 0, 0, 0],
                None,
                "rnbqkbnr/1ppppppp/q7/8/8/Q7/1PPPPPPP/RNBQKBNR w - - 0 1",
            ),
            (
                "Only the kings are left",
                [8, 2, 2, 2, 1],
                [8, 2, 2, 2, 1],
                None,
                "4k3/8/8/8/8/8/8/4K3 w - - 0 1",
            ),
            (
                "White has seven queens and Black only its king",
                [8, 2, 2, 2, 1],
                [8, 2, 2, 2, 0],
                Some((PieceColor::WHITE, 63)),
                "4k3/8/8/8/8/8/8/QQQQKQQQ w - - 0 1",
            ),
            (
                "White has thirty-one queens and Black only its king",
                [8, 2, 2, 2, 1],
                [8, 2, 2, 2, 0],
                Some((PieceColor::WHITE, 279)),
                "4k3/8/8/8/QQQQQQQQ/QQQQQQQQ/QQQQQQQQ/QQQQKQQQ b - - 0 1",
            ),
        ];

        #[test]
        fn counts_missing_pieces_and_compares_pieces_on_board() {
            for (case, expected_white, expected_black, expected_advantage, fen) in CASES {
                let board = parse_board(fen).unwrap();

                let capture_state = CaptureState::from_board(&board);

                let white =
                    CAPTURABLE_PIECES.map(|typ| capture_state[PieceColor::WHITE][typ].count);
                let black =
                    CAPTURABLE_PIECES.map(|typ| capture_state[PieceColor::BLACK][typ].count);
                assert_eq!(expected_white, white, "case: {case}");
                assert_eq!(expected_black, black, "case: {case}");
                assert_eq!(expected_advantage, capture_state.get_advantage(), "case: {case}");
            }
        }
    }

    mod sync_capture_state {
        use crate::{
            game::{
                LoadGame,
                board::{MovePiece, PiecesMap, Square},
                menu::test::TestMenuStateInGamePlugin,
                ui::GameUiPlugin,
            },
            utils::GameTestPlugin,
        };

        use super::*;

        /// Build an app with the game UI, and load the board of the given FEN.
        fn build_app(fen: &str) -> App {
            let mut app = App::new();
            app.add_plugins(GameTestPlugin);
            app.add_plugins(TestMenuStateInGamePlugin);
            app.add_plugins(GameUiPlugin);
            app.update();
            app.world_mut().trigger(LoadGame::in_game(parse_board(fen).unwrap(), 0, 1));
            app.update();
            app
        }

        #[test]
        fn sets_capture_state_of_loaded_board() {
            // White has two queens and seven pawns.
            let app = build_app("rnbqkbnr/pppppppp/8/8/8/Q7/1PPPPPPP/RNBQKBNR w KQkq - 0 1");

            let capture_state = app.world().resource::<CaptureState>();
            assert_eq!(1, capture_state[PieceColor::BLACK][PieceType::PAWN].count);
            assert_eq!(0, capture_state[PieceColor::BLACK][PieceType::QUEEN].count);
            assert_eq!(Some((PieceColor::WHITE, 8)), capture_state.get_advantage());
        }

        #[test]
        fn counts_captured_piece() {
            let mut app = build_app("3rk3/8/8/8/8/8/8/3QK3 w - - 0 1");
            let queen = app.world().resource::<PiecesMap>().at(Square::D1);

            app.world_mut().trigger(MovePiece::new(queen, Square::D1, Square::D8, None, false));
            app.update();

            let capture_state = app.world().resource::<CaptureState>();
            assert_eq!(2, capture_state[PieceColor::WHITE][PieceType::ROOK].count);
            assert_eq!(Some((PieceColor::WHITE, 9)), capture_state.get_advantage());
        }

        #[test]
        fn counts_promoted_pawn_as_captured() {
            // White still has its queen, so the queen that it promotes to is a second one.
            let mut app = build_app("7k/P7/8/8/8/8/8/3QK3 w - - 0 1");
            let pawn = app.world().resource::<PiecesMap>().at(Square::A7);

            let promotion = Some(PieceType::QUEEN);
            app.world_mut().trigger(MovePiece::new(pawn, Square::A7, Square::A8, promotion, false));
            app.update();

            let capture_state = app.world().resource::<CaptureState>();
            assert_eq!(8, capture_state[PieceColor::BLACK][PieceType::PAWN].count);
            assert_eq!(0, capture_state[PieceColor::BLACK][PieceType::QUEEN].count);
        }

        #[test]
        fn adds_piece_beyond_starting_set_to_advantage() {
            // White still has its queen, so the queen that it promotes to is a second one.
            let mut app = build_app("7k/P7/8/8/8/8/8/3QK3 w - - 0 1");
            let pawn = app.world().resource::<PiecesMap>().at(Square::A7);
            let advantage = app.world().resource::<CaptureState>().get_advantage();
            assert_eq!(Some((PieceColor::WHITE, 10)), advantage);

            let promotion = Some(PieceType::QUEEN);
            app.world_mut().trigger(MovePiece::new(pawn, Square::A7, Square::A8, promotion, false));
            app.update();

            // The advantage grows by the value of the queen less that of the pawn.
            let advantage = app.world().resource::<CaptureState>().get_advantage();
            assert_eq!(Some((PieceColor::WHITE, 18)), advantage);
        }

        #[test]
        fn removes_capture_of_piece_type_that_pawn_promotes_to() {
            // White has already lost its queen.
            let mut app = build_app("7k/P7/8/8/8/8/8/4K3 w - - 0 1");
            let pawn = app.world().resource::<PiecesMap>().at(Square::A7);
            let capture_state = app.world().resource::<CaptureState>();
            assert_eq!(1, capture_state[PieceColor::BLACK][PieceType::QUEEN].count);

            let promotion = Some(PieceType::QUEEN);
            app.world_mut().trigger(MovePiece::new(pawn, Square::A7, Square::A8, promotion, false));
            app.update();

            let capture_state = app.world().resource::<CaptureState>();
            assert_eq!(0, capture_state[PieceColor::BLACK][PieceType::QUEEN].count);
            assert_eq!(8, capture_state[PieceColor::BLACK][PieceType::PAWN].count);
        }

        #[test]
        fn counts_no_capture_of_piece_beyond_starting_set() {
            // White promotes to a second queen, and Black captures the queen that White started
            // with.
            let mut app = build_app("1r1rk3/P7/8/8/8/8/8/3QK3 w - - 0 1");
            let pawn = app.world().resource::<PiecesMap>().at(Square::A7);
            let rook = app.world().resource::<PiecesMap>().at(Square::D8);
            let promotion = Some(PieceType::QUEEN);
            app.world_mut().trigger(MovePiece::new(pawn, Square::A7, Square::A8, promotion, false));
            app.update();

            app.world_mut().trigger(MovePiece::new(rook, Square::D8, Square::D1, None, false));
            app.update();

            let capture_state = app.world().resource::<CaptureState>();
            assert_eq!(0, capture_state[PieceColor::BLACK][PieceType::QUEEN].count);
            assert_eq!(Some((PieceColor::BLACK, 1)), capture_state.get_advantage());
        }

        #[test]
        fn counts_captured_promoted_piece_as_its_promoted_type() {
            // White has already lost its queen, and Black captures the queen that White promotes
            // to.
            let mut app = build_app("1r5k/P7/8/8/8/8/8/7K w - - 0 1");
            let pawn = app.world().resource::<PiecesMap>().at(Square::A7);
            let rook = app.world().resource::<PiecesMap>().at(Square::B8);
            let promotion = Some(PieceType::QUEEN);
            app.world_mut().trigger(MovePiece::new(pawn, Square::A7, Square::A8, promotion, false));
            app.update();

            app.world_mut().trigger(MovePiece::new(rook, Square::B8, Square::A8, None, false));
            app.update();

            let capture_state = app.world().resource::<CaptureState>();
            assert_eq!(8, capture_state[PieceColor::BLACK][PieceType::PAWN].count);
            assert_eq!(1, capture_state[PieceColor::BLACK][PieceType::QUEEN].count);
        }
    }
}
