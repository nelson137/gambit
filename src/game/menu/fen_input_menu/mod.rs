use bevy::{
    ecs::system::SystemParam,
    feathers,
    input_focus::tab_navigation::TabIndex,
    prelude::*,
    text::{self, TextSection},
    ui, ui_widgets,
};

use crate::{
    game::LoadGame,
    utils::{GameFontWeight, text_font},
};

use super::MenuState;

pub use state::FenInputMenuState;
use state::FenOutcome;

mod state;

pub(super) struct FenInputMenuPlugin;

impl Plugin for FenInputMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FenInputMenuState>();
        #[cfg(test)]
        app.init_resource::<FenParseCount>();

        app.add_observer(FenTextInputInvalid::on_add);
        app.add_observer(FenTextInputInvalid::on_remove);
        app.add_systems(
            OnEnter(MenuState::FenInput),
            (menu.spawn(), (reset_fen_input_menu, ignore_pointer_on_number_input_chevrons)).chain(),
        );
        app.add_systems(
            Update,
            (
                update_load_button_disabled.run_if(resource_changed::<FenInputMenuState>),
                keep_focused_number_input_editable,
            )
                .run_if(in_state(MenuState::FenInput)),
        );
    }
}

/// The root of the FEN input menu.
#[derive(Component, Clone, Default)]
pub(super) struct FenInputMenu;

/// The container of the FEN text input, which has the input's border.
#[derive(Component, Clone, Copy, Default)]
pub(super) struct FenTextInputContainer;

/// The editable text of the FEN text input, which is a child of the container.
#[derive(Component, Clone, Copy, Default)]
struct FenTextInput;

/// Visually mark the FEN text input as invalid.
///
/// Turn the border of the FEN text input container red when added to it, and transparent when
/// removed.
#[derive(Component, Clone, Copy, Default)]
struct FenTextInputInvalid;

impl FenTextInputInvalid {
    fn on_add(add: On<Add<Self>>, mut commands: Commands) {
        let border_color =
            feathers::theme::ThemeBorderColor(super::tokens::theme::FEN_TEXT_INPUT_BORDER_INVALID);
        commands.entity(add.entity).insert(border_color);
    }

    fn on_remove(remove: On<Remove<Self>>, mut commands: Commands) {
        let border_color =
            feathers::theme::ThemeBorderColor(super::tokens::theme::FEN_TEXT_INPUT_BORDER);
        // The container is already gone when the removal comes from the menu being despawned.
        commands.entity(remove.entity).try_insert(border_color);
    }
}

/// Cause the validity indicators of the FEN text input to update live.
///
/// While the FEN text input container has this component, every edit that changes the value
/// re-checks its validity, and the border and the load button react. Without it the value is only
/// checked when it is committed.
#[derive(Component, Clone, Copy, Default)]
struct FenTextInputLiveValidation;

/// A count of how many times the FEN text input's value is parsed. Only used in tests.
///
/// Tests use the count to track when a parse happens so that parsing does not happen more often
/// than it should be.
#[cfg(test)]
#[derive(Resource, Default)]
struct FenParseCount(usize);

#[derive(Component, Clone, Copy, Default)]
struct SideToMoveRadioGroup;

#[derive(Component, Clone, Copy, Default)]
struct SideToMoveRadioButtonWhite;

#[derive(Component, Clone, Copy, Default)]
struct SideToMoveRadioButtonBlack;

/// The checkbox that turns en passant on and off.
#[derive(Component, Clone, Copy, Default)]
struct EnPassantCheckbox;

/// The en passant file menu: the "File" button and its popup.
#[derive(Component, Clone, Copy, Default)]
struct EnPassantMenu;

/// The "File" button of the en passant file menu, which opens its popup.
#[derive(Component, Clone, Copy, Default)]
struct EnPassantMenuButton;

/// The popup of the en passant file menu, which holds one option per file.
#[derive(Component, Clone, Copy, Default)]
struct EnPassantMenuPopup;

/// An option of the en passant file menu, with the file that it selects.
#[derive(Component, Clone, Copy, Debug)]
struct EnPassantMenuOption(chess::File);

impl Default for EnPassantMenuOption {
    fn default() -> Self {
        Self(chess::File::A)
    }
}

/// The label that shows the selected en passant file.
#[derive(Component, Clone, Copy, Default)]
struct EnPassantFileLabel;

static EN_PASSANT_FILE_LABELS: [&str; 8] = ["A", "B", "C", "D", "E", "F", "G", "H"];

#[derive(Component, Clone, Copy, Default)]
struct CastleRightsWhiteKingsideCheckbox;

#[derive(Component, Clone, Copy, Default)]
struct CastleRightsWhiteQueensideCheckbox;

#[derive(Component, Clone, Copy, Default)]
struct CastleRightsBlackKingsideCheckbox;

#[derive(Component, Clone, Copy, Default)]
struct CastleRightsBlackQueensideCheckbox;

#[derive(Component, Clone, Copy, Default)]
struct HalfmoveClockNumberInput;

#[derive(Component, Clone, Copy, Default)]
struct FullmoveCountNumberInput;

#[derive(Component, Clone, Copy, Default)]
struct CancelButton;

#[derive(Component, Clone, Copy, Default)]
struct LoadButton;

/// A query for the entity of the control that has the marker `Marker`.
type ControlQuery<'w, 's, Marker> = Query<'w, 's, Entity, With<Marker>>;

