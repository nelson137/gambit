use std::collections::{HashMap, hash_map::Entry};

use bevy::{prelude::*, ui::RelativeCursorPosition};
use chess::{File, Rank};

use crate::utils::text_font;

use super::Square;

#[derive(Component, Clone, Default)]
pub struct Tile;

impl Tile {
    /// Add the tile to the `TilesMap` at its square. Run when a `Tile` is added.
    ///
    /// Warn when the tile has no `Square`.
    pub(super) fn on_add(
        add: On<Add<Self>>,
        q_squares: Query<&Square>,
        mut tiles_map: ResMut<TilesMap>,
    ) {
        if let Ok(square) = q_squares.get(add.entity) {
            tiles_map.set(*square, add.entity);
        } else {
            warn!(
                entity = %add.entity,
                "Tile added without a square, so it is not in the tiles map"
            );
        }
    }

    /// Remove the tile from the `TilesMap`. Run when a `Tile` is removed, or when its entity is
    /// despawned.
    ///
    /// Warn when the tile has no `Square`.
    pub(super) fn on_remove(
        remove: On<Remove<Self>>,
        q_squares: Query<&Square>,
        mut tiles_map: ResMut<TilesMap>,
    ) {
        if let Ok(square) = q_squares.get(remove.entity) {
            tiles_map.remove(*square);
        } else {
            warn!(
                entity = %remove.entity,
                "Tile removed without a square, so it may still be in the tiles map"
            );
        }
    }
}

/// The "black" bord color.
///
/// `#769656`
pub const COLOR_BLACK: Color = Color::srgb(
    0x76 as f32 / u8::MAX as f32,
    0x96 as f32 / u8::MAX as f32,
    0x56 as f32 / u8::MAX as f32,
);

/// The "white" bord color.
///
/// `#eeeed2`
pub const COLOR_WHITE: Color = Color::srgb(
    0xee as f32 / u8::MAX as f32,
    0xee as f32 / u8::MAX as f32,
    0xd2 as f32 / u8::MAX as f32,
);

pub(super) fn tiles() -> impl SceneList {
    let mut scenes = Vec::with_capacity(chess::ALL_SQUARES.len());

    for square in chess::ALL_SQUARES.map(Square::new) {
        let file = square.get_file();
        let rank = square.get_rank();

        let file_rank_sum = rank.to_index() + file.to_index();
        let color = if file_rank_sum.is_multiple_of(2) { COLOR_BLACK } else { COLOR_WHITE };

        let mut labels: Vec<Box<dyn Scene>> = Vec::new();
        let text_color =
            TextColor(if file_rank_sum.is_multiple_of(2) { COLOR_WHITE } else { COLOR_BLACK });

        // File markers
        if square.get_rank() == Rank::First {
            labels.push(Box::new(bsn! {
                Text({ square.file_char().to_string() })
                @text_font(16., FontWeight::BOLD)
                text_color
                Node {
                    position_type: PositionType::Absolute,
                    bottom: percent(3.5),
                    right: percent(6.0),
                }
            }));
        }

        // Rank markers
        if square.get_file() == File::A {
            labels.push(Box::new(bsn! {
                Text({ square.rank_char().to_string() })
                @text_font(16., FontWeight::BOLD)
                text_color
                Node {
                    position_type: PositionType::Absolute,
                    top: percent(1.0),
                    left: percent(4.5),
                }
            }));
        }

        scenes.push(bsn! {
            Name::new(format!("Tile ({square})"))
            Tile
            square
            RelativeCursorPosition
            Node {
                position_type: PositionType::Relative,
                width: percent(100.0 / 8.0),
                height: percent(100.0 / 8.0),
            }
            BackgroundColor(color)
            Children [
                { labels }
                --
                @super::highlight_tile(square)
                --
                @super::move_hint(square)
                --
                @super::capture_hint(square)
            ]
        });
    }

    scenes
}

#[derive(Resource)]
pub struct TilesMap(HashMap<Square, Entity>);

impl Default for TilesMap {
    fn default() -> Self {
        Self(HashMap::with_capacity(64))
    }
}

impl TilesMap {
    fn set(&mut self, square: Square, entity: Entity) {
        match self.0.entry(square) {
            Entry::Occupied(_) => panic!("tile already in the state at {square}"),
            Entry::Vacant(e) => e.insert(entity),
        };
    }

    fn remove(&mut self, square: Square) {
        self.0.remove(&square);
    }

    pub fn at(&self, square: Square) -> Entity {
        self.0.get(&square).copied().unwrap_or_else(|| panic!("no tile at {square}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a world with the `TilesMap` and the `Tile` observers.
    fn build_world() -> World {
        let mut world = World::new();
        world.init_resource::<TilesMap>();
        world.add_observer(Tile::on_add);
        world.add_observer(Tile::on_remove);
        world
    }

    #[test]
    fn adds_tile_to_map() {
        let mut world = build_world();

        let entity = world.spawn((Tile, Square::E4)).id();

        assert_eq!(entity, world.resource::<TilesMap>().at(Square::E4));
    }

    #[test]
    fn removes_tile_from_map_on_despawn() {
        let mut world = build_world();
        let entity = world.spawn((Tile, Square::E4)).id();

        world.despawn(entity);

        assert_eq!(None, world.resource::<TilesMap>().0.get(&Square::E4));
    }

    #[test]
    fn ignores_tile_without_square() {
        let mut world = build_world();

        world.spawn(Tile);

        assert!(world.resource::<TilesMap>().0.is_empty());
    }
}
