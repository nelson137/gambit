use std::{fmt, hash, mem};

use bevy::prelude::*;

use crate::{cli::CliArgs, game::LoadGame};

#[derive(Clone, Copy, Debug, Default, Eq, States)]
pub enum MenuState {
    #[default]
    Main,
    FenInput,
    Game,
}

pub(super) fn init_menu_state_from_cli(
    cli_args: Res<CliArgs>,
    mut next_menu_state: ResMut<NextState<MenuState>>,
) {
    next_menu_state.set(match cli_args.fen {
        Some(_) => MenuState::Game,
        _ => MenuState::Main,
    });
}

pub(super) fn set_state_to_game_on_load(
    load_game: On<LoadGame>,
    mut next_state: ResMut<NextState<MenuState>>,
) {
    next_state.set(load_game.menu_state);
}

impl PartialEq for MenuState {
    fn eq(&self, other: &Self) -> bool {
        mem::discriminant(self) == mem::discriminant(other)
    }
}

impl hash::Hash for MenuState {
    fn hash<H: hash::Hasher>(&self, state: &mut H) {
        mem::discriminant(self).hash(state);
    }
}

impl fmt::Display for MenuState {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}