/// Read and set the controls of the FEN input menu.
///
/// Find each control by its marker. Queue every change as a command.
#[derive(SystemParam)]
struct FenInputMenuControls<'w, 's> {
    commands: Commands<'w, 's>,
    q_fen_text_input: ControlQuery<'w, 's, FenTextInput>,
    q_fen_text_input_container: ControlQuery<'w, 's, FenTextInputContainer>,
    q_side_to_move_button_white: ControlQuery<'w, 's, SideToMoveRadioButtonWhite>,
    q_side_to_move_button_black: ControlQuery<'w, 's, SideToMoveRadioButtonBlack>,
    q_en_passant_checkbox: ControlQuery<'w, 's, EnPassantCheckbox>,
    q_en_passant_menu: ControlQuery<'w, 's, EnPassantMenu>,
    q_en_passant_menu_button: ControlQuery<'w, 's, EnPassantMenuButton>,
    q_en_passant_file_label: ControlQuery<'w, 's, EnPassantFileLabel>,
    q_castle_checkbox_white_kingside: ControlQuery<'w, 's, CastleRightsWhiteKingsideCheckbox>,
    q_castle_checkbox_white_queenside: ControlQuery<'w, 's, CastleRightsWhiteQueensideCheckbox>,
    q_castle_checkbox_black_kingside: ControlQuery<'w, 's, CastleRightsBlackKingsideCheckbox>,
    q_castle_checkbox_black_queenside: ControlQuery<'w, 's, CastleRightsBlackQueensideCheckbox>,
    q_halfmove_number_input: ControlQuery<'w, 's, HalfmoveClockNumberInput>,
    q_fullmove_number_input: ControlQuery<'w, 's, FullmoveCountNumberInput>,
    q_load_button: ControlQuery<'w, 's, LoadButton>,
    q_children: Query<'w, 's, &'static Children>,
    q_editable_text: Query<'w, 's, &'static text::EditableText>,

    #[cfg(test)]
    fen_parse_count: ResMut<'w, FenParseCount>,
}

// State
impl FenInputMenuControls<'_, '_> {
    /// Show the state in the FEN text input and in every position control.
    ///
    /// Rewrite the input's value in the state's canonical form, and mark the input by the state's
    /// validity:
    ///
    /// - Valid: mark the input as valid and set validation to lazy.
    /// - Invalid: mark the input as invalid and set validation to live, the same as after an
    ///   invalid commit. The state is invalid when a control edit produces a position that cannot
    ///   become a board. The input's value and the controls retain the invalid position.
    fn show_state(&mut self, state: &FenInputMenuState) {
        let invalid = !state.is_checked_fen_valid();

        self.set_fen_text_input_value(state.fen());
        self.set_fen_text_input_invalid(invalid);
        self.set_fen_text_input_live_validation(invalid);

        self.set_position_controls(state);
    }

    /// Commit the value of the FEN text input to the state, show the outcome, and return it.
    ///
    /// - `Unchanged`: do nothing.
    /// - `Valid`: show the state, which holds the position of the committed value.
    /// - `Invalid`: leave the value as typed, mark the input as invalid, and set validation to
    ///   live. Leave the state's position and the position controls untouched.
    ///
    /// A blur commits the value, and so does Enter in the FEN text input. So does every handler
    /// that a press can reach while the FEN text input has focus: the radio, checkbox, and file
    /// menu handlers, the drag handlers of the number inputs, and the load button. They cannot rely
    /// on the blur having run. A press moves the focus, but the blur is only processed later in
    /// that frame. A control's change fires on release, and a drag can start in the frame of its
    /// press. If either lands in the frame of the press, the handler would otherwise build on a
    /// state that does not include the typed FEN, and overwrite the value.
    ///
    /// The Enter and blur handlers of the number inputs do not commit the value. See `Number
    /// Inputs`.
    fn commit_fen(&mut self, state: &mut ResMut<FenInputMenuState>) -> FenOutcome {
        let fen = self.fen_text_input_value();

        // An unchanged value leaves the state alone, so it must not mark the state as changed.
        let outcome = state.bypass_change_detection().commit_fen(&fen);
        if outcome == FenOutcome::Unchanged {
            return outcome;
        }
        state.set_changed();
        #[cfg(test)]
        self.count_fen_parse();

        if outcome == FenOutcome::Valid {
            self.show_state(state);
        } else {
            self.set_fen_text_input_invalid(true);
            self.set_fen_text_input_live_validation(true);
        }

        outcome
    }

    /// Load the game from the given state, or do nothing when given a state that is invalid.
    fn try_load_game(&mut self, state: &FenInputMenuState) {
        if !state.is_checked_fen_valid() {
            return;
        }
        let Ok(board) = state.try_board() else { return };
        let game = LoadGame::in_game(board, state.halfmove_clock(), state.fullmove_count());
        self.commands.trigger(game);
    }
}

// FEN Text Input
impl FenInputMenuControls<'_, '_> {
    fn fen_text_input_value(&self) -> String {
        let entity = self.q_fen_text_input.single().unwrap();
        self.q_editable_text.get(entity).unwrap().value().to_string()
    }

    fn set_fen_text_input_value(&mut self, fen: String) {
        let entity = self.q_fen_text_input.single().unwrap();
        self.commands.queue(move |world: &mut World| {
            set_editable_text_value(world, entity, &fen);
        });
    }

