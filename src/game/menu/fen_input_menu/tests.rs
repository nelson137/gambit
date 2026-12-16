use std::{fmt, sync::LazyLock};

use bevy::{
    color::palettes,
    ecs::system::SystemState,
    input::{
        ButtonState,
        keyboard::{Key, KeyboardInput},
    },
    input_focus::{FocusCause, InputFocus},
    ui_widgets::{Activate, ListBox, ValueChange},
    window::PrimaryWindow,
};
use shakmaty::{Chess, Position as _};

use crate::game::board::parse_board;

use super::{
    super::{GameMenuDimLayer, MenuState, create_theme},
    *,
};

static NONE: LazyLock<String> = LazyLock::new(|| Color::NONE.to_srgba().to_hex());
static RED: LazyLock<String> = LazyLock::new(|| palettes::css::RED.to_hex());

/// A FEN that differs from the default FEN in every position control.
///
/// `FenBuilder::non_default` builds the same FEN.
const NON_DEFAULT_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR b - e3 5 10";

/// A FEN with White in check, which a board only allows with White to move.
const WHITE_IN_CHECK_FEN: &str = "4k3/8/8/8/4r3/8/8/4K3 w - - 0 1";

/// A FEN with no rook on h1, and without the White kingside castle right that needs that rook.
const NO_H1_ROOK_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBN1 w Qkq - 0 1";

/// `NO_H1_ROOK_FEN` with the White kingside castle right added, which cannot become a board.
const CASTLE_RIGHT_WITHOUT_ROOK_FEN: &str =
    "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBN1 w KQkq - 0 1";

/// A builder for a FEN of the default position, with the given position controls.
#[derive(Clone)]
struct FenBuilder {
    side_to_move: shakmaty::Color,
    en_passant: Option<shakmaty::File>,
    castle_rights_white: CastleRights,
    castle_rights_black: CastleRights,
    halfmove_clock: u8,
    fullmove_count: u16,
}

impl Default for FenBuilder {
    fn default() -> Self {
        Self {
            side_to_move: shakmaty::Color::White,
            en_passant: None,
            castle_rights_white: CastleRights::Both,
            castle_rights_black: CastleRights::Both,
            halfmove_clock: 0,
            fullmove_count: 1,
        }
    }
}

impl FenBuilder {
    /// Return a builder for `NON_DEFAULT_FEN`.
    fn non_default() -> Self {
        Self::default()
            .side_to_move(shakmaty::Color::Black)
            .en_passant(Some(shakmaty::File::E))
            .castle_rights(CastleRights::NoRights, CastleRights::NoRights)
            .halfmove_clock(5)
            .fullmove_count(10)
    }

    fn side_to_move(mut self, color: shakmaty::Color) -> Self {
        self.side_to_move = color;
        self
    }

    fn en_passant(mut self, file: Option<shakmaty::File>) -> Self {
        self.en_passant = file;
        self
    }

    fn castle_rights(mut self, white: CastleRights, black: CastleRights) -> Self {
        self.castle_rights_white = white;
        self.castle_rights_black = black;
        self
    }

    fn halfmove_clock(mut self, moves: u8) -> Self {
        self.halfmove_clock = moves;
        self
    }

    fn fullmove_count(mut self, moves: u16) -> Self {
        self.fullmove_count = moves;
        self
    }
}

impl fmt::Display for FenBuilder {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let mut castle_rights = String::new();
        castle_rights += self.castle_rights_white.to_fen_letters(shakmaty::Color::White);
        castle_rights += self.castle_rights_black.to_fen_letters(shakmaty::Color::Black);
        if castle_rights.is_empty() {
            castle_rights.push('-');
        }

        // The en passant square is on the sixth rank as seen from the side to move.
        let en_passant_rank = self.side_to_move.fold_wb('6', '3');
        let en_passant = self
            .en_passant
            .map_or_else(|| "-".to_string(), |file| format!("{}{en_passant_rank}", file.char()));

        write!(
            f,
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR {} {} {} {} {}",
            self.side_to_move.char(),
            castle_rights,
            en_passant,
            self.halfmove_clock,
            self.fullmove_count
        )
    }
}

impl fmt::Debug for FenBuilder {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl PartialEq<String> for FenBuilder {
    fn eq(&self, other: &String) -> bool {
        self.to_string().eq(other)
    }
}

impl PartialEq<&str> for FenBuilder {
    fn eq(&self, other: &&str) -> bool {
        self.to_string().eq(other)
    }
}

impl PartialEq<FenBuilder> for String {
    fn eq(&self, other: &FenBuilder) -> bool {
        other.to_string().eq(self)
    }
}

impl PartialEq<FenBuilder> for &str {
    fn eq(&self, other: &FenBuilder) -> bool {
        other.to_string().eq(self)
    }
}

/// The games that the menu asks to load.
///
/// Each entry holds the board of one `LoadGame`, then the halfmove clock and the fullmove count of
/// that board. The equality of boards ignores the move counts.
#[derive(Resource, Default)]
struct LoadedGames(Vec<(Chess, u32, u32)>);

/// An app that runs the FEN input menu, with helpers that drive it the way a user does.
struct TestBed {
    app: App,
}

// Setup
impl TestBed {
    /// Build an app with only the plugins that the menu needs, and enter the FEN input menu.
    ///
    /// The UI and feathers plugins are left out, so no font is ever applied to an `EditableText`.
    /// Adding those two is not enough: they depend on more plugins in turn, such as picking,
    /// windowing and shaders. The text falls back to the sans-serif family instead, which is mapped
    /// to the default font here. Without that mapping every text layout stays empty, and
    /// layout-based cursor and selection operations such as `select_all` do not work.
    fn new() -> Self {
        let mut app = App::new();
        app.add_plugins(bevy::app::TaskPoolPlugin::default());
        app.add_plugins(bevy::asset::AssetPlugin::default());
        app.add_plugins(bevy::scene::ScenePlugin);
        app.add_plugins(bevy::text::TextPlugin);
        app.add_plugins(bevy::image::ImagePlugin::default());
        app.add_plugins(bevy::state::app::StatesPlugin);
        app.add_plugins(bevy::input::InputPlugin);
        app.add_plugins(bevy::input_focus::InputFocusPlugin);
        app.add_plugins(bevy::input_focus::InputDispatchPlugin);
        app.add_plugins(bevy::input_focus::tab_navigation::TabNavigationPlugin);
        // Tab navigation skips a control that is hidden, and a control only becomes visible once
        // the visibility plugin propagates its visibility. That plugin reads the mesh assets.
        app.add_plugins(bevy::mesh::MeshPlugin);
        app.add_plugins(bevy::camera::visibility::VisibilityPlugin);
        app.add_plugins(FenInputMenuPlugin);
        app.init_state::<MenuState>();

        // A number input reads the theme and the units registry when it spawns. In the game the
        // menu UI plugin adds the theme and the feathers plugins add the units registry.
        app.insert_resource(feathers::theme::UiTheme(create_theme()));
        app.init_resource::<feathers::controls::UnitsRegistry>();

        // A key press goes to the control that has focus by way of the primary window.
        app.world_mut().spawn((Window::default(), PrimaryWindow));

        app.init_resource::<LoadedGames>();
        app.add_observer(|load: On<LoadGame>, mut loaded_games: ResMut<LoadedGames>| {
            let board = &load.board;
            let game = (board.clone(), board.halfmoves(), board.fullmoves().get());
            loaded_games.0.push(game);
        });

        // The menu state starts in `Main`, as it does in the game. Entering the FEN input menu
        // spawns it.
        let mut test_bed = Self { app };
        test_bed.update(1);

        // Map the sans-serif family to the default font, which the first update loads. A number
        // input writes its own value by selecting all of its text and inserting the new value, and
        // the selection depends on the text layout.
        let mut font_cx = test_bed.app.world_mut().resource_mut::<text::FontCx>();
        font_cx.set_sans_serif_family("Fira Mono").unwrap();

        test_bed.enter_fen_input_menu();
        test_bed
    }
}

// App Control
impl TestBed {
    fn update(&mut self, n: usize) {
        for _ in 0..n {
            self.app.update();
        }
    }

    fn element_id<M: Component>(&mut self) -> Entity {
        let world = self.app.world_mut();
        let mut q = world.query_filtered::<Entity, With<M>>();
        q.single(world).unwrap()
    }

    fn element_mut<M: Component>(&mut self) -> EntityWorldMut<'_> {
        let id = self.element_id::<M>();
        self.app.world_mut().entity_mut(id)
    }

    fn element_set_checkbox<M: Component>(&mut self, checked: bool) {
        let mut checkbox = self.element_mut::<M>();
        checkbox.trigger(move |source| ValueChange { source, value: checked, is_final: true });
        self.update(1);
    }

    /// Return the text input inside a number input.
    fn element_number_input_editable<M: Component>(&mut self) -> Entity {
        let world = self.app.world_mut();
        let mut state = SystemState::<(
            Single<&Children, With<M>>,
            Query<Entity, With<text::EditableText>>,
        )>::new(world);
        let (input_children, q_editable) = state.get(world).unwrap();
        q_editable.iter_many(*input_children).matched().next().unwrap()
    }

    /// Return the value of a number input.
    fn element_number_input_value<M: Component>(&mut self) -> String {
        let editable = self.element_number_input_editable::<M>();
        let editable = self.app.world().entity(editable);
        editable.get::<text::EditableText>().unwrap().value().to_string()
    }

    /// Focus a number input, and run two frames so that it can show a count that the focus change
    /// commits.
    ///
    /// The first frame reports the lost focus of the control that had it. When that control is the
    /// FEN text input, the report commits its value, which sets the value of the number input. The
    /// number input may only write that value to its text input in the second frame, where it would
    /// replace a value that is typed after the first.
    fn element_focus_number_input<M: Component>(&mut self) {
        let editable = self.element_number_input_editable::<M>();
        let world = self.app.world_mut();
        world.resource_mut::<InputFocus>().set(editable, FocusCause::Pressed);
        self.update(2);
    }

    /// Focus a number input and replace its value, without blurring it.
    fn element_type_number_input<M: Component>(&mut self, value: &str) {
        self.element_focus_number_input::<M>();
        let editable = self.element_number_input_editable::<M>();
        set_editable_text_value(self.app.world_mut(), editable, value);
        self.update(1);
    }

    /// Focus a number input, replace its value, and blur it, which commits its value.
    fn element_commit_number_input<M: Component>(&mut self, value: &str) {
        self.element_type_number_input::<M>(value);
        self.clear_focus();
    }

    /// Focus a number input and blur it without typing.
    fn element_focus_and_blur_number_input<M: Component>(&mut self) {
        self.element_focus_number_input::<M>();
        self.clear_focus();
    }

    /// Drag a number input to the given value.
    ///
    /// The test bed has no pointer, so send what the number input sends for a drag: the value in a
    /// change that is not final while the drag is in progress, and again in a final change when the
    /// drag ends.
    fn element_drag_number_input<M: Component>(&mut self, value: i64) {
        let mut number_input = self.element_mut::<M>();
        for is_final in [false, true] {
            number_input.trigger(move |source| ValueChange { source, value, is_final });
        }
        self.update(1);
    }

    fn element_set_focus<M: Component>(&mut self) {
        let element = self.element_id::<M>();
        let world = self.app.world_mut();
        world.resource_mut::<InputFocus>().set(element, FocusCause::Pressed);
        self.update(1);
    }

    /// Send a key press or a key release. The control that has focus receives it.
    fn send_key(&mut self, key_code: KeyCode, logical_key: Key, state: ButtonState) {
        let world = self.app.world_mut();
        let window = world.query_filtered::<Entity, With<PrimaryWindow>>().single(world).unwrap();
        let text = None;
        let input = KeyboardInput { key_code, logical_key, state, text, repeat: false, window };
        world.write_message(input);
        self.update(1);
    }

    /// Press and release a key.
    fn press_key(&mut self, key_code: KeyCode, logical_key: Key) {
        self.send_key(key_code, logical_key.clone(), ButtonState::Pressed);
        self.send_key(key_code, logical_key, ButtonState::Released);
    }

    fn press_enter(&mut self) {
        self.press_key(KeyCode::Enter, Key::Enter);
    }

    fn get_focus(&self) -> Option<Entity> {
        self.app.world().resource::<InputFocus>().get()
    }

    /// Clear the focus, and run two frames so that the load button can react.
    ///
    /// The first frame reports the lost focus, but only after `Update`, where the load button is
    /// updated. So the load button reacts in the second frame.
    fn clear_focus(&mut self) {
        let world = self.app.world_mut();
        world.resource_mut::<InputFocus>().clear();
        self.update(2);
    }

