use bevy::{prelude::*, ui::RelativeCursorPosition};

use crate::game::board::{Square, Tile};

#[derive(Default, Deref, DerefMut, Resource)]
pub(super) struct MouseBoardSquare(pub Option<Square>);

pub(super) fn update_mouse_board_square(
    q_tiles: Query<(&RelativeCursorPosition, &Square), With<Tile>>,
    mut mouse_sq: ResMut<MouseBoardSquare>,
) {
    **mouse_sq = q_tiles.iter().find(|(rel, _)| rel.cursor_over).map(|(_, sq)| *sq);
}
