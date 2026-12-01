use bevy::prelude::*;
use chess::File;

use crate::game::{board::AnimatePiece, game_over::GameOver, mouse::Dragging};

use super::{
    BoardState, Captured, GameStatus, PieceColor, PieceMeta, PieceType, PiecesMap, PromotedPawn,
    PromotingPiece, Square, TilesMap,
};

#[derive(EntityEvent, Debug, PartialEq, Eq)]
pub struct MovePiece {
    pub entity: Entity,
    pub from_sq: Square,
    pub to_sq: Square,
    pub promotion: Option<PieceType>,
    pub animate: bool,
}

impl MovePiece {
    pub fn new(
        entity: Entity,
        from_sq: Square,
        to_sq: Square,
        promotion: Option<PieceType>,
        animate: bool,
    ) -> Self {
        Self { entity, from_sq, to_sq, promotion, animate }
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
    let MovePiece { entity, from_sq, to_sq, promotion, animate } = *move_piece;
    let Ok((mut meta, mut image)) = q_info.get_mut(entity) else { return };
    // The type that makes the move. A promotion changes the type of the piece below.
    let PieceMeta { color, typ } = *meta;

    trace!(?color, ?typ, %from_sq, %to_sq, ?promotion, "Move piece");

    // The move ends the drag of the piece, also when it only starts a promotion
    commands.entity(entity).remove::<Dragging>();

    if let Some(promo_typ) = promotion {
        // Update the piece type and texture
        meta.typ = promo_typ;
        image.image = asset_server.load(meta.asset_path());
        commands.entity(entity).insert(PromotedPawn);
    } else if typ == PieceType::PAWN && to_sq.get_rank() == color.to_their_backrank() {
        // Start promotion
        commands.entity(entity).insert(PromotingPiece::new(from_sq, to_sq));
        return;
    }

    // Update piece maps
    commands.queue(UpdatePieceState::new(color, from_sq, to_sq));

    // Move UI piece
    commands.queue(MoveUiPiece::new(entity, from_sq, to_sq, animate));

    let is_capture = pieces_map.has(to_sq);
    let is_en_passant = board_state.move_is_en_passant(color, to_sq);

    let mut is_castle = false;
    if typ == PieceType::KING {
        let castle_rights = board_state.my_castle_rights();
        let back_rank = color.to_my_backrank();
        let kingside_sq = Square::from_coords(back_rank, File::G);
        let queenside_sq = Square::from_coords(back_rank, File::C);

        // Move UI rook
        if castle_rights.has_kingside() && to_sq == kingside_sq {
            let from_sq = Square::from_coords(back_rank, File::H);
            let to_sq = Square::from_coords(back_rank, File::F);
            let entity = pieces_map.at(from_sq);
            commands.queue(UpdatePieceState::new(color, from_sq, to_sq));
            commands.queue(MoveUiPiece::new(entity, from_sq, to_sq, true));
            is_castle = true;
        } else if castle_rights.has_queenside() && to_sq == queenside_sq {
            let from_sq = Square::from_coords(back_rank, File::A);
            let to_sq = Square::from_coords(back_rank, File::D);
            let entity = pieces_map.at(from_sq);
            commands.queue(UpdatePieceState::new(color, from_sq, to_sq));
            commands.queue(MoveUiPiece::new(entity, from_sq, to_sq, true));
            is_castle = true;
        }
    }

    commands.queue(UpdateBoardState::new(from_sq, to_sq, color, typ, promotion, is_capture));

    commands.trigger(MovePieceCompleted {
        is_promotion: promotion.is_some(),
        is_capture: is_capture || is_en_passant,
        is_castle,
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

        if let Some(mut square) = world.entity_mut(entity).get_mut::<Square>() {
            *square = to_sq;
        }

        if animate {
            AnimatePiece::new(entity, from_sq, to_sq).apply(world);
        } else {
            let to_tile_entity = world.resource::<TilesMap>().at(to_sq);
            world.entity_mut(entity).insert(ChildOf(to_tile_entity));
        }
    }
}

struct UpdatePieceState {
    color: PieceColor,
    from_sq: Square,
    to_sq: Square,
}

impl UpdatePieceState {
    fn new(color: PieceColor, from_sq: Square, to_sq: Square) -> Self {
        Self { color, from_sq, to_sq }
    }
}

impl Command for UpdatePieceState {
    type Out = ();

    fn apply(self, world: &mut World) -> Self::Out {
        let Self { color, from_sq, to_sq } = self;
        world.resource_scope(|world, mut pieces_map: Mut<PiecesMap>| {
            let mut board_state = world.resource_mut::<BoardState>();
            let captured = board_state.update_piece(&mut pieces_map, color, from_sq, to_sq);
            if let Some(piece) = captured {
                world.trigger(Captured(piece));
            }
        });
    }
}

struct UpdateBoardState {
    from_sq: Square,
    to_sq: Square,
    color: PieceColor,
    typ: PieceType,
    promotion: Option<PieceType>,
    is_capture: bool,
}

impl UpdateBoardState {
    fn new(
        from_sq: Square,
        to_sq: Square,
        color: PieceColor,
        typ: PieceType,
        promotion: Option<PieceType>,
        is_capture: bool,
    ) -> Self {
        Self { from_sq, to_sq, color, typ, promotion, is_capture }
    }
}

impl Command for UpdateBoardState {
    type Out = ();

    fn apply(self, world: &mut World) -> Self::Out {
        let Self { from_sq, to_sq, color, typ, promotion, is_capture } = self;
        let mut board_state = world.resource_mut::<BoardState>();

        // Update `chess::Board`
        board_state.make_board_move(from_sq, to_sq, promotion);

        if typ == PieceType::PAWN || is_capture {
            board_state.reset_half_move_clock();
        } else {
            board_state.inc_half_move_clock();
        }

        if color == PieceColor::BLACK {
            board_state.inc_full_move_count();
        }

        let game_status = board_state.game_status();
        *world.resource_mut::<GameStatus>() = game_status;

        if game_status.is_game_over() {
            world.trigger(GameOver);
        }
    }
}

#[derive(Event)]
pub struct MovePieceCompleted {
    pub is_promotion: bool,
    pub is_capture: bool,
    pub is_castle: bool,
    pub color: PieceColor,
}

#[cfg(test)]
mod tests {
    use crate::{
        game::{LoadGame, menu::test::TestMenuStateInGamePlugin, ui::GameUiPlugin},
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
        app.world_mut().trigger(LoadGame::in_game(fen.parse().unwrap(), 0, 1));
        app.update();
        app
    }

    #[test]
    fn promotion_changes_piece_type() {
        let mut app = build_app("8/P7/8/8/8/8/8/k6K w - - 0 1");
        let pawn = app.world().resource::<PiecesMap>().at(Square::A7);

        let promotion = Some(PieceType::QUEEN);
        app.world_mut().trigger(MovePiece::new(pawn, Square::A7, Square::A8, promotion, false));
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
        let king = app.world().resource::<PiecesMap>().at(Square::A1);
        let promotion = Some(PieceType::QUEEN);
        app.world_mut().trigger(MovePiece::new(pawn, Square::A7, Square::A8, promotion, false));
        app.update();
        app.world_mut().trigger(MovePiece::new(king, Square::A1, Square::B2, None, false));
        app.update();

        app.world_mut().trigger(MovePiece::new(pawn, Square::A8, Square::B8, None, false));

        app.update();

        assert!(!app.world().entity(pawn).contains::<PromotingPiece>());
        assert_eq!(pawn, app.world().resource::<PiecesMap>().at(Square::B8));
    }
}
