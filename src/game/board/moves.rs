use bevy::prelude::*;

use crate::game::{board::AnimatePiece, game_over::GameOver};

use super::{
    BoardState, ChessBoardExts, PieceColor, PieceMeta, PieceType, PiecesMap, Square, TilesMap,
};

/// Move the piece on `from_sq` to `to_sq`.
///
/// A pawn's move to the last rank promotes the pawn to the piece type of `promotion`, or starts a
/// promotion when `promotion` is `None`.
#[derive(Event, Debug, PartialEq, Eq)]
pub struct MovePiece {
    pub from_sq: Square,
    pub to_sq: Square,
    pub promotion: Option<PieceType>,
    pub animate: bool,
}

impl MovePiece {
    pub fn new(
        from_sq: Square,
        to_sq: Square,
        promotion: Option<PieceType>,
        animate: bool,
    ) -> Self {
        Self { from_sq, to_sq, promotion, animate }
    }
}

/// Make the given move in the board state, then trigger `MovePieceCompleted` with what the move
/// did, and `GameOver` when the move ends the game.
///
/// Start a promotion instead when the move takes a pawn to the last rank and is given no piece type
/// to promote to. The board state then stays as it is.
///
/// Panic when the move is not legal.
pub(super) fn move_piece(
    move_piece: On<MovePiece>,
    mut commands: Commands,
    mut board_state: ResMut<BoardState>,
) {
    let MovePiece { from_sq, to_sq, promotion, animate } = *move_piece;

    let description = board_state.describe_move(from_sq, to_sq).unwrap_or_else(|| {
        panic!("Failed to move piece from {from_sq} to {to_sq}: the move is not legal")
    });
    // A legal move has a piece on the square that it moves from
    let PieceMeta { color, typ } = board_state.board().get_piece_meta(from_sq).unwrap();

    trace!(?color, ?typ, %from_sq, %to_sq, ?promotion, "Move piece");

    if promotion.is_none() && description.is_promotion {
        commands.trigger(StartPromotion { from_sq, to_sq });
        return;
    }

    // Update `shakmaty::Chess`, which advances its own move counts
    board_state.make_board_move(from_sq, to_sq, promotion);

    if let Some(kind) = board_state.game_over() {
        commands.trigger(GameOver(kind));
    }

    commands.trigger(MovePieceCompleted {
        from_sq,
        to_sq,
        color,
        promotion,
        captured_sq: description.captured_sq,
        castle_rook_move: description.castle_rook_move,
        animate,
    });
}

/// Start the promotion of the pawn that moves from `from_sq` to `to_sq`.
#[derive(Event, Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartPromotion {
    pub from_sq: Square,
    pub to_sq: Square,
}

/// The move of a piece from `from_sq` to `to_sq` has been made in the board state.
///
/// A move that only starts a promotion does not trigger this event. The move that finishes the
/// promotion does.
#[derive(Event, Clone, Copy, Debug, PartialEq, Eq)]
pub struct MovePieceCompleted {
    pub from_sq: Square,
    pub to_sq: Square,
    /// The color of the piece that moved.
    pub color: PieceColor,
    /// The piece type that the pawn promoted to, when the move is a promotion.
    pub promotion: Option<PieceType>,
    /// The square of the piece that the move captured.
    ///
    /// The square is `to_sq`, except for an en passant capture. That one took the pawn that is one
    /// square behind `to_sq`, as seen from the color that moved.
    pub captured_sq: Option<Square>,
    /// The squares that the rook moved from and to when the move is a castle, in that order.
    pub castle_rook_move: Option<(Square, Square)>,
    /// Whether the piece is animated to `to_sq`.
    pub animate: bool,
}

