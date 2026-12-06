use std::collections::{HashMap, hash_map::Entry};

use bevy::prelude::*;

use crate::game::consts::z;

use super::Square;

#[derive(Component, Clone, Default)]
pub struct HighlightTile;

/// The color used to highlight tiles.
pub const COLOR_HIGHLIGHT: Color = Color::srgba(1.0, 1.0, 0.0, 0.5);

pub fn highlight_tile(square: Square) -> impl Scene {
    bsn! {
        Name::new(format!("Highlight Tile ({square})"))
        HighlightTile
        crate::utils::AutoRegister<HighlightTilesMap, _>::new(square)
        square
        BackgroundColor(COLOR_HIGHLIGHT)
        Visibility::Hidden
        ZIndex(z::HIGHLIGHT_TILE)
        Node {
            position_type: PositionType::Absolute,
            top: px(0.0),
            left: px(0.0),
            width: percent(100.0),
            height: percent(100.0),
        }
        on(super::EnableSelectionHighlight::handle)
        on(super::ShowingIndicator::on_add)
        on(super::ShowingIndicator::on_remove)
    }
}

#[derive(Resource)]
pub struct HighlightTilesMap(HashMap<Square, Entity>);

impl Default for HighlightTilesMap {
    fn default() -> Self {
        Self(HashMap::with_capacity(64))
    }
}

impl HighlightTilesMap {
    pub fn at(&self, square: Square) -> Entity {
        *self.0.get(&square).unwrap_or_else(|| panic!("no highlight at {square}"))
    }
}

impl crate::utils::EntityRegistry<Square> for HighlightTilesMap {
    fn insert(&mut self, key: Square, entity: Entity) {
        match self.0.entry(key) {
            Entry::Occupied(_) => panic!("highlight tile already registered for {key}"),
            Entry::Vacant(e) => e.insert(entity),
        };
    }

    fn remove(&mut self, entity: Entity) {
        self.0.retain(|_, e| *e != entity);
    }
}
