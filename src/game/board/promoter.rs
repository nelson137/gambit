use std::iter;

use bevy::{
    picking::cursor::{EntityCursor, OverrideCursor},
    prelude::*,
    window::SystemCursorIcon,
};

use crate::{
    game::{board::MovePiece, consts::z},
    utils::text_font,
};

use super::{PieceColor, PieceMeta, PieceType, PiecesMap, Square, StartPromotion, Tile, TilesMap};

pub struct PromotionPlugin;

impl Plugin for PromotionPlugin {
    fn build(&self, app: &mut App) {
        // Observers
        app.add_observer(promote_piece_on_start_promotion);
        app.add_observer(PromotingPiece::on_add);
        app.add_observer(PromotingPiece::on_remove);
        app.add_observer(finish_promotion_on_press);
        // Systems
        app.add_systems(Startup, promoters.spawn());
        app.add_systems(Update, promotion_ui_sizes);
    }
}

#[derive(Component, Clone, Default)]
pub struct PromotionUi(PieceColor);

#[derive(Component, Clone, Default, Debug)]
pub struct PromotionButton(PieceType);

#[derive(Component, Clone, Default)]
pub struct PromotionCancelButton;

/// `#f1f1f1`
const CANCEL_BUTTON_BG_COLOR: Color =
    Color::srgb(0xf1 as f32 / 255.0, 0xf1 as f32 / 255.0, 0xf1 as f32 / 255.0);

/// `#8b8987`
const CANCEL_BUTTON_FG_COLOR: Color =
    Color::srgb(0x8b as f32 / 255.0, 0x89 as f32 / 255.0, 0x87 as f32 / 255.0);

fn promoters() -> impl SceneList {
    bsn_list! {
        @promoter(PieceColor::WHITE)
        --
        @promoter(PieceColor::BLACK)
    }
}

fn promoter(color: PieceColor) -> impl Scene {
    let (top, bottom, flex_direction) = if color == PieceColor::WHITE {
        (px(0.0), auto(), FlexDirection::Column)
    } else {
        (auto(), px(0.0), FlexDirection::ColumnReverse)
    };
    bsn! {
        Name::new(format!("Promoter ({color})"))
        PromotionUi(color)
        Visibility::Hidden
        GlobalZIndex(z::G_PROMOTER)
        Node {
            position_type: PositionType::Absolute,
            left: px(0.0),
            top,
            bottom,
            flex_direction,
        }
        Children [
            @promoter_piece_button(color, PieceType::QUEEN)
            --
            @promoter_piece_button(color, PieceType::KNIGHT)
            --
            @promoter_piece_button(color, PieceType::ROOK)
            --
            @promoter_piece_button(color, PieceType::BISHOP)
            --
            @promoter_cancel_button(color)
        ]
    }
}

fn promoter_piece_button(color: PieceColor, typ: PieceType) -> impl Scene {
    let asset_path = PieceMeta::new(color, typ).asset_path();
    bsn! {
        Name::new(format!("Promotion Button ({color}) ({typ})"))
        PromotionButton(typ)
        Node
        BackgroundColor(Color::WHITE)
        Children [
            Name::new(format!("Promotion Piece ({color}) ({typ})"))
            ImageNode { image: asset_path }
            Node { width: percent(100.0), height: percent(100.0) }
        ]
    }
}

fn promoter_cancel_button(color: PieceColor) -> impl Scene {
    bsn! {
        Name::new(format!("Promotion Cancel Button Wrapper ({color})"))
        Node
        Children [
            Name::new(format!("Promotion Cancel Button ({color})"))
            PromotionCancelButton
            BackgroundColor(CANCEL_BUTTON_BG_COLOR)
            Node {
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                width: percent(100.0),
            }
            Children [
                Text("x")
                @text_font(24., FontWeight::BOLD)
                TextColor(CANCEL_BUTTON_FG_COLOR)
            ]
        ]
    }
}

#[derive(Component, Clone, Copy)]
#[component(immutable, storage = "SparseSet")]
pub struct PromotingPiece {
    from_sq: Square,
    to_sq: Square,
}

impl PromotingPiece {
    pub fn new(from_sq: Square, to_sq: Square) -> Self {
        Self { from_sq, to_sq }
    }
}

