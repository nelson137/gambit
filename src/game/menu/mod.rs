use bevy::{feathers, picking, prelude::*, ui};

use crate::{game::consts::z, utils::NoopExts};

use self::{fen_input_menu::*, main_menu::*};

pub use self::state::*;

mod fen_input_menu;
mod main_menu;
mod state;

pub struct GameMenuUiPlugin;

impl Plugin for GameMenuUiPlugin {
    fn build(&self, app: &mut App) {
        app.noop()
            .add_plugins(feathers::FeathersPlugins)
            .add_plugins(CustomButtonThemePlugin)
            .add_plugins(MainMenuPlugin)
            .add_plugins(FenInputMenuPlugin)
            .insert_resource(feathers::theme::UiTheme(create_theme()))
            .add_systems(Startup, load_menu_fonts)
            .add_systems(
                PostStartup,
                clear_initial_window_focus.after(bevy::input_focus::set_initial_focus),
            )
            .noop();
    }
}

/// Keep the UI kit's font that the menus use loaded while no menu exists.
///
/// A menu is spawned when its menu state is entered. A font that is only loaded then takes at least
/// a frame to arrive, and the menu's text is missing until it does.
#[derive(Resource)]
struct MenuFonts {
    _feathers_regular: Handle<Font>,
}

/// Load the UI kit's font and hold it in `MenuFonts`. Run at `Startup`.
fn load_menu_fonts(asset_server: Res<AssetServer>, mut commands: Commands) {
    let _feathers_regular = asset_server.load(feathers::constants::fonts::REGULAR);
    commands.insert_resource(MenuFonts { _feathers_regular });
}

/// Clear the focus that bevy gives the primary window at startup. Run in `PostStartup`, after bevy
/// sets that focus.
///
/// The window is not in any tab group, so the first Tab from it produces a warning that "users will
/// not be able to navigate back to this entity". Tabbing works without an initial focus on the
/// window.
fn clear_initial_window_focus(
    mut input_focus: ResMut<bevy::input_focus::InputFocus>,
    window: Single<Entity, With<bevy::window::PrimaryWindow>>,
) {
    if input_focus.get() == Some(*window) {
        input_focus.clear();
    }
}

fn create_theme() -> feathers::theme::ThemeProps {
    let mut theme = feathers::dark_theme::create_dark_theme();
    theme.color.insert(feathers::tokens::BUTTON_BG, BUTTON_COLOR_DEFAULT);
    theme.color.insert(feathers::tokens::BUTTON_BG_HOVER, BUTTON_COLOR_HOVER);
    theme.color.insert(feathers::tokens::BUTTON_BG_PRESSED, BUTTON_COLOR_PRESSED);
    theme.color.insert(tokens::GAME_MENU_BG, MENU_COLOR);
    theme
}

mod tokens {
    use bevy::feathers::theme::ThemeToken;

    pub const GAME_MENU_BG: ThemeToken = ThemeToken::new_static("gambit.menu.body.bg");
}

struct CustomButtonThemePlugin;

impl Plugin for CustomButtonThemePlugin {
    fn build(&self, app: &mut App) {
        app.noop()
            .configure_sets(
                PreUpdate,
                CustomButtonThemeSystems.after(picking::PickingSystems::Last),
            )
            .add_systems(
                PreUpdate,
                (update_custom_button_styles, update_custom_button_styles_remove)
                    .in_set(CustomButtonThemeSystems),
            )
            .add_observer(on_add_custom_button_theme)
            .noop();
    }
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
struct CustomButtonThemeSystems;

#[derive(Component, Clone, Default)]
struct CustomButtonTheme(Color);

fn on_add_custom_button_theme(
    add: On<Add, CustomButtonTheme>,
    mut q_theme: Query<(&CustomButtonTheme, &mut BackgroundColor)>,
) {
    if let Ok((theme, mut bg)) = q_theme.get_mut(add.entity) {
        **bg = theme.0;
    }
}

/// Taken from [`update_button_styles`][source] in `bevy_feathers`.
///
/// [source]: https://github.com/bevyengine/bevy/blob/b56fc29d3016e641754765244b5ba3f9cc504671/crates/bevy_feathers/src/controls/button.rs#L199
fn update_custom_button_styles(
    q_buttons: Query<
        (
            Entity,
            Has<ui::InteractionDisabled>,
            Has<ui::Pressed>,
            &picking::hover::Hovered,
            &CustomButtonTheme,
        ),
        (
            With<CustomButtonTheme>,
            Or<(
                Changed<picking::hover::Hovered>,
                Added<ui::Pressed>,
                Added<ui::InteractionDisabled>,
            )>,
        ),
    >,
    mut commands: Commands,
) {
    for (button_ent, disabled, pressed, hovered, custom_theme) in q_buttons.iter() {
        set_custom_button_styles(
            button_ent,
            disabled,
            pressed,
            hovered.0,
            custom_theme,
            &mut commands,
        );
    }
}

/// Taken from [`update_button_styles_remove`][source] in `bevy_feathers`.
///
/// [source]: https://github.com/bevyengine/bevy/blob/b56fc29d3016e641754765244b5ba3f9cc504671/crates/bevy_feathers/src/controls/button.rs#L234
fn update_custom_button_styles_remove(
    q_buttons: Query<
        (
            Entity,
            Has<ui::InteractionDisabled>,
            Has<ui::Pressed>,
            &picking::hover::Hovered,
            &CustomButtonTheme,
        ),
        With<CustomButtonTheme>,
    >,
    mut removed_disabled: RemovedComponents<ui::InteractionDisabled>,
    mut removed_pressed: RemovedComponents<ui::Pressed>,
    mut commands: Commands,
) {
    removed_disabled.read().chain(removed_pressed.read()).for_each(|ent| {
        if let Ok((button_ent, disabled, pressed, hovered, custom_theme)) = q_buttons.get(ent) {
            set_custom_button_styles(
                button_ent,
                disabled,
                pressed,
                hovered.0,
                custom_theme,
                &mut commands,
            );
        }
    });
}

/// Taken from [`set_button_styles`][source] in `bevy_feathers`.
///
/// [source]: https://github.com/bevyengine/bevy/blob/b56fc29d3016e641754765244b5ba3f9cc504671/crates/bevy_feathers/src/controls/button.rs#L269
fn set_custom_button_styles(
    button_ent: Entity,
    disabled: bool,
    pressed: bool,
    hovered: bool,
    custom_theme: &CustomButtonTheme,
    commands: &mut Commands,
) {
    let bg_color: Color = match (disabled, pressed, hovered) {
        (true, _, _) => feathers::palette::GRAY_2,
        (false, true, _) => custom_theme.0.lighter(0.1),
        (false, false, true) => custom_theme.0.lighter(0.05),
        (false, false, false) => custom_theme.0,
    };

    let cursor_shape = match disabled {
        true => bevy::window::SystemCursorIcon::NotAllowed,
        false => bevy::window::SystemCursorIcon::Pointer,
    };

    commands.entity(button_ent).insert(BackgroundColor(bg_color));

    // Change cursor shape
    commands.entity(button_ent).insert(feathers::cursor::EntityCursor::System(cursor_shape));
}

/// Return the dim layer that a menu sits on.
///
/// The layer is despawned, along with its menu, when the menu state leaves the given one.
///
/// The layer is also the tab group of the menu, so the Tab key moves the focus through the menu's
/// controls. The group is not modal, because the Tab key only uses a modal group once the focus is
/// inside it.
fn menu_dim_layer(menu_state: MenuState) -> impl Scene {
    bsn! {
        #GameMenuDimLayer
        GameMenuDimLayer
        DespawnOnExit<MenuState>(menu_state)
        bevy::input_focus::tab_navigation::TabGroup
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.7))
        GlobalZIndex(z::G_MENU)
        Node {
            position_type: PositionType::Absolute,
            top: px(0),
            left: px(0),
            width: percent(100),
            height: percent(100),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
        }
    }
}

