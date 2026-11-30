use std::collections::{HashMap, hash_map::Entry};

use bevy::prelude::*;

use crate::game::consts::z;

use super::Square;

#[derive(Component, Clone, Copy, Default)]
pub enum Hint {
    Move,
    #[default]
    Capture,
}

impl Hint {
    /// Add the hint to the `TileHintsMap`, as the move hint or the capture hint of its square. Run
    /// when a `Hint` is added.
    ///
    /// Warn when the hint has no `Square`.
    pub(super) fn on_add(
        add: On<Add, Self>,
        q_data: Query<(&Square, &Hint)>,
        mut hints_map: ResMut<TileHintsMap>,
    ) {
        if let Ok((square, hint)) = q_data.get(add.entity) {
            let entry = hints_map.0.entry(*square).or_default();
            entry.set_entity(*hint, add.entity);
        } else {
            warn!(
                entity = %add.entity,
                "Hint added without a square, so it is not in the tile hints map"
            );
        }
    }

    /// Remove the hint from the `TileHintsMap`. Run when a `Hint` is removed, or when its entity is
    /// despawned.
    ///
    /// The entry of a square in the map holds both of its hints: the move hint and the capture
    /// hint. Replace the removed hint in that entry with `Entity::PLACEHOLDER`, and leave the other
    /// hint in the map. Remove the whole entry once both of its hints are placeholders, which
    /// happens when the second hint of the square is removed.
    ///
    /// Do nothing when the map has no entry for the square. Warn when the hint has no `Square`.
    pub(super) fn on_remove(
        remove: On<Remove, Self>,
        q_data: Query<(&Square, &Hint)>,
        mut hints_map: ResMut<TileHintsMap>,
    ) {
        if let Ok((square, hint)) = q_data.get(remove.entity) {
            if let Entry::Occupied(mut entry) = hints_map.0.entry(*square) {
                let entry_hints = entry.get_mut();
                entry_hints.set_entity(*hint, Entity::PLACEHOLDER);
                if entry_hints.is_empty() {
                    entry.remove();
                }
            }
        } else {
            warn!(
                entity = %remove.entity,
                "Hint removed without a square, so it may still be in the tile hints map"
            );
        }
    }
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

#[derive(Debug)]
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
}

pub(super) fn hints(square: Square) -> impl SceneList {
    bsn_list! {
        (
            Name::new(format!("Move Hint ({square})"))
            template_value(Hint::Move)
            template_value(square)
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
                (
                    ImageNode { image: "images/hints/move.png" }
                    Node { width: percent(100.0 / 3.0), height: percent(100.0 / 3.0) }
                )
            ]
        ),
        (
            Name::new(format!("Capture Hint ({square})"))
            template_value(Hint::Capture)
            template_value(square)
            Visibility::Hidden
            ZIndex(z::MOVE_HINT)
            ImageNode { image: "images/hints/capture.png" }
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
        ),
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a world with the `TileHintsMap` and the `Hint` observers.
    fn build_world() -> World {
        let mut world = World::new();
        world.init_resource::<TileHintsMap>();
        world.add_observer(Hint::on_add);
        world.add_observer(Hint::on_remove);
        world
    }

    #[test]
    fn adds_both_hints_of_square_to_one_entry() {
        let mut world = build_world();

        let move_hint = world.spawn((Hint::Move, Square::E4)).id();
        let capture_hint = world.spawn((Hint::Capture, Square::E4)).id();

        let hints = world.resource::<TileHintsMap>().at(Square::E4);
        assert_eq!(move_hint, hints.move_entity);
        assert_eq!(capture_hint, hints.capture_entity);
    }

    #[test]
    fn keeps_other_hint_when_one_hint_is_despawned() {
        let mut world = build_world();
        let move_hint = world.spawn((Hint::Move, Square::E4)).id();
        let capture_hint = world.spawn((Hint::Capture, Square::E4)).id();

        world.despawn(move_hint);

        let hints = world.resource::<TileHintsMap>().at(Square::E4);
        assert_eq!(Entity::PLACEHOLDER, hints.move_entity);
        assert_eq!(capture_hint, hints.capture_entity);
    }

    #[test]
    fn removes_entry_when_both_hints_are_despawned() {
        let mut world = build_world();
        let move_hint = world.spawn((Hint::Move, Square::E4)).id();
        let capture_hint = world.spawn((Hint::Capture, Square::E4)).id();

        world.despawn(move_hint);
        world.despawn(capture_hint);

        assert!(world.resource::<TileHintsMap>().0.is_empty());
    }

    #[test]
    fn ignores_hint_without_square() {
        let mut world = build_world();

        world.spawn(Hint::Move);

        assert!(world.resource::<TileHintsMap>().0.is_empty());
    }
}
