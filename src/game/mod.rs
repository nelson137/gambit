use bevy::prelude::*;

use crate::cli::CliArgs;

use self::{
    audio::GameAudioPlugin,
    board::{PieceAnimationPlugin, SelectionPlugin},
    camera::setup_camera,
    game_over::GameOverPlugin,
    menu::GameMenuLogicPlugin,
    menu::MenuState,
    mouse::MouseLogicPlugin,
    stockfish::StockfishPlugin,
    ui::GameUiPlugin,
};

pub mod audio;
pub mod board;
pub mod camera;
pub mod consts;
pub mod eval_bar;
pub mod game_over;
pub mod menu;
pub mod mouse;
pub mod panels;
pub mod stockfish;
pub mod ui;

pub struct GameLogicPlugin;

impl Plugin for GameLogicPlugin {
    fn build(&self, app: &mut App) {
        // Plugins
        app.add_plugins(GameUiPlugin);
        app.add_plugins(MouseLogicPlugin);
        app.add_plugins(GameMenuLogicPlugin);
        app.add_plugins(SelectionPlugin);
        app.add_plugins(GameAudioPlugin);
        app.add_plugins(PieceAnimationPlugin);
        app.add_plugins(StockfishPlugin);
        app.add_plugins(GameOverPlugin);
        // Startup
        app.add_systems(Startup, setup_camera);
        app.add_systems(PostStartup, load_game_on_startup);
    }
}

fn load_game_on_startup(world: &mut World) {
    let cli_args = world.resource::<CliArgs>();
    let (data, menu_state) = match cli_args.fen.as_deref().map(board::parse_fen) {
        None => ((default(), 0, 1), MenuState::Main),
        Some(Err(err)) => {
            error!("{err}");
            return;
        }
        Some(Ok(data)) => (data, MenuState::Game),
    };

    world.trigger(LoadGame::new(data.0, data.1, data.2, menu_state));
}

#[derive(Event)]
pub struct LoadGame {
    pub board: chess::Board,
    pub menu_state: MenuState,
    pub half_move_clock: u8,
    pub full_move_count: u16,
}

impl LoadGame {
    pub fn new(
        board: chess::Board,
        half_move_clock: u8,
        full_move_count: u16,
        menu_state: MenuState,
    ) -> Self {
        Self { board, half_move_clock, full_move_count, menu_state }
    }

    pub fn in_game(board: chess::Board, half_move_clock: u8, full_move_count: u16) -> Self {
        Self::new(board, half_move_clock, full_move_count, MenuState::Game)
    }

    #[cfg(test)]
    pub fn in_game_default() -> Self {
        Self::in_game(chess::Board::default(), 0, 0)
    }

    pub fn in_menu() -> Self {
        Self::new(default(), 0, 1, MenuState::Main)
    }
}

#[cfg(test)]
mod tests {
    use crate::utils::GameTestPlugin;

    use super::{
        menu::test::TestMenuStateInGamePlugin,
        panels::{CaptureCount, CaptureDisplay},
        *,
    };

    #[test]
    fn startup_fen_shows_capture_displays() {
        // Only the kings are left, so each player has captured every piece type.
        let fen = "4k3/8/8/8/8/8/8/4K3 w - - 0 1";

        let mut app = App::new();
        app.add_plugins(GameTestPlugin);
        app.add_plugins(TestMenuStateInGamePlugin);
        app.add_plugins(GameUiPlugin);
        app.insert_resource(CliArgs { fen: Some(fen.to_string()) });
        app.add_systems(PostStartup, load_game_on_startup);
        app.update();

        let world = app.world_mut();
        let mut q_capture_displays = world.query::<(&CaptureDisplay, &CaptureCount, &Node)>();
        let capture_displays: Vec<_> = q_capture_displays.iter(world).collect();

        assert_eq!(10, capture_displays.len());
        for (&CaptureDisplay { color, typ }, count, node) in capture_displays {
            // Every piece of a type is captured, so the count is the number of pieces of that type.
            assert_eq!(typ.num_pieces(), count.0, "{color} {typ}");
            assert_eq!(Display::Flex, node.display, "{color} {typ}");
        }
    }
}