    fn enter_fen_input_menu(&mut self) {
        let world = self.app.world_mut();
        world.resource_mut::<NextState<MenuState>>().set(MenuState::FenInput);
        self.update(1);
    }

    fn enter_main_menu(&mut self) {
        let world = self.app.world_mut();
        world.resource_mut::<NextState<MenuState>>().set(MenuState::Main);
        self.update(1);
    }

    /// Enter the main menu, then enter the FEN input menu again.
    fn reenter_fen_input_menu(&mut self) {
        self.enter_main_menu();
        self.enter_fen_input_menu();
    }
}

// State
impl TestBed {
    fn get_state(&self) -> &FenInputMenuState {
        self.app.world().resource::<FenInputMenuState>()
    }
}

// Controls
impl TestBed {
    /// Assert that the FEN text input, every position control and the load button show their
    /// defaults.
    #[track_caller]
    fn assert_default_controls(&mut self) {
        assert_eq!("", self.get_fen_input_value(), "FEN text input");
        assert!(!self.get_fen_input_invalid(), "FEN text input invalid");

        self.assert_position_controls(&FenBuilder::default(), "default controls");

        assert!(!self.get_load_button_disabled(), "load button disabled");
    }

    /// Assert that every position control shows the position of the given FEN.
    ///
    /// Each assert message names its control and `case`.
    #[track_caller]
    fn assert_position_controls(&mut self, expected: &FenBuilder, case: &str) {
        let white_to_move = expected.side_to_move == shakmaty::Color::White;
        assert_eq!(
            white_to_move,
            self.get_side_to_move_button_white(),
            "side to move white | case: {case}"
        );
        assert_eq!(
            !white_to_move,
            self.get_side_to_move_button_black(),
            "side to move black | case: {case}"
        );

        let file = expected.en_passant;
        let vis = if file.is_some() { Visibility::Visible } else { Visibility::Hidden };
        assert_eq!(
            file.is_some(),
            self.get_en_passant_checkbox(),
            "en passant checkbox | case: {case}"
        );
        assert_eq!(
            vis,
            self.get_en_passant_file_select_vis(),
            "en passant file select | case: {case}"
        );
        if file.is_some() {
            assert_eq!(file, self.get_en_passant_file_select(), "en passant file | case: {case}");
        }

        let white = expected.castle_rights_white;
        let black = expected.castle_rights_black;
        let (w_k, w_q) = (white.has_kingside(), white.has_queenside());
        let (b_k, b_q) = (black.has_kingside(), black.has_queenside());
        assert_eq!(w_k, self.get_castle_rights_w_k(), "white kingside | case: {case}");
        assert_eq!(w_q, self.get_castle_rights_w_q(), "white queenside | case: {case}");
        assert_eq!(b_k, self.get_castle_rights_b_k(), "black kingside | case: {case}");
        assert_eq!(b_q, self.get_castle_rights_b_q(), "black queenside | case: {case}");

        let (half, full) = (expected.halfmove_clock, expected.fullmove_count);
        assert_eq!(half.to_string(), self.get_halfmove_clock(), "halfmove | case: {case}");
        assert_eq!(full.to_string(), self.get_fullmove_count(), "fullmove | case: {case}");
    }

    fn get_fen_input_invalid(&mut self) -> bool {
        self.element_mut::<FenTextInputContainer>().contains::<FenTextInputInvalid>()
    }

    /// Return the color that the theme holds for the border of the FEN text input container.
    ///
    /// The test bed leaves out the feathers plugins, so nothing applies the theme to the border of
    /// the container. Look the color up in the theme by the border token of the container instead.
    fn get_fen_input_border_color(&mut self) -> Color {
        let container = self.element_mut::<FenTextInputContainer>();
        let token = &container.get::<feathers::theme::ThemeBorderColor>().unwrap().0;
        create_theme().color(token)
    }

    #[track_caller]
    fn assert_fen_input_border(&mut self, expected: &str) {
        let border_color = self.get_fen_input_border_color();
        assert_eq!(expected, border_color.to_srgba().to_hex());
    }

    fn get_fen_input_value(&mut self) -> String {
        let input = self.element_mut::<FenTextInput>();
        input.get::<text::EditableText>().unwrap().value().to_string()
    }

    fn set_fen_input_value(&mut self, fen: &str) {
        let editable = self.element_id::<FenTextInput>();
        let world = self.app.world_mut();
        set_editable_text_value(world, editable, fen);
    }

    /// Focus the FEN text input and replace its value, then run two frames so that the load button
    /// can react.
    ///
    /// The first frame reports the text edit, but only after `Update`, where the load button is
    /// updated. So the load button reacts in the second frame.
    fn type_fen_input_value(&mut self, fen: &str) {
        self.element_set_focus::<FenTextInput>();
        self.set_fen_input_value(fen);
        self.update(2);
    }

    /// Type the given value into the FEN text input and blur it, which commits the value.
    fn commit_fen_input_value(&mut self, fen: &str) {
        self.type_fen_input_value(fen);
        self.clear_focus();
    }

    /// Focus the FEN text input and blur it without typing.
    fn focus_and_blur_fen_input(&mut self) {
        self.element_set_focus::<FenTextInput>();
        self.clear_focus();
    }

    fn get_fen_parse_count(&self) -> usize {
        self.app.world().resource::<FenParseCount>().0
    }

    fn get_side_to_move_button_white(&mut self) -> bool {
        self.element_mut::<SideToMoveRadioButtonWhite>().contains::<ui::Checked>()
    }

    fn get_side_to_move_button_black(&mut self) -> bool {
        self.element_mut::<SideToMoveRadioButtonBlack>().contains::<ui::Checked>()
    }

    fn select_side_to_move(&mut self, color: shakmaty::Color) {
        let button_id = match color {
            shakmaty::Color::White => self.element_id::<SideToMoveRadioButtonWhite>(),
            shakmaty::Color::Black => self.element_id::<SideToMoveRadioButtonBlack>(),
        };
        let mut group = self.element_mut::<SideToMoveRadioGroup>();
        group.trigger(move |source| ValueChange { source, value: button_id, is_final: true });
        self.update(1);
    }

    fn get_en_passant_checkbox(&mut self) -> bool {
        self.element_mut::<EnPassantCheckbox>().contains::<ui::Checked>()
    }

    fn set_en_passant_checkbox(&mut self, checked: bool) {
        self.element_set_checkbox::<EnPassantCheckbox>(checked);
    }

    fn get_en_passant_file_select_vis(&mut self) -> Visibility {
        *self.element_mut::<EnPassantFileSelect>().get::<Visibility>().unwrap()
    }

    /// Return the file of the option that is selected in the en passant file select, or `None`
    /// unless exactly one option is selected.
    fn get_en_passant_file_select(&mut self) -> Option<shakmaty::File> {
        let world = self.app.world_mut();
        let mut q_selected =
            world.query_filtered::<&feathers::controls::OptionIndex, With<ui::Selected>>();
        q_selected.single(world).ok().and_then(|index| shakmaty::File::try_from(index.0).ok())
    }

    /// Select the option of the given file in the en passant file select.
    ///
    /// The test bed has no pointer, so send what the list of the select sends for a click on an
    /// option: a change to that option.
    fn set_en_passant_file(&mut self, file: shakmaty::File) {
        let world = self.app.world_mut();
        let mut q_options = world.query::<(Entity, &feathers::controls::OptionIndex)>();
        let mut options = q_options.iter(world);
        let (option, _) = options.find(|(_, index)| index.0 == file.to_usize()).unwrap();
        let mut q_list = world.query_filtered::<Entity, With<ListBox>>();
        let list = q_list.single(world).unwrap();
        world.entity_mut(list).trigger(|source| ValueChange {
            source,
            value: option,
            is_final: true,
        });
        self.update(1);
    }

    fn get_castle_rights_w_k(&mut self) -> bool {
        self.element_mut::<CastleRightsWhiteKingsideCheckbox>().contains::<ui::Checked>()
    }

    fn set_castle_rights_w_k(&mut self, checked: bool) {
        self.element_set_checkbox::<CastleRightsWhiteKingsideCheckbox>(checked);
    }

    fn get_castle_rights_w_q(&mut self) -> bool {
        self.element_mut::<CastleRightsWhiteQueensideCheckbox>().contains::<ui::Checked>()
    }

    fn set_castle_rights_w_q(&mut self, checked: bool) {
        self.element_set_checkbox::<CastleRightsWhiteQueensideCheckbox>(checked);
    }

    fn get_castle_rights_b_k(&mut self) -> bool {
        self.element_mut::<CastleRightsBlackKingsideCheckbox>().contains::<ui::Checked>()
    }

    fn set_castle_rights_b_k(&mut self, checked: bool) {
        self.element_set_checkbox::<CastleRightsBlackKingsideCheckbox>(checked);
    }

    fn get_castle_rights_b_q(&mut self) -> bool {
        self.element_mut::<CastleRightsBlackQueensideCheckbox>().contains::<ui::Checked>()
    }

    fn set_castle_rights_b_q(&mut self, checked: bool) {
        self.element_set_checkbox::<CastleRightsBlackQueensideCheckbox>(checked);
    }

    fn get_halfmove_clock(&mut self) -> String {
        self.element_number_input_value::<HalfmoveClockNumberInput>()
    }

    fn type_halfmove_clock(&mut self, value: &str) {
        self.element_type_number_input::<HalfmoveClockNumberInput>(value);
    }

    fn commit_halfmove_clock(&mut self, value: &str) {
        self.element_commit_number_input::<HalfmoveClockNumberInput>(value);
    }

    fn focus_and_blur_halfmove_clock(&mut self) {
        self.element_focus_and_blur_number_input::<HalfmoveClockNumberInput>();
    }

    fn drag_halfmove_clock(&mut self, value: i64) {
        self.element_drag_number_input::<HalfmoveClockNumberInput>(value);
    }

    fn get_fullmove_count(&mut self) -> String {
        self.element_number_input_value::<FullmoveCountNumberInput>()
    }

    fn type_fullmove_count(&mut self, value: &str) {
        self.element_type_number_input::<FullmoveCountNumberInput>(value);
    }

    fn commit_fullmove_count(&mut self, value: &str) {
        self.element_commit_number_input::<FullmoveCountNumberInput>(value);
    }

    fn focus_and_blur_fullmove_count(&mut self) {
        self.element_focus_and_blur_number_input::<FullmoveCountNumberInput>();
    }

    fn drag_fullmove_count(&mut self, value: i64) {
        self.element_drag_number_input::<FullmoveCountNumberInput>(value);
    }

    fn get_load_button_disabled(&mut self) -> bool {
        self.element_mut::<LoadButton>().contains::<ui::InteractionDisabled>()
    }

    fn activate_cancel_button(&mut self) {
        self.element_mut::<CancelButton>().trigger(|entity| Activate { entity });
        self.update(1);
    }

    fn activate_load_button(&mut self) {
        self.element_mut::<LoadButton>().trigger(|entity| Activate { entity });
        self.update(1);
    }

    fn get_loaded_games(&self) -> &[(Chess, u32, u32)] {
        &self.app.world().resource::<LoadedGames>().0
    }
}

#[test]
fn non_default_builder_matches_non_default_fen() {
    assert_eq!(NON_DEFAULT_FEN, FenBuilder::non_default());
}

mod on_menu_enter {
    use super::*;

    #[test]
    fn focuses_fen_input() {
        let mut test_bed = TestBed::new();

        let fen_input = test_bed.element_id::<FenTextInput>();
        assert_eq!(Some(fen_input), test_bed.get_focus());

        // The focus is on another control when the menu is left. Entering the menu again spawns a
        // new FEN text input, which takes the focus.
        test_bed.element_set_focus::<CancelButton>();
        test_bed.reenter_fen_input_menu();

        let new_fen_input = test_bed.element_id::<FenTextInput>();
        assert_ne!(fen_input, new_fen_input);
        assert_eq!(Some(new_fen_input), test_bed.get_focus());
    }

    #[test]
    fn default_state() {
        let test_bed = TestBed::new();

        assert_eq!(&FenInputMenuState::default(), test_bed.get_state());
    }

    #[test]
    fn default_controls() {
        let mut test_bed = TestBed::new();

        test_bed.assert_default_controls();
    }

