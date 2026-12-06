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
        'static + EntityRegistry<K> + Resource<Mutability = ecs::component::Mutable>
);

super::trait_bound_alias!(pub KeyBounds: 'static + Clone + Send + Sync);

/// Register the entity in the registry `R` under the key that this component holds.
///
/// This component is "one-shot": it registers the entity when added to it, then removes itself. The
/// required `AutoUnregister` stays on the entity so that it is present when the entity despawns.
#[derive(Component)]
#[component(on_add)]
#[require(AutoUnregister<R, K>)]
pub struct AutoRegister<R: RegistryBounds<K>, K: KeyBounds> {
    _phantom_registry: std::marker::PhantomData<R>,
    key: K,
}

// Implement `Clone`, requiring it only of the type parameters whose values the component owns.
//
// This component must implement `Clone` to implement `FromTemplate` for use in a scene, but it
// never owns an `R` so it does not need `R: Clone` to be cloneable. It does own a `K`, so
// `K: Clone` is needed.
//
// `#[derive(Clone)]` adds a `Clone` bound on every type parameter to the `impl` that it generates,
// whether or not the `impl` needs it. This is an "imperfect derive", see
// <https://github.com/rust-lang/rust/issues/26925>.
impl<R: RegistryBounds<K>, K: KeyBounds> Clone for AutoRegister<R, K> {
    fn clone(&self) -> Self {
        Self { _phantom_registry: default(), key: self.key.clone() }
    }
}

// Implement `Default`, requiring it only of the type parameters whose values the component owns.
//
// This component must implement `Default` to implement `FromTemplate` for use in a scene, but it
// never owns an `R` so it does not need `R: Default` to construct a value. It does own a `K`, so
// `K: Default` is needed.
//
// `#[derive(Default)]` adds a `Default` bound on every type parameter to the `impl` that it
// generates, whether or not the `impl` needs it. This is an "imperfect derive", see
// <https://github.com/rust-lang/rust/issues/26925>.
impl<R: RegistryBounds<K>, K: KeyBounds + Default> Default for AutoRegister<R, K> {
    fn default() -> Self {
        Self { _phantom_registry: default(), key: default() }
    }
}

impl<R: RegistryBounds<K>, K: KeyBounds> AutoRegister<R, K> {
    pub fn new(key: K) -> Self {
        Self { _phantom_registry: default(), key }
    }
}

impl<R: RegistryBounds<K>, K: KeyBounds> AutoRegister<R, K> {
    /// Register the entity in the registry `R` and remove the component.
    fn on_add(mut world: ecs::world::DeferredWorld, ctx: ecs::lifecycle::HookContext) {
        if let Some(auto_reg) = world.get::<Self>(ctx.entity) {
            let key = auto_reg.key.clone();
            world.resource_mut::<R>().insert(key, ctx.entity);
            world.commands().entity(ctx.entity).remove::<Self>();
        } else {
            warn!(
                entity = %ctx.entity,
                registry = std::any::type_name::<Self>(),
                "Attempted to register entity without key data"
            );
        }
    }
}

/// Unregister an entity from the registry `R` when the entity is despawned.
#[derive(Component)]
#[component(on_despawn)]
pub struct AutoUnregister<R: RegistryBounds<K>, K: KeyBounds> {
    _phantom_registry: std::marker::PhantomData<R>,
    _phantom_key: std::marker::PhantomData<K>,
}

// Implement `Default` without requiring it of any of the type parameters.
//
// This component must implement `Default` to be used as a required component, but it never owns an
// `R` or `K` so it does not need `R: Default` or `K: Default` to construct a value.
//
// `#[derive(Default)]` adds a `Default` bound on every type parameter to the `impl` that it
// generates, whether or not the `impl` needs it. This is an "imperfect derive", see
// <https://github.com/rust-lang/rust/issues/26925>.
impl<R: RegistryBounds<K>, K: KeyBounds> Default for AutoUnregister<R, K> {
    fn default() -> Self {
        Self { _phantom_registry: default(), _phantom_key: default() }
    }
}

impl<R: RegistryBounds<K>, K: KeyBounds> AutoUnregister<R, K> {
    /// Unregister the entity from the registry `R`.
    fn on_despawn(mut world: ecs::world::DeferredWorld, ctx: ecs::lifecycle::HookContext) {
        world.resource_mut::<R>().remove(ctx.entity);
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
            app
        }

        #[track_caller]
        fn get_registry_entities(world: &mut World) -> Vec<Entity> {
            world.resource::<TestRegistry>().0.values().copied().collect()
        }

        #[test]
        fn inserts_auto_unregister() {
            let mut app = build_app();
            let world = app.world_mut();

            let has_auto_unreg = world
                .spawn_scene(bsn! {
                    AutoRegister::<TestRegistry, _>::new(Square::A1)
                })
                .unwrap()
                .contains::<AutoUnregister<TestRegistry, _>>();

            assert!(has_auto_unreg);
        }

        #[test]
        fn registers_entity() {
            let mut app = build_app();
            let world = app.world_mut();

            let entity = world
                .spawn_scene(bsn! {
                    AutoRegister::<TestRegistry, _>::new(Square::A1)
                })
                .unwrap()
                .id();

            let actual_entities = get_registry_entities(world);
            assert_eq!([entity], &*actual_entities);
        }

        #[test]
        fn removes_self_after_registering() {
            let mut app = build_app();
            let world = app.world_mut();

            let has_auto_reg = world
                .spawn_scene(bsn! {
                    AutoRegister::<TestRegistry, _>::new(Square::A1)
                })
                .unwrap()
                .contains::<AutoRegister<TestRegistry, _>>();

            assert!(!has_auto_reg);
        }

        #[test]
        fn unregisters_entity_on_despawn() {
            let mut app = build_app();
            let world = app.world_mut();

            world
                .spawn_scene(bsn! {
                    AutoRegister::<TestRegistry, _>::new(Square::A1)
                })
                .unwrap()
                .despawn();

            let actual_entities = get_registry_entities(app.world_mut());
            assert!(actual_entities.is_empty());
        }
    }
}
