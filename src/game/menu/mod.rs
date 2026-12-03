use bevy::{feathers, prelude::*};

use crate::game::consts::{COLOR_BG, z};

use self::{fen_input_menu::*, main_menu::*};

pub use self::state::*;

mod fen_input_menu;
mod main_menu;
mod state;

pub struct GameMenuUiPlugin;

impl Plugin for GameMenuUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(feathers::FeathersPlugins);
        app.add_plugins(MainMenuPlugin);
        app.add_plugins(FenInputMenuPlugin);
        app.insert_resource(feathers::theme::UiTheme(create_theme()));
        app.add_systems(Startup, load_menu_fonts);
        app.add_systems(
            PostStartup,
            clear_initial_window_focus.after(bevy::input_focus::set_initial_focus),
        );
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

/// Return the theme of the menus, which is the dark theme of feathers with the colors of the game.
///
/// A theme gives a color to a design token in two steps. Every design token, which is one visual
/// aspect of one widget, is assigned a semantic token, which is a general class of color. Every
/// semantic token is then given a color from a palette.
fn create_theme() -> feathers::theme::ThemeProps {
    let mut props = feathers::dark_theme::create_dark_theme();

    props.token_assignments.extend([
        // Primary buttons take their own fill in place of the accent fill of feathers, which the
        // checked controls and the text selection keep.
        (feathers::tokens::BUTTON_PRIMARY_BG, tokens::semantic::FILL_PRIMARY_DEFAULT),
        (feathers::tokens::BUTTON_PRIMARY_BG_HOVER, tokens::semantic::FILL_PRIMARY_HOVER),
        (feathers::tokens::BUTTON_PRIMARY_BG_PRESSED, tokens::semantic::FILL_PRIMARY_PRESSED),
        (tokens::theme::GAME_MENU_DIM_LAYER_BG, tokens::semantic::SURFACE_DIM_LAYER),
        (tokens::theme::FEN_TEXT_INPUT_BORDER, feathers::tokens::semantic::FILL_NONE),
        (tokens::theme::FEN_TEXT_INPUT_BORDER_INVALID, tokens::semantic::BORDER_INVALID),
    ]);

    props.semantic_base.extend([
        // The body of a menu is the body of a feathers pane.
        (feathers::tokens::semantic::SURFACE_PANE_BODY, COLOR_BG.with_alpha(0.975)),
        (tokens::semantic::FILL_PRIMARY_DEFAULT, palette::GREEN),
        (tokens::semantic::FILL_PRIMARY_HOVER, palette::GREEN_LIGHT),
        (tokens::semantic::FILL_PRIMARY_PRESSED, palette::GREEN_LIGHTER),
        (tokens::semantic::SURFACE_DIM_LAYER, feathers::palette::BLACK.with_alpha(0.7)),
        (tokens::semantic::BORDER_INVALID, palette::RED),
    ]);

    props
}

/// The colors of the menus that are not in the palette of feathers.
mod palette {
    use bevy::{color::palettes, prelude::*};

    /// `#7fa650`
    pub const GREEN: Color = Color::srgb(
        0x7f as f32 / u8::MAX as f32,
        0xa6 as f32 / u8::MAX as f32,
        0x50 as f32 / u8::MAX as f32,
    );

    /// `#8cb25f`
    ///
    /// 10% lighter than `GREEN`.
    pub const GREEN_LIGHT: Color = Color::srgb(
        0x8c as f32 / u8::MAX as f32,
        0xb2 as f32 / u8::MAX as f32,
        0x5f as f32 / u8::MAX as f32,
    );

    /// `#97ba6f`
    ///
    /// 10% lighter than `GREEN_LIGHT`.
    pub const GREEN_LIGHTER: Color = Color::srgb(
        0x97 as f32 / u8::MAX as f32,
        0xba as f32 / u8::MAX as f32,
        0x6f as f32 / u8::MAX as f32,
    );

    /// `#ff0000`
    pub const RED: Color = Color::Srgba(palettes::css::RED);
}

mod tokens {
    /// The design tokens of the menus. Each is one visual aspect of one widget.
    pub mod theme {
        use bevy::feathers::theme::ThemeToken;

        pub const GAME_MENU_DIM_LAYER_BG: ThemeToken =
            ThemeToken::new_static("gambit.menu.dim_layer.bg");
        pub const FEN_TEXT_INPUT_BORDER: ThemeToken =
            ThemeToken::new_static("gambit.fen_text_input.border");
        pub const FEN_TEXT_INPUT_BORDER_INVALID: ThemeToken =
            ThemeToken::new_static("gambit.fen_text_input.border.invalid");
    }

    /// The semantic tokens of the menus, for the classes of color that feathers has no semantic
    /// token for. Each is named for what the color is for, and not for a widget or a color.
    pub mod semantic {
        use bevy::feathers::theme::SemanticToken;

        /// Fill of a control for the main action of a menu
        pub const FILL_PRIMARY_DEFAULT: SemanticToken =
            SemanticToken::new_static("gambit.fill.primary.default");
        /// Primary fill when hovered
        pub const FILL_PRIMARY_HOVER: SemanticToken =
            SemanticToken::new_static("gambit.fill.primary.hover");
        /// Primary fill when pressed
        pub const FILL_PRIMARY_PRESSED: SemanticToken =
            SemanticToken::new_static("gambit.fill.primary.pressed");

        /// Layer that dims what is behind a menu
        pub const SURFACE_DIM_LAYER: SemanticToken =
            SemanticToken::new_static("gambit.surface.dim_layer");

        /// Border of a control that holds an invalid value
        pub const BORDER_INVALID: SemanticToken =
            SemanticToken::new_static("gambit.border.invalid");
    }
}

/// Return a button of the primary variant with the given caption.
///
/// The button starts with the background of the primary variant. Feathers spawns every button with
/// the background of the normal variant, and only switches to the one of the button's variant in
/// the next `PreUpdate`, so the button would be gray on its first frame.
fn primary_button(caption: impl Into<String>) -> impl Scene {
    let caption = caption.into();
    bsn! {
        @feathers::controls::FeathersButton {
            @caption: bsn! { Text(caption) feathers::theme::ThemedText },
            @variant: feathers::controls::ButtonVariant::Primary,
        }
        feathers::theme::ThemeBackgroundColor(feathers::tokens::BUTTON_PRIMARY_BG)
    }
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
        feathers::theme::ThemeBackgroundColor(tokens::theme::GAME_MENU_DIM_LAYER_BG)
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
        // States
        app.init_state::<MenuState>();
        // Observers
        app.add_observer(set_state_to_game_on_load);
        // Systems
        app.add_systems(Startup, init_menu_state_from_cli);
    }
}

#[cfg(test)]
pub mod test {
    use super::*;

    pub struct TestMenuStateInGamePlugin;

    impl Plugin for TestMenuStateInGamePlugin {
        fn build(&self, app: &mut App) {
            app.init_state::<MenuState>();
            app.add_systems(PreStartup, |mut s: ResMut<NextState<_>>| s.set(MenuState::Game));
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
        // The FEN input menu reads the mouse buttons.
        app.add_plugins(bevy::input::InputPlugin);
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