    #[test]
    fn number_input_chevrons_ignore_pointer() {
        let mut test_bed = TestBed::new();

        // A chevron is the parent of its icon, and the grandchild of its number input. Each of the
        // two number inputs has two chevrons.
        let world = test_bed.app.world_mut();
        let mut q_icons = world.query_filtered::<(Entity, &ChildOf), With<ImageNode>>();
        let icons: Vec<_> = q_icons.iter(world).map(|(icon, c)| (icon, c.parent())).collect();
        let mut chevron_count = 0;
        for (icon, chevron) in icons {
            let text_input = world.get::<ChildOf>(chevron).unwrap().parent();
            let number_input = world.get::<ChildOf>(text_input).unwrap().parent();
            if !world.entity(number_input).contains::<feathers::controls::FeathersNumberInput>() {
                continue;
            }

            chevron_count += 1;
            assert_eq!(Some(&Pickable::IGNORE), world.get::<Pickable>(icon));
            assert_eq!(Some(&Pickable::IGNORE), world.get::<Pickable>(chevron));
        }
        assert_eq!(4, chevron_count);
    }

    #[test]
    fn resets_state() {
        let mut test_bed = TestBed::new();

        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);
        assert_eq!(NON_DEFAULT_FEN, test_bed.get_state().fen());

        test_bed.reenter_fen_input_menu();
        assert_eq!(&FenInputMenuState::default(), test_bed.get_state());
    }

    #[test]
    fn resets_fen_input() {
        let mut test_bed = TestBed::new();

        test_bed.type_fen_input_value(NON_DEFAULT_FEN);
        assert_eq!(NON_DEFAULT_FEN, test_bed.get_fen_input_value());

        test_bed.reenter_fen_input_menu();
        assert_eq!("", test_bed.get_fen_input_value());
    }

    #[test]
    fn resets_controls() {
        let mut test_bed = TestBed::new();

        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);
        assert!(test_bed.get_side_to_move_button_black());
        assert!(test_bed.get_en_passant_checkbox());
        assert!(!test_bed.get_castle_rights_w_k());
        assert_eq!("5", test_bed.get_halfmove_clock());
        assert_eq!("10", test_bed.get_fullmove_count());

        test_bed.reenter_fen_input_menu();
        test_bed.assert_default_controls();
    }

    #[test]
    fn resets_invalid_fen() {
        let mut test_bed = TestBed::new();

        test_bed.commit_fen_input_value("abc");
        assert!(!test_bed.get_state().is_checked_fen_valid());
        assert!(test_bed.get_load_button_disabled());

        test_bed.reenter_fen_input_menu();
        assert_eq!(&FenInputMenuState::default(), test_bed.get_state());
        test_bed.assert_default_controls();
    }

    #[test]
    fn resets_validation() {
        let mut test_bed = TestBed::new();

        test_bed.commit_fen_input_value("abc");
        assert!(test_bed.get_fen_input_invalid());

        test_bed.reenter_fen_input_menu();
        assert!(!test_bed.get_fen_input_invalid());

        // Back to only indicating on blur.
        test_bed.type_fen_input_value("def");
        assert!(!test_bed.get_fen_input_invalid());

        test_bed.clear_focus();
        assert!(test_bed.get_fen_input_invalid());
    }
}

/// Test cases for one edit of every position control, and for a drag of each move count as a second
/// edit of its number input.
///
/// Each case holds:
///
/// 1. A label.
/// 2. A closure that produces the expected FEN by applying an edit to the given FEN builder.
/// 3. A closure that applies the edit.
///
/// A user can only make these edits while the controls show the non-default FEN.
const CONTROL_EDITS: [(&str, fn(FenBuilder) -> FenBuilder, fn(&mut TestBed)); 9] = [
    (
        "side to move",
        |f| f.side_to_move(shakmaty::Color::White),
        |t| t.select_side_to_move(shakmaty::Color::White),
    ),
    ("en passant checkbox", |f| f.en_passant(None), |t| t.set_en_passant_checkbox(false)),
    (
        "en passant file",
        |f| f.en_passant(Some(shakmaty::File::B)),
        |t| t.set_en_passant_file(shakmaty::File::B),
    ),
    (
        "castle rights kingside",
        |f| f.castle_rights(CastleRights::KingSide, CastleRights::NoRights),
        |t| t.set_castle_rights_w_k(true),
    ),
    (
        "castle rights queenside",
        |f| f.castle_rights(CastleRights::QueenSide, CastleRights::NoRights),
        |t| t.set_castle_rights_w_q(true),
    ),
    ("halfmove clock", |f| f.halfmove_clock(50), |t| t.commit_halfmove_clock("50")),
    ("halfmove clock drag", |f| f.halfmove_clock(50), |t| t.drag_halfmove_clock(50)),
    ("fullmove count", |f| f.fullmove_count(100), |t| t.commit_fullmove_count("100")),
    ("fullmove count drag", |f| f.fullmove_count(100), |t| t.drag_fullmove_count(100)),
];

mod fen_input_commit {
    use shakmaty::File::*;

    use super::*;

    #[test]
    fn commits_fen_on_blur() {
        let mut test_bed = TestBed::new();

        // Typing parses nothing.
        test_bed.type_fen_input_value(NON_DEFAULT_FEN);
        test_bed.update(2);
        assert_eq!(NON_DEFAULT_FEN, test_bed.get_fen_input_value());
        assert_eq!(&FenInputMenuState::default(), test_bed.get_state());

        test_bed.clear_focus();
        assert_eq!(NON_DEFAULT_FEN, test_bed.get_fen_input_value());
        assert_eq!(NON_DEFAULT_FEN, test_bed.get_state().fen());
    }

    #[test]
    fn keeps_state_and_controls_while_typing() {
        let mut test_bed = TestBed::new();

        // Neither a valid FEN nor an invalid one is parsed before the blur.
        let cases = [("valid FEN", NON_DEFAULT_FEN), ("invalid FEN", "abc")];

        for (case, fen) in cases {
            test_bed.type_fen_input_value(fen);
            test_bed.update(2);

            assert_eq!(fen, test_bed.get_fen_input_value(), "case: {case}");
            assert_eq!(&FenInputMenuState::default(), test_bed.get_state(), "case: {case}");
            assert!(!test_bed.get_fen_input_invalid(), "case: {case}");
            test_bed.assert_position_controls(&FenBuilder::default(), case);
            assert!(!test_bed.get_load_button_disabled(), "case: {case}");
        }
    }

    #[test]
    fn updates_controls_on_blur() {
        let mut test_bed = TestBed::new();

        // The second FEN has a different castle right for each color, which tells the four castle
        // rights checkboxes apart.
        let cases = [
            ("every control changed", FenBuilder::non_default()),
            (
                "one castle right per color",
                FenBuilder::default()
                    .en_passant(Some(B))
                    .castle_rights(CastleRights::KingSide, CastleRights::QueenSide)
                    .halfmove_clock(7)
                    .fullmove_count(20),
            ),
        ];

        for (case, expected) in cases {
            test_bed.commit_fen_input_value(&expected.to_string());

            test_bed.assert_position_controls(&expected, case);
        }
    }

    #[test]
    fn keeps_controls_on_invalid_blur() {
        let mut test_bed = TestBed::new();

        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);
        test_bed.assert_position_controls(&FenBuilder::non_default(), "valid blur");

        test_bed.commit_fen_input_value("abc");

        assert!(test_bed.get_fen_input_invalid());
        assert_eq!(NON_DEFAULT_FEN, test_bed.get_state().fen());
        test_bed.assert_position_controls(&FenBuilder::non_default(), "invalid blur");
    }

    #[test]
    fn control_edit_commits_typed_fen_first() {
        // Differs from the non-default FEN that the controls show, so an edit that does not build
        // on the typed FEN produces a different result.
        let typed = FenBuilder::non_default().halfmove_clock(7).fullmove_count(20);

        for (control, change, act) in CONTROL_EDITS {
            let expected_fen = change(typed.clone());

            let mut test_bed = TestBed::new();
            test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

            // Not blurred, so the state still holds the non-default FEN.
            test_bed.type_fen_input_value(&typed.to_string());
            assert_eq!(FenBuilder::non_default(), test_bed.get_state().fen(), "control: {control}");

            act(&mut test_bed);

            assert_eq!(expected_fen, test_bed.get_state().fen(), "control: {control}");
            assert_eq!(expected_fen, test_bed.get_fen_input_value(), "control: {control}");

            // The blur that follows has nothing left to commit.
            test_bed.clear_focus();

            assert_eq!(expected_fen, test_bed.get_state().fen(), "control: {control}");
            assert_eq!(expected_fen, test_bed.get_fen_input_value(), "control: {control}");
        }
    }

    #[test]
    fn discards_valid_edit_made_invalid_before_blur() {
        let mut test_bed = TestBed::new();

        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        // The valid edit is replaced before a blur can commit it.
        test_bed.type_fen_input_value(&FenBuilder::default().to_string());
        test_bed.commit_fen_input_value("abc");

        assert!(test_bed.get_fen_input_invalid());
        assert_eq!("abc", test_bed.get_fen_input_value());
        assert_eq!(NON_DEFAULT_FEN, test_bed.get_state().fen());
        test_bed.assert_position_controls(&FenBuilder::non_default(), "blur of invalid edit");
    }

    #[test]
    fn keeps_empty_input_on_blur_without_edit() {
        let mut test_bed = TestBed::new();

        let parse_count = test_bed.get_fen_parse_count();

        // The fresh input.
        test_bed.focus_and_blur_fen_input();

        assert_eq!("", test_bed.get_fen_input_value());
        assert!(!test_bed.get_fen_input_invalid());
        assert_eq!(&FenInputMenuState::default(), test_bed.get_state());
        assert_eq!(parse_count, test_bed.get_fen_parse_count());

        // The input of the menu that was entered again.
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);
        test_bed.reenter_fen_input_menu();
        let parse_count = test_bed.get_fen_parse_count();

        test_bed.focus_and_blur_fen_input();

        assert_eq!("", test_bed.get_fen_input_value());
        assert!(!test_bed.get_fen_input_invalid());
        assert_eq!(&FenInputMenuState::default(), test_bed.get_state());
        assert_eq!(parse_count, test_bed.get_fen_parse_count());
    }

    #[test]
    fn ignores_unchanged_fen() {
        let mut test_bed = TestBed::new();

        let parse_count = test_bed.get_fen_parse_count();

        test_bed.type_fen_input_value(NON_DEFAULT_FEN);
        assert_eq!(parse_count, test_bed.get_fen_parse_count());

        test_bed.clear_focus();
        assert_eq!(parse_count + 1, test_bed.get_fen_parse_count());

        // The value is the same as the last commit, so a second blur does not parse it again.
        test_bed.focus_and_blur_fen_input();
        assert_eq!(parse_count + 1, test_bed.get_fen_parse_count());
    }

    #[test]
    fn ignores_unchanged_invalid_fen() {
        let mut test_bed = TestBed::new();

        let parse_count = test_bed.get_fen_parse_count();

        test_bed.commit_fen_input_value("abc");
        assert!(!test_bed.get_state().is_checked_fen_valid());
        assert_eq!(parse_count + 1, test_bed.get_fen_parse_count());

        // The value is the same as the last commit, so a second blur does not parse it again.
        test_bed.focus_and_blur_fen_input();
        assert!(!test_bed.get_state().is_checked_fen_valid());
        assert!(test_bed.get_fen_input_invalid());
        assert_eq!(parse_count + 1, test_bed.get_fen_parse_count());
    }

    #[test]
    fn ignores_fen_set_by_controls() {
        let mut test_bed = TestBed::new();

        for (control, change, act) in CONTROL_EDITS {
            let expected_fen = change(FenBuilder::non_default());

            test_bed.commit_fen_input_value(NON_DEFAULT_FEN);
            let parse_count = test_bed.get_fen_parse_count();

            act(&mut test_bed);
            assert_eq!(expected_fen, test_bed.get_state().fen(), "control: {control}");
            assert_eq!(expected_fen, test_bed.get_fen_input_value(), "control: {control}");

            // The control edit wrote the value, so a blur does not parse it.
            test_bed.focus_and_blur_fen_input();

            assert_eq!(expected_fen, test_bed.get_fen_input_value(), "control: {control}");
            assert_eq!(parse_count, test_bed.get_fen_parse_count(), "control: {control}");
        }
    }
}

mod fen_input_validation {
    use shakmaty::Color::*;

    use super::*;

    #[test]
    fn indicates_invalid_fen() {
        let mut test_bed = TestBed::new();

        // Neither parsed nor indicated while typing.
        test_bed.type_fen_input_value("abc");
        assert!(test_bed.get_state().is_checked_fen_valid());
        assert!(!test_bed.get_fen_input_invalid());

        test_bed.clear_focus();
        assert!(!test_bed.get_state().is_checked_fen_valid());
        assert!(test_bed.get_fen_input_invalid());
    }

    #[test]
    fn indicates_valid_fen_after_invalid() {
        let mut test_bed = TestBed::new();

        test_bed.commit_fen_input_value("abc");
        assert!(test_bed.get_fen_input_invalid());

        // Indicated immediately, without a blur.
        test_bed.type_fen_input_value(NON_DEFAULT_FEN);
        assert!(test_bed.get_state().is_checked_fen_valid());
        assert!(!test_bed.get_fen_input_invalid());
    }

