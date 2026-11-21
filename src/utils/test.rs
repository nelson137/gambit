use bevy::{
    app::{App, Plugin},
    asset::AssetApp,
};

pub struct GameTestPlugin;

impl Plugin for GameTestPlugin {
    fn build(&self, app: &mut App) {
        #[cfg(feature = "debug")]
        app.add_plugins(bevy::log::LogPlugin {
            level: bevy::log::Level::TRACE,
            ..Default::default()
        });

        app.add_plugins(bevy::app::TaskPoolPlugin::default());
        app.add_plugins(bevy::asset::AssetPlugin::default());
        app.add_plugins(bevy::state::app::StatesPlugin);
        app.add_plugins(bevy::scene::ScenePlugin);
        app.add_plugins(bevy::input_focus::InputFocusPlugin);
        app.add_plugins(bevy::image::ImagePlugin::default());
        app.add_plugins(bevy::text::TextPlugin);
        app.init_asset::<bevy::shader::Shader>();
    }
}