    fn set_fen_text_input_invalid(&mut self, invalid: bool) {
        let entity = self.q_fen_text_input_container.single().unwrap();
        let mut entity = self.commands.entity(entity);
        if invalid {
            entity.insert(FenTextInputInvalid);
        } else {
            entity.remove::<FenTextInputInvalid>();
        }
    }

    fn set_fen_text_input_live_validation(&mut self, live: bool) {
        let entity = self.q_fen_text_input_container.single().unwrap();
        let mut entity = self.commands.entity(entity);
        if live {
            entity.insert(FenTextInputLiveValidation);
        } else {
            entity.remove::<FenTextInputLiveValidation>();
        }
    }

    /// Count one parse of the FEN text input's value. Only used in tests.
    #[cfg(test)]
    fn count_fen_parse(&mut self) {
        self.fen_parse_count.0 += 1;
    }
}

// Position Controls
impl FenInputMenuControls<'_, '_> {
    /// Set every position control from the state.
    fn set_position_controls(&mut self, state: &FenInputMenuState) {
        self.set_side_to_move(state.side_to_move());

        self.set_en_passant(state.en_passant_file());

        self.set_castle_rights(state.castle_rights_white(), state.castle_rights_black());

        self.set_halfmove_clock(state.halfmove_clock());
        self.set_fullmove_count(state.fullmove_count());
    }
}

// Side To Move Radio Group
impl FenInputMenuControls<'_, '_> {
    /// Return the side to move that the radio button `entity` selects, or `None` if `entity` is
    /// neither radio button.
    fn side_to_move_button_color(&self, entity: Entity) -> Option<chess::Color> {
        let entity_white = self.q_side_to_move_button_white.single().unwrap();
        let entity_black = self.q_side_to_move_button_black.single().unwrap();
        match entity {
            e if e == entity_white => Some(chess::Color::White),
            e if e == entity_black => Some(chess::Color::Black),
            _ => None,
        }
    }

    fn set_side_to_move(&mut self, color: chess::Color) {
        let e_white = self.q_side_to_move_button_white.single().unwrap();
        let e_black = self.q_side_to_move_button_black.single().unwrap();
        match color {
            chess::Color::White => {
                self.commands.entity(e_white).insert(ui::Checked);
                self.commands.entity(e_black).remove::<ui::Checked>();
            }
            chess::Color::Black => {
                self.commands.entity(e_white).remove::<ui::Checked>();
                self.commands.entity(e_black).insert(ui::Checked);
            }
        }
    }
}

// En Passant Checkbox & Menu
impl FenInputMenuControls<'_, '_> {
    fn set_en_passant(&mut self, file: Option<chess::File>) {
        self.set_en_passant_checkbox(file.is_some());
        self.set_en_passant_menu(file);
    }

    fn set_en_passant_checkbox(&mut self, enabled: bool) {
        let entity = self.q_en_passant_checkbox.single().unwrap();
        let mut entity = self.commands.entity(entity);
        if enabled {
            entity.insert(ui::Checked);
        } else {
            entity.remove::<ui::Checked>();
        }
    }

    /// Show the en passant file menu and the file label with `file` selected, or hide both when
    /// given `None`.
    ///
    /// Make the menu button a tab stop only while the menu shows.
    fn set_en_passant_menu(&mut self, file: Option<chess::File>) {
        let visibility = if file.is_some() { Visibility::Visible } else { Visibility::Hidden };
        let tab_index = TabIndex(-(file.is_none() as i32));

        let entity = self.q_en_passant_menu.single().unwrap();
        self.commands.entity(entity).insert(visibility);

        // Skip the menu button if it is not visible.
        let entity = self.q_en_passant_menu_button.single().unwrap();
        self.commands.entity(entity).insert(tab_index);

        let entity = self.q_en_passant_file_label.single().unwrap();
        self.commands.entity(entity).insert(visibility);

        if let Some(file) = file {
            self.commands.queue(move |world: &mut World| {
                let mut entity = world.entity_mut(entity);
                let mut text = entity.get_mut::<Text>().unwrap();
                let text = text.get_text_mut();
                text.replace_range(.., EN_PASSANT_FILE_LABELS[file.to_index()]);
            });
        }
    }
}

// Castle Rights
impl FenInputMenuControls<'_, '_> {
    fn set_castle_rights(
        &mut self,
        white_rights: chess::CastleRights,
        black_rights: chess::CastleRights,
    ) {
        let entity = self.q_castle_checkbox_white_kingside.single().unwrap();
        self.set_castle_right_checkbox(entity, white_rights.has_kingside());

        let entity = self.q_castle_checkbox_white_queenside.single().unwrap();
        self.set_castle_right_checkbox(entity, white_rights.has_queenside());

        let entity = self.q_castle_checkbox_black_kingside.single().unwrap();
        self.set_castle_right_checkbox(entity, black_rights.has_kingside());

        let entity = self.q_castle_checkbox_black_queenside.single().unwrap();
        self.set_castle_right_checkbox(entity, black_rights.has_queenside());
    }

    fn set_castle_right_checkbox(&mut self, entity: Entity, has_right: bool) {
        let mut entity = self.commands.entity(entity);
        if has_right {
            entity.insert(ui::Checked);
        } else {
            entity.remove::<ui::Checked>();
        }
    }
}

// Move Counts
impl FenInputMenuControls<'_, '_> {
    fn halfmove_clock_value(&self) -> String {
        self.number_input_value(self.q_halfmove_number_input.single().unwrap())
    }

