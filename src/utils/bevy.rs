use std::borrow::Borrow;

use bevy::{ecs, feathers, prelude::*, text};

use crate::game::consts;

/// Return the text font of the game with the given size and weight.
pub fn text_font(font_size: impl Into<FontSize>, weight: FontWeight) -> impl Scene {
    let font_size = font_size.into();
    bsn! {
        TextFont {
            font: text::FontSourceTemplate::Handle(consts::FONT_PATH),
            font_size,
            weight,
        }
    }
}

/// Return the inheritable font of the game with the given size and weight.
pub fn inheritable_font(font_size: impl Into<FontSize>, weight: FontWeight) -> impl Scene {
    let font_size = font_size.into();
    bsn! {
        feathers::font_styles::InheritableFont {
            font: consts::FONT_PATH,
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
