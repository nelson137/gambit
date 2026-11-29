use bevy::{prelude::*, ui::UiSystems};

use super::{board::PromoterSystem, menu::MenuState};

pub use self::{handler::*, position::*};

mod handler;
mod position;

pub struct MouseUiPlugin;

impl Plugin for MouseUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, drag_container.spawn());
    }
}

pub struct MouseLogicPlugin;

impl Plugin for MouseLogicPlugin {
    fn build(&self, app: &mut App) {
        // Resources
        app.init_resource::<MouseWorldPosition>();
        app.init_resource::<MouseBoardSquare>();
        // Systems
        app.add_systems(
            PreUpdate,
            (
                update_mouse_board_square.after(UiSystems::Focus),
                mouse_handler.after(PromoterSystem),
            )
                .chain()
                .run_if(in_state(MenuState::Game))
                .run_if(mouse_is_in_world),
        );
        app.add_systems(
            PreUpdate,
            (mouse_screen_position_to_world, update_drag_container)
                .chain()
                .run_if(in_state(MenuState::Game))
                .run_if(mouse_is_in_world),
        );
    }
}

#[cfg(feature = "debug-inspector")]
fn mouse_is_in_world(value: Res<crate::debug_inspector::DebugInspectorIsUsingMouse>) -> bool {
    !**value
}

#[cfg(not(feature = "debug-inspector"))]
fn mouse_is_in_world() -> bool {
    true
}