    fn fullmove_count_value(&self) -> String {
        self.number_input_value(self.q_fullmove_number_input.single().unwrap())
    }

    /// Return the value of the given number input.
    ///
    /// The value is that of the text input that is a child of the number input.
    fn number_input_value(&self, number_input: Entity) -> String {
        let children = self.q_children.get(number_input).unwrap();
        let editable_text = self.q_editable_text.iter_many(children).matched().next().unwrap();
        editable_text.value().to_string()
    }

    /// Set the halfmove clock from the value of its number input, and show the state.
    ///
    /// Do nothing if the value is already the state's halfmove clock. Any other value is a control
    /// edit: parse it as a `u64` and set the state's halfmove clock to the result, which may be
    /// defaulted or capped. See `FenInputMenuState::set_halfmove_clock` for more info.
    fn commit_halfmove_clock(&mut self, state: &mut ResMut<FenInputMenuState>) {
        let value = self.halfmove_clock_value();
        if value == state.halfmove_clock().to_string() {
            return;
        }

        state.set_halfmove_clock(value.parse().ok());
        self.show_state(state);
    }

    /// Set the fullmove count from the value of its number input, and show the state.
    ///
    /// Do nothing if the value is already the state's fullmove count. Any other value is a control
    /// edit: parse it as a `u64` and set the state's fullmove count to the result, which may be
    /// defaulted or capped. See `FenInputMenuState::set_fullmove_count` for more info.
    fn commit_fullmove_count(&mut self, state: &mut ResMut<FenInputMenuState>) {
        let value = self.fullmove_count_value();
        if value == state.fullmove_count().to_string() {
            return;
        }

        state.set_fullmove_count(value.parse().ok());
        self.show_state(state);
    }

    fn set_halfmove_clock(&mut self, halfmoves: u8) {
        self.set_number_input_value(self.q_halfmove_number_input.single().unwrap(), halfmoves as _);
    }

    fn set_fullmove_count(&mut self, fullmoves: u16) {
        self.set_number_input_value(self.q_fullmove_number_input.single().unwrap(), fullmoves as _);
    }

    /// Set the value of the given number input.
    fn set_number_input_value(&mut self, number_input: Entity, value: i64) {
        let input_value = feathers::controls::NumberInputValue::I64(value);
        self.commands.entity(number_input).insert(input_value);
    }
}

// Action Buttons
impl FenInputMenuControls<'_, '_> {
    fn set_load_button_disabled(&mut self, disabled: bool) {
        let entity = self.q_load_button.single().unwrap();
        let mut entity = self.commands.entity(entity);
        if disabled {
            entity.insert(ui::InteractionDisabled);
        } else {
            entity.remove::<ui::InteractionDisabled>();
        }
    }
}

/// Replace the value of an `EditableText` and leave the cursor at the end of the new value.
///
/// Use `PlainEditorDriver` directly instead of `PlainEditor` because the editor does not have
/// public methods for changing the selection (`PlainEditor::set_selection`) and
/// `PlainEditor::set_text` does not update the selection so it may be out of bounds.
///
/// Delete by bytes rather than with `PlainEditorDriver::select_all`, because layout-based selection
/// does not work in tests: their slimmed-down test bed does not run the UI systems that lay out the
/// text.
///
/// TODO: Use `PlainEditor` if parley exposes a way to correctly set the text and update the
/// selection.
fn set_editable_text_value(world: &mut World, entity: Entity, value: &str) {
    world.resource_scope(|world, mut font_ctx: Mut<text::FontCx>| {
        world.resource_scope(|world, mut layout_ctx: Mut<text::LayoutCx>| {
            let mut entity = world.entity_mut(entity);
            let mut editable = entity.get_mut::<text::EditableText>().unwrap();
            if editable.value() == value {
                return;
            }
            let raw_len = editable.editor.raw_text().len();
            let mut driver = editable.editor.driver(&mut font_ctx.context, &mut layout_ctx.0);
            // Clamps a selection left stale by any earlier direct `set_text` (e.g. `EditableText::new`).
            driver.refresh_layout();
            if let Some(len) = std::num::NonZeroUsize::new(raw_len) {
                driver.delete_bytes_before_selection(len);
                driver.delete_bytes_after_selection(len);
            }
            driver.insert_or_replace_selection(value);
        });
    });
}

fn item_gap() -> Val {
    vh(1.5)
}

fn column_width() -> Val {
    vh(30)
}

/// Reset the menu to its defaults. Run when `MenuState::FenInput` is entered, after the menu is
/// spawned.
///
/// Reset the `FenInputMenuState` to its default, and set every position control from the state. The
/// FEN text input needs no reset: the menu is spawned with an empty input that is marked as valid,
/// with lazy validation.
fn reset_fen_input_menu(mut state: ResMut<FenInputMenuState>, mut controls: FenInputMenuControls) {
    state.reset();

    controls.set_position_controls(&state);
}

/// Return the FEN input menu on its dim layer, which lasts while the menu state is `FenInput`.
fn menu() -> impl Scene {
    bsn! {
        @super::menu_dim_layer(MenuState::FenInput)
        Children [
            @ui()
        ]
    }
}

