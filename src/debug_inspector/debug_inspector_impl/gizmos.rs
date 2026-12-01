use bevy::{camera::visibility::RenderLayers, ecs::entity::EntityHashSet, prelude::*};

use super::state::InspectorState;

/// The render layer of the gizmos of the debug inspector.
///
/// Only the gizmo camera renders this layer, so the gizmos are drawn once.
const GIZMO_LAYER: RenderLayers = RenderLayers::layer(1);

/// The half size of the cross that marks a UI node without a size.
const CROSS_HALF_SIZE: f32 = 6.0;

/// The gizmos of the debug inspector.
#[derive(Default, Reflect, GizmoConfigGroup)]
pub(super) struct InspectorGizmos;

/// The camera that renders the gizmos of the debug inspector.
#[derive(Component)]
pub(super) struct GizmoCamera;

/// Return the config of the gizmos of the debug inspector.
pub(super) fn gizmo_config() -> GizmoConfig {
    GizmoConfig {
        line: GizmoLineConfig { width: 4.0, joints: GizmoLineJoint::Miter, ..default() },
        render_layers: GIZMO_LAYER,
        ..default()
    }
}

pub(super) fn spawn_gizmo_camera(mut commands: Commands) {
    commands.spawn((
        GizmoCamera,
        Camera2d,
        // Render after the main camera, on top of the game UI that it renders
        Camera { order: 1, clear_color: ClearColorConfig::None, ..default() },
        GIZMO_LAYER,
    ));
}

pub(super) fn draw_entity_hover_gizmo(
    mut drawn_entities: Local<EntityHashSet>,
    mut inspector_state: ResMut<InspectorState>,
    camera: Single<(&Camera, &GlobalTransform), With<GizmoCamera>>,
    q_nodes: Query<(&UiGlobalTransform, &ComputedNode)>,
    mut gizmos: Gizmos<InspectorGizmos>,
) {
    let (camera, camera_transform) = *camera;

    drawn_entities.extend(inspector_state.panes_state.selected_entities.iter());
    drawn_entities.extend(inspector_state.panes_state.hierarchy_hover.take());

    for entity in drawn_entities.drain() {
        let Ok((global_transform, computed_node)) = q_nodes.get(entity) else { continue };
        let Some(rect) = node_world_rect(camera, camera_transform, global_transform, computed_node)
        else {
            continue;
        };

        const GIZMO_COLOR: Srgba = Srgba::RED;

        if rect.size() == Vec2::ZERO {
            gizmos.cross_2d(rect.center(), CROSS_HALF_SIZE, GIZMO_COLOR);
        } else {
            gizmos.rect_2d(rect.center(), rect.size(), GIZMO_COLOR);
        }
    }
}

/// Return the rectangle of a UI node in the world space of the given camera.
///
/// Return `None` when the camera cannot convert the position of the node.
fn node_world_rect(
    camera: &Camera,
    camera_transform: &GlobalTransform,
    global_transform: &UiGlobalTransform,
    computed_node: &ComputedNode,
) -> Option<Rect> {
    // A node is laid out in physical pixels, and the viewport of a camera is in logical pixels
    let inverse_scale_factor = computed_node.inverse_scale_factor();
    let center = global_transform.translation * inverse_scale_factor;
    let half_size = computed_node.size() * inverse_scale_factor / 2.0;

    let min = camera.viewport_to_world_2d(camera_transform, center - half_size).ok()?;
    let max = camera.viewport_to_world_2d(camera_transform, center + half_size).ok()?;
    Some(Rect::from_corners(min, max))
}
