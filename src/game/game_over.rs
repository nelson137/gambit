use bevy::prelude::*;

use super::{
    LoadGame,
    board::{GameStatus, ShowCheckmateIcons, ShowDrawIcons},
};

pub struct GameOverPlugin;

impl Plugin for GameOverPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(GameOver::handle);
    }
}

#[derive(Event)]
pub struct GameOver(pub GameStatus);

impl GameOver {
    fn handle(game_over: On<Self>, mut commands: Commands) {
        trace!("Game over");

        match game_over.0 {
            GameStatus::GameOverCheckmate => commands.trigger(ShowCheckmateIcons),
            GameStatus::GameOverStalemate
            | GameStatus::GameOver50Moves
            | GameStatus::GameOverRepetition => commands.trigger(ShowDrawIcons),
            GameStatus::Ongoing => {
                warn!("Running game over sequence when the game is still ongoing")
            }
        }

        commands.delayed().secs(2.).queue(Self::execute);
    }

    fn execute(world: &mut World) {
        trace!("Reset game");
        world.trigger(LoadGame::in_menu());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The icons that are asked to be shown, in order.
    #[derive(Resource, Default)]
    struct ShownIcons(Vec<&'static str>);

    #[test]
    fn shows_icons_of_status() {
        let cases = [
            (GameStatus::GameOverCheckmate, "checkmate"),
            (GameStatus::GameOverStalemate, "draw"),
            (GameStatus::GameOver50Moves, "draw"),
            (GameStatus::GameOverRepetition, "draw"),
        ];

        for (status, expected) in cases {
            let mut app = App::new();
            app.add_plugins(GameOverPlugin);
            // The delayed reset of the game reads the time when it is queued.
            app.init_resource::<Time>();
            app.init_resource::<ShownIcons>();
            app.add_observer(|_: On<ShowCheckmateIcons>, mut shown_icons: ResMut<ShownIcons>| {
                shown_icons.0.push("checkmate");
            });
            app.add_observer(|_: On<ShowDrawIcons>, mut shown_icons: ResMut<ShownIcons>| {
                shown_icons.0.push("draw");
            });

            app.world_mut().trigger(GameOver(status));
            app.update();

            assert_eq!(vec![expected], app.world().resource::<ShownIcons>().0, "case: {status:?}");
        }
    }
}
