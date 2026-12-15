use std::borrow::Borrow;

use bevy::{ecs, feathers, prelude::*};

/// Return the text font of the game with the given size and weight.
pub fn text_font(font_size: impl Into<FontSize>, weight: FontWeight) -> impl Scene {
    let font_size = font_size.into();
    bsn! { TextFont { font_size, weight } }
}

/// Return the inheritable font of the game with the given size and weight.
pub fn inheritable_font(font_size: impl Into<FontSize>, weight: FontWeight) -> impl Scene {
    let font_size = font_size.into();
    bsn! {
        feathers::font_styles::InheritableFont {
            font: { Handle::<Font>::default() },
            font_size,
            weight,
        }
    }
}

pub trait CommandsTriggerMany {
    #[allow(unused)]
    fn trigger_many<'trigger, Evt>(&mut self, entities: impl IntoIterator<Item: Borrow<Entity>>)
    where
        Evt: From<Entity> + Event,
        Evt::Trigger<'trigger>: ecs::event::Trigger<Evt> + Default;

    #[allow(unused)]
    fn trigger_many_with<'trigger, Evt, F>(
        &mut self,
        entities: impl IntoIterator<Item: Borrow<Entity>>,
        f: F,
    ) where
        Evt: Event,
        Evt::Trigger<'trigger>: ecs::event::Trigger<Evt> + Default,
        F: Fn(Entity) -> Evt;
}

impl<'w, 's> CommandsTriggerMany for Commands<'w, 's> {
    fn trigger_many<'trigger, Evt>(&mut self, entities: impl IntoIterator<Item: Borrow<Entity>>)
    where
        Evt: From<Entity> + Event,
        Evt::Trigger<'trigger>: ecs::event::Trigger<Evt> + Default,
    {
        for e in entities {
            self.trigger(<Evt as From<Entity>>::from(*e.borrow()));
        }
    }

    fn trigger_many_with<'trigger, Evt, F>(
        &mut self,
        entities: impl IntoIterator<Item: Borrow<Entity>>,
        f: F,
    ) where
        Evt: Event,
        Evt::Trigger<'trigger>: ecs::event::Trigger<Evt> + Default,
        F: Fn(Entity) -> Evt,
    {
        for e in entities {
            self.trigger(f(*e.borrow()));
        }
    }
}

/// A registry of entities, each registered under a key of type `K`.
pub trait EntityRegistry<K> {
    /// Register the given entity under the given key.
    fn insert(&mut self, key: K, entity: Entity);

    /// Unregister the given entity.
    fn remove(&mut self, entity: Entity);
}

super::trait_bound_alias!(
    pub RegistryBounds<K>:
        EntityRegistry<K> + Resource<Mutability = ecs::component::Mutable>
);

super::trait_bound_alias!(
    pub KeyBounds: Clone + Component<Mutability = ecs::component::Immutable>
);

/// Keep the registry `R` in sync with the entities that have an `AutoRegister<R, K>` component.
pub struct AutoRegisterPlugin<R: RegistryBounds<K>, K: KeyBounds> {
    _phantom_registry: std::marker::PhantomData<R>,
    _phantom_key: std::marker::PhantomData<K>,
}

// Implement `Default` without requiring it of any of the type parameters.
//
// This plugin never owns an `R` or `K` so it does not need `R: Default` or `K: Default` to
// construct the plugin.
//
// `#[derive(Default)]` adds a `Default` bound on every type parameter to the `impl` that it
// generates, whether or not the `impl` needs it. This is an "imperfect derive", see
// <https://github.com/rust-lang/rust/issues/26925>.
impl<R: RegistryBounds<K>, K: KeyBounds> Default for AutoRegisterPlugin<R, K> {
    fn default() -> Self {
        Self { _phantom_registry: default(), _phantom_key: default() }
    }
}

impl<R: RegistryBounds<K>, K: KeyBounds> Plugin for AutoRegisterPlugin<R, K> {
    fn build(&self, app: &mut App) {
        // Observers
        app.add_observer(AutoRegister::<R, K>::register);
        app.add_observer(AutoRegister::<R, K>::unregister);
    }
}

/// Keep the entity registered in the registry `R`, keyed by the entity's `K` component.
///
/// While the entity has this component, an insert of a `K` component registers the entity under the
/// inserted key, and a discard unregisters the entity. The registry therefore follows the key when
/// another `K` component replaces it, and loses the entity when the `K` component is removed or the
/// entity despawns.
///
/// An entity that gets this component after its `K` component is not registered until a `K`
/// component is inserted again. `K` is immutable, so that no change of the key can skip the
/// registry.
///
/// This component has no effect unless `AutoRegisterPlugin<R, K>` is added to the app.
#[derive(Component)]
pub struct AutoRegister<R: RegistryBounds<K>, K: KeyBounds> {
    _phantom_registry: std::marker::PhantomData<R>,
    _phantom_key: std::marker::PhantomData<K>,
}

