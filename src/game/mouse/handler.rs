use bevy::{
    feathers::cursor::{EntityCursor, OverrideCursor},
    prelude::*,
    window::{PrimaryWindow, SystemCursorIcon},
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

    if mouse_buttons.just_released(MouseButton::Left)
        && let Some(square) = **mouse_sq
    {
        message_writer.write(MouseSelectionEvent::MouseUp(square));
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
        template_value(Pickable::IGNORE)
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
#[component(storage = "SparseSet")]
pub struct Dragging {
    pub original_square: Square,
}

impl Dragging {
    pub fn on_add(
        add: On<Add, Self>,
        mut commands: Commands,
        mut override_cursor: ResMut<OverrideCursor>,
        drag_container: Single<Entity, With<DragContainer>>,
    ) {
        // Show the grabbing cursor for as long as the piece is dragged
        override_cursor.0 = Some(EntityCursor::System(SystemCursorIcon::Grabbing));

        commands.entity(*drag_container).add_child(add.entity);
    }

    pub fn on_remove(
        remove: On<Remove, Self>,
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