fn ui() -> impl Scene {
    bsn! {
        #FenInputMenu
        FenInputMenu
        @feathers::containers::pane()
        Children [
            @feathers::containers::pane_body()
            Node {
                padding: UiRect::all(vh(3)),
                border_radius: {
                    feathers::rounded_corners::RoundedCorners::All.to_border_radius(12.0)
                },
            }
            Children [
                Text("Load Game")
                @text_font(FontSize::Vh(4.), GameFontWeight::Bold)
                text::LineHeight::RelativeToFont(1.)
                --
                @feathers::controls::FeathersMenuDivider
                --
                Node {
                    width: percent(100),
                    margin: { vh(2).top() },
                    display: Display::Flex,
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Stretch,
                    row_gap: vh(2),
                }
                Children [
                    @ui_row_fen()
                    --
                    @ui_row_side_to_move()
                    --
                    @ui_row_en_passant()
                    --
                    @ui_row_castle_rights()
                    --
                    @ui_row_counts()
                    --
                    @ui_row_action_buttons()
                ]
            ]
        ]
    }
}

fn ui_row_fen() -> impl Scene {
    bsn! {
        Node {
            display: Display::Flex,
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
        }
        Children [
            @feathers::display::label("FEN:")
            Node { margin: { item_gap().right() } }
            --
            FenTextInputContainer
            @feathers::controls::FeathersTextInputContainer
            Node { border: { px(1).all() } }
            feathers::theme::ThemeBorderColor({ super::tokens::theme::FEN_TEXT_INPUT_BORDER })
            Children [
                FenTextInput
                bevy::input_focus::AutoFocus
                @feathers::controls::FeathersTextInput { @visible_width: 70_f32 }
                on(on_fen_text_edit_change)
                on(on_fen_text_input_enter)
                on(on_fen_text_input_focus_lost)
            ]
        ]
    }
}

// FEN Text Input
//
// The input's value is parsed when it is committed, and the state, the position controls, and the
// value only change together. A blur commits the value. So do the radio, checkbox, file menu and
// load button handlers: see `FenInputMenuControls::commit_fen`. A commit does nothing if the value
// is the same as the last commit. Enter commits the value and then loads the game if the FEN is
// valid, which is what the load button does.
//
// - A valid commit gives the state the parsed position, rewrites the value in canonical form, and
//   syncs the position controls.
// - An invalid commit leaves the value as typed and marks the input as invalid. The state keeps the
//   position it had, and the position controls are untouched.
//
// Parsing and validation is lazy by default so that error indicators are less intrusive while
// typing. An invalid commit switches the input to live validation, where every edit that changes
// the value re-checks its validity and updates the UI accordingly. Live validation only checks the
// value and does not commit it: the state's position and the position controls stay as they are,
// and the value is not rewritten, until the next commit. A valid commit or a control edit returns
// the input to lazy validation.
//
// A FEN is only valid if its position can become a board, so a commit never gives the state a
// position that cannot be loaded. A control edit can, for example a castle right without its rook.
// The edit still applies and the value is rewritten, but the input is marked invalid, just as it is
// with an unparseable value, until a later edit or commit produces a position that can become a
// board.

/// Commit the FEN text input's value, then load the game from the state. Run when the FEN text
/// input receives a key.
///
/// Do nothing unless the key is a press of Enter. Do not load when the state is invalid after the
/// commit.
fn on_fen_text_input_enter(
    key: On<bevy::input_focus::FocusedInput<bevy::input::keyboard::KeyboardInput>>,
    mut state: ResMut<FenInputMenuState>,
    mut controls: FenInputMenuControls,
) {
    if is_enter_press(&key.input) {
        controls.commit_fen(&mut state);
        controls.try_load_game(&state);
    }
}

fn on_fen_text_input_focus_lost(
    _: On<bevy::input_focus::FocusLost>,
    mut state: ResMut<FenInputMenuState>,
    mut controls: FenInputMenuControls,
) {
    controls.commit_fen(&mut state);
}

/// Check the FEN text input's value and mark the input as valid or invalid. Run when the input
/// reports a text edit.
///
/// Do nothing unless validation is live, or when the value is the one that was checked last.
fn on_fen_text_edit_change(
    _: On<text::TextEditChange>,
    is_live_validation: Single<Has<FenTextInputLiveValidation>, With<FenTextInputContainer>>,
    mut state: ResMut<FenInputMenuState>,
    mut controls: FenInputMenuControls,
) {
    if !*is_live_validation {
        return;
    }

    let fen = controls.fen_text_input_value();
    let was_valid = state.is_checked_fen_valid();

    // `TextEditChange` also fires for cursor moves and selection changes. Those leave the value as
    // it was last checked, which leaves the state alone, so it must not mark the state as changed.
    let outcome = state.bypass_change_detection().check_fen(&fen);
    if outcome == FenOutcome::Unchanged {
        return;
    }
    state.set_changed();
    #[cfg(test)]
    controls.count_fen_parse();

    if state.is_checked_fen_valid() != was_valid {
        controls.set_fen_text_input_invalid(!state.is_checked_fen_valid());
    }
}

fn ui_row_side_to_move() -> impl Scene {
    bsn! {
        Node {
            display: Display::Flex,
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
        }
        Children [
            @feathers::display::label("Side to move:")
            Node { margin: { item_gap().right() } }
            --
            SideToMoveRadioGroup
            ui_widgets::RadioGroup
            on(ui_widgets::radio_self_update)
            on(on_side_to_move_change)
            Node {
                display: Display::Flex,
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: item_gap(),
            }
            Children [
                SideToMoveRadioButtonWhite
                @feathers::controls::FeathersRadio {
                    @caption: bsn! { Text("White") feathers::theme::ThemedText }
                }
                ui::Checked
                --
                SideToMoveRadioButtonBlack
                @feathers::controls::FeathersRadio {
                    @caption: bsn! { Text("Black") feathers::theme::ThemedText }
                }
            ]
        ]
    }
}

