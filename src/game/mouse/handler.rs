use bevy::{
    picking::cursor::{EntityCursor, OverrideCursor},
    prelude::*,
    window::{CursorLeft, PrimaryWindow, SystemCursorIcon},
};

use crate::game::{
    board::{MouseSelectionEvent, Square, Tile, TilesMap},
    consts::z,
};

use super::position::MouseBoardSquare;

pub(super) fn mouse_handler(
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    mouse_sq: Res<MouseBoardSquare>,
    mut message_writer: MessageWriter<MouseSelectionEvent>,
) {
    if mouse_buttons.just_pressed(MouseButton::Left)
        && let Some(square) = **mouse_sq
    {
        message_writer.write(MouseSelectionEvent::MouseDown(square));
    }

    // A release off the board has no square, and still ends a drag
    if mouse_buttons.just_released(MouseButton::Left) {
        message_writer.write(MouseSelectionEvent::MouseUp(**mouse_sq));
    }
}

/// Drop the piece that is being dragged when the cursor leaves the window.
///
/// The piece is dropped the way a release of the mouse off the board drops it.
pub(super) fn drop_piece_on_cursor_left(
    mut cursor_left: MessageReader<CursorLeft>,
    mut message_writer: MessageWriter<MouseSelectionEvent>,
) {
    if cursor_left.read().count() > 0 {
        message_writer.write(MouseSelectionEvent::MouseUp(None));
    }
}

#[derive(Component, Clone, Default)]
pub struct DragContainer;

pub(super) fn drag_container() -> impl Scene {
    bsn! {
        #DragContainer
        DragContainer
        Node
        GlobalZIndex(z::G_PIECE_MOVE)
        // The container follows the cursor, so it must not take the pointer from what is below it
        Pickable::IGNORE
    }
}

