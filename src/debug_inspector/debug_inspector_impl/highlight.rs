use bevy::{ecs::entity::EntityHashSet, prelude::*};

use super::state::InspectorState;

/// Return the UI debug overlay that outlines a highlighted UI node.
fn highlight_overlay() -> UiDebugOptions {
    UiDebugOptions {
        enabled: true,
        line_width: 2.0,
        line_color_override: Some(LinearRgba::RED),
        // A node that is hidden or clipped is still outlined
        show_hidden: true,
        show_clipped: true,
        ..default()
    }
}

/// Outline the UI nodes that are selected or hovered in the debug inspector.
///
/// Give the UI debug overlay to those nodes, and take it from the nodes that were outlined before
/// and are no longer selected or hovered.
pub(super) fn highlight_nodes(
    mut highlighted: Local<EntityHashSet>,
    mut inspector_state: ResMut<InspectorState>,
    q_nodes: Query<(), With<ComputedNode>>,
    mut commands: Commands,
) {
    let mut entities = EntityHashSet::default();
    entities.extend(inspector_state.panes_state.selected_entities.iter());
    entities.extend(inspector_state.panes_state.hierarchy_hover.take());
    entities.retain(|entity| q_nodes.contains(*entity));

    // An entity may have been despawned since it was highlighted
    for &entity in highlighted.difference(&entities) {
        commands.entity(entity).try_remove::<UiDebugOptions>();
    }
    for &entity in entities.difference(&highlighted) {
        commands.entity(entity).try_insert(highlight_overlay());
    }

    *highlighted = entities;
}
