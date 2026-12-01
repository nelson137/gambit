use bevy::{ecs::prelude::*, utils::default};
use bevy_egui::egui::{Context, Id, LayerId, Rect, Ui, UiBuilder};

use super::{
    panes::{InspectorPaneViewer, Pane, PanesState},
    split_panel::{SplitPanel, SplitPanelState},
};

#[derive(Resource)]
pub(super) struct InspectorState {
    pub left_state: SplitPanelState<Pane>,
    pub right_state: SplitPanelState<Pane>,
    pub panes_state: PanesState,
}

impl Default for InspectorState {
    fn default() -> Self {
        let left_state = SplitPanelState::equally_sized([Pane::Hierarchy, Pane::EntityComponents]);
        let right_state = SplitPanelState::equally_sized([Pane::Resources, Pane::Stockfish]);
        Self { left_state, right_state, panes_state: default() }
    }
}

impl InspectorState {
    /// Show the panels of the debug inspector, and return the area that they leave free.
    pub(super) fn ui(&mut self, world: &mut World, ctx: &mut Context) -> Rect {
        let mut panel_viewer = InspectorPaneViewer { world, state: &mut self.panes_state };

        const DEFAULT_WIDTH: f32 = 318.0;

        // The panels are shown inside one UI that covers the window
        let ui_builder =
            UiBuilder::new().layer_id(LayerId::background()).max_rect(ctx.content_rect());
        let mut viewport_ui = Ui::new(ctx.clone(), Id::new("Debug Inspector"), ui_builder);

        SplitPanel::left("Left Panel", &mut self.left_state)
            .default_width(DEFAULT_WIDTH)
            .show(&mut viewport_ui, &mut panel_viewer);

        SplitPanel::right("Right Panel", &mut self.right_state)
            .default_width(DEFAULT_WIDTH)
            .show(&mut viewport_ui, &mut panel_viewer);

        viewport_ui.available_rect_before_wrap()
    }
}
