use bevy::{feathers, prelude::*, text, ui_widgets};

use crate::utils::{GameFontWeight, GameInheritableFont, text_font};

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

pub(super) struct MainMenuPlugin;

impl Plugin for MainMenuPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(MenuState::Main), menu.spawn());
    }
}

/// Return the main menu on its dim layer, which lasts while the menu state is `Main`.
fn menu() -> impl Scene {
    bsn! {
        @super::menu_dim_layer(MenuState::Main)
        Children [
            @ui()
        ]
    }
}

fn ui() -> impl Scene {
    bsn! {
        #GameMenu
        GameMenu
        @feathers::containers::pane()
        Children [
            @feathers::containers::pane_body()
            Node {
                padding: UiRect::axes(vh(6), vh(5)),
                border_radius: {
                    feathers::rounded_corners::RoundedCorners::All.to_border_radius(12.0)
                },
            }
            Children [
                Text("Gambit")
                @text_font(FontSize::Vh(16.), GameFontWeight::Bold)
                text::LineHeight::RelativeToFont(1.)
                --
                Node {
                    width: percent(100),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    margin: { vh(4).top() }
                }
                Children [
                    #StartGameButton
                    GameMenuButton::Start
                    @menu_btn("Start".into(), MenuState::Game)
                    --
                    #LoadFenButton
                    GameMenuButton::LoadFen
                    @menu_btn("Load FEN".into(), MenuState::FenInput)
                    Node { margin: { vh(4).top() } }
                ]
            ]
        ]
    }
}

fn menu_btn(text: String, target_menu_state: MenuState) -> impl Scene {
    bsn! {
        @super::primary_button(text)
        Node { width: percent(78), height: vh(10) }
        @GameInheritableFont { @font_size: FontSize::Vh(7.) }
        on(move |_: On<ui_widgets::Activate>, mut next_state: ResMut<NextState<MenuState>>| {
            next_state.set(target_menu_state);
        })
    }
}

#[cfg(test)]
mod tests {
    use bevy::{
        input::{
            ButtonState,
            keyboard::{Key, KeyboardInput},
        },
        input_focus::InputFocus,
        window::PrimaryWindow,
    };

    use super::*;

    #[test]
    fn buttons_enter_their_menu_state() {
        // The name of a button, then the menu state that it enters.
        let cases = [("StartGameButton", MenuState::Game), ("LoadFenButton", MenuState::FenInput)];

        for (button, expected) in cases {
            let mut app = App::new();
            app.add_plugins(crate::utils::GameTestPlugin);
            app.add_plugins(MainMenuPlugin);
            app.init_state::<MenuState>();
            app.update();

            let world = app.world_mut();
            let mut q_names = world.query::<(Entity, &Name)>();
            let (entity, _) =
                q_names.iter(world).find(|(_, name)| name.as_str() == button).unwrap();
            world.entity_mut(entity).trigger(|entity| ui_widgets::Activate { entity });
            app.update();

            assert_eq!(expected, **app.world().resource::<State<MenuState>>(), "button: {button}");
        }
    }

    #[test]
    fn tab_moves_focus_to_next_button() {
        let mut app = App::new();
        app.add_plugins(crate::utils::GameTestPlugin);
        app.add_plugins(bevy::input::InputPlugin);
        app.add_plugins(bevy::input_focus::InputDispatchPlugin);
        app.add_plugins(bevy::input_focus::tab_navigation::TabNavigationPlugin);
        // Tab navigation skips a button that is hidden, and a button only becomes visible once the
        // visibility plugin propagates its visibility. That plugin reads the mesh assets.
        app.add_plugins(bevy::mesh::MeshPlugin);
        app.add_plugins(bevy::camera::visibility::VisibilityPlugin);
        app.add_plugins(MainMenuPlugin);
        app.init_state::<MenuState>();
        let window = app.world_mut().spawn((Window::default(), PrimaryWindow)).id();
        app.update();

        // The first Tab focuses the first button, and Tab on the last button wraps around.
        for button in ["StartGameButton", "LoadFenButton", "StartGameButton"] {
            for state in [ButtonState::Pressed, ButtonState::Released] {
                let (key_code, logical_key) = (KeyCode::Tab, Key::Tab);
                let text = None;
                let input =
                    KeyboardInput { key_code, logical_key, state, text, repeat: false, window };
                app.world_mut().write_message(input);
                app.update();
            }

            let world = app.world();
            let focus = world.resource::<InputFocus>().get().unwrap();
            assert_eq!(Some(button), world.entity(focus).get::<Name>().map(Name::as_str));
        }
    }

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
