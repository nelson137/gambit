use bevy::prelude::*;

use super::{
    LoadGame,
    board::{GameOverKind, ShowCheckmateIcons, ShowDrawIcons},
};

pub struct GameOverPlugin;

impl Plugin for GameOverPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(GameOver::handle);
    }
}

#[derive(Event)]
pub struct GameOver(pub GameOverKind);

impl GameOver {
    fn handle(game_over: On<Self>, mut commands: Commands) {
        trace!("Game over");

        match game_over.0 {
            GameOverKind::Checkmate => commands.trigger(ShowCheckmateIcons),
            GameOverKind::Draw(_) => commands.trigger(ShowDrawIcons),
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
    use crate::game::board::DrawReason;

    use super::*;

    /// The icons that are asked to be shown, in order.
    #[derive(Resource, Default)]
    struct ShownIcons(Vec<&'static str>);

    #[test]
    fn shows_icons_of_kind() {
        let cases = [
            (GameOverKind::Checkmate, "checkmate"),
            (GameOverKind::Draw(DrawReason::Stalemate), "draw"),
            (GameOverKind::Draw(DrawReason::FiftyMoves), "draw"),
            (GameOverKind::Draw(DrawReason::Repetition), "draw"),
        ];

        for (kind, expected) in cases {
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

            app.world_mut().trigger(GameOver(kind));
            app.update();

            assert_eq!(vec![expected], app.world().resource::<ShownIcons>().0, "case: {kind:?}");
        }
    }
}