    #[test]
    fn indicates_invalid_fen_live_after_blur() {
        let mut test_bed = TestBed::new();

        test_bed.commit_fen_input_value("abc");
        assert!(test_bed.get_fen_input_invalid());

        test_bed.type_fen_input_value(NON_DEFAULT_FEN);
        assert!(!test_bed.get_fen_input_invalid());

        // Indicated immediately, without a blur, until the next blur.
        test_bed.type_fen_input_value("abc");
        assert!(test_bed.get_fen_input_invalid());

        test_bed.type_fen_input_value(NON_DEFAULT_FEN);
        assert!(!test_bed.get_fen_input_invalid());
    }

    #[test]
    fn stops_live_validation_after_valid_blur() {
        let mut test_bed = TestBed::new();

        test_bed.commit_fen_input_value("abc");
        assert!(test_bed.get_fen_input_invalid());

        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);
        assert!(!test_bed.get_fen_input_invalid());

        // Back to only indicating on blur.
        test_bed.type_fen_input_value("abc");
        assert!(!test_bed.get_fen_input_invalid());

        test_bed.clear_focus();
        assert!(test_bed.get_fen_input_invalid());
    }

    #[test]
    fn live_validation_only_updates_validity() {
        let mut test_bed = TestBed::new();

        test_bed.commit_fen_input_value("abc");
        assert!(test_bed.get_fen_input_invalid());
        assert!(test_bed.get_load_button_disabled());

        // A valid edit clears the border and enables the load button, and nothing else.
        test_bed.type_fen_input_value(NON_DEFAULT_FEN);
        assert!(!test_bed.get_fen_input_invalid());
        assert!(!test_bed.get_load_button_disabled());
        assert_eq!(NON_DEFAULT_FEN, test_bed.get_fen_input_value());
        assert_eq!(FenBuilder::default(), test_bed.get_state().fen());
        test_bed.assert_position_controls(&FenBuilder::default(), "valid edit");

        // An invalid edit sets them again.
        test_bed.type_fen_input_value("abc");
        assert!(test_bed.get_fen_input_invalid());
        assert!(test_bed.get_load_button_disabled());

        // Its blur has nothing to commit, so the state and the controls stay as they were.
        test_bed.clear_focus();
        assert!(test_bed.get_fen_input_invalid());
        assert_eq!(FenBuilder::default(), test_bed.get_state().fen());
        test_bed.assert_position_controls(&FenBuilder::default(), "blur of invalid edit");
    }

    #[test]
    fn live_validation_ignores_unchanged_value() {
        let mut test_bed = TestBed::new();

        test_bed.commit_fen_input_value("abc");
        let parse_count = test_bed.get_fen_parse_count();

        // Nothing syncs `EditableTextGeneration` in the test bed, so the FEN text input reports a
        // text edit every frame even though its value has not changed. That stands in for the
        // cursor moves and selection changes that report one in the app.
        test_bed.element_set_focus::<FenTextInput>();
        test_bed.update(2);
        assert_eq!(parse_count, test_bed.get_fen_parse_count());

        // An edit that changes the value is parsed once.
        test_bed.type_fen_input_value("def");
        test_bed.update(3);
        assert_eq!(parse_count + 1, test_bed.get_fen_parse_count());
    }

    #[test]
    fn commits_live_edit_on_blur() {
        let mut test_bed = TestBed::new();

        test_bed.commit_fen_input_value("abc");
        assert!(test_bed.get_fen_input_invalid());

        // Valid, but not in canonical form.
        let typed = format!("  {NON_DEFAULT_FEN}  ");
        test_bed.type_fen_input_value(&typed);
        assert!(!test_bed.get_fen_input_invalid());
        assert_eq!(typed, test_bed.get_fen_input_value());
        assert_eq!(FenBuilder::default(), test_bed.get_state().fen());

        test_bed.clear_focus();
        assert!(!test_bed.get_fen_input_invalid());
        assert_eq!(NON_DEFAULT_FEN, test_bed.get_fen_input_value());
        assert_eq!(NON_DEFAULT_FEN, test_bed.get_state().fen());
        test_bed.assert_position_controls(&FenBuilder::non_default(), "blur of valid edit");
    }

    #[test]
    fn returns_to_lazy_validation_after_control_edit() {
        let mut test_bed = TestBed::new();

        test_bed.commit_fen_input_value("abc");
        assert!(test_bed.get_fen_input_invalid());

        test_bed.select_side_to_move(Black);
        assert!(!test_bed.get_fen_input_invalid());

        // Back to only indicating on blur.
        test_bed.type_fen_input_value("abc");
        assert!(test_bed.get_state().is_checked_fen_valid());
        assert!(!test_bed.get_fen_input_invalid());

        test_bed.clear_focus();
        assert!(test_bed.get_fen_input_invalid());
    }
}

mod fen_input_parsing {
    use shakmaty::File::*;

    use super::*;

    /// Return the default FEN without its move counts.
    fn default_position() -> String {
        let fen = FenBuilder::default().to_string();
        fen.strip_suffix(" 0 1").unwrap().to_string()
    }

    /// Return the default FEN with the given move counts, which do not have to fit their backing
    /// types.
    fn default_fen_with_counts(halfmove: u64, fullmove: u64) -> String {
        format!("{} {halfmove} {fullmove}", default_position())
    }

    /// Typed halfmove and fullmove counts, then the counts they are capped at.
    const CAPPED_COUNTS: [(u64, u64, u8, u16); 2] = [(256, 1, u8::MAX, 1), (0, 65536, 0, u16::MAX)];

    #[test]
    fn rewrites_whitespace_only_fen_as_default() {
        let mut test_bed = TestBed::new();

        // Typed into the fresh input.
        test_bed.commit_fen_input_value(" ");

        assert_eq!(FenBuilder::default(), test_bed.get_fen_input_value());
        assert_eq!(FenBuilder::default(), test_bed.get_state().fen());
        assert!(!test_bed.get_fen_input_invalid());

        // Typed over a FEN.
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);
        test_bed.commit_fen_input_value("   ");

        assert_eq!(FenBuilder::default(), test_bed.get_fen_input_value());
        assert_eq!(FenBuilder::default(), test_bed.get_state().fen());
        assert!(!test_bed.get_fen_input_invalid());
        test_bed.assert_position_controls(&FenBuilder::default(), "typed over a FEN");
    }

    #[test]
    fn rewrites_emptied_fen_as_default() {
        let mut test_bed = TestBed::new();

        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        test_bed.commit_fen_input_value("");

        assert_eq!(FenBuilder::default(), test_bed.get_fen_input_value());
        assert_eq!(FenBuilder::default(), test_bed.get_state().fen());
        assert!(!test_bed.get_fen_input_invalid());
        test_bed.assert_position_controls(&FenBuilder::default(), "emptied FEN");
    }

    #[test]
    fn caps_move_counts() {
        let mut test_bed = TestBed::new();

        for (halfmove, fullmove, expected_halfmove, expected_fullmove) in CAPPED_COUNTS {
            test_bed.commit_fen_input_value(&default_fen_with_counts(halfmove, fullmove));

            assert_eq!(
                expected_halfmove,
                test_bed.get_state().halfmove_clock(),
                "counts: {halfmove} {fullmove}"
            );
            assert_eq!(
                expected_fullmove,
                test_bed.get_state().fullmove_count(),
                "counts: {halfmove} {fullmove}"
            );
            assert_eq!(
                expected_halfmove.to_string(),
                test_bed.get_halfmove_clock(),
                "counts: {halfmove} {fullmove}"
            );
            assert_eq!(
                expected_fullmove.to_string(),
                test_bed.get_fullmove_count(),
                "counts: {halfmove} {fullmove}"
            );
        }
    }

    #[test]
    fn defaults_missing_move_counts() {
        let mut test_bed = TestBed::new();

        // What follows the position in the FEN, then the halfmove clock and the fullmove count that
        // the FEN produces.
        let cases: [(&str, u8, u16); 2] = [("", 0, 1), (" 7", 7, 1)];

        for (counts, expected_halfmove, expected_fullmove) in cases {
            let expected_fen = FenBuilder::default()
                .halfmove_clock(expected_halfmove)
                .fullmove_count(expected_fullmove);

            test_bed.commit_fen_input_value(&default_fen_with_counts(50, 30));
            assert_eq!(50, test_bed.get_state().halfmove_clock(), "counts: {counts:?}");
            assert_eq!(30, test_bed.get_state().fullmove_count(), "counts: {counts:?}");
            assert_eq!("50", test_bed.get_halfmove_clock(), "counts: {counts:?}");
            assert_eq!("30", test_bed.get_fullmove_count(), "counts: {counts:?}");

            test_bed.commit_fen_input_value(&format!("{}{counts}", default_position()));

            assert!(!test_bed.get_fen_input_invalid(), "counts: {counts:?}");
            assert_eq!(
                expected_halfmove,
                test_bed.get_state().halfmove_clock(),
                "counts: {counts:?}"
            );
            assert_eq!(
                expected_fullmove,
                test_bed.get_state().fullmove_count(),
                "counts: {counts:?}"
            );
            assert_eq!(
                expected_halfmove.to_string(),
                test_bed.get_halfmove_clock(),
                "counts: {counts:?}"
            );
            assert_eq!(
                expected_fullmove.to_string(),
                test_bed.get_fullmove_count(),
                "counts: {counts:?}"
            );
            assert_eq!(expected_fen, test_bed.get_fen_input_value(), "counts: {counts:?}");
        }
    }

    #[test]
    fn rejects_unparseable_move_counts() {
        let mut test_bed = TestBed::new();

        test_bed.commit_fen_input_value(&default_fen_with_counts(50, 30));

        // What follows the position in the FEN: a halfmove clock that is not a number, then a
        // negative fullmove count.
        let cases = [" abc 31", " 51 -5"];

        for counts in cases {
            let typed = format!("{}{counts}", default_position());

            test_bed.commit_fen_input_value(&typed);

            assert!(test_bed.get_fen_input_invalid(), "counts: {counts:?}");
            assert!(!test_bed.get_state().is_checked_fen_valid(), "counts: {counts:?}");
            assert_eq!(50, test_bed.get_state().halfmove_clock(), "counts: {counts:?}");
            assert_eq!(30, test_bed.get_state().fullmove_count(), "counts: {counts:?}");
            assert_eq!("50", test_bed.get_halfmove_clock(), "counts: {counts:?}");
            assert_eq!("30", test_bed.get_fullmove_count(), "counts: {counts:?}");
            assert_eq!(typed, test_bed.get_fen_input_value(), "counts: {counts:?}");
        }
    }

    #[test]
    fn rewrites_capped_fen_on_blur() {
        let mut test_bed = TestBed::new();

        for (halfmove, fullmove, expected_halfmove, expected_fullmove) in CAPPED_COUNTS {
            let typed = default_fen_with_counts(halfmove, fullmove);
            let expected_fen = FenBuilder::default()
                .halfmove_clock(expected_halfmove)
                .fullmove_count(expected_fullmove);

            // Left as typed while the input has focus.
            test_bed.type_fen_input_value(&typed);
            test_bed.update(2);
            assert_eq!(typed, test_bed.get_fen_input_value(), "counts: {halfmove} {fullmove}");

            test_bed.clear_focus();
            assert_eq!(
                expected_fen,
                test_bed.get_fen_input_value(),
                "counts: {halfmove} {fullmove}"
            );
        }
    }

    #[test]
    fn rewrites_capped_fen_on_blur_when_state_is_unchanged() {
        let mut test_bed = TestBed::new();

        let expected_fen = FenBuilder::default().halfmove_clock(u8::MAX).fullmove_count(u16::MAX);

        test_bed.commit_fen_input_value(&expected_fen.to_string());
        let state_before = test_bed.get_state().clone();
        let parse_count = test_bed.get_fen_parse_count();

        // The value differs from the last commit, so it is parsed even though it produces the
        // position that the state already holds.
        let typed = default_fen_with_counts(256, 65536);
        test_bed.type_fen_input_value(&typed);
        assert_eq!(typed, test_bed.get_fen_input_value());
        assert_eq!(parse_count, test_bed.get_fen_parse_count());

        test_bed.clear_focus();
        assert_eq!(expected_fen, test_bed.get_fen_input_value());
        assert_eq!(&state_before, test_bed.get_state());
        assert_eq!(parse_count + 1, test_bed.get_fen_parse_count());
    }

    #[test]
    fn rewrites_valid_fen_on_blur() {
        let mut test_bed = TestBed::new();

        // A valid FEN that is not in canonical form, then its canonical form.
        let cases = [
            // Padding.
            (
                "  rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR b - - 5 10  ",
                "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR b - - 5 10",
            ),
            // Castle rights out of order.
            (
                "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w qkQK - 5 10",
                "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 5 10",
            ),
        ];

        for (typed, expected_fen) in cases {
            // Left as typed while the input has focus.
            test_bed.type_fen_input_value(typed);
            assert_eq!(typed, test_bed.get_fen_input_value(), "FEN: {typed:?}");

            test_bed.clear_focus();
            assert!(!test_bed.get_fen_input_invalid(), "FEN: {typed:?}");
            assert_eq!(expected_fen, test_bed.get_fen_input_value(), "FEN: {typed:?}");
            assert_eq!(expected_fen, test_bed.get_state().fen(), "FEN: {typed:?}");
        }
    }

    #[test]
    fn rejects_fen_that_cannot_become_board() {
        let mut test_bed = TestBed::new();

        // FENs that the `shakmaty` crate parses, with positions that cannot become a board.
        let cases = [
            ("no kings", "8/8/8/8/8/8/8/8 w - - 0 1"),
            ("castle right without its rook", CASTLE_RIGHT_WITHOUT_ROOK_FEN),
        ];

        for (case, typed) in cases {
            test_bed.commit_fen_input_value(NON_DEFAULT_FEN);
            assert!(!test_bed.get_fen_input_invalid(), "case: {case}");

            test_bed.commit_fen_input_value(typed);

            assert_eq!(typed, test_bed.get_fen_input_value(), "case: {case}");
            assert!(test_bed.get_fen_input_invalid(), "case: {case}");
            assert!(!test_bed.get_state().is_checked_fen_valid(), "case: {case}");
            assert_eq!(NON_DEFAULT_FEN, test_bed.get_state().fen(), "case: {case}");
            test_bed.assert_position_controls(&FenBuilder::non_default(), case);
            assert!(test_bed.get_load_button_disabled(), "case: {case}");
        }
    }

    #[test]
    fn keeps_fen_with_uncapturable_en_passant_valid() {
        let mut test_bed = TestBed::new();

        // The default position has no pawn that could be captured en passant.
        let fen = FenBuilder::default().en_passant(Some(E));

        test_bed.commit_fen_input_value(&fen.to_string());

        assert!(!test_bed.get_fen_input_invalid());
        assert!(test_bed.get_state().is_checked_fen_valid());
        assert_eq!(Some(E), test_bed.get_state().en_passant_file());
        assert_eq!(fen, test_bed.get_fen_input_value());
        assert!(test_bed.get_en_passant_checkbox());
        assert!(!test_bed.get_load_button_disabled());
    }

    #[test]
    fn keeps_invalid_fen_as_typed() {
        let mut test_bed = TestBed::new();

        let cases = [
            "abc",
            // Invalid, with move counts over their max that must not be rewritten.
            "abc def ghi jkl 300 70000",
        ];

        for typed in cases {
            test_bed.type_fen_input_value(typed);
            assert_eq!(typed, test_bed.get_fen_input_value(), "FEN: {typed:?}");

            test_bed.clear_focus();
            assert!(test_bed.get_fen_input_invalid(), "FEN: {typed:?}");
            assert!(!test_bed.get_state().is_checked_fen_valid(), "FEN: {typed:?}");
            assert_eq!(typed, test_bed.get_fen_input_value(), "FEN: {typed:?}");
        }
    }
}

