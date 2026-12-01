use bevy::{app::prelude::*, ecs::prelude::*, gizmos::AppGizmoBuilder, prelude::Deref};
use bevy_egui::{EguiContext, EguiPlugin, EguiPrimaryContextPass, PrimaryEguiContext};
use bevy_inspector_egui::DefaultInspectorConfigPlugin;

use super::DebugInspectorPlugin;

use self::state::InspectorState;

mod gizmos;
mod panes;
mod split_panel;
mod state;

impl Plugin for DebugInspectorPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(EguiPlugin::default());
        app.add_plugins(DefaultInspectorConfigPlugin);
        app.init_resource::<InspectorState>();
        app.init_resource::<DebugInspectorIsUsingMouse>();
        app.insert_gizmo_config(gizmos::InspectorGizmos, gizmos::gizmo_config());
        app.add_systems(PreStartup, gizmos::spawn_gizmo_camera);
        app.add_systems(EguiPrimaryContextPass, inspector_ui);
        app.add_systems(Update, self::gizmos::draw_entity_hover_gizmo);
    }
}

fn inspector_ui(world: &mut World) {
    let mut q = world.query_filtered::<&mut EguiContext, With<PrimaryEguiContext>>();
    let Ok(context) = q.single_mut(world) else { return };
    let mut context = EguiContext::clone(&context);

    world
        .resource_scope::<InspectorState, _>(|world, mut state| state.ui(world, context.get_mut()));

    let ctx = context.get_mut();
    world.resource_mut::<DebugInspectorIsUsingMouse>().0 =
        ctx.is_pointer_over_egui() || ctx.egui_wants_pointer_input();
}

#[derive(Default, Deref, Resource)]
pub struct DebugInspectorIsUsingMouse(bool);