fn on_side_to_move_change(
    change: On<ui_widgets::ValueChange<Entity>>,
    mut state: ResMut<FenInputMenuState>,
    mut controls: FenInputMenuControls,
) {
    controls.commit_fen(&mut state);

    let selected_color =
        controls.side_to_move_button_color(change.value).unwrap_or(chess::Color::White);
    state.set_side_to_move(selected_color);
    controls.show_state(&state);
}

fn ui_row_en_passant() -> impl Scene {
    fn file_button(file: chess::File) -> impl Scene {
        let caption = EN_PASSANT_FILE_LABELS[file.to_index()];

        let on_activate = move |_: On<ui_widgets::Activate>,
                                mut state: ResMut<FenInputMenuState>,
                                mut controls: FenInputMenuControls| {
            controls.commit_fen(&mut state);

            state.set_en_passant_file(Some(file));
            controls.show_state(&state);
        };

        bsn! {
            EnPassantMenuOption(file)
            @feathers::controls::FeathersMenuItem {
                @caption: bsn! { Text(caption) feathers::theme::ThemedText }
            }
            on(on_activate)
        }
    }

    bsn! {
        Node {
            display: Display::Flex,
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
        }
        Children [
            @feathers::display::label("En Passant:")
            Node { margin: { item_gap().right() } }
            --
            EnPassantCheckbox
            @feathers::controls::FeathersCheckbox
            on(ui_widgets::checkbox_self_update)
            on(on_en_passant_checkbox_change)
            --
            EnPassantMenu
            @feathers::controls::FeathersMenu
            Visibility::Hidden
            Children [
                EnPassantMenuButton
                @feathers::controls::FeathersMenuButton {
                    @caption: bsn! { Text("File") feathers::theme::ThemedText }
                }
                Node { margin: { item_gap().left() } }
                TabIndex(-1)
                --
                EnPassantMenuPopup
                @feathers::controls::FeathersMenuPopup
                Children [
                    @file_button(chess::File::A)
                    --
                    @file_button(chess::File::B)
                    --
                    @file_button(chess::File::C)
                    --
                    @file_button(chess::File::D)
                    --
                    @file_button(chess::File::E)
                    --
                    @file_button(chess::File::F)
                    --
                    @file_button(chess::File::G)
                    --
                    @file_button(chess::File::H)
                ]
            ]
            --
            EnPassantFileLabel
            @feathers::display::label_dim("A")
            Node { margin: { item_gap().left() } }
            Visibility::Hidden
        ]
    }
}

fn on_en_passant_checkbox_change(
    change: On<ui_widgets::ValueChange<bool>>,
    mut state: ResMut<FenInputMenuState>,
    mut controls: FenInputMenuControls,
) {
    controls.commit_fen(&mut state);

    state.set_en_passant_file(change.value.then_some(chess::File::A));
    controls.show_state(&state);
}

fn ui_row_castle_rights() -> impl Scene {
    fn ui_castle_rights_section<
        K: Component + Clone + Copy + Default + Unpin,
        Q: Component + Clone + Copy + Default + Unpin,
    >(
        color: chess::Color,
        label: &str,
        kingside_marker: K,
        queenside_marker: Q,
    ) -> impl Scene {
        bsn! {
            Node {
                display: Display::Flex,
                flex_direction: FlexDirection::Column,
                width: column_width(),
                row_gap: vh(0.5),
            }
            Children [
                @feathers::display::label(label)
                --
                kingside_marker
                @feathers::controls::FeathersCheckbox {
                    @caption: bsn! { Text("Kingside (O-O)") feathers::theme::ThemedText },
                }
                ui::Checked
                on(ui_widgets::checkbox_self_update)
                on(move |change: On<ui_widgets::ValueChange<bool>>,
                         mut state: ResMut<FenInputMenuState>,
                         mut controls: FenInputMenuControls| {
                    controls.commit_fen(&mut state);

                    if change.value {
                        state.add_castle_rights(color, chess::CastleRights::KingSide);
                    } else {
                        state.remove_castle_rights(color, chess::CastleRights::KingSide);
                    }
                    controls.show_state(&state);
                })
                --
                queenside_marker
                @feathers::controls::FeathersCheckbox {
                    @caption: bsn! { Text("Queenside (O-O-O)") feathers::theme::ThemedText },
                }
                ui::Checked
                on(ui_widgets::checkbox_self_update)
                on(move |change: On<ui_widgets::ValueChange<bool>>,
                         mut state: ResMut<FenInputMenuState>,
                         mut controls: FenInputMenuControls| {
                    controls.commit_fen(&mut state);

                    if change.value {
                        state.add_castle_rights(color, chess::CastleRights::QueenSide);
                    } else {
                        state.remove_castle_rights(color, chess::CastleRights::QueenSide);
                    }
                    controls.show_state(&state);
                })
            ]
        }
    }

    bsn! {
        Node {
            display: Display::Flex,
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
        }
        Children [
            @ui_castle_rights_section(
                chess::Color::White,
                "White Castle Rights:",
                CastleRightsWhiteKingsideCheckbox,
                CastleRightsWhiteQueensideCheckbox,
            )
            --
            @ui_castle_rights_section(
                chess::Color::Black,
                "Black Castle Rights:",
                CastleRightsBlackKingsideCheckbox,
                CastleRightsBlackQueensideCheckbox,
            )
        ]
    }
}

