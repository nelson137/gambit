use std::collections::{HashMap, hash_map::Entry};

use bevy::{prelude::*, ui::RelativeCursorPosition};
use shakmaty::{File, Rank};

use crate::utils::text_font;

use super::Square;

#[derive(Component, Clone, Default)]
pub struct Tile;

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
    let mut scenes = Vec::with_capacity(shakmaty::Square::ALL.len());

    for square in shakmaty::Square::ALL.map(Square::new) {
        let file = square.get_file();
        let rank = square.get_rank();

        let file_rank_sum = rank.to_usize() + file.to_usize();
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
            crate::utils::AutoRegister<TilesMap, _>::new(square)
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
    pub fn at(&self, square: Square) -> Entity {
        *self.0.get(&square).unwrap_or_else(|| panic!("no tile at {square}"))
    }
}

impl crate::utils::EntityRegistry<Square> for TilesMap {
    fn insert(&mut self, key: Square, entity: Entity) {
        match self.0.entry(key) {
            Entry::Occupied(_) => panic!("tile already registered for {key}"),
            Entry::Vacant(e) => e.insert(entity),
        };
    }

    fn remove(&mut self, entity: Entity) {
        self.0.retain(|_, e| *e != entity);
    }
}
