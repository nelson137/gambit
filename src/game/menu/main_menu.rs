use bevy::{feathers, prelude::*, text};

use crate::utils::{GameFontWeight, GameInheritableFont, set_state_on, text_font};

use super::MenuState;

#[derive(Component, Clone, Default)]
pub(super) struct GameMenuDimLayer;

#[derive(Component, Clone, Default)]
pub(super) struct GameMenu;

#[derive(Component, Clone, Copy, Debug, Default)]
enum GameMenuButton {
    #[default]
    Start,
    LoadFen,
}

/// `#302e2b`
pub(super) const MENU_COLOR: Color = Color::srgba(
    0x30 as f32 / u8::MAX as f32,
    0x2e as f32 / u8::MAX as f32,
    0x2b as f32 / u8::MAX as f32,
    0.975,
);

/// `#7fa650`
pub(super) const BUTTON_COLOR_DEFAULT: Color = Color::srgb(
    0x7f as f32 / u8::MAX as f32,
    0xa6 as f32 / u8::MAX as f32,
    0x50 as f32 / u8::MAX as f32,
);

/// `#8cb25f`
///
/// 10% lighter than `BUTTON_COLOR_DEFAULT`.
pub(super) const BUTTON_COLOR_HOVER: Color = Color::srgb(
    0x8c as f32 / u8::MAX as f32,
    0xb2 as f32 / u8::MAX as f32,
    0x5f as f32 / u8::MAX as f32,
);

/// `#97ba6f`
///
/// 10% lighter than `BUTTON_COLOR_HOVER`.
pub(super) const BUTTON_COLOR_PRESSED: Color = Color::srgb(
    0x97 as f32 / u8::MAX as f32,
    0xba as f32 / u8::MAX as f32,
    0x6f as f32 / u8::MAX as f32,
);

pub(super) struct MainMenuPlugin;

impl Plugin for MainMenuPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(MenuState::Main), menu.spawn());
    }
}

/// Return the main menu on its dim layer, which lasts while the menu state is `Main`.
fn menu() -> impl Scene {
    bsn! {
        super::menu_dim_layer(MenuState::Main)
        Children [
            ui(),
        ]
    }
}

fn ui() -> impl Scene {
    bsn! {
        #GameMenu
        GameMenu
        feathers::containers::pane()
        Children [
            (
                feathers::containers::pane_body()
                feathers::theme::ThemeBackgroundColor({ super::tokens::GAME_MENU_BG })
                Node {
                    padding: { UiRect::axes(vh(6), vh(5)) },
                    border_radius: {
                        feathers::rounded_corners::RoundedCorners::All.to_border_radius(12.0)
                    },
                }
                Children [
                    (
                        Text("Gambit")
                        text_font(FontSize::Vh(16.), GameFontWeight::Bold)
                        template_value(text::LineHeight::RelativeToFont(1.))
                    ),
                    (
                        Node {
                            width: percent(100),
                            flex_direction: FlexDirection::Column,
                            align_items: AlignItems::Center,
                            margin: { vh(4).top() }
                        }
                        Children [
                            (
                                #StartGameButton
                                template_value(GameMenuButton::Start)
                                menu_btn("Start".into(), MenuState::Game)
                            ),
                            (
                                #LoadFenButton
                                template_value(GameMenuButton::LoadFen)
                                menu_btn("Load FEN".into(), MenuState::FenInput)
                                Node { margin: { vh(4).top() } }
                            ),
                        ]
                    ),
                ]
            ),
        ]
    }
}

fn menu_btn(text: String, target_menu_state: MenuState) -> impl Scene {
    bsn! {
        @feathers::controls::FeathersButton
        Node { width: percent(78), height: vh(10) }
        @GameInheritableFont { @font_size: FontSize::Vh(7.) }
        on(set_state_on::<_, MenuState, Pointer<Click>, _>(target_menu_state))
        Children [
            (Text(text) feathers::theme::ThemedText),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exists_only_in_main_state() {
        let mut app = App::new();
        app.add_plugins(crate::utils::GameTestPlugin);
        app.add_plugins(MainMenuPlugin);
        app.init_state::<MenuState>();
        app.update();

        let world = app.world_mut();
        let mut q_menu = world.query_filtered::<(), With<GameMenu>>();
        let mut q_dim_layer = world.query_filtered::<(), With<GameMenuDimLayer>>();

        // The menu state starts in `Main`.
        assert_eq!(1, q_menu.iter(world).count());
        assert_eq!(1, q_dim_layer.iter(world).count());

        // The menu state to enter, then the number of main menus in it.
        let cases = [
            ("game", MenuState::Game, 0),
            ("main after game", MenuState::Main, 1),
            ("FEN input", MenuState::FenInput, 0),
            ("main after FEN input", MenuState::Main, 1),
            ("main while in main", MenuState::Main, 1),
        ];

        for (case, menu_state, expected) in cases {
            app.world_mut().resource_mut::<NextState<MenuState>>().set(menu_state);
            app.update();

            let world = app.world();
            assert_eq!(expected, q_menu.iter(world).count(), "case: {case}");
            assert_eq!(expected, q_dim_layer.iter(world).count(), "case: {case}");
        }
    }
}
