use bevy::{picking::PickingSystems, prelude::*, ui::UiSystems};

use super::{board::is_promoting_piece, menu::MenuState};

pub use self::handler::*;
use self::position::*;

mod handler;
mod position;

pub struct MouseUiPlugin;

impl Plugin for MouseUiPlugin {
    fn build(&self, app: &mut App) {
        // Observers
        app.add_observer(Dragging::on_add);
        app.add_observer(Dragging::on_remove);
        // Systems
        app.add_systems(Startup, drag_container.spawn());
        app.add_systems(
            PreUpdate,
            update_drag_container.run_if(in_state(MenuState::Game)).run_if(mouse_is_in_world),
        );
    }
}

pub struct MouseLogicPlugin;

impl Plugin for MouseLogicPlugin {
    fn build(&self, app: &mut App) {
        // Resources
        app.init_resource::<MouseBoardSquare>();
        // Systems
        app.add_systems(
            PreUpdate,
            (
                update_mouse_board_square.after(UiSystems::Focus),
                // A press during a promotion finishes the promotion, and is not for the board. The
                // promotion is finished when picking delivers the press, so the mouse handler runs
                // before that, while the piece is still being promoted.
                mouse_handler.run_if(not(is_promoting_piece)).before(PickingSystems::Hover),
            )
                .chain()
                .run_if(in_state(MenuState::Game))
                .run_if(mouse_is_in_world),
        );
        // After the mouse handler, so that a release in the same frame comes first
        app.add_systems(
            PreUpdate,
            drop_piece_on_cursor_left
                .after(mouse_handler)
                .run_if(in_state(MenuState::Game))
                .run_if(is_dragging_piece),
        );
    }
}

/// Return whether the mouse is free for the game, which it is unless the debug inspector is using
/// it. In an app without the plugin of the debug inspector, nothing else uses the mouse.
#[cfg(feature = "debug-inspector")]
fn mouse_is_in_world(
    value: Option<Res<crate::debug_inspector::DebugInspectorIsUsingMouse>>,
) -> bool {
    value.is_none_or(|value| !**value)
}

#[cfg(not(feature = "debug-inspector"))]
fn mouse_is_in_world() -> bool {
    true
}
