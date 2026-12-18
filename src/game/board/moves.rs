use bevy::prelude::*;

use crate::game::{board::AnimatePiece, game_over::GameOver, mouse::Dragging};

use super::{
    BoardState, PieceColor, PieceMeta, PieceType, PiecesMap, PromotingPiece, Square, TilesMap,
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

pub fn move_piece(
    move_piece: On<MovePiece>,
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    pieces_map: Res<PiecesMap>,
    board_state: Res<BoardState>,
    mut q_info: Query<(&mut PieceMeta, &mut ImageNode)>,
) {
    let MovePiece { from_sq, to_sq, promotion, animate } = *move_piece;
    let entity = pieces_map.at(from_sq);
    let Ok((mut meta, mut image)) = q_info.get_mut(entity) else { return };
    // The type that makes the move. A promotion changes the type of the piece below.
    let PieceMeta { color, typ } = *meta;

    trace!(?color, ?typ, %from_sq, %to_sq, ?promotion, "Move piece");

    // The move ends the drag of the piece, also when it only starts a promotion
    commands.entity(entity).remove::<Dragging>();

    let description = board_state.describe_move(from_sq, to_sq).unwrap_or_else(|| {
        panic!("Failed to move piece from {from_sq} to {to_sq}: the move is not legal")
    });

    if let Some(promo_typ) = promotion {
        // Update the piece type and texture
        meta.typ = promo_typ;
        image.image = asset_server.load(meta.asset_path());
    } else if description.is_promotion {
        // Start promotion
        commands.entity(entity).insert(PromotingPiece::new(from_sq, to_sq));
        return;
    }

    if let Some(captured) = description.captured_sq.and_then(|sq| pieces_map.get(sq)) {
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
    if let Some((rook_from_sq, rook_to_sq)) = description.castle_rook_move {
        let rook = pieces_map.at(rook_from_sq);
        commands.entity(rook).insert(rook_to_sq);
        commands.queue(MoveUiPiece::new(rook, rook_from_sq, rook_to_sq, true));
    }

    commands.queue(UpdateBoardState::new(from_sq, to_sq, promotion));

    commands.trigger(MovePieceCompleted {
        from_sq,
        to_sq,
        is_promotion: promotion.is_some(),
        is_capture: description.captured_sq.is_some(),
        is_castle: description.castle_rook_move.is_some(),
        color,
    });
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

struct UpdateBoardState {
    from_sq: Square,
    to_sq: Square,
    promotion: Option<PieceType>,
}

impl UpdateBoardState {
    fn new(from_sq: Square, to_sq: Square, promotion: Option<PieceType>) -> Self {
        Self { from_sq, to_sq, promotion }
    }
}

impl Command for UpdateBoardState {
    type Out = ();

    fn apply(self, world: &mut World) -> Self::Out {
        let Self { from_sq, to_sq, promotion } = self;
        let mut board_state = world.resource_mut::<BoardState>();

        // Update `shakmaty::Chess`, which advances its own move counts
        board_state.make_board_move(from_sq, to_sq, promotion);

        if let Some(kind) = board_state.game_over() {
            world.trigger(GameOver(kind));
        }
    }
}

/// The move of a piece from `from_sq` to `to_sq` has been made on the board.
///
/// A move that only starts a promotion does not trigger this event. The move that finishes the
/// promotion does.
#[derive(Event)]
pub struct MovePieceCompleted {
    pub from_sq: Square,
    pub to_sq: Square,
    pub is_promotion: bool,
    pub is_capture: bool,
    pub is_castle: bool,
    pub color: PieceColor,
}

#[cfg(test)]
mod tests {
    use crate::{
        game::{
            LoadGame,
            board::{GameOverKind, parse_board},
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