mod fen_input_border {
    use super::*;

    #[test]
    fn clear_by_default() {
        let mut test_bed = TestBed::new();

        assert!(!test_bed.get_fen_input_invalid());
        test_bed.assert_fen_input_border(&NONE);
    }

    #[test]
    fn red_after_invalid_commit() {
        let mut test_bed = TestBed::new();

        test_bed.commit_fen_input_value("abc");
        assert!(test_bed.get_fen_input_invalid());

        test_bed.assert_fen_input_border(&RED);
    }

    #[test]
    fn clear_after_valid_commit() {
        let mut test_bed = TestBed::new();

        test_bed.commit_fen_input_value("abc");
        assert!(test_bed.get_fen_input_invalid());

        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);
        assert!(!test_bed.get_fen_input_invalid());

        test_bed.assert_fen_input_border(&NONE);
    }
}

mod fen_input_enter_key {
    use super::*;

    #[test]
    fn loads_default_position_from_empty_fen_input() {
        let mut test_bed = TestBed::new();

        // The menu opens with the focus on the empty FEN text input.
        test_bed.press_enter();

        assert_eq!([(Chess::default(), 0, 1)], test_bed.get_loaded_games());
    }

    #[test]
    fn loads_typed_fen() {
        let mut test_bed = TestBed::new();

        // Not in canonical form, and with pieces that only the value holds.
        let typed = "  r1bqkb1r/pppp1ppp/2n2n2/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w qkQK - 300 4  ";
        let expected_board = parse_board(typed.trim()).unwrap();

        test_bed.type_fen_input_value(typed);
        test_bed.press_enter();

        assert_eq!([(expected_board, u8::MAX.into(), 4)], test_bed.get_loaded_games());
    }

    #[test]
    fn rejects_invalid_typed_fen() {
        let mut test_bed = TestBed::new();

        test_bed.type_fen_input_value("abc");
        test_bed.press_enter();

        assert!(test_bed.get_loaded_games().is_empty());
        assert_eq!("abc", test_bed.get_fen_input_value());
        assert!(test_bed.get_fen_input_invalid());
        assert!(test_bed.get_load_button_disabled());
        assert_eq!(FenBuilder::default(), test_bed.get_state().fen());
        test_bed.assert_position_controls(&FenBuilder::default(), "rejected");
    }

    #[test]
    fn loads_valid_fen_typed_after_rejected_fen() {
        let mut test_bed = TestBed::new();

        let expected_board = parse_board(NON_DEFAULT_FEN).unwrap();

        test_bed.type_fen_input_value("abc");
        test_bed.press_enter();
        assert!(test_bed.get_loaded_games().is_empty());

        test_bed.type_fen_input_value(NON_DEFAULT_FEN);
        test_bed.press_enter();

        assert_eq!([(expected_board, 5, 10)], test_bed.get_loaded_games());
    }

    #[test]
    fn ignores_repeats_of_held_enter() {
        let mut test_bed = TestBed::new();

        // A held key sends repeats of its press. The FEN text input receives them when Enter
        // activates the main menu's button, which opens this menu, and the key stays down.
        let world = test_bed.app.world_mut();
        let window = world.query_filtered::<Entity, With<PrimaryWindow>>().single(world).unwrap();
        let (key_code, logical_key, state) = (KeyCode::Enter, Key::Enter, ButtonState::Pressed);
        let text = None;
        let input = KeyboardInput { key_code, logical_key, state, text, repeat: true, window };
        world.write_message(input);
        test_bed.update(1);

        assert!(test_bed.get_loaded_games().is_empty());
    }
}

mod side_to_move {
    use shakmaty::Color::*;

    use super::*;

    #[test]
    fn updates_state_on_interaction() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        for color in shakmaty::Color::ALL {
            let expected_fen = FenBuilder::non_default().side_to_move(color);

            test_bed.select_side_to_move(color);

            assert_eq!(color, test_bed.get_state().side_to_move(), "color: {color:?}");
            assert_eq!(expected_fen, test_bed.get_state().fen(), "color: {color:?}");
        }
    }

    #[test]
    fn updates_fen_input_on_interaction() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        for color in shakmaty::Color::ALL {
            let expected_fen = FenBuilder::non_default().side_to_move(color);

            test_bed.select_side_to_move(color);

            assert_eq!(expected_fen, test_bed.get_fen_input_value(), "color: {color:?}");
        }
    }

    #[test]
    fn updates_invalid_fen() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        for color in shakmaty::Color::ALL {
            let expected_fen = FenBuilder::non_default().side_to_move(color);

            test_bed.commit_fen_input_value("abc");
            assert!(!test_bed.get_state().is_checked_fen_valid(), "color: {color:?}");
            assert!(test_bed.get_fen_input_invalid(), "color: {color:?}");

            test_bed.select_side_to_move(color);

            assert_eq!(color, test_bed.get_state().side_to_move(), "color: {color:?}");
            assert!(test_bed.get_state().is_checked_fen_valid(), "color: {color:?}");
            assert_eq!(expected_fen, test_bed.get_state().fen(), "color: {color:?}");
            assert_eq!(expected_fen, test_bed.get_fen_input_value(), "color: {color:?}");
            assert!(!test_bed.get_fen_input_invalid(), "color: {color:?}");
        }
    }

    #[test]
    fn indicates_side_to_move_that_leaves_check() {
        let mut test_bed = TestBed::new();

        test_bed.commit_fen_input_value(WHITE_IN_CHECK_FEN);
        assert!(!test_bed.get_fen_input_invalid());
        assert!(!test_bed.get_load_button_disabled());

        // The edit applies, but the position cannot become a board.
        test_bed.select_side_to_move(Black);

        let expected_fen = "4k3/8/8/8/4r3/8/8/4K3 b - - 0 1";
        assert_eq!(Black, test_bed.get_state().side_to_move());
        assert_eq!(expected_fen, test_bed.get_state().fen());
        assert_eq!(expected_fen, test_bed.get_fen_input_value());
        assert!(!test_bed.get_state().is_checked_fen_valid());
        assert!(test_bed.get_fen_input_invalid());
        assert!(test_bed.get_load_button_disabled());

        test_bed.select_side_to_move(White);

        assert_eq!(WHITE_IN_CHECK_FEN, test_bed.get_state().fen());
        assert_eq!(WHITE_IN_CHECK_FEN, test_bed.get_fen_input_value());
        assert!(test_bed.get_state().is_checked_fen_valid());
        assert!(!test_bed.get_fen_input_invalid());
        assert!(!test_bed.get_load_button_disabled());
    }
}

mod en_passant {
    use bevy::prelude::Visibility::*;
    use shakmaty::File::*;

    use super::*;

    /// Test cases for editing the en passant control.
    ///
    /// Each case holds:
    ///
    /// 1. A label.
    /// 2. The expected en passant file in the state after the edit.
    /// 3. The expected visibility of the file select after the edit.
    /// 4. A closure that applies the edit.
    ///
    /// The non-default FEN has en passant on file E, so the edits start with the file select, which
    /// is showing, and uncheck the checkbox before they check it.
    const CASES: [(&str, Option<shakmaty::File>, Visibility, fn(&mut TestBed)); 4] = [
        ("file B", Some(B), Visible, |t| t.set_en_passant_file(B)),
        ("file H", Some(H), Visible, |t| t.set_en_passant_file(H)),
        ("uncheck", None, Hidden, |t| t.set_en_passant_checkbox(false)),
        ("check", Some(A), Visible, |t| t.set_en_passant_checkbox(true)),
    ];

    #[test]
    fn updates_state_on_interaction() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        for (case, expected_file, _, act) in CASES {
            let expected_fen = FenBuilder::non_default().en_passant(expected_file);

            act(&mut test_bed);

            assert_eq!(expected_file, test_bed.get_state().en_passant_file(), "case: {case}");
            assert_eq!(expected_fen, test_bed.get_state().fen(), "case: {case}");
        }
    }

    #[test]
    fn updates_file_select_visibility_on_interaction() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        for (case, _, expected_vis, act) in CASES {
            act(&mut test_bed);

            assert_eq!(expected_vis, test_bed.get_en_passant_file_select_vis(), "case: {case}");
        }
    }

    #[test]
    fn updates_selected_file_on_interaction() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        for (case, expected_file, _, act) in CASES {
            act(&mut test_bed);

            // A hidden file select keeps the file that it had selected.
            if expected_file.is_some() {
                assert_eq!(expected_file, test_bed.get_en_passant_file_select(), "case: {case}");
            }
        }
    }

    #[test]
    fn updates_fen_input_on_interaction() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        for (case, expected_file, _, act) in CASES {
            let expected_fen = FenBuilder::non_default().en_passant(expected_file);

            act(&mut test_bed);

            assert_eq!(expected_fen, test_bed.get_fen_input_value(), "case: {case}");
        }
    }

    #[test]
    fn updates_invalid_fen() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        for (case, expected_file, _, act) in CASES {
            let expected_fen = FenBuilder::non_default().en_passant(expected_file);

            test_bed.commit_fen_input_value("abc");
            assert!(!test_bed.get_state().is_checked_fen_valid(), "case: {case}");
            assert!(test_bed.get_fen_input_invalid(), "case: {case}");

            act(&mut test_bed);

            assert_eq!(expected_file, test_bed.get_state().en_passant_file(), "case: {case}");
            assert!(test_bed.get_state().is_checked_fen_valid(), "case: {case}");
            assert_eq!(expected_fen, test_bed.get_state().fen(), "case: {case}");
            assert_eq!(expected_fen, test_bed.get_fen_input_value(), "case: {case}");
            assert!(!test_bed.get_fen_input_invalid(), "case: {case}");
        }
    }
}

