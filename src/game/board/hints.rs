use std::collections::{HashMap, hash_map::Entry};

use bevy::prelude::*;

use crate::{assets::embedded_asset_path, game::consts::z};

use super::Square;

#[derive(Component, Clone, Copy, Default, Debug)]
#[component(immutable)]
pub enum Hint {
    Move,
    #[default]
    Capture,
}

#[derive(Clone, Copy)]
pub struct HintDescriptor {
    hint: Hint,
    square: Square,
}

impl HintDescriptor {
    fn new(hint: Hint, square: Square) -> Self {
        Self { hint, square }
    }

    pub fn r#move(square: Square) -> Self {
        Self::new(Hint::Move, square)
    }

    pub fn capture(square: Square) -> Self {
        Self::new(Hint::Capture, square)
    }
}

#[derive(Clone, Debug)]
pub struct TileHints {
    pub move_entity: Entity,
    pub capture_entity: Entity,
}

impl Default for TileHints {
    fn default() -> Self {
        Self { move_entity: Entity::PLACEHOLDER, capture_entity: Entity::PLACEHOLDER }
    }
}

impl TileHints {
    fn with_hint(hint: Hint, entity: Entity) -> Self {
        match hint {
            Hint::Move => Self { move_entity: entity, capture_entity: Entity::PLACEHOLDER },
            Hint::Capture => Self { move_entity: Entity::PLACEHOLDER, capture_entity: entity },
        }
    }

    fn is_empty(&self) -> bool {
        self.move_entity == Entity::PLACEHOLDER && self.capture_entity == Entity::PLACEHOLDER
    }

    fn entity(&self, hint: Hint) -> Entity {
        match hint {
            Hint::Move => self.move_entity,
            Hint::Capture => self.capture_entity,
        }
    }

    fn set_entity(&mut self, hint: Hint, entity: Entity) {
        match hint {
            Hint::Move => self.move_entity = entity,
            Hint::Capture => self.capture_entity = entity,
        }
    }

    fn remove_entity(&mut self, entity: Entity) {
        if self.move_entity == entity {
            self.move_entity = Entity::PLACEHOLDER;
        }
        if self.capture_entity == entity {
            self.capture_entity = Entity::PLACEHOLDER;
        }
    }
}

pub(super) fn move_hint(square: Square) -> impl Scene {
    bsn! {
        Name::new(format!("Move Hint ({square})"))
        Hint::Move
        crate::utils::AutoRegister<TileHintsMap, _>::new((square, Hint::Move))
        square
        Visibility::Hidden
        ZIndex(z::MOVE_HINT)
        Node {
            position_type: PositionType::Absolute,
            top: px(0.0),
            left: px(0.0),
            width: percent(100.0),
            height: percent(100.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
        }
        on(super::EnableHint::handle)
        on(super::ShowingIndicator::on_add)
        on(super::ShowingIndicator::on_remove)
        Children [
            ImageNode { image: embedded_asset_path!("images/hints/move.png") }
            Node { width: percent(100.0 / 3.0), height: percent(100.0 / 3.0) }
        ]
    }
}

pub(super) fn capture_hint(square: Square) -> impl Scene {
    bsn! {
        Name::new(format!("Capture Hint ({square})"))
        Hint::Capture
        crate::utils::AutoRegister<TileHintsMap, _>::new((square, Hint::Capture))
        square
        Visibility::Hidden
        ZIndex(z::MOVE_HINT)
        ImageNode { image: embedded_asset_path!("images/hints/capture.png") }
        Node {
            position_type: PositionType::Absolute,
            top: px(0.0),
            left: px(0.0),
            width: percent(100.0),
            height: percent(100.0),
        }
        on(super::EnableHint::handle)
        on(super::ShowingIndicator::on_add)
        on(super::ShowingIndicator::on_remove)
    }
}

#[derive(Resource)]
pub struct TileHintsMap(HashMap<Square, TileHints>);

impl Default for TileHintsMap {
    fn default() -> Self {
        Self(HashMap::with_capacity(64))
    }
}

impl TileHintsMap {
    pub fn at(&self, square: Square) -> &TileHints {
        self.0.get(&square).unwrap_or_else(|| panic!("no move hints at {square}"))
    }

    pub fn many_from_descriptors(&self, descriptors: &[HintDescriptor]) -> Vec<Entity> {
        descriptors.iter().map(|d| self.at(d.square).entity(d.hint)).collect()
    }
}

impl crate::utils::EntityRegistry<(Square, Hint)> for TileHintsMap {
    fn insert(&mut self, (key, hint): (Square, Hint), entity: Entity) {
        match self.0.entry(key) {
            Entry::Occupied(mut e) => {
                let hints = e.get_mut();
                if hints.entity(hint) != Entity::PLACEHOLDER {
                    panic!("tile hint already registered for {key}: {hint:?}")
                }
                hints.set_entity(hint, entity);
            }
            Entry::Vacant(e) => {
                e.insert(TileHints::with_hint(hint, entity));
            }
        };
    }

    fn remove(&mut self, entity: Entity) {
        self.0.retain(|_, hints| {
            hints.remove_entity(entity);
            !hints.is_empty()
        });
    }
}