impl PromotingPiece {
    fn on_add(
        add: On<Add<Self>>,
        mut commands: Commands,
        mut override_cursor: ResMut<OverrideCursor>,
        tiles_map: Res<TilesMap>,
        q_promoting: Query<&Self>,
        q_piece_meta: Query<&PieceMeta>,
        mut q_visibility: Query<&mut Visibility>,
        mut q_promoters: Query<(Entity, &PromotionUi)>,
    ) {
        // Show the default cursor for as long as the piece is being promoted
        override_cursor.0 = Some(EntityCursor::System(SystemCursorIcon::Default));

        let Ok(&Self { from_sq, to_sq, .. }) = q_promoting.get(add.entity) else { return };
        let Ok(&PieceMeta { color, .. }) = q_piece_meta.get(add.entity) else { return };
        let Ok(mut vis) = q_visibility.get_mut(add.entity) else { return };

        trace!(?color, %from_sq, %to_sq, "Start promotion");

        // Hide the piece
        *vis = Visibility::Hidden;

        // Show the promoter UI
        if let Some((entity, _)) = q_promoters.iter_mut().find(|(_, promo)| promo.0 == color) {
            commands.entity(tiles_map.at(to_sq)).add_child(entity);
            if let Ok(mut vis) = q_visibility.get_mut(entity) {
                *vis = Visibility::Visible;
            }
        }
    }

    fn on_remove(
        remove: On<Remove<Self>>,
        mut override_cursor: ResMut<OverrideCursor>,
        q_promoting: Query<&Self>,
        q_piece_meta: Query<&PieceMeta>,
        mut q_visibility: Query<&mut Visibility>,
        mut q_promoters: Query<(Entity, &PromotionUi)>,
    ) {
        override_cursor.0 = None;

        let Ok(&Self { from_sq, to_sq, .. }) = q_promoting.get(remove.entity) else { return };
        let Ok(&PieceMeta { color, .. }) = q_piece_meta.get(remove.entity) else { return };
        let Ok(mut piece_vis) = q_visibility.get_mut(remove.entity) else { return };

        trace!(?color, %from_sq, %to_sq, "End promotion");

        // Show the piece
        *piece_vis = Visibility::Visible;

        // Hide the promoter UI
        if let Some((entity, _)) = q_promoters.iter_mut().find(|(_, promo)| promo.0 == color)
            && let Ok(mut vis) = q_visibility.get_mut(entity)
        {
            *vis = Visibility::Hidden;
        }
    }
}

/// Insert `PromotingPiece` on the pawn that the given promotion moves.
fn promote_piece_on_start_promotion(
    start_promotion: On<StartPromotion>,
    mut commands: Commands,
    pieces_map: Res<PiecesMap>,
) {
    let StartPromotion { from_sq, to_sq } = *start_promotion;
    commands.entity(pieces_map.at(from_sq)).insert(PromotingPiece::new(from_sq, to_sq));
}

pub fn is_promoting_piece(q_promo: Query<(), With<PromotingPiece>>) -> bool {
    !q_promo.is_empty()
}

type PromoButtonD<'a> = (&'a ViewVisibility, &'a mut Node);

fn promotion_ui_sizes(
    q_tile: Query<&ComputedNode, With<Tile>>,
    mut q_node: Query<PromoButtonD>,
    mut q_promo_button: Query<(), With<PromotionButton>>,
    mut q_cancel_buttons: Query<(), With<PromotionCancelButton>>,
) {
    let Some(tile_computed_node) = q_tile.iter().next() else { return };
    let tile_size = tile_computed_node.size() * tile_computed_node.inverse_scale_factor();

    let mut lens = q_promo_button.join::<PromoButtonD, PromoButtonD>(&mut q_node);
    for (_, mut node) in lens.query().iter_mut().filter(|(vis, _)| vis.get()) {
        node.width = px(tile_size.x);
        node.height = px(tile_size.y);
    }

    let mut lens = q_cancel_buttons.join::<PromoButtonD, PromoButtonD>(&mut q_node);
    for (_, mut node) in lens.query().iter_mut().filter(|(vis, _)| vis.get()) {
        node.width = px(tile_size.x);
        node.height = px(tile_size.y / 2.0);
    }
}

#[derive(Clone, Copy, Debug)]
enum PromotionResult {
    Promote(PieceType),
    Cancel,
}