mod castle_rights {
    use CastleRights::*;

    use super::*;

    /// Test cases for editing the castle rights checkboxes.
    ///
    /// Each case holds:
    ///
    /// 1. A label.
    /// 2. The expected White castle rights in the state after the edit.
    /// 3. The expected Black castle rights in the state after the edit.
    /// 4. A closure that applies the edit.
    ///
    /// The non-default FEN has no castle rights, so the edits add all four and then remove them.
    const CASES: [(&str, CastleRights, CastleRights, fn(&mut TestBed)); 8] = [
        ("white kingside on", KingSide, NoRights, |t| t.set_castle_rights_w_k(true)),
        ("white queenside on", Both, NoRights, |t| t.set_castle_rights_w_q(true)),
        ("black kingside on", Both, KingSide, |t| t.set_castle_rights_b_k(true)),
        ("black queenside on", Both, Both, |t| t.set_castle_rights_b_q(true)),
        ("white kingside off", QueenSide, Both, |t| t.set_castle_rights_w_k(false)),
        ("white queenside off", NoRights, Both, |t| t.set_castle_rights_w_q(false)),
        ("black kingside off", NoRights, QueenSide, |t| t.set_castle_rights_b_k(false)),
        ("black queenside off", NoRights, NoRights, |t| t.set_castle_rights_b_q(false)),
    ];

    #[test]
    fn updates_state_on_interaction() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        for (case, expected_white, expected_black, act) in CASES {
            let expected_fen =
                FenBuilder::non_default().castle_rights(expected_white, expected_black);

            act(&mut test_bed);

            assert_eq!(expected_white, test_bed.get_state().castle_rights_white(), "case: {case}");
            assert_eq!(expected_black, test_bed.get_state().castle_rights_black(), "case: {case}");
            assert_eq!(expected_fen, test_bed.get_state().fen(), "case: {case}");
        }
    }

    #[test]
    fn updates_fen_input_on_interaction() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        for (case, expected_white, expected_black, act) in CASES {
            let expected_fen =
                FenBuilder::non_default().castle_rights(expected_white, expected_black);

            act(&mut test_bed);

            assert_eq!(expected_fen, test_bed.get_fen_input_value(), "case: {case}");
        }
    }

    #[test]
    fn updates_invalid_fen() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        for (case, expected_white, expected_black, act) in CASES {
            let expected_fen =
                FenBuilder::non_default().castle_rights(expected_white, expected_black);

            test_bed.commit_fen_input_value("abc");
            assert!(!test_bed.get_state().is_checked_fen_valid(), "case: {case}");
            assert!(test_bed.get_fen_input_invalid(), "case: {case}");

            act(&mut test_bed);

            assert_eq!(expected_white, test_bed.get_state().castle_rights_white(), "case: {case}");
            assert_eq!(expected_black, test_bed.get_state().castle_rights_black(), "case: {case}");
            assert!(test_bed.get_state().is_checked_fen_valid(), "case: {case}");
            assert_eq!(expected_fen, test_bed.get_state().fen(), "case: {case}");
            assert_eq!(expected_fen, test_bed.get_fen_input_value(), "case: {case}");
            assert!(!test_bed.get_fen_input_invalid(), "case: {case}");
        }
    }

    #[test]
    fn indicates_castle_right_without_rook() {
        let mut test_bed = TestBed::new();

        test_bed.commit_fen_input_value(NO_H1_ROOK_FEN);
        assert!(!test_bed.get_fen_input_invalid());
        assert!(!test_bed.get_castle_rights_w_k());
        assert!(!test_bed.get_load_button_disabled());

        // The edit applies, but the position cannot become a board.
        test_bed.set_castle_rights_w_k(true);

        assert_eq!(Both, test_bed.get_state().castle_rights_white());
        assert_eq!(CASTLE_RIGHT_WITHOUT_ROOK_FEN, test_bed.get_state().fen());
        assert_eq!(CASTLE_RIGHT_WITHOUT_ROOK_FEN, test_bed.get_fen_input_value());
        assert!(test_bed.get_castle_rights_w_k());
        assert!(!test_bed.get_state().is_checked_fen_valid());
        assert!(test_bed.get_fen_input_invalid());
        assert!(test_bed.get_load_button_disabled());

        test_bed.set_castle_rights_w_k(false);

        assert_eq!(QueenSide, test_bed.get_state().castle_rights_white());
        assert_eq!(NO_H1_ROOK_FEN, test_bed.get_state().fen());
        assert_eq!(NO_H1_ROOK_FEN, test_bed.get_fen_input_value());
        assert!(!test_bed.get_castle_rights_w_k());
        assert!(test_bed.get_state().is_checked_fen_valid());
        assert!(!test_bed.get_fen_input_invalid());
        assert!(!test_bed.get_load_button_disabled());
    }

    #[test]
    fn validates_live_after_castle_right_without_rook() {
        let mut test_bed = TestBed::new();

        test_bed.commit_fen_input_value(NO_H1_ROOK_FEN);
        test_bed.set_castle_rights_w_k(true);
        assert!(test_bed.get_fen_input_invalid());

        // A blur without an edit has nothing to commit, so the input stays marked.
        test_bed.focus_and_blur_fen_input();
        assert!(test_bed.get_fen_input_invalid());

        // Marked the same way as after an invalid commit, so an edit is indicated without a blur.
        test_bed.type_fen_input_value(&FenBuilder::default().to_string());
        assert!(!test_bed.get_fen_input_invalid());
        assert!(!test_bed.get_load_button_disabled());

        test_bed.type_fen_input_value("abc");
        assert!(test_bed.get_fen_input_invalid());
        assert!(test_bed.get_load_button_disabled());
    }
}

mod halfmove_clock {
    use shakmaty::Color::*;

    use super::*;

    const HALFMOVES: [u8; 4] = [1, 50, u8::MAX, 0];

    #[test]
    fn updates_state_on_enter_key() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        for expected in HALFMOVES {
            let expected_fen = FenBuilder::non_default().halfmove_clock(expected);

            test_bed.type_halfmove_clock(&expected.to_string());
            test_bed.press_enter();

            assert_eq!(expected, test_bed.get_state().halfmove_clock(), "halfmove: {expected:?}");
            assert_eq!(expected_fen, test_bed.get_state().fen(), "halfmove: {expected:?}");
        }
    }

    #[test]
    fn updates_fen_input_on_enter_key() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        for expected in HALFMOVES {
            let expected_fen = FenBuilder::non_default().halfmove_clock(expected);

            test_bed.type_halfmove_clock(&expected.to_string());
            test_bed.press_enter();

            assert_eq!(expected_fen, test_bed.get_fen_input_value(), "halfmove: {expected:?}");
        }
    }

    #[test]
    fn updates_invalid_fen() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        for expected in HALFMOVES {
            let expected_fen = FenBuilder::non_default().halfmove_clock(expected);

            test_bed.commit_fen_input_value("abc");
            assert!(!test_bed.get_state().is_checked_fen_valid(), "halfmove: {expected:?}");
            assert!(test_bed.get_fen_input_invalid(), "halfmove: {expected:?}");

            test_bed.type_halfmove_clock(&expected.to_string());
            test_bed.press_enter();

            assert_eq!(expected, test_bed.get_state().halfmove_clock(), "halfmove: {expected:?}");
            assert!(test_bed.get_state().is_checked_fen_valid(), "halfmove: {expected:?}");
            assert_eq!(expected_fen, test_bed.get_state().fen(), "halfmove: {expected:?}");
            assert_eq!(expected_fen, test_bed.get_fen_input_value(), "halfmove: {expected:?}");
            assert!(!test_bed.get_fen_input_invalid(), "halfmove: {expected:?}");
        }
    }

    #[test]
    fn keeps_state_while_typing() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        let fen_input_before = test_bed.get_fen_input_value();

        // Neither the typed value nor a key other than Enter finishes the edit.
        test_bed.type_halfmove_clock("50");
        test_bed.press_key(KeyCode::ShiftLeft, Key::Shift);

        assert_eq!(5, test_bed.get_state().halfmove_clock());
        assert_eq!(FenBuilder::non_default(), test_bed.get_state().fen());
        assert_eq!("50", test_bed.get_halfmove_clock());
        assert_eq!(fen_input_before, test_bed.get_fen_input_value());
    }

    #[test]
    fn updates_state_on_blur() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        for expected in HALFMOVES {
            let expected_fen = FenBuilder::non_default().halfmove_clock(expected);

            test_bed.commit_halfmove_clock(&expected.to_string());

            assert_eq!(expected, test_bed.get_state().halfmove_clock(), "halfmove: {expected:?}");
            assert_eq!(expected_fen, test_bed.get_fen_input_value(), "halfmove: {expected:?}");
        }
    }

    #[test]
    fn caps_at_max() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        let expected_fen = FenBuilder::non_default().halfmove_clock(u8::MAX);

        let typed_values = [
            u8::MAX.to_string(),
            i32::MAX.to_string(),
            "99999999999".to_string(),
            i64::MAX.to_string(),
            // The largest value that the menu parses.
            u64::MAX.to_string(),
        ];

        for typed in typed_values {
            // Start below the max so that every value has to be capped again.
            test_bed.commit_halfmove_clock("7");
            assert_eq!(7, test_bed.get_state().halfmove_clock(), "typed: {typed:?}");

            test_bed.commit_halfmove_clock(&typed);

            assert_eq!(u8::MAX, test_bed.get_state().halfmove_clock(), "typed: {typed:?}");
            assert_eq!(u8::MAX.to_string(), test_bed.get_halfmove_clock(), "typed: {typed:?}");
            assert_eq!(expected_fen, test_bed.get_fen_input_value(), "typed: {typed:?}");
        }
    }

    #[test]
    fn defaults_negative_value() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        test_bed.commit_halfmove_clock("7");
        assert_eq!(7, test_bed.get_state().halfmove_clock());

        test_bed.commit_halfmove_clock("-1");

        assert_eq!(0, test_bed.get_state().halfmove_clock());
        assert_eq!("0", test_bed.get_halfmove_clock());
        assert_eq!(FenBuilder::non_default().halfmove_clock(0), test_bed.get_fen_input_value());
    }

    #[test]
    fn defaults_invalid_value() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        let expected_fen = FenBuilder::non_default().halfmove_clock(0);

        // The last one does not fit a `u64`.
        for typed in ["", "-", "1e3", "99999999999999999999"] {
            test_bed.commit_halfmove_clock("7");
            assert_eq!(7, test_bed.get_state().halfmove_clock(), "typed: {typed:?}");

            test_bed.commit_halfmove_clock(typed);

            assert_eq!(0, test_bed.get_state().halfmove_clock(), "typed: {typed:?}");
            assert_eq!("0", test_bed.get_halfmove_clock(), "typed: {typed:?}");
            assert_eq!(expected_fen, test_bed.get_fen_input_value(), "typed: {typed:?}");
        }
    }

    #[test]
    fn normalizes_value() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        let expected_fen = FenBuilder::non_default().halfmove_clock(7);

        test_bed.commit_halfmove_clock("007");

        assert_eq!(7, test_bed.get_state().halfmove_clock());
        assert_eq!("7", test_bed.get_halfmove_clock());
        assert_eq!(expected_fen, test_bed.get_fen_input_value());
    }

    #[test]
    fn rewrites_value_on_enter_key() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        // The count before the edit, the typed value, then the count that Enter produces.
        let cases: [(&str, u8, &str, u8); 7] = [
            ("over the max at the max", u8::MAX, "999", u8::MAX),
            ("leading zeros", 7, "007", 7),
            ("empty", 7, "", 0),
            ("negative", 7, "-1", 0),
            ("not a number", 7, "1e3", 0),
            ("over i64::MAX", 7, "18446744073709551615", u8::MAX),
            ("over u64::MAX", 7, "99999999999999999999", 0),
        ];

        for (case, start, typed, expected) in cases {
            let expected_fen = FenBuilder::non_default().halfmove_clock(expected);

            test_bed.commit_halfmove_clock(&start.to_string());
            assert_eq!(start, test_bed.get_state().halfmove_clock(), "case: {case}");

            test_bed.type_halfmove_clock(typed);
            test_bed.press_enter();

            assert_eq!(expected, test_bed.get_state().halfmove_clock(), "case: {case}");
            assert_eq!(expected.to_string(), test_bed.get_halfmove_clock(), "case: {case}");
            assert_eq!(expected_fen, test_bed.get_fen_input_value(), "case: {case}");
        }
    }

    #[test]
    fn updates_state_on_drag() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        for expected in HALFMOVES {
            let expected_fen = FenBuilder::non_default().halfmove_clock(expected);

            test_bed.drag_halfmove_clock(expected.into());

            assert_eq!(expected, test_bed.get_state().halfmove_clock(), "halfmove: {expected:?}");
            assert_eq!(
                expected.to_string(),
                test_bed.get_halfmove_clock(),
                "halfmove: {expected:?}"
            );
            assert_eq!(expected_fen, test_bed.get_fen_input_value(), "halfmove: {expected:?}");
        }
    }

    #[test]
    fn limits_value_of_number_input() {
        let mut test_bed = TestBed::new();

        // The number input stops a drag at either end of its hard limit. The test bed has no
        // pointer to drag with, so check the limit itself.
        let number_input = test_bed.element_mut::<HalfmoveClockNumberInput>();
        let limit = number_input.get::<feathers::controls::HardLimit>().unwrap();
        let expected = feathers::controls::NumberInputRange::I64(0..=u8::MAX.into());
        assert_eq!(expected, limit.0);
    }

    #[test]
    fn stays_editable_after_enter_key() {
        let mut test_bed = TestBed::new();

        test_bed.type_halfmove_clock("7");
        test_bed.press_enter();

        // The number input keeps the focus, so its text input has to keep taking typed keys.
        let editable = test_bed.element_number_input_editable::<HalfmoveClockNumberInput>();
        let mode = test_bed.app.world().get::<text::TextReadWriteMode>(editable).copied();
        assert_eq!(Some(editable), test_bed.get_focus());
        assert_eq!(Some(text::TextReadWriteMode::Editable), mode);
    }

    #[test]
    fn sets_value_of_number_input() {
        let mut test_bed = TestBed::new();

        // A click on the number input makes it show its value again, so every change of the
        // halfmove clock has to set that value.
        //
        // A label, the expected halfmove clock after the edit, then a closure that applies the
        // edit.
        let cases: [(&str, u8, fn(&mut TestBed)); 3] = [
            ("FEN text input blur", 5, |t| t.commit_fen_input_value(NON_DEFAULT_FEN)),
            ("number input blur", 7, |t| t.commit_halfmove_clock("7")),
            ("number input Enter, capped", u8::MAX, |t| {
                t.type_halfmove_clock("999");
                t.press_enter();
            }),
        ];

        for (case, expected, act) in cases {
            act(&mut test_bed);

            let number_input = test_bed.element_mut::<HalfmoveClockNumberInput>();
            let value = number_input.get::<feathers::controls::NumberInputValue>().copied();
            let expected = feathers::controls::NumberInputValue::I64(expected.into());
            assert_eq!(Some(expected), value, "case: {case}");
        }
    }

    #[test]
    fn ignores_unchanged_blur() {
        let mut test_bed = TestBed::new();

        test_bed.commit_fen_input_value("abc");
        assert!(test_bed.get_fen_input_invalid());
        let state_before = test_bed.get_state().clone();

        test_bed.focus_and_blur_halfmove_clock();

        assert_eq!("abc", test_bed.get_fen_input_value());
        assert!(test_bed.get_fen_input_invalid());
        assert!(!test_bed.get_state().is_checked_fen_valid());
        assert_eq!(&state_before, test_bed.get_state());
    }

    #[test]
    fn keeps_invalid_marker_while_position_cannot_become_board() {
        let mut test_bed = TestBed::new();

        // White is in check, so Black to move produces a position that cannot become a board.
        test_bed.commit_fen_input_value(WHITE_IN_CHECK_FEN);
        test_bed.select_side_to_move(Black);
        assert!(test_bed.get_fen_input_invalid());

        test_bed.type_halfmove_clock("50");
        test_bed.press_enter();

        let expected_fen = "4k3/8/8/8/4r3/8/8/4K3 b - - 50 1";
        assert_eq!(50, test_bed.get_state().halfmove_clock());
        assert_eq!(expected_fen, test_bed.get_state().fen());
        assert_eq!(expected_fen, test_bed.get_fen_input_value());
        assert!(!test_bed.get_state().is_checked_fen_valid());
        assert!(test_bed.get_fen_input_invalid());
        assert!(test_bed.get_load_button_disabled());
    }
}

