use std::collections::{HashMap, hash_map::Entry};

use bevy::prelude::*;

use crate::game::consts::z;

use super::Square;

#[derive(Component, Clone, Default)]
pub struct HighlightTile;

impl HighlightTile {
    /// Add the highlight tile to the `HighlightTilesMap` at its square. Run when a `HighlightTile`
    /// is added.
    ///
    /// Warn when the highlight tile has no `Square`.
    pub(super) fn on_add(
        add: On<Add, Self>,
        q_squares: Query<&Square>,
        mut highlights_map: ResMut<HighlightTilesMap>,
    ) {
        if let Ok(square) = q_squares.get(add.entity) {
            highlights_map.set(*square, add.entity);
        } else {
            warn!(
                entity = %add.entity,
                "Highlight tile added without a square, so it is not in the highlight tiles map"
            );
        }
    }

    /// Remove the highlight tile from the `HighlightTilesMap`. Run when a `HighlightTile` is
    /// removed, or when its entity is despawned.
    ///
    /// Warn when the highlight tile has no `Square`.
    pub(super) fn on_remove(
        remove: On<Remove, Self>,
        q_squares: Query<&Square>,
        mut highlights_map: ResMut<HighlightTilesMap>,
    ) {
        if let Ok(square) = q_squares.get(remove.entity) {
            highlights_map.remove(*square);
        } else {
            warn!(
                entity = %remove.entity,
                "Highlight tile removed without a square, so it may still be in the highlight \
                 tiles map"
            );
        }
    }
}

/// The color used to highlight tiles.
pub const COLOR_HIGHLIGHT: Color = Color::srgba(1.0, 1.0, 0.0, 0.5);

pub fn highlight_tile(square: Square) -> impl Scene {
    bsn! {
        Name::new(format!("Highlight Tile ({square})"))
        HighlightTile
        template_value(square)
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
    fn set(&mut self, square: Square, entity: Entity) {
        match self.0.entry(square) {
            Entry::Occupied(_) => panic!("highlight already in the state at {square}"),
            Entry::Vacant(e) => e.insert(entity),
        };
    }

    fn remove(&mut self, square: Square) {
        self.0.remove(&square);
    }

    pub fn at(&self, square: Square) -> Entity {
        self.0.get(&square).copied().unwrap_or_else(|| panic!("no highlight at {square}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a world with the `HighlightTilesMap` and the `HighlightTile` observers.
    fn build_world() -> World {
        let mut world = World::new();
        world.init_resource::<HighlightTilesMap>();
        world.add_observer(HighlightTile::on_add);
        world.add_observer(HighlightTile::on_remove);
        world
    }

    #[test]
    fn adds_highlight_tile_to_map() {
        let mut world = build_world();

        let entity = world.spawn((HighlightTile, Square::E4)).id();

        assert_eq!(entity, world.resource::<HighlightTilesMap>().at(Square::E4));
    }

    #[test]
    fn removes_highlight_tile_from_map_on_despawn() {
        let mut world = build_world();
        let entity = world.spawn((HighlightTile, Square::E4)).id();

        world.despawn(entity);

        assert_eq!(None, world.resource::<HighlightTilesMap>().0.get(&Square::E4));
    }

    #[test]
    fn ignores_highlight_tile_without_square() {
        let mut world = build_world();

        world.spawn(HighlightTile);

        assert!(world.resource::<HighlightTilesMap>().0.is_empty());
    }
}