fn ui_row_counts() -> impl Scene {
    fn width() -> Val {
        vh(10)
    }
    bsn! {
        Node {
            display: Display::Flex,
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
        }
        Children [
            Node {
                display: Display::Flex,
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                width: column_width(),
            }
            Children [
                @feathers::display::label("Halfmove Clock:")
                Node { margin: { item_gap().right() } }
                --
                HalfmoveClockNumberInput
                @feathers::controls::FeathersNumberInput
                feathers::controls::NumberInputValue::I64(state::DEFAULT_HALFMOVE_CLOCK)
                feathers::controls::NumberInputStep(MOVE_COUNT_STEP)
                feathers::controls::HardLimit::i64(0..=state::MAX_HALFMOVE_CLOCK as _)
                Node { flex_grow: 0., width: width() }
                on(on_halfmove_input_enter)
                on(on_halfmove_input_focus_lost)
                on(on_halfmove_input_drag)
            ]
            --
            Node {
                display: Display::Flex,
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                width: column_width(),
            }
            Children [
                @feathers::display::label("Fullmove Count:")
                Node { margin: { item_gap().right() } }
                --
                FullmoveCountNumberInput
                @feathers::controls::FeathersNumberInput
                feathers::controls::NumberInputValue::I64(state::DEFAULT_FULLMOVE_COUNT)
                feathers::controls::NumberInputStep(MOVE_COUNT_STEP)
                feathers::controls::HardLimit::i64(0..=state::MAX_FULLMOVE_COUNT as _)
                Node { flex_grow: 0., width: width() }
                on(on_fullmove_input_enter)
                on(on_fullmove_input_focus_lost)
                on(on_fullmove_input_drag)
            ]
        ]
    }
}

// Number Inputs
//
// Enter and a blur both finish an edit of a number input, and they do the same thing: they set the
// count from the value of the input. A value that is the state's count does nothing. Any other
// value is a control edit. The state's count may differ from the typed value, because the count is
// capped, defaulted, or normalized (`007` becomes `7`), so the number input is rewritten to show
// the state's count. The FEN text input is also rewritten to hold the new count.
//
// A number input has no invalid state. A value that is not a move count becomes the default, and a
// count over its max is capped: see `FenInputMenuState::set_halfmove_clock` and
// `FenInputMenuState::set_fullmove_count`.
//
// The Enter and blur observers read the value of the text input inside the number input, and do not
// use the widget's `ValueChange`. The widget sends none for a value that it cannot parse as an
// `i64`, which includes an empty input, and the number that it sends cannot tell `7` from `007`.
//
// A drag on a number input sets the count too, while the drag is in progress. The widget sends each
// value of a drag in a `ValueChange` that is not final, and the drag observers only act on those.
// The final `ValueChange` that ends a drag repeats its last value, and the ones that the widget
// sends on Enter and on a blur are left to the observers above. The widget keeps the value of a
// drag within the hard limit of the number input, which is the range of its count.
//
// The menu shows a count by setting the value of the number input, its `NumberInputValue`, and
// never by writing the text input inside it. The widget writes its value to that text input, and
// writes it again when a click starts an edit, so a count that is only in the text input is lost on
// the next click.
//
// The widget makes the text input inside it static after Enter, after a blur, and for a drag. A
// static text input ignores typed keys, and only a click on the number input makes it editable
// again. `keep_focused_number_input_editable` undoes that, so that a count can be typed whenever
// its number input has focus.
//
// Enter reaches a number input because the text input inside it passes on the keys that it does not
// handle.
//
// The Enter and blur observers do not commit the value of the FEN text input first. Enter and a
// blur both need the number input to have focus, and the blur of the FEN text input has committed
// the value by then. The drag observers do commit it first: a press on a number input can start a
// drag before that blur is processed.

/// The step of the move count number inputs, which sets the speed of a drag on them.
///
/// A drag moves the value of a number input by a hundredth of its step per pixel, so by one count
/// every 5 pixels.
const MOVE_COUNT_STEP: f64 = 20.0;

/// Return whether the given input is a press of the Enter key, and not a repeat from holding the
/// key down.
fn is_enter_press(input: &bevy::input::keyboard::KeyboardInput) -> bool {
    input.key_code == KeyCode::Enter && input.state.is_pressed() && !input.repeat
}

fn on_halfmove_input_enter(
    key: On<bevy::input_focus::FocusedInput<bevy::input::keyboard::KeyboardInput>>,
    mut state: ResMut<FenInputMenuState>,
    mut controls: FenInputMenuControls,
) {
    if is_enter_press(&key.input) {
        controls.commit_halfmove_clock(&mut state);
    }
}

fn on_halfmove_input_focus_lost(
    _: On<bevy::input_focus::FocusLost>,
    mut state: ResMut<FenInputMenuState>,
    mut controls: FenInputMenuControls,
) {
    controls.commit_halfmove_clock(&mut state);
}

fn on_fullmove_input_enter(
    key: On<bevy::input_focus::FocusedInput<bevy::input::keyboard::KeyboardInput>>,
    mut state: ResMut<FenInputMenuState>,
    mut controls: FenInputMenuControls,
) {
    if is_enter_press(&key.input) {
        controls.commit_fullmove_count(&mut state);
    }
}

