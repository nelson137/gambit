use bevy::{prelude::*, ui::IsDefaultUiCamera};

/// The camera that renders the game and its UI.
///
/// It is marked as the default UI camera. Without the marker the UI is rendered by the camera with
/// the highest order, which is the gizmo camera of the debug inspector when that is enabled.
#[derive(Component)]
#[require(Camera2d, IsDefaultUiCamera)]
pub struct MainCamera;

pub fn setup_camera(mut commands: Commands) {
    commands.spawn(MainCamera);
}
