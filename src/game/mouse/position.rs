use bevy::{prelude::*, ui::RelativeCursorPosition, window::PrimaryWindow};

use crate::game::{
    board::{Square, Tile},
    camera::MainCamera,
};

#[derive(Default, Deref, DerefMut, Resource)]
pub struct MouseWorldPosition(pub Vec2);

// Source: https://bevy-cheatbook.github.io/cookbook/cursor2world.html
pub(super) fn mouse_screen_position_to_world(
    win: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<MainCamera>>,
    mut mouse_world_pos: ResMut<MouseWorldPosition>,
) {
    let Some(screen_pos) = win.cursor_position() else { return };
    let (camera, camera_transf) = *camera;

    let window_size = Vec2::new(win.width(), win.height());

    // Convert mouse position on screen [0..resolution] to ndc [0..2] (gpu coordinates)
    let ndc = 2.0 * screen_pos / window_size;

    if let Some(ndc_to_world) = camera.ndc_to_world(camera_transf, ndc.extend(0.)) {
        **mouse_world_pos = ndc_to_world.truncate();
    };
}

#[derive(Default, Deref, DerefMut, Resource)]
pub(super) struct MouseBoardSquare(pub Option<Square>);

pub(super) fn update_mouse_board_square(
    q_tiles: Query<(&RelativeCursorPosition, &Square), With<Tile>>,
    mut mouse_sq: ResMut<MouseBoardSquare>,
) {
    **mouse_sq = q_tiles.iter().find(|(rel, _)| rel.cursor_over).map(|(_, sq)| *sq);
}
