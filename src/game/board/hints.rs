use std::collections::{HashMap, hash_map::Entry};

use bevy::prelude::*;

use crate::{assets::embedded_asset_path, game::consts::z};

use super::Square;

#[derive(Component, Clone, Copy, Default)]
pub struct Hint;

#[derive(Component, Clone, Copy, Default)]
pub struct MoveHint;

#[derive(Component, Clone, Copy, Default)]
pub struct CaptureHint;

pub(super) fn move_hint(square: Square) -> impl Scene {
    bsn! {
        Name::new(format!("Move Hint ({square})"))
        Hint
        MoveHint
        crate::utils::AutoRegister<TileMoveHintsMap, _>::new(square)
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
        Hint
        CaptureHint
        crate::utils::AutoRegister<TileCaptureHintsMap, _>::new(square)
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
pub struct TileMoveHintsMap(HashMap<Square, Entity>);

impl Default for TileMoveHintsMap {
    fn default() -> Self {
        Self(HashMap::with_capacity(64))
    }
}

impl TileMoveHintsMap {
    pub fn at(&self, square: Square) -> Entity {
        *self.0.get(&square).unwrap_or_else(|| panic!("no move hint at {square}"))
    }

    pub fn many(&self, squares: &[Square]) -> Vec<Entity> {
        squares.iter().map(|sq| self.at(*sq)).collect()
    }
}

impl crate::utils::EntityRegistry<Square> for TileMoveHintsMap {
    fn insert(&mut self, key: Square, entity: Entity) {
        match self.0.entry(key) {
            Entry::Occupied(_) => panic!("move hint already registered for {key}"),
            Entry::Vacant(e) => e.insert(entity),
        };
    }

    fn remove(&mut self, entity: Entity) {
        self.0.retain(|_, e| *e != entity);
    }
}

#[derive(Resource)]
pub struct TileCaptureHintsMap(HashMap<Square, Entity>);

impl Default for TileCaptureHintsMap {
    fn default() -> Self {
        Self(HashMap::with_capacity(64))
    }
}

impl TileCaptureHintsMap {
    pub fn at(&self, square: Square) -> Entity {
        *self.0.get(&square).unwrap_or_else(|| panic!("no capture hint at {square}"))
    }

    pub fn many(&self, squares: &[Square]) -> Vec<Entity> {
        squares.iter().map(|sq| self.at(*sq)).collect()
    }
}

impl crate::utils::EntityRegistry<Square> for TileCaptureHintsMap {
    fn insert(&mut self, key: Square, entity: Entity) {
        match self.0.entry(key) {
            Entry::Occupied(_) => panic!("capture hint already registered for {key}"),
            Entry::Vacant(e) => e.insert(entity),
        };
    }

    fn remove(&mut self, entity: Entity) {
        self.0.retain(|_, e| *e != entity);
    }
}