pub(super) fn update_drag_container(
    win: Single<&Window, With<PrimaryWindow>>,
    q_tiles: Query<&ComputedNode, With<Tile>>,
    mut q_container: Single<&mut Node, With<DragContainer>>,
) {
    // The cursor position is in logical pixels from the top left of the window. That is also the
    // position in the UI, because the camera has no viewport.
    let Some(cursor_pos) = win.cursor_position() else { return };
    let Some(tile_computed_node) = q_tiles.iter().next() else { return };
    let inverse_scale_factor = tile_computed_node.inverse_scale_factor();
    let Vec2 { x: width, y: height } = tile_computed_node.size() * inverse_scale_factor;
    let node = &mut **q_container;
    node.width = px(width);
    node.height = px(height);
    node.top = px(cursor_pos.y - height / 2.0);
    node.left = px(cursor_pos.x - width / 2.0);
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[component(immutable, storage = "SparseSet")]
pub struct Dragging {
    pub original_square: Square,
}

impl Dragging {
    pub(super) fn on_add(
        add: On<Add<Self>>,
        mut commands: Commands,
        mut override_cursor: ResMut<OverrideCursor>,
        drag_container: Single<Entity, With<DragContainer>>,
    ) {
        // Show the grabbing cursor for as long as the piece is dragged
        override_cursor.0 = Some(EntityCursor::System(SystemCursorIcon::Grabbing));

        commands.entity(*drag_container).add_child(add.entity);
    }

    pub(super) fn on_remove(
        remove: On<Remove<Self>>,
        mut commands: Commands,
        mut override_cursor: ResMut<OverrideCursor>,
        tiles_map: Res<TilesMap>,
        q_dragging: Query<&Self>,
    ) {
        override_cursor.0 = None;

        let Ok(dragging) = q_dragging.get(remove.entity) else { return };
        let original_tile = tiles_map.at(dragging.original_square);
        commands.entity(original_tile).add_child(remove.entity);
    }
}

pub(super) fn is_dragging_piece(q_dragging: Query<(), With<Dragging>>) -> bool {
    !q_dragging.is_empty()
}

#[cfg(test)]
mod tests {
    use crate::{
        game::{LoadGame, board::PiecesMap, menu::GameMenuLogicPlugin, ui::GameUiPlugin},
        utils::GameTestPlugin,
    };

    use super::*;

    #[test]
    fn start_of_drag_moves_piece_into_drag_container() {
        let mut app = App::new();
        app.add_plugins(GameTestPlugin);
        app.add_plugins(GameMenuLogicPlugin);
        app.add_plugins(GameUiPlugin);
        app.update();
        app.world_mut().trigger(LoadGame::in_game_default());
        app.update();
        let pawn = app.world().resource::<PiecesMap>().at(Square::E2);

        app.world_mut().entity_mut(pawn).insert(Dragging { original_square: Square::E2 });
        app.update();

        let drag_container =
            app.world_mut().query_filtered::<Entity, With<DragContainer>>().single(app.world());
        let parent = app.world().entity(pawn).get::<ChildOf>().map(ChildOf::parent);
        assert_eq!(drag_container.ok(), parent);
        let expected_cursor = Some(EntityCursor::System(SystemCursorIcon::Grabbing));
        assert_eq!(expected_cursor, app.world().resource::<OverrideCursor>().0);
    }

    #[test]
    fn end_of_drag_moves_piece_onto_original_tile() {
        let mut app = App::new();
        app.add_plugins(GameTestPlugin);
        app.add_plugins(GameMenuLogicPlugin);
        app.add_plugins(GameUiPlugin);
        app.update();
        app.world_mut().trigger(LoadGame::in_game_default());
        app.update();
        let pawn = app.world().resource::<PiecesMap>().at(Square::E2);
        app.world_mut().entity_mut(pawn).insert(Dragging { original_square: Square::E2 });
        app.update();

        app.world_mut().entity_mut(pawn).remove::<Dragging>();
        app.update();

        let tile = app.world().resource::<TilesMap>().at(Square::E2);
        let parent = app.world().entity(pawn).get::<ChildOf>().map(ChildOf::parent);
        assert_eq!(Some(tile), parent);
        assert_eq!(None, app.world().resource::<OverrideCursor>().0);
    }

    #[test]
    fn sends_mouse_up_with_square_on_release_on_the_board() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<MouseButton>>();
        app.insert_resource(MouseBoardSquare(Some(Square::E4)));
        app.add_message::<MouseSelectionEvent>();
        app.add_systems(Update, mouse_handler);
        let mut mouse_buttons = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        mouse_buttons.press(MouseButton::Left);
        mouse_buttons.clear_just_pressed(MouseButton::Left);
        mouse_buttons.release(MouseButton::Left);

        app.update();

        let mut messages = app.world_mut().resource_mut::<Messages<MouseSelectionEvent>>();
        let expected = vec![MouseSelectionEvent::MouseUp(Some(Square::E4))];
        assert_eq!(expected, messages.drain().collect::<Vec<_>>());
    }

    #[test]
    fn sends_mouse_up_without_square_on_release_off_the_board() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<MouseButton>>();
        app.insert_resource(MouseBoardSquare(None));
        app.add_message::<MouseSelectionEvent>();
        app.add_systems(Update, mouse_handler);
        let mut mouse_buttons = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        mouse_buttons.press(MouseButton::Left);
        mouse_buttons.clear_just_pressed(MouseButton::Left);
        mouse_buttons.release(MouseButton::Left);

        app.update();

        let mut messages = app.world_mut().resource_mut::<Messages<MouseSelectionEvent>>();
        let expected = vec![MouseSelectionEvent::MouseUp(None)];
        assert_eq!(expected, messages.drain().collect::<Vec<_>>());
    }

    #[test]
    fn sends_mouse_up_when_cursor_leaves_window_during_drag() {
        let mut app = App::new();
        app.add_message::<CursorLeft>();
        app.add_message::<MouseSelectionEvent>();
        app.add_systems(Update, drop_piece_on_cursor_left.run_if(is_dragging_piece));
        app.world_mut().spawn(Dragging { original_square: Square::E2 });
        app.world_mut().write_message(CursorLeft { window: Entity::PLACEHOLDER });

        app.update();

        let mut messages = app.world_mut().resource_mut::<Messages<MouseSelectionEvent>>();
        let expected = vec![MouseSelectionEvent::MouseUp(None)];
        assert_eq!(expected, messages.drain().collect::<Vec<_>>());
    }

    #[test]
    fn sends_nothing_when_cursor_leaves_window_without_drag() {
        let mut app = App::new();
        app.add_message::<CursorLeft>();
        app.add_message::<MouseSelectionEvent>();
        app.add_systems(Update, drop_piece_on_cursor_left.run_if(is_dragging_piece));
        app.world_mut().write_message(CursorLeft { window: Entity::PLACEHOLDER });

        app.update();

        assert!(app.world().resource::<Messages<MouseSelectionEvent>>().is_empty());
    }
}