mod fullmove_count {
    use super::*;

    const FULLMOVES: [u16; 4] = [2, 100, u16::MAX, 1];

    #[test]
    fn updates_state_on_enter_key() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        for expected in FULLMOVES {
            let expected_fen = FenBuilder::non_default().fullmove_count(expected);

            test_bed.type_fullmove_count(&expected.to_string());
            test_bed.press_enter();

            assert_eq!(expected, test_bed.get_state().fullmove_count(), "fullmove: {expected:?}");
            assert_eq!(expected_fen, test_bed.get_state().fen(), "fullmove: {expected:?}");
        }
    }

    #[test]
    fn updates_fen_input_on_enter_key() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        for expected in FULLMOVES {
            let expected_fen = FenBuilder::non_default().fullmove_count(expected);

            test_bed.type_fullmove_count(&expected.to_string());
            test_bed.press_enter();

            assert_eq!(expected_fen, test_bed.get_fen_input_value(), "fullmove: {expected:?}");
        }
    }

    #[test]
    fn updates_invalid_fen() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        for expected in FULLMOVES {
            let expected_fen = FenBuilder::non_default().fullmove_count(expected);

            test_bed.commit_fen_input_value("abc");
            assert!(!test_bed.get_state().is_checked_fen_valid(), "fullmove: {expected:?}");
            assert!(test_bed.get_fen_input_invalid(), "fullmove: {expected:?}");

            test_bed.type_fullmove_count(&expected.to_string());
            test_bed.press_enter();

            assert_eq!(expected, test_bed.get_state().fullmove_count(), "fullmove: {expected:?}");
            assert!(test_bed.get_state().is_checked_fen_valid(), "fullmove: {expected:?}");
            assert_eq!(expected_fen, test_bed.get_state().fen(), "fullmove: {expected:?}");
            assert_eq!(expected_fen, test_bed.get_fen_input_value(), "fullmove: {expected:?}");
            assert!(!test_bed.get_fen_input_invalid(), "fullmove: {expected:?}");
        }
    }

    #[test]
    fn keeps_state_while_typing() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        let fen_input_before = test_bed.get_fen_input_value();

        // Neither the typed value nor a key other than Enter finishes the edit.
        test_bed.type_fullmove_count("100");
        test_bed.press_key(KeyCode::ShiftLeft, Key::Shift);

        assert_eq!(10, test_bed.get_state().fullmove_count());
        assert_eq!(FenBuilder::non_default(), test_bed.get_state().fen());
        assert_eq!("100", test_bed.get_fullmove_count());
        assert_eq!(fen_input_before, test_bed.get_fen_input_value());
    }

    #[test]
    fn updates_state_on_blur() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        for expected in FULLMOVES {
            let expected_fen = FenBuilder::non_default().fullmove_count(expected);

            test_bed.commit_fullmove_count(&expected.to_string());

            assert_eq!(expected, test_bed.get_state().fullmove_count(), "fullmove: {expected:?}");
            assert_eq!(expected_fen, test_bed.get_fen_input_value(), "fullmove: {expected:?}");
        }
    }

    #[test]
    fn caps_at_max() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        let expected_fen = FenBuilder::non_default().fullmove_count(u16::MAX);

        let typed_values = [
            u16::MAX.to_string(),
            i32::MAX.to_string(),
            "99999999999".to_string(),
            i64::MAX.to_string(),
            // The largest value that the menu parses.
            u64::MAX.to_string(),
        ];

        for typed in typed_values {
            // Start below the max so that every value has to be capped again.
            test_bed.commit_fullmove_count("7");
            assert_eq!(7, test_bed.get_state().fullmove_count(), "typed: {typed:?}");

            test_bed.commit_fullmove_count(&typed);

            assert_eq!(u16::MAX, test_bed.get_state().fullmove_count(), "typed: {typed:?}");
            assert_eq!(u16::MAX.to_string(), test_bed.get_fullmove_count(), "typed: {typed:?}");
            assert_eq!(expected_fen, test_bed.get_fen_input_value(), "typed: {typed:?}");
        }
    }

    #[test]
    fn defaults_negative_value() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        test_bed.commit_fullmove_count("7");
        assert_eq!(7, test_bed.get_state().fullmove_count());

        test_bed.commit_fullmove_count("-1");

        assert_eq!(1, test_bed.get_state().fullmove_count());
        assert_eq!("1", test_bed.get_fullmove_count());
        assert_eq!(FenBuilder::non_default().fullmove_count(1), test_bed.get_fen_input_value());
    }

    #[test]
    fn defaults_invalid_value() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        let expected_fen = FenBuilder::non_default().fullmove_count(1);

        // The last one does not fit a `u64`.
        for typed in ["", "-", "1e3", "99999999999999999999"] {
            test_bed.commit_fullmove_count("7");
            assert_eq!(7, test_bed.get_state().fullmove_count(), "typed: {typed:?}");

            test_bed.commit_fullmove_count(typed);

            assert_eq!(1, test_bed.get_state().fullmove_count(), "typed: {typed:?}");
            assert_eq!("1", test_bed.get_fullmove_count(), "typed: {typed:?}");
            assert_eq!(expected_fen, test_bed.get_fen_input_value(), "typed: {typed:?}");
        }
    }

    #[test]
    fn normalizes_value() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        let expected_fen = FenBuilder::non_default().fullmove_count(7);

        test_bed.commit_fullmove_count("007");

        assert_eq!(7, test_bed.get_state().fullmove_count());
        assert_eq!("7", test_bed.get_fullmove_count());
        assert_eq!(expected_fen, test_bed.get_fen_input_value());
    }

    #[test]
    fn rewrites_value_on_enter_key() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        // The count before the edit, the typed value, then the count that Enter produces.
        let cases: [(&str, u16, &str, u16); 7] = [
            ("over the max at the max", u16::MAX, "99999", u16::MAX),
            ("leading zeros", 7, "007", 7),
            ("empty", 7, "", 1),
            ("negative", 7, "-1", 1),
            ("not a number", 7, "1e3", 1),
            ("over i64::MAX", 7, "18446744073709551615", u16::MAX),
            ("over u64::MAX", 7, "99999999999999999999", 1),
        ];

        for (case, start, typed, expected) in cases {
            let expected_fen = FenBuilder::non_default().fullmove_count(expected);

            test_bed.commit_fullmove_count(&start.to_string());
            assert_eq!(start, test_bed.get_state().fullmove_count(), "case: {case}");

            test_bed.type_fullmove_count(typed);
            test_bed.press_enter();

            assert_eq!(expected, test_bed.get_state().fullmove_count(), "case: {case}");
            assert_eq!(expected.to_string(), test_bed.get_fullmove_count(), "case: {case}");
            assert_eq!(expected_fen, test_bed.get_fen_input_value(), "case: {case}");
        }
    }

    #[test]
    fn updates_state_on_drag() {
        let mut test_bed = TestBed::new();
        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        for expected in FULLMOVES {
            let expected_fen = FenBuilder::non_default().fullmove_count(expected);

            test_bed.drag_fullmove_count(expected.into());

            assert_eq!(expected, test_bed.get_state().fullmove_count(), "fullmove: {expected:?}");
            assert_eq!(
                expected.to_string(),
                test_bed.get_fullmove_count(),
                "fullmove: {expected:?}"
            );
            assert_eq!(expected_fen, test_bed.get_fen_input_value(), "fullmove: {expected:?}");
        }
    }

    #[test]
    fn limits_value_of_number_input() {
        let mut test_bed = TestBed::new();

        // The number input stops a drag at either end of its hard limit. The test bed has no
        // pointer to drag with, so check the limit itself.
        let number_input = test_bed.element_mut::<FullmoveCountNumberInput>();
        let limit = number_input.get::<feathers::controls::HardLimit>().unwrap();
        let expected = feathers::controls::NumberInputRange::I64(0..=u16::MAX.into());
        assert_eq!(expected, limit.0);
    }

    #[test]
    fn stays_editable_after_enter_key() {
        let mut test_bed = TestBed::new();

        test_bed.type_fullmove_count("7");
        test_bed.press_enter();

        // The number input keeps the focus, so its text input has to keep taking typed keys.
        let editable = test_bed.element_number_input_editable::<FullmoveCountNumberInput>();
        let mode = test_bed.app.world().get::<text::TextReadWriteMode>(editable).copied();
        assert_eq!(Some(editable), test_bed.get_focus());
        assert_eq!(Some(text::TextReadWriteMode::Editable), mode);
    }

    #[test]
    fn sets_value_of_number_input() {
        let mut test_bed = TestBed::new();

        // A click on the number input makes it show its value again, so every change of the
        // fullmove count has to set that value.
        //
        // A label, the expected fullmove count after the edit, then a closure that applies the
        // edit.
        let cases: [(&str, u16, fn(&mut TestBed)); 3] = [
            ("FEN text input blur", 10, |t| t.commit_fen_input_value(NON_DEFAULT_FEN)),
            ("number input blur", 20, |t| t.commit_fullmove_count("20")),
            ("number input Enter, capped", u16::MAX, |t| {
                t.type_fullmove_count("99999");
                t.press_enter();
            }),
        ];

        for (case, expected, act) in cases {
            act(&mut test_bed);

            let number_input = test_bed.element_mut::<FullmoveCountNumberInput>();
            let value = number_input.get::<feathers::controls::NumberInputValue>().copied();
            let expected = feathers::controls::NumberInputValue::I64(expected.into());
            assert_eq!(Some(expected), value, "case: {case}");
        }
    }

    #[test]
    fn ignores_unchanged_blur() {
        let mut test_bed = TestBed::new();

        test_bed.commit_fen_input_value("abc");
        assert!(test_bed.get_fen_input_invalid());
        let state_before = test_bed.get_state().clone();

        test_bed.focus_and_blur_fullmove_count();

        assert_eq!("abc", test_bed.get_fen_input_value());
        assert!(test_bed.get_fen_input_invalid());
        assert!(!test_bed.get_state().is_checked_fen_valid());
        assert_eq!(&state_before, test_bed.get_state());
    }
}