/// Update the pieces on the board for the given completed move.
///
/// Move the piece to its square, and with it the rook of a castle. Hide the captured piece, and
/// change the type of a pawn that promotes.
pub(super) fn update_pieces_on_move_piece_completed(
    move_piece_completed: On<MovePieceCompleted>,
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    pieces_map: Res<PiecesMap>,
    mut q_info: Query<(&mut PieceMeta, &mut ImageNode)>,
) {
    let MovePieceCompleted {
        from_sq,
        to_sq,
        promotion,
        captured_sq,
        castle_rook_move,
        animate,
        ..
    } = *move_piece_completed;
    let entity = pieces_map.at(from_sq);

    if let Some(promo_typ) = promotion
        && let Ok((mut meta, mut image)) = q_info.get_mut(entity)
    {
        // Update the piece type and texture
        meta.typ = promo_typ;
        image.image = asset_server.load(meta.asset_path());
    }

    if let Some(captured) = captured_sq.and_then(|sq| pieces_map.get(sq)) {
        if let Ok((&PieceMeta { color, typ }, _)) = q_info.get(captured) {
            trace!(?color, ?typ, "Capture piece");
        }
        // A captured piece is hidden and has no square. Remove its square before the piece that
        // moves gets one, because the pieces map holds one piece per square.
        commands.entity(captured).remove::<Square>().insert(Visibility::Hidden);
    }

    // Move the piece to its square, which the pieces map follows
    commands.entity(entity).insert(to_sq);

    // Move UI piece
    commands.queue(MoveUiPiece::new(entity, from_sq, to_sq, animate));

    // A castle also moves its rook
    if let Some((rook_from_sq, rook_to_sq)) = castle_rook_move {
        let rook = pieces_map.at(rook_from_sq);
        commands.entity(rook).insert(rook_to_sq);
        commands.queue(MoveUiPiece::new(rook, rook_from_sq, rook_to_sq, true));
    }
}

pub struct MoveUiPiece {
    entity: Entity,
    from_sq: Square,
    to_sq: Square,
    animate: bool,
}

impl MoveUiPiece {
    pub fn new(entity: Entity, from_sq: Square, to_sq: Square, animate: bool) -> Self {
        Self { entity, from_sq, to_sq, animate }
    }
}

impl Command for MoveUiPiece {
    type Out = ();