// Implement `Clone` without requiring it of any of the type parameters.
//
// This component must implement `Clone` to implement `FromTemplate` for use in a scene, but it
// never owns an `R` or `K` so it does not need `R: Clone` or `K: Clone` to be cloneable.
//
// `#[derive(Clone)]` adds a `Clone` bound on every type parameter to the `impl` that it generates,
// whether or not the `impl` needs it. This is an "imperfect derive", see
// <https://github.com/rust-lang/rust/issues/26925>.
impl<R: RegistryBounds<K>, K: KeyBounds> Clone for AutoRegister<R, K> {
    fn clone(&self) -> Self {
        default()
    }
}

// Implement `Default` without requiring it of any of the type parameters.
//
// This component must implement `Default` to implement `FromTemplate` for use in a scene, but it
// never owns an `R` or `K` so it does not need `R: Default` or `K: Default` to construct the
// component.
//
// `#[derive(Default)]` adds a `Default` bound on every type parameter to the `impl` that it
// generates, whether or not the `impl` needs it. This is an "imperfect derive", see
// <https://github.com/rust-lang/rust/issues/26925>.
impl<R: RegistryBounds<K>, K: KeyBounds> Default for AutoRegister<R, K> {
    fn default() -> Self {
        Self { _phantom_registry: default(), _phantom_key: default() }
    }
}

impl<R: RegistryBounds<K>, K: KeyBounds> AutoRegister<R, K> {
    /// Register the entity in the registry `R` under the key that its `K` component holds, when the
    /// entity has this component. Run when a `K` component is inserted.
    fn register(insert: On<Insert<K>>, q_key: Query<&K, With<Self>>, mut registry: ResMut<R>) {
        let Ok(key) = q_key.get(insert.entity) else { return };
        registry.insert(key.clone(), insert.entity);
    }

    /// Unregister the entity from the registry `R`, when the entity has this component. Run when a
    /// `K` component is discarded.
    fn unregister(
        discard: On<Discard<K>>,
        q_auto_reg: Query<(), With<Self>>,
        mut registry: ResMut<R>,
    ) {
        if q_auto_reg.contains(discard.entity) {
            registry.remove(discard.entity);
        }
    }
}

#[cfg(test)]
mod tests {
    mod entity_registry {
        use std::collections;

        use crate::game::board::Square;

        use super::super::*;

        #[derive(Resource, Clone, Default)]
        struct TestRegistry(collections::HashMap<Square, Entity>);

        impl EntityRegistry<Square> for TestRegistry {
            fn insert(&mut self, key: Square, entity: Entity) {
                self.0.insert(key, entity);
            }
            fn remove(&mut self, entity: Entity) {
                self.0.retain(|_, e| *e != entity);
            }
        }

        fn build_app() -> App {
            let mut app = App::new();
            app.add_plugins(bevy::asset::AssetPlugin::default());
            app.add_plugins(bevy::scene::ScenePlugin);
            app.init_resource::<TestRegistry>();
            app.add_plugins(AutoRegisterPlugin::<TestRegistry, Square>::default());
            app
        }

        #[test]
        fn registers_entity() {
            let mut app = build_app();
            let world = app.world_mut();
            let square = Square::A1;

            let entity = world
                .spawn_scene(bsn! {
                    AutoRegister<TestRegistry, Square>
                    square
                })
                .unwrap()
                .id();

            let expected = collections::HashMap::from([(Square::A1, entity)]);
            assert_eq!(expected, world.resource::<TestRegistry>().0);
        }

        #[test]
        fn does_not_register_entity_without_auto_register() {
            let mut app = build_app();
            let world = app.world_mut();

            world.spawn(Square::A1);

            assert!(world.resource::<TestRegistry>().0.is_empty());
        }

        #[test]
        fn registers_entity_under_inserted_key() {
            let mut app = build_app();
            let world = app.world_mut();
            let square = Square::A1;
            let mut entity = world
                .spawn_scene(bsn! {
                    AutoRegister<TestRegistry, Square>
                    square
                })
                .unwrap();

            let entity = entity.insert(Square::B1).id();

            let expected = collections::HashMap::from([(Square::B1, entity)]);
            assert_eq!(expected, world.resource::<TestRegistry>().0);
        }

        #[test]
        fn unregisters_entity_when_key_is_removed() {
            let mut app = build_app();
            let world = app.world_mut();
            let square = Square::A1;
            let mut entity = world
                .spawn_scene(bsn! {
                    AutoRegister<TestRegistry, Square>
                    square
                })
                .unwrap();

            entity.remove::<Square>();

            assert!(world.resource::<TestRegistry>().0.is_empty());
        }

        #[test]
        fn unregisters_entity_on_despawn() {
            let mut app = build_app();
            let world = app.world_mut();
            let square = Square::A1;

            world
                .spawn_scene(bsn! {
                    AutoRegister<TestRegistry, Square>
                    square
                })
                .unwrap()
                .despawn();

            assert!(world.resource::<TestRegistry>().0.is_empty());
        }
    }
}