mod cancel_button {
    use super::*;

    #[test]
    fn despawns_menu() {
        let mut test_bed = TestBed::new();

        let world = test_bed.app.world_mut();
        let mut q_menu = world.query_filtered::<(), With<FenInputMenu>>();
        let mut q_dim_layer = world.query_filtered::<(), With<GameMenuDimLayer>>();
        assert_eq!(1, q_menu.iter(world).count());
        assert_eq!(1, q_dim_layer.iter(world).count());

        test_bed.activate_cancel_button();

        let world = test_bed.app.world();
        assert_eq!(MenuState::Main, **world.resource::<State<MenuState>>());
        assert_eq!(0, q_menu.iter(world).count());
        assert_eq!(0, q_dim_layer.iter(world).count());
    }
}

mod load_button {
    use super::*;

    #[test]
    fn disabled_on_invalid_fen() {
        let mut test_bed = TestBed::new();

        test_bed.commit_fen_input_value("abc");

        assert!(!test_bed.get_state().is_checked_fen_valid());
        assert!(test_bed.get_load_button_disabled());
    }

    #[test]
    fn stays_enabled_while_typing_invalid_fen() {
        let mut test_bed = TestBed::new();

        test_bed.type_fen_input_value("abc");
        test_bed.update(2);

        assert!(test_bed.get_state().is_checked_fen_valid());
        assert!(!test_bed.get_load_button_disabled());
    }

    #[test]
    fn enabled_on_valid_fen() {
        let mut test_bed = TestBed::new();

        test_bed.commit_fen_input_value("abc");

        assert!(!test_bed.get_state().is_checked_fen_valid());
        assert!(test_bed.get_load_button_disabled());

        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

        assert!(test_bed.get_state().is_checked_fen_valid());
        assert!(!test_bed.get_load_button_disabled());
    }

    #[test]
    fn enabled_on_interaction() {
        let mut test_bed = TestBed::new();

        for (control, _, act) in CONTROL_EDITS {
            test_bed.commit_fen_input_value(NON_DEFAULT_FEN);

            test_bed.commit_fen_input_value("abc");

            assert!(!test_bed.get_state().is_checked_fen_valid(), "control: {control}");
            assert!(test_bed.get_load_button_disabled(), "control: {control}");

            act(&mut test_bed);

            assert!(test_bed.get_state().is_checked_fen_valid(), "control: {control}");
            assert!(!test_bed.get_load_button_disabled(), "control: {control}");
        }
    }

    #[test]
    fn loads_default_position_from_empty_fen_input() {
        let mut test_bed = TestBed::new();
        assert_eq!("", test_bed.get_fen_input_value());
        assert!(!test_bed.get_load_button_disabled());

        test_bed.activate_load_button();

        assert_eq!([(Chess::default(), 0, 1)], test_bed.get_loaded_games());
    }

    #[test]
    fn loads_committed_fen() {
        let mut test_bed = TestBed::new();

        let expected_board = parse_board(NON_DEFAULT_FEN).unwrap();

        test_bed.commit_fen_input_value(NON_DEFAULT_FEN);
        test_bed.activate_load_button();

        assert_eq!([(expected_board, 5, 10)], test_bed.get_loaded_games());
    }

    #[test]
    fn loads_typed_fen_without_blur() {
        let mut test_bed = TestBed::new();

        // Not in canonical form, and with pieces that only the value holds.
        let typed = "  r1bqkb1r/pppp1ppp/2n2n2/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w qkQK - 300 4  ";
        let expected_board = parse_board(typed.trim()).unwrap();

        test_bed.type_fen_input_value(typed);
        test_bed.activate_load_button();

        assert_eq!([(expected_board, u8::MAX.into(), 4)], test_bed.get_loaded_games());
    }

    #[test]
    fn rejects_invalid_typed_fen() {
        let mut test_bed = TestBed::new();

        // The button is still enabled because the value has not been parsed.
        test_bed.type_fen_input_value("abc");
        assert!(!test_bed.get_load_button_disabled());

        test_bed.activate_load_button();

        assert!(test_bed.get_loaded_games().is_empty());
        assert_eq!("abc", test_bed.get_fen_input_value());
        assert!(test_bed.get_fen_input_invalid());
        assert!(test_bed.get_load_button_disabled());
    }

    #[test]
    fn rejects_invalid_fen_restored_after_valid_live_edit() {
        let mut test_bed = TestBed::new();

        test_bed.commit_fen_input_value("abc");

        // A valid live edit enables the button.
        test_bed.type_fen_input_value(NON_DEFAULT_FEN);
        assert!(!test_bed.get_load_button_disabled());

        // The value returns to the invalid one that was committed, and the button is activated
        // before that value is checked again.
        test_bed.set_fen_input_value("abc");
        test_bed.activate_load_button();

        assert!(test_bed.get_loaded_games().is_empty());
        assert_eq!("abc", test_bed.get_fen_input_value());
        assert!(test_bed.get_fen_input_invalid());
        assert!(test_bed.get_load_button_disabled());
    }

    #[test]
    fn commits_typed_fen_once() {
        let mut test_bed = TestBed::new();

        let parse_count = test_bed.get_fen_parse_count();

        test_bed.type_fen_input_value(NON_DEFAULT_FEN);
        test_bed.activate_load_button();
        assert_eq!(parse_count + 1, test_bed.get_fen_parse_count());

        // The load button committed the value, so the blur does not parse it again.
        test_bed.clear_focus();
        assert_eq!(parse_count + 1, test_bed.get_fen_parse_count());
        assert_eq!(1, test_bed.get_loaded_games().len());
    }
}

mod tab_navigation {
    use super::*;

    /// The controls that the Tab key stops at while the en passant file select is hidden, in order.
    ///
    /// Each entry holds:
    ///
    /// 1. A label.
    /// 2. A closure that returns the entity of the control.
    const TAB_STOPS: [(&str, fn(&mut TestBed) -> Entity); 12] = [
        ("FEN text input", |t| t.element_id::<FenTextInput>()),
        ("side to move white", |t| t.element_id::<SideToMoveRadioButtonWhite>()),
        ("side to move black", |t| t.element_id::<SideToMoveRadioButtonBlack>()),
        ("en passant checkbox", |t| t.element_id::<EnPassantCheckbox>()),
        ("castle rights white kingside", |t| t.element_id::<CastleRightsWhiteKingsideCheckbox>()),
        ("castle rights white queenside", |t| t.element_id::<CastleRightsWhiteQueensideCheckbox>()),
        ("castle rights black kingside", |t| t.element_id::<CastleRightsBlackKingsideCheckbox>()),
        ("castle rights black queenside", |t| t.element_id::<CastleRightsBlackQueensideCheckbox>()),
        ("halfmove clock", |t| t.element_number_input_editable::<HalfmoveClockNumberInput>()),
        ("fullmove count", |t| t.element_number_input_editable::<FullmoveCountNumberInput>()),
        ("cancel button", |t| t.element_id::<CancelButton>()),
        ("load button", |t| t.element_id::<LoadButton>()),
    ];

    #[test]
    fn tab_moves_focus_to_next_control() {
        let mut test_bed = TestBed::new();

        // The menu opens with the focus on the first control, and Tab on the last control wraps
        // around.
        for (case, tab_stop) in TAB_STOPS[1..].iter().chain(&TAB_STOPS[..1]) {
            test_bed.press_key(KeyCode::Tab, Key::Tab);

            let expected = tab_stop(&mut test_bed);
            assert_eq!(Some(expected), test_bed.get_focus(), "case: {case}");
        }
    }

    #[test]
    fn shift_tab_moves_focus_to_previous_control() {
        let mut test_bed = TestBed::new();

        test_bed.send_key(KeyCode::ShiftLeft, Key::Shift, ButtonState::Pressed);

        // The menu opens with the focus on the first control, where Shift+Tab wraps around.
        for (case, tab_stop) in TAB_STOPS.iter().rev().chain(&TAB_STOPS[TAB_STOPS.len() - 1..]) {
            test_bed.press_key(KeyCode::Tab, Key::Tab);

            let expected = tab_stop(&mut test_bed);
            assert_eq!(Some(expected), test_bed.get_focus(), "case: {case}");
        }
    }

    #[test]
    fn tab_makes_number_input_editable() {
        let mut test_bed = TestBed::new();

        let number_inputs = [
            test_bed.element_number_input_editable::<HalfmoveClockNumberInput>(),
            test_bed.element_number_input_editable::<FullmoveCountNumberInput>(),
        ];

        // Tab around the menu twice, so that the second lap reaches each number input after it has
        // lost the focus. Its text input has to take typed keys both times.
        let mut check_count = 0;
        for _ in 0..2 * TAB_STOPS.len() {
            test_bed.press_key(KeyCode::Tab, Key::Tab);

            let Some(focused) = test_bed.get_focus().filter(|f| number_inputs.contains(f)) else {
                continue;
            };
            let mode = test_bed.app.world().get::<text::TextReadWriteMode>(focused).copied();
            check_count += 1;
            assert_eq!(Some(text::TextReadWriteMode::Editable), mode, "check: {check_count}");
        }
        assert_eq!(4, check_count);
    }

    #[test]
    fn tab_stops_at_en_passant_file_select_only_while_it_shows() {
        let mut test_bed = TestBed::new();

        // Whether en passant is checked, then the control that Tab moves to from the checkbox. The
        // tab stop of the file select is its button.
        let cases: [(&str, bool, fn(&mut TestBed) -> Entity); 3] = [
            ("unchecked", false, |t| t.element_id::<CastleRightsWhiteKingsideCheckbox>()),
            ("checked", true, |t| t.element_id::<feathers::controls::FeathersMenuButton>()),
            ("unchecked again", false, |t| t.element_id::<CastleRightsWhiteKingsideCheckbox>()),
        ];

        for (case, checked, next_tab_stop) in cases {
            if checked != test_bed.get_en_passant_checkbox() {
                test_bed.set_en_passant_checkbox(checked);
            }

            test_bed.element_set_focus::<EnPassantCheckbox>();
            test_bed.press_key(KeyCode::Tab, Key::Tab);

            let expected = next_tab_stop(&mut test_bed);
            assert_eq!(Some(expected), test_bed.get_focus(), "case: {case}");
        }
    }

    #[test]
    fn keeps_invalid_fen_while_tabbing_through_controls() {
        let mut test_bed = TestBed::new();

        // The first Tab moves the focus off the FEN text input, which commits the value.
        test_bed.type_fen_input_value("abc");
        for _ in TAB_STOPS {
            test_bed.press_key(KeyCode::Tab, Key::Tab);
        }

        // Back on the FEN text input, after every other control has had the focus.
        let fen_input = test_bed.element_id::<FenTextInput>();
        assert_eq!(Some(fen_input), test_bed.get_focus());
        assert_eq!("abc", test_bed.get_fen_input_value());
        assert!(test_bed.get_fen_input_invalid());
        assert!(!test_bed.get_state().is_checked_fen_valid());
        assert_eq!(FenBuilder::default(), test_bed.get_state().fen());
        test_bed.assert_position_controls(&FenBuilder::default(), "tabbed through");
    }
}