/// Finish the promotion. Run when a pointer is pressed on any entity.
///
/// Promote the piece when the press is on a promotion button or on one of its descendants. Cancel
/// the promotion when the press is anywhere else, including the cancel button.
///
/// Do nothing unless a piece is being promoted and the press is of the primary button. Stop the
/// press from propagating, so that it finishes the promotion only once.
fn finish_promotion_on_press(
    mut press: On<PointerPress>,
    mut commands: Commands,
    tiles_map: Res<TilesMap>,
    q_parents: Query<&ChildOf>,
    q_buttons: Query<&PromotionButton>,
    promo: Single<(Entity, &PieceMeta, &PromotingPiece)>,
) {
    if press.button != PointerButton::Primary {
        return;
    }
    let (entity, &PieceMeta { color, .. }, &PromotingPiece { from_sq, to_sq, .. }) = *promo;

    press.propagate(false);

    let result = iter::once(press.entity)
        .chain(q_parents.iter_ancestors(press.entity))
        .find_map(|entity| q_buttons.get(entity).ok())
        .map_or(PromotionResult::Cancel, |button| PromotionResult::Promote(button.0));

    trace!(?color, %from_sq, %to_sq, ?result, "Finish promotion");

    commands.entity(entity).remove::<PromotingPiece>();

    match result {
        PromotionResult::Promote(promo_typ) => {
            // Move the piece
            commands.trigger(MovePiece::new(from_sq, to_sq, Some(promo_typ), false));
        }
        PromotionResult::Cancel => {
            // Re-parent piece back to its original square
            commands.entity(tiles_map.at(from_sq)).add_children(&[entity]);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        game::{
            LoadGame,
            board::{PiecesMap, parse_board},
            menu::GameMenuLogicPlugin,
            ui::GameUiPlugin,
        },
        utils::GameTestPlugin,
    };

    use super::*;

    #[test]
    fn start_of_promotion_hides_piece_and_shows_promoter_of_its_color() {
        let mut app = App::new();
        app.add_plugins(GameTestPlugin);
        app.add_plugins(GameMenuLogicPlugin);
        app.add_plugins(GameUiPlugin);
        app.update();
        let board = parse_board("8/P7/8/8/8/8/8/k6K w - - 0 1").unwrap();
        app.world_mut().trigger(LoadGame::in_game(board));
        app.update();
        let pawn = app.world().resource::<PiecesMap>().at(Square::A7);

        app.world_mut().trigger(MovePiece::new(Square::A7, Square::A8, None, false));
        app.update();

        assert_eq!(Some(&Visibility::Hidden), app.world().entity(pawn).get::<Visibility>());
        let tile = app.world().resource::<TilesMap>().at(Square::A8);
        let mut q_promoters =
            app.world_mut().query::<(&PromotionUi, &Visibility, Option<&ChildOf>)>();
        let promoters: Vec<_> = q_promoters
            .iter(app.world())
            .map(|(promoter, vis, child_of)| (promoter.0, *vis, child_of.map(ChildOf::parent)))
            .collect();
        // The promoter of the other color has not been shown, so it is on no tile
        let expected = [
            (PieceColor::WHITE, Visibility::Visible, Some(tile)),
            (PieceColor::BLACK, Visibility::Hidden, None),
        ];
        assert_eq!(expected.len(), promoters.len());
        for promoter in expected {
            assert!(promoters.contains(&promoter), "{promoter:?} is not in {promoters:?}");
        }
        let expected_cursor = Some(EntityCursor::System(SystemCursorIcon::Default));
        assert_eq!(expected_cursor, app.world().resource::<OverrideCursor>().0);
    }

    #[test]
    fn end_of_promotion_shows_piece_and_hides_promoter() {
        let mut app = App::new();
        app.add_plugins(GameTestPlugin);
        app.add_plugins(GameMenuLogicPlugin);
        app.add_plugins(GameUiPlugin);
        app.update();
        let board = parse_board("8/P7/8/8/8/8/8/k6K w - - 0 1").unwrap();
        app.world_mut().trigger(LoadGame::in_game(board));
        app.update();
        let pawn = app.world().resource::<PiecesMap>().at(Square::A7);
        app.world_mut().trigger(MovePiece::new(Square::A7, Square::A8, None, false));
        app.update();

        app.world_mut().entity_mut(pawn).remove::<PromotingPiece>();
        app.update();

        assert_eq!(Some(&Visibility::Visible), app.world().entity(pawn).get::<Visibility>());
        let mut q_promoters = app.world_mut().query::<(&PromotionUi, &Visibility)>();
        for (promoter, vis) in q_promoters.iter(app.world()) {
            assert_eq!(Visibility::Hidden, *vis, "promoter of {}", promoter.0);
        }
        assert_eq!(None, app.world().resource::<OverrideCursor>().0);
    }
}