    fn apply(self, world: &mut World) -> Self::Out {
        let Self { entity, from_sq, to_sq, animate } = self;
        trace!(to_sq = %to_sq, "Move UI piece");

        if animate {
            AnimatePiece::new(entity, from_sq, to_sq).apply(world);
        } else {
            let to_tile_entity = world.resource::<TilesMap>().at(to_sq);
            world.entity_mut(entity).insert(ChildOf(to_tile_entity));
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        game::{
            LoadGame,
            board::{GameOverKind, PromotingPiece, parse_board},
            menu::GameMenuLogicPlugin,
            ui::GameUiPlugin,
        },
        utils::GameTestPlugin,
    };

    use super::*;

    /// Build an app with the game UI, and load the board of the given FEN.
    fn build_app(fen: &str) -> App {
        let mut app = App::new();
        app.add_plugins(GameTestPlugin);
        app.add_plugins(GameMenuLogicPlugin);
        app.add_plugins(GameUiPlugin);
        app.update();
        app.world_mut().trigger(LoadGame::in_game(parse_board(fen).unwrap()));
        app.update();
        app
    }

    mod move_piece {
        use super::*;

        /// The `MovePieceCompleted` events that are triggered, in order.
        #[derive(Resource, Default)]
        struct CompletedMoves(Vec<MovePieceCompleted>);

        /// The `StartPromotion` events that are triggered, in order.
        #[derive(Resource, Default)]
        struct StartedPromotions(Vec<StartPromotion>);

        /// Build an app with only the observer of `MovePiece` and the board state of the given FEN.
        fn build_board_state_app(fen: &str) -> App {
            let mut app = App::new();
            app.insert_resource(BoardState::new(parse_board(fen).unwrap()));
            app.init_resource::<CompletedMoves>();
            app.init_resource::<StartedPromotions>();
            app.add_observer(move_piece);
            app.add_observer(
                |completed: On<MovePieceCompleted>, mut moves: ResMut<CompletedMoves>| {
                    moves.0.push(*completed);
                },
            );
            app.add_observer(
                |start_promotion: On<StartPromotion>, mut promotions: ResMut<StartedPromotions>| {
                    promotions.0.push(*start_promotion);
                },
            );
            app
        }

        #[test]
        fn makes_move_in_board_state() {
            let mut app = build_board_state_app("4k3/8/8/8/8/8/8/3QK3 w - - 0 1");

            app.world_mut().trigger(MovePiece::new(Square::D1, Square::D8, None, false));
            app.update();

            let expected = "3Qk3/8/8/8/8/8/8/4K3 b - - 1 1";
            assert_eq!(expected, app.world().resource::<BoardState>().fen());
        }

        /// The expected `MovePieceCompleted` event of the white queen's move from `d1` to `d4`,
        /// which the events of the test cases are based on.
        const QUIET_MOVE: MovePieceCompleted = MovePieceCompleted {
            from_sq: Square::D1,
            to_sq: Square::D4,
            color: PieceColor::WHITE,
            promotion: None,
            captured_sq: None,
            castle_rook_move: None,
            animate: false,
        };

        /// Test cases for the `MovePieceCompleted` event that a move triggers.
        ///
        /// Each case holds:
        ///
        /// 1. A label.
        /// 2. The expected event.
        /// 3. The FEN of the board before the move.
        /// 4. The move.
        const CASES: [(&str, MovePieceCompleted, &str, MovePiece); 7] = [
            (
                "quiet move",
                QUIET_MOVE,
                "4k3/8/8/8/8/8/8/3QK3 w - - 0 1",
                MovePiece {
                    from_sq: Square::D1,
                    to_sq: Square::D4,
                    promotion: None,
                    animate: false,
                },
            ),
            (
                "animated move",
                MovePieceCompleted { animate: true, ..QUIET_MOVE },
                "4k3/8/8/8/8/8/8/3QK3 w - - 0 1",
                MovePiece {
                    from_sq: Square::D1,
                    to_sq: Square::D4,
                    promotion: None,
                    animate: true,
                },
            ),
            (
                "move of black",
                MovePieceCompleted {
                    from_sq: Square::E8,
                    to_sq: Square::F7,
                    color: PieceColor::BLACK,
                    ..QUIET_MOVE
                },
                "4k3/8/8/8/8/8/8/3QK3 b - - 0 1",
                MovePiece {
                    from_sq: Square::E8,
                    to_sq: Square::F7,
                    promotion: None,
                    animate: false,
                },
            ),
            (
                "capture",
                MovePieceCompleted {
                    to_sq: Square::D8,
                    captured_sq: Some(Square::D8),
                    ..QUIET_MOVE
                },
                "3rk3/8/8/8/8/8/8/3QK3 w - - 0 1",
                MovePiece {
                    from_sq: Square::D1,
                    to_sq: Square::D8,
                    promotion: None,
                    animate: false,
                },
            ),
            (
                "en passant",
                MovePieceCompleted {
                    from_sq: Square::E5,
                    to_sq: Square::D6,
                    captured_sq: Some(Square::D5),
                    ..QUIET_MOVE
                },
                "4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1",
                MovePiece {
                    from_sq: Square::E5,
                    to_sq: Square::D6,
                    promotion: None,
                    animate: false,
                },
            ),
            (
                "castle",
                MovePieceCompleted {
                    from_sq: Square::E1,
                    to_sq: Square::G1,
                    castle_rook_move: Some((Square::H1, Square::F1)),
                    ..QUIET_MOVE
                },
                "4k3/8/8/8/8/8/8/4K2R w K - 0 1",
                MovePiece {
                    from_sq: Square::E1,
                    to_sq: Square::G1,
                    promotion: None,
                    animate: false,
                },
            ),
            (
                "promotion",
                MovePieceCompleted {
                    from_sq: Square::A7,
                    to_sq: Square::A8,
                    promotion: Some(PieceType::QUEEN),
                    ..QUIET_MOVE
                },
                "8/P7/8/8/8/8/8/k6K w - - 0 1",
                MovePiece {
                    from_sq: Square::A7,
                    to_sq: Square::A8,
                    promotion: Some(PieceType::QUEEN),
                    animate: false,
                },
            ),
        ];

        #[test]
        fn completes_move_with_what_it_did() {
            for (label, expected, fen, mov) in CASES {
                let mut app = build_board_state_app(fen);

                app.world_mut().trigger(mov);
                app.update();

                let completed_moves = &app.world().resource::<CompletedMoves>().0;
                assert_eq!(&vec![expected], completed_moves, "case: {label}");
            }
        }

        #[test]
        fn pawn_move_to_last_rank_without_piece_type_starts_promotion() {
            let mut app = build_board_state_app("8/P7/8/8/8/8/8/k6K w - - 0 1");

            app.world_mut().trigger(MovePiece::new(Square::A7, Square::A8, None, false));
            app.update();

            let expected = vec![StartPromotion { from_sq: Square::A7, to_sq: Square::A8 }];
            assert_eq!(expected, app.world().resource::<StartedPromotions>().0);
        }

        #[test]
        fn move_that_starts_promotion_is_not_made() {
            let fen = "8/P7/8/8/8/8/8/k6K w - - 0 1";
            let mut app = build_board_state_app(fen);

            app.world_mut().trigger(MovePiece::new(Square::A7, Square::A8, None, false));
            app.update();

            assert_eq!(fen, app.world().resource::<BoardState>().fen());
            assert!(app.world().resource::<CompletedMoves>().0.is_empty());
        }

        #[test]
        fn move_with_piece_type_starts_no_promotion() {
            let mut app = build_board_state_app("8/P7/8/8/8/8/8/k6K w - - 0 1");
            let promotion = Some(PieceType::QUEEN);

            app.world_mut().trigger(MovePiece::new(Square::A7, Square::A8, promotion, false));
            app.update();

            assert!(app.world().resource::<StartedPromotions>().0.is_empty());
        }
    }

    #[test]
    fn move_updates_pieces_map() {
        let mut app = build_app("4k3/8/8/8/8/8/8/3QK3 w - - 0 1");
        let queen = app.world().resource::<PiecesMap>().at(Square::D1);

        app.world_mut().trigger(MovePiece::new(Square::D1, Square::D8, None, false));
        app.update();

        let pieces_map = app.world().resource::<PiecesMap>();
        assert_eq!(queen, pieces_map.at(Square::D8));
        assert!(!pieces_map.has(Square::D1));
    }

    #[test]
    fn capture_replaces_captured_piece_in_pieces_map() {
        let mut app = build_app("3rk3/8/8/8/8/8/8/3QK3 w - - 0 1");
        let queen = app.world().resource::<PiecesMap>().at(Square::D1);
        let rook = app.world().resource::<PiecesMap>().at(Square::D8);

        app.world_mut().trigger(MovePiece::new(Square::D1, Square::D8, None, false));
        app.update();

        let pieces_map = app.world().resource::<PiecesMap>();
        assert_eq!(queen, pieces_map.at(Square::D8));
        assert!(!pieces_map.has(Square::D1));
        assert_eq!(Some(&Visibility::Hidden), app.world().entity(rook).get::<Visibility>());
    }

    #[test]
    fn en_passant_captures_pawn_behind_destination() {
        let mut app = build_app("4k3/8/8/3pP3/4N3/8/8/4K3 w - d6 0 2");
        let white_pawn = app.world().resource::<PiecesMap>().at(Square::E5);
        let black_pawn = app.world().resource::<PiecesMap>().at(Square::D5);

        app.world_mut().trigger(MovePiece::new(Square::E5, Square::D6, None, false));
        app.update();

        let pieces_map = app.world().resource::<PiecesMap>();
        assert_eq!(white_pawn, pieces_map.at(Square::D6));
        assert!(!pieces_map.has(Square::E5));
        assert!(!pieces_map.has(Square::D5));
        assert_eq!(Some(&Visibility::Hidden), app.world().entity(black_pawn).get::<Visibility>());
    }

    #[test]
    fn knight_on_en_passant_square_captures_nothing() {
        let mut app = build_app("4k3/8/8/3pP3/4N3/8/8/4K3 w - d6 0 2");
        let white_knight = app.world().resource::<PiecesMap>().at(Square::E4);
        let black_pawn = app.world().resource::<PiecesMap>().at(Square::D5);

        app.world_mut().trigger(MovePiece::new(Square::E4, Square::D6, None, false));
        app.update();

        let pieces_map = app.world().resource::<PiecesMap>();
        assert_eq!(white_knight, pieces_map.at(Square::D6));
        assert_eq!(black_pawn, pieces_map.at(Square::D5));
        assert!(!pieces_map.has(Square::E4));
        assert_eq!(
            Some(&Visibility::Inherited),
            app.world().entity(black_pawn).get::<Visibility>()
        );
    }

    #[test]
    fn castle_updates_pieces_map_for_rook() {
        let mut app = build_app("4k3/8/8/8/8/8/8/4K2R w K - 0 1");
        let king = app.world().resource::<PiecesMap>().at(Square::E1);
        let rook = app.world().resource::<PiecesMap>().at(Square::H1);

        app.world_mut().trigger(MovePiece::new(Square::E1, Square::G1, None, false));
        app.update();

        let pieces_map = app.world().resource::<PiecesMap>();
        assert_eq!(king, pieces_map.at(Square::G1));
        assert_eq!(rook, pieces_map.at(Square::F1));
        assert!(!pieces_map.has(Square::E1));
        assert!(!pieces_map.has(Square::H1));
    }

    #[test]
    fn promotion_changes_piece_type() {
        let mut app = build_app("8/P7/8/8/8/8/8/k6K w - - 0 1");
        let pawn = app.world().resource::<PiecesMap>().at(Square::A7);

        let promotion = Some(PieceType::QUEEN);
        app.world_mut().trigger(MovePiece::new(Square::A7, Square::A8, promotion, false));
        app.update();

        let expected = PieceMeta::new(PieceColor::WHITE, PieceType::QUEEN);
        assert_eq!(Some(&expected), app.world().entity(pawn).get::<PieceMeta>());
    }

    #[test]
    fn promoted_piece_does_not_promote_again_on_back_rank() {
        // Bug reproduction:
        // - Promote the white pawn on `a7` to a queen
        // - `Kb2`
        // - Move the queen from `a8` to `b8`, which starts a second promotion

        let mut app = build_app("8/P7/8/8/8/8/8/k6K w - - 0 1");
        let pawn = app.world().resource::<PiecesMap>().at(Square::A7);
        let promotion = Some(PieceType::QUEEN);
        app.world_mut().trigger(MovePiece::new(Square::A7, Square::A8, promotion, false));
        app.update();
        app.world_mut().trigger(MovePiece::new(Square::A1, Square::B2, None, false));
        app.update();

        app.world_mut().trigger(MovePiece::new(Square::A8, Square::B8, None, false));

        app.update();

        assert!(!app.world().entity(pawn).contains::<PromotingPiece>());
        assert_eq!(pawn, app.world().resource::<PiecesMap>().at(Square::B8));
    }

    #[test]
    fn move_that_ends_game_triggers_game_over_with_kind() {
        /// The kinds of the `GameOver` events that are triggered.
        #[derive(Resource, Default)]
        struct GameOverKinds(Vec<GameOverKind>);

        // The queen mates on `g7`, where the king protects it.
        let mut app = build_app("7k/Q7/6K1/8/8/8/8/8 w - - 0 1");
        app.init_resource::<GameOverKinds>();
        app.add_observer(|game_over: On<GameOver>, mut kinds: ResMut<GameOverKinds>| {
            kinds.0.push(game_over.0);
        });

        app.world_mut().trigger(MovePiece::new(Square::A7, Square::G7, None, false));
        app.update();

        let kinds = &app.world().resource::<GameOverKinds>().0;
        assert_eq!(&vec![GameOverKind::Checkmate], kinds);
    }
}