fn on_fullmove_input_focus_lost(
    _: On<bevy::input_focus::FocusLost>,
    mut state: ResMut<FenInputMenuState>,
    mut controls: FenInputMenuControls,
) {
    controls.commit_fullmove_count(&mut state);
}

/// Set the halfmove clock to the value of a drag on its number input, and show the state. Run when
/// the number input reports a value.
///
/// Do nothing unless the value is from a drag that is in progress. Commit the value of the FEN text
/// input first. Then do nothing if the value of the drag is already the state's halfmove clock.
fn on_halfmove_input_drag(
    change: On<ui_widgets::ValueChange<i64>>,
    mut state: ResMut<FenInputMenuState>,
    mut controls: FenInputMenuControls,
) {
    if change.is_final {
        return;
    }
    controls.commit_fen(&mut state);

    // The hard limit of the number input keeps the value within the range of the halfmove clock.
    let halfmoves = change.value as u64;
    if halfmoves == u64::from(state.halfmove_clock()) {
        return;
    }
    state.set_halfmove_clock(Some(halfmoves));
    controls.show_state(&state);
}

/// Set the fullmove count to the value of a drag on its number input, and show the state. Run when
/// the number input reports a value.
///
/// Do nothing unless the value is from a drag that is in progress. Commit the value of the FEN text
/// input first. Then do nothing if the value of the drag is already the state's fullmove count.
fn on_fullmove_input_drag(
    change: On<ui_widgets::ValueChange<i64>>,
    mut state: ResMut<FenInputMenuState>,
    mut controls: FenInputMenuControls,
) {
    if change.is_final {
        return;
    }
    controls.commit_fen(&mut state);

    // The hard limit of the number input keeps the value within the range of the fullmove count.
    let fullmoves = change.value as u64;
    if fullmoves == u64::from(state.fullmove_count()) {
        return;
    }
    state.set_fullmove_count(Some(fullmoves));
    controls.show_state(&state);
}

/// Make the chevrons of every number input ignore the pointer. Run when `MenuState::FenInput` is
/// entered, after the menu is spawned.
///
/// A number input shows a chevron at each end while the pointer is over it. The chevrons lie on top
/// of the part of the number input that takes a press. A press on a chevron does not reach that
/// part, so it starts neither a drag nor an edit.
fn ignore_pointer_on_number_input_chevrons(
    q_number_inputs: Query<Entity, With<feathers::controls::FeathersNumberInput>>,
    q_children: Query<&Children>,
    q_icons: Query<&ChildOf, With<ImageNode>>,
    mut commands: Commands,
) {
    for number_input in &q_number_inputs {
        for descendant in q_children.iter_descendants(number_input) {
            // A chevron is the parent of its icon, and the only icons of a number input are those
            // of its chevrons.
            let Ok(icon_child_of) = q_icons.get(descendant) else { continue };
            commands.entity(descendant).insert(Pickable::IGNORE);
            commands.entity(icon_child_of.parent()).insert(Pickable::IGNORE);
        }
    }
}

/// Make the text input of the number input that has focus editable when it is static, so that it
/// takes typed keys.
///
/// Do nothing while a mouse button is down, which is when a drag on the number input can be in
/// progress. See `Number Inputs` for what makes the text input static.
fn keep_focused_number_input_editable(
    input_focus: Res<bevy::input_focus::InputFocus>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    q_text_inputs: Query<(&ChildOf, &text::TextReadWriteMode)>,
    q_number_inputs: Query<(), With<feathers::controls::FeathersNumberInput>>,
    mut commands: Commands,
) {
    let Some(focused) = input_focus.get() else { return };
    let Ok((child_of, mode)) = q_text_inputs.get(focused) else { return };
    if *mode != text::TextReadWriteMode::Static || !q_number_inputs.contains(child_of.parent()) {
        return;
    }
    if mouse_buttons.get_pressed().next().is_some() {
        return;
    }

    commands.entity(focused).insert(text::TextReadWriteMode::Editable);
}

fn ui_row_action_buttons() -> impl Scene {
    bsn! {
        Node {
            display: Display::Flex,
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::FlexEnd,
            align_items: AlignItems::Center,
            column_gap: vh(2),
        }
        Children [
            CancelButton
            @feathers::controls::FeathersButton {
                @caption: bsn! { Text("Cancel") feathers::theme::ThemedText }
            }
            on(on_cancel_button_activate)
            --
            LoadButton
            @super::primary_button("Load")
            on(on_load_button_activate)
        ]
    }
}

/// Disable the load button when the state is invalid, and enable it otherwise. Run when the state
/// has changed.
fn update_load_button_disabled(state: Res<FenInputMenuState>, mut controls: FenInputMenuControls) {
    let disabled = !state.is_checked_fen_valid();
    controls.set_load_button_disabled(disabled);
}

fn on_cancel_button_activate(
    _: On<ui_widgets::Activate>,
    mut next_state: ResMut<NextState<MenuState>>,
) {
    next_state.set(MenuState::Main);
}

/// Commit the FEN text input's value, then load the game from the state. Run when the load button
/// is activated.
///
/// Do not load when the state is invalid after the commit.
fn on_load_button_activate(
    _: On<ui_widgets::Activate>,
    mut state: ResMut<FenInputMenuState>,
    mut controls: FenInputMenuControls,
) {
    // A typed FEN that is invalid marks the input and disables the button instead of loading.
    controls.commit_fen(&mut state);
    controls.try_load_game(&state);
}

#[cfg(test)]
mod tests;
