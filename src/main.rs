#![allow(clippy::too_many_arguments, clippy::type_complexity)]

use bevy::prelude::*;
use game::consts::*;

mod assets;
mod cli;
mod debug_inspector;
mod game;
mod utils;

fn main() {
    App::new()
        // CLI: parse the arguments before any other plugin is built, so that an invalid argument
        // and `--help` exit before the app starts and logs
        .add_plugins(cli::CliPlugin)
        // App
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "Gambit".into(),
                        resolution: bevy::window::WindowResolution::new(
                            INIT_WIN_WIDTH,
                            INIT_WIN_HEIGHT,
                        ),
                        resizable: true,
                        ..default()
                    }),
                    ..default()
                })
                .set(bevy::log::LogPlugin {
                    level: LOG_LEVEL,
                    filter: LOG_FILTER.into(),
                    ..default()
                }),
        )
        // Game
        .add_plugins(assets::GameAssetsPlugin)
        .add_plugins(game::GameLogicPlugin)
        .add_plugins(debug_inspector::DebugInspectorPlugin)
        // Resources
        .insert_resource(ClearColor(COLOR_BG))
        // Run
        .run();
}