pub struct GameMenuLogicPlugin;

impl Plugin for GameMenuLogicPlugin {
    fn build(&self, app: &mut App) {
        app.noop()
            // States
            .init_state::<MenuState>()
            // Observers
            .add_observer(set_state_to_game_on_load)
            // Systems
            .add_systems(Startup, init_menu_state_from_cli)
            .noop();
    }
}

#[cfg(test)]
pub mod test {
    use crate::utils::NoopExts;

    use super::*;

    pub struct TestMenuStateInGamePlugin;

    impl Plugin for TestMenuStateInGamePlugin {
        fn build(&self, app: &mut App) {
            app.noop()
                .init_state::<MenuState>()
                .add_systems(PreStartup, |mut s: ResMut<NextState<_>>| s.set(MenuState::Game))
                .noop();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{thread, time::Duration};

    use bevy::text::FontSource;

    use super::*;

    #[test]
    fn clears_window_focus_at_startup() {
        let mut app = App::new();
        app.add_plugins(crate::utils::GameTestPlugin);
        app.add_plugins(GameMenuUiPlugin);
        app.init_state::<MenuState>();
        app.world_mut().spawn((Window::default(), bevy::window::PrimaryWindow));
        app.update();

        assert_eq!(None, app.world().resource::<bevy::input_focus::InputFocus>().get());
    }

    #[test]
    fn ui_kit_fonts_are_loaded_when_a_menu_spawns() {
        const UI_KIT_ASSETS: &str = "embedded://bevy_feathers/";

        let mut app = App::new();
        app.add_plugins(crate::utils::GameTestPlugin);
        app.add_plugins(GameMenuUiPlugin);
        app.init_state::<MenuState>();
        app.update();

        // The asset server loads a font in the background.
        let asset_server = app.world().resource::<AssetServer>().clone();
        let is_loaded = |asset_server: &AssetServer| {
            let font = asset_server.get_handle::<Font>(feathers::constants::fonts::REGULAR);
            font.is_some_and(|font| asset_server.is_loaded(font.id()))
        };
        for _ in 0..1000 {
            if is_loaded(&asset_server) {
                break;
            }
            thread::sleep(Duration::from_millis(1));
            app.update();
        }
        assert!(is_loaded(&asset_server));

        // The menu state to enter, then whether its menu has text in a font of the UI kit.
        let cases = [
            ("FEN input", MenuState::FenInput, true),
            ("main", MenuState::Main, false),
            ("FEN input again", MenuState::FenInput, true),
        ];

        for (case, menu_state, expected_any) in cases {
            app.world_mut().resource_mut::<NextState<MenuState>>().set(menu_state);
            app.update();

            // On the frame that spawned the menu.
            let world = app.world_mut();
            let mut q_text_font = world.query::<&TextFont>();
            let mut any = false;
            for text_font in q_text_font.iter(world) {
                let FontSource::Handle(font) = &text_font.font else {
                    continue;
                };
                let path = asset_server.get_path(font.id()).map(|path| path.to_string());
                if path.is_some_and(|path| path.starts_with(UI_KIT_ASSETS)) {
                    any = true;
                    assert!(asset_server.is_loaded(font.id()), "case: {case}");
                }
            }
            assert_eq!(expected_any, any, "case: {case}");
        }
    }
}
