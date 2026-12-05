use bevy::{app::prelude::*, ecs::prelude::*, prelude::Deref};
use bevy_egui::{EguiContext, EguiPlugin, EguiPrimaryContextPass, PrimaryEguiContext};
use bevy_inspector_egui::DefaultInspectorConfigPlugin;

use super::DebugInspectorPlugin;

use self::state::InspectorState;

mod highlight;
mod panes;
mod split_panel;
mod state;

/// The default width of each panel of the debug inspector.
pub const DEFAULT_PANEL_WIDTH: f32 = 318.0;

impl Plugin for DebugInspectorPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(EguiPlugin::default());
        app.add_plugins(DefaultInspectorConfigPlugin);
        app.init_resource::<InspectorState>();
        app.init_resource::<DebugInspectorIsUsingMouse>();
        app.add_systems(EguiPrimaryContextPass, inspector_ui);
        app.add_systems(Update, highlight::highlight_nodes);
    }
}

fn inspector_ui(world: &mut World) {
    let mut q = world.query_filtered::<&mut EguiContext, With<PrimaryEguiContext>>();
    let Ok(context) = q.single_mut(world) else { return };
    let mut context = EguiContext::clone(&context);

    let free_rect = world
        .resource_scope::<InspectorState, _>(|world, mut state| state.ui(world, context.get_mut()));

    let ctx = context.get_mut();

    // The panels are in the background layer, where egui cannot tell which part is in use. So the
    // pointer is over a panel when it is outside the area that the panels leave free.
    let is_pointer_over_panels =
        ctx.pointer_interact_pos().is_some_and(|pos| !free_rect.contains(pos));
    let debug_inspector_is_using_pointer =
        ctx.egui_wants_pointer_input() || ctx.is_pointer_over_egui() || is_pointer_over_panels;

    world.resource_mut::<DebugInspectorIsUsingMouse>().0 = debug_inspector_is_using_pointer;
}

#[derive(Default, Deref, Resource)]
pub struct DebugInspectorIsUsingMouse(bool);
