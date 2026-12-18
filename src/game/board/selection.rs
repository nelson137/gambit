use std::fmt;

use bevy::prelude::*;

use crate::{
    game::{LoadGame, menu::MenuState, mouse::Dragging},
    utils::CommandsTriggerMany,
};

use super::{
    BoardState, HighlightTile, HighlightTilesMap, Hint, MovePiece, MovePieceCompleted, PiecesMap,
    Square, StartPromotion, TileCaptureHintsMap, TileMoveHintsMap,
};

pub struct SelectionPlugin;

impl Plugin for SelectionPlugin {
    fn build(&self, app: &mut App) {
        // Resources
        app.init_resource::<SelectionState>();
        // Events
        app.add_message::<MouseSelectionEvent>();
        // Observers
        app.add_observer(Select::handle);
        app.add_observer(Unselect::handle);
        app.add_observer(EnableLastMove::handle);
        app.add_observer(DisableSelectionHighlight::handle);
        app.add_observer(DisableHints::handle);
        app.add_observer(DisableLastMove::handle);
        // Observers - LoadGame
        app.add_observer(|_load_game: On<LoadGame>, mut commands: Commands| {
            commands.trigger(Unselect);
            commands.trigger(DisableLastMove);
        });
        // Observers - MovePieceCompleted
        app.add_observer(unselect_on_move_piece_completed);
        // Observers - StartPromotion
        app.add_observer(|_start_promotion: On<StartPromotion>, mut commands: Commands| {
            commands.trigger(Unselect);
        });
        // Systems
        app.add_systems(Update, handle_mouse_selection_events.run_if(in_state(MenuState::Game)));
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Resource)]
enum SelectionState {
    #[default]
    Unselected,
    SelectingDragging(Square),
    Selected(Square),
    SelectedDragging(Square),
}

#[derive(Clone, Debug)]
enum SelectionStateAction {
    ChangeSelection(Square),
    DropSelect(Square),
    Move { from_sq: Square, to_sq: Square, animate: bool },
    None,
    StartSelectedDragging(Square),
    StartSelectingDragging(Square),
    Unselect(Square),
}

impl fmt::Display for SelectionStateAction {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match *self {
            Self::ChangeSelection(sq) => f.write_fmt(format_args!("ChangeSelection(=> {sq})")),
            Self::DropSelect(sq) => f.write_fmt(format_args!("DropSelect({sq})")),
            Self::Move { from_sq, to_sq, animate } => f.write_fmt(format_args!(
                "Move({from_sq} => {to_sq}, {})",
                if animate { "anim" } else { "no_anim" }
            )),
            Self::None => f.write_str("None"),
            Self::StartSelectedDragging(sq) => {
                f.write_fmt(format_args!("StartSelectedDragging({sq})"))
            }
            Self::StartSelectingDragging(sq) => {
                f.write_fmt(format_args!("StartSelectingDragging({sq})"))
            }
            Self::Unselect(sq) => f.write_fmt(format_args!("Unselect({sq})")),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Message)]
pub enum MouseSelectionEvent {
    /// A press of the mouse on a square.
    MouseDown(Square),
    /// A release of the mouse on a square, or off the board when it holds `None`.
    MouseUp(Option<Square>),
}

impl fmt::Display for MouseSelectionEvent {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match *self {
            Self::MouseDown(sq) => f.write_fmt(format_args!("MouseDown({sq})")),
            Self::MouseUp(Some(sq)) => f.write_fmt(format_args!("MouseUp({sq})")),
            Self::MouseUp(None) => f.write_str("MouseUp(off-board)"),
        }
    }
}

fn handle_mouse_selection_events(
    mut commands: Commands,
    mut selection_state: ResMut<SelectionState>,
    pieces_map: Res<PiecesMap>,
    board_state: Res<BoardState>,
    mut message_reader: MessageReader<MouseSelectionEvent>,
) {
    for &event in message_reader.read() {
        trace!(state = ?*selection_state, %event, "Processing mouse selection");
        let action = match *selection_state {
            SelectionState::Unselected => match event {
                MouseSelectionEvent::MouseDown(square) => {
                    if pieces_map.has(square) {
                        SelectionStateAction::StartSelectingDragging(square)
                    } else {
                        SelectionStateAction::None
                    }
                }
                MouseSelectionEvent::MouseUp(_) => SelectionStateAction::None,
            },
            SelectionState::SelectingDragging(selecting_sq) => match event {
                MouseSelectionEvent::MouseDown(_) => todo!("reset previous drag target"), // TODO
                MouseSelectionEvent::MouseUp(maybe_sq) => {
                    if let Some(square) = maybe_sq
                        && board_state.move_is_valid(selecting_sq, square)
                    {
                        SelectionStateAction::Move {
                            from_sq: selecting_sq,
                            to_sq: square,
                            animate: false,
                        }
                    } else {
                        SelectionStateAction::DropSelect(selecting_sq)
                    }
                }
            },
            SelectionState::Selected(selected_sq) => match event {
                MouseSelectionEvent::MouseDown(square) => {
                    if square == selected_sq {
                        SelectionStateAction::StartSelectedDragging(selected_sq)
                    } else if board_state.move_is_valid(selected_sq, square) {
                        SelectionStateAction::Move {
                            from_sq: selected_sq,
                            to_sq: square,
                            animate: true,
                        }
                    } else if pieces_map.has(square) {
                        SelectionStateAction::ChangeSelection(square)
                    } else {
                        SelectionStateAction::Unselect(selected_sq)
                    }
                }
                MouseSelectionEvent::MouseUp(_) => SelectionStateAction::None,
            },
            SelectionState::SelectedDragging(selected_sq) => match event {
                MouseSelectionEvent::MouseDown(_) => todo!("reset previous drag target"), // TODO
                MouseSelectionEvent::MouseUp(maybe_sq) => {
                    if maybe_sq == Some(selected_sq) {
                        SelectionStateAction::Unselect(selected_sq)
                    } else if let Some(square) = maybe_sq
                        && board_state.move_is_valid(selected_sq, square)
                    {
                        SelectionStateAction::Move {
                            from_sq: selected_sq,
                            to_sq: square,
                            animate: false,
                        }
                    } else {
                        SelectionStateAction::DropSelect(selected_sq)
                    }
                }
            },
        };

        trace!(%action, "Processing mouse selection");
        match action {
            SelectionStateAction::None => {}
            SelectionStateAction::ChangeSelection(to_sq) => {
                // Start dragging piece
                let piece = pieces_map.at(to_sq);
                commands.entity(piece).insert(Dragging { original_square: to_sq });
                // Update selection & hints
                commands.trigger(Select(to_sq));
                // Set state to SelectingDragging
                *selection_state = SelectionState::SelectingDragging(to_sq);
            }
            SelectionStateAction::DropSelect(square) => {
                // Drop piece
                let piece = pieces_map.at(square);
                commands.entity(piece).remove::<Dragging>();
                // Set state to Selected
                *selection_state = SelectionState::Selected(square);
            }
            SelectionStateAction::Move { from_sq, to_sq, animate } => {
                // The move ends the drag of the piece, also when it only starts a promotion
                let piece = pieces_map.at(from_sq);
                commands.entity(piece).remove::<Dragging>();
                commands.trigger(MovePiece::new(from_sq, to_sq, None, animate));
                // Set state to Unselected
                *selection_state = SelectionState::Unselected;
            }
            SelectionStateAction::StartSelectedDragging(square) => {
                // Start dragging piece
                let piece = pieces_map.at(square);
                commands.entity(piece).insert(Dragging { original_square: square });
                // Set state to SelectedDragging
                *selection_state = SelectionState::SelectedDragging(square);
            }
            SelectionStateAction::StartSelectingDragging(square) => {
                // Start dragging piece
                let piece = pieces_map.at(square);
                commands.entity(piece).insert(Dragging { original_square: square });
                // Update selection & hints
                commands.trigger(Select(square));
                // Set state to SelectingDragging
                *selection_state = SelectionState::SelectingDragging(square);
            }
            SelectionStateAction::Unselect(square) => {
                // Drop piece
                let piece = pieces_map.at(square);
                commands.entity(piece).remove::<Dragging>();
                // Unselect square & remove hints
                commands.trigger(Unselect);
                // Set state to Unselected
                *selection_state = SelectionState::Unselected;
            }
        };
    }
}

#[derive(Component)]
#[component(storage = "SparseSet")]
struct Selected;

#[derive(Component)]
#[component(storage = "SparseSet")]
struct EnabledHint;

#[derive(Component)]
#[component(storage = "SparseSet")]
struct LastMove;

#[derive(Component)]
#[component(storage = "SparseSet")]
pub(super) struct ShowingIndicator;

impl ShowingIndicator {
    pub(super) fn on_add(add: On<Add<Self>>, mut q_vis: Query<&mut Visibility>) {
        if let Ok(mut vis) = q_vis.get_mut(add.entity) {
            *vis = Visibility::Visible;
        }
    }

    pub(super) fn on_remove(remove: On<Remove<Self>>, mut q_vis: Query<&mut Visibility>) {
        if let Ok(mut vis) = q_vis.get_mut(remove.entity) {
            *vis = Visibility::Hidden;
        }
    }
}

/// Clear the selection, and highlight the squares of the completed move as the last move.
///
/// A move that only starts a promotion is not completed, so it leaves the highlight of the last
/// move as it is.
fn unselect_on_move_piece_completed(
    move_piece_completed: On<MovePieceCompleted>,
    mut commands: Commands,
) {
    let MovePieceCompleted { from_sq, to_sq, .. } = *move_piece_completed;
    commands.trigger(Unselect);
    commands.trigger(DisableLastMove);
    commands.trigger(EnableLastMove(from_sq, to_sq));
}

/// Select the given square, in place of the square that is selected.
///
/// Highlight the square, and show a hint on every square that its piece can legally move to.
#[derive(Event, Debug)]
struct Select(Square);

impl fmt::Display for Select {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_fmt(format_args!("Select({})", self.0))
    }
}

impl Select {
    fn handle(
        select: On<Self>,
        mut commands: Commands,
        board_state: Res<BoardState>,
        highlights_map: Res<HighlightTilesMap>,
        move_hints_map: Res<TileMoveHintsMap>,
        capture_hints_map: Res<TileCaptureHintsMap>,
    ) {
        let hl_tile = highlights_map.at(select.0);
        let (move_squares, capture_squares) = board_state.calculate_valid_moves(select.0);
        let mut hints = move_hints_map.many(&move_squares);
        hints.extend(&capture_hints_map.many(&capture_squares));

        commands.trigger(Unselect);
        commands.trigger(EnableSelectionHighlight(hl_tile));
        commands.trigger_many::<EnableHint>(&hints);
    }
}

#[derive(Event, Debug)]
struct Unselect;

impl fmt::Display for Unselect {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_fmt(format_args!("{self:?}"))
    }
}

impl Unselect {
    fn handle(_unselect: On<Self>, mut commands: Commands) {
        commands.trigger(DisableSelectionHighlight);
        commands.trigger(DisableHints);
    }
}

#[derive(EntityEvent)]
pub(super) struct EnableSelectionHighlight(Entity);

impl EnableSelectionHighlight {
    pub(super) fn handle(enable_selection_highlight: On<Self>, mut commands: Commands) {
        commands.entity(enable_selection_highlight.0).insert((ShowingIndicator, Selected));
    }
}

#[derive(EntityEvent)]
pub(super) struct EnableHint(Entity);

impl From<Entity> for EnableHint {
    fn from(value: Entity) -> Self {
        Self(value)
    }
}

impl EnableHint {
    pub(super) fn handle(enable_hint: On<Self>, mut commands: Commands) {
        commands.entity(enable_hint.0).insert((ShowingIndicator, EnabledHint));
    }
}

#[derive(Event, Debug)]
struct EnableLastMove(Square, Square);

impl fmt::Display for EnableLastMove {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let Self(from_sq, to_sq) = *self;
        f.write_fmt(format_args!("UpdateLastMove({from_sq} => {to_sq})"))
    }
}

impl EnableLastMove {
    fn handle(
        enable_last_move: On<Self>,
        mut commands: Commands,
        highlights_map: Res<HighlightTilesMap>,
    ) {
        let Self(from_sq, to_sq) = *enable_last_move;
        let e1 = highlights_map.at(from_sq);
        let e2 = highlights_map.at(to_sq);
        commands.entity(e1).insert((ShowingIndicator, LastMove));
        commands.entity(e2).insert((ShowingIndicator, LastMove));
    }
}

#[derive(Event)]
struct DisableSelectionHighlight;

impl DisableSelectionHighlight {
    fn handle(
        _disable_selection_highlight: On<Self>,
        mut commands: Commands,
        q_selection: Query<(Entity, Has<LastMove>), (With<HighlightTile>, With<Selected>)>,
    ) {
        for (entity, is_last_move) in &q_selection {
            let mut entity_cmds = commands.entity(entity);
            entity_cmds.remove::<Selected>();
            if !is_last_move {
                entity_cmds.remove::<ShowingIndicator>();
            }
        }
    }
}

#[derive(Event)]
struct DisableHints;

impl DisableHints {
    fn handle(
        _disable_hints: On<Self>,
        mut commands: Commands,
        q_selected_hints: Query<Entity, (With<Hint>, With<EnabledHint>)>,
    ) {
        for entity in &q_selected_hints {
            commands.entity(entity).remove::<(ShowingIndicator, EnabledHint)>();
        }
    }
}

#[derive(Event)]
struct DisableLastMove;

impl DisableLastMove {
    fn handle(
        _disable_last_move: On<Self>,
        mut commands: Commands,
        q_last_move: Query<Entity, (With<HighlightTile>, With<LastMove>)>,
    ) {
        for entity in &q_last_move {
            commands.entity(entity).remove::<(ShowingIndicator, LastMove)>();
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::game::board::{PieceColor, PieceType, PromotingPiece, PromotionButton, parse_board};

    use super::*;

    mod utils {
        use bevy::{
            camera::NormalizedRenderTarget,
            picking::{
                backend::HitData,
                pointer::{Location, PointerId},
            },
            platform::collections::HashSet,
        };

        use crate::game::{
            board::{CaptureHint, MoveHint, PieceMeta, TilesMap},
            menu::GameMenuLogicPlugin,
            ui::GameUiPlugin,
        };

        use super::*;

        pub fn build_app() -> App {
            let mut app = App::new();
            app.add_plugins(crate::utils::GameTestPlugin)
                .add_plugins(GameMenuLogicPlugin)
                .add_plugins(GameUiPlugin)
                .add_plugins(SelectionPlugin);
            // The color wheel of the feathers plugins observes every pointer press and reads the UI
            // scale. In the game the UI plugin of Bevy adds it.
            app.init_resource::<UiScale>();
            app.update();
            app.world_mut().trigger(LoadGame::in_game_default());
            app.update();
            app
        }

        #[allow(dead_code)]
        pub trait TestAppExts {
            fn tiles_map(&self) -> &TilesMap;
            fn highlights_map(&self) -> &HighlightTilesMap;
            fn move_hints_map(&self) -> &TileMoveHintsMap;
            fn capture_hints_map(&self) -> &TileCaptureHintsMap;
            fn pieces_map(&self) -> &PiecesMap;

            fn set_state(&mut self, state: SelectionState);
            fn set_selected(&mut self, square: Square);
            fn set_hints(&mut self, squares: impl IntoIterator<Item = Square>);
            fn set_dragging_piece(&mut self, square: Square);
            fn press(&mut self, entity: Entity);

            fn entity_debug_name(&mut self, entity: Entity) -> String;

            fn assert_state(&self, expected: SelectionState);
            fn assert_piece_has_dragging(&mut self, piece: Square);
            fn assert_selected(&mut self, expected: Option<Square>);
            fn assert_move_hints(&mut self, expected: impl IntoIterator<Item = Square>);
            fn assert_capture_hints(&mut self, expected: impl IntoIterator<Item = Square>);
            fn assert_last_move(&mut self, expected: impl IntoIterator<Item = Square>);
            fn assert_piece_on_tile(&mut self, sq: Square, color: PieceColor, typ: PieceType);
        }

        impl TestAppExts for App {
            fn tiles_map(&self) -> &TilesMap {
                self.world().resource::<TilesMap>()
            }

            fn highlights_map(&self) -> &HighlightTilesMap {
                self.world().resource::<HighlightTilesMap>()
            }

            fn move_hints_map(&self) -> &TileMoveHintsMap {
                self.world().resource::<TileMoveHintsMap>()
            }

            fn capture_hints_map(&self) -> &TileCaptureHintsMap {
                self.world().resource::<TileCaptureHintsMap>()
            }

            fn pieces_map(&self) -> &PiecesMap {
                self.world().resource::<PiecesMap>()
            }

            fn set_state(&mut self, state: SelectionState) {
                *self.world_mut().resource_mut::<SelectionState>() = state;
            }

            fn set_selected(&mut self, square: Square) {
                let entity = self.highlights_map().at(square);
                self.world_mut().entity_mut(entity).insert(Selected);
            }

            fn set_hints(&mut self, squares: impl IntoIterator<Item = Square>) {
                for sq in squares.into_iter() {
                    // Test assertions don't differentiate between move hints and capture hints
                    let entity = self.move_hints_map().at(sq);
                    self.world_mut().entity_mut(entity).insert(EnabledHint);
                }
            }

            fn set_dragging_piece(&mut self, square: Square) {
                let piece = self.pieces_map().at(square);
                self.world_mut().entity_mut(piece).insert(Dragging { original_square: square });
            }

            fn press(&mut self, entity: Entity) {
                let location = Location {
                    target: NormalizedRenderTarget::None { width: 0, height: 0 },
                    position: Vec2::ZERO,
                };
                self.world_mut().trigger(PointerPress {
                    entity,
                    pointer: Pointer::new(PointerId::Mouse, location),
                    button: PointerButton::Primary,
                    hit: HitData::new(Entity::PLACEHOLDER, 0.0, None, None),
                    count: 1,
                });
            }

            fn entity_debug_name(&mut self, entity: Entity) -> String {
                let world = self.world_mut();
                let mut q = world.query::<NameOrEntity>();
                let name_or_entity = q.get(world, entity).unwrap();
                match name_or_entity.name {
                    Some(name) => format!("{entity:?} ({name})"),
                    None => format!("{entity:?}"),
                }
            }

            #[track_caller]
            fn assert_state(&self, expected: SelectionState) {
                let actual = *self.world().resource::<SelectionState>();
                assert_eq!(actual, expected);
            }

            #[track_caller]
            fn assert_piece_has_dragging(&mut self, piece: Square) {
                let expected = Some(Dragging { original_square: piece });
                let entity = self.pieces_map().at(piece);

                let actual = self.world().entity(entity).get::<Dragging>().copied();

                assert_eq!(actual, expected);
            }

            #[track_caller]
            fn assert_selected(&mut self, expected: Option<Square>) {
                if let Some(expected) = expected {
                    let entity = self.highlights_map().at(expected);
                    let is_selected = self.world().entity(entity).contains::<Selected>();
                    assert!(is_selected, "selected highlight tile entitiy");
                } else {
                    let mut q = self
                        .world_mut()
                        .query_filtered::<(), (With<HighlightTile>, With<Selected>)>();
                    let actual_count = q.iter(self.world()).count();
                    assert_eq!(actual_count, 0, "count of selected highlight tile entities");
                }
            }

            #[track_caller]
            fn assert_move_hints(&mut self, expected: impl IntoIterator<Item = Square>) {
                let move_hints_map = self.move_hints_map();

                let expected =
                    expected.into_iter().map(|sq| move_hints_map.at(sq)).collect::<HashSet<_>>();

                let mut q = self
                    .world_mut()
                    .query_filtered::<Entity, (With<MoveHint>, With<EnabledHint>)>();
                let actual = q.iter(self.world()).collect::<HashSet<_>>();

                assert_eq!(actual, expected, "enabled move hint entities");
            }

            #[track_caller]
            fn assert_capture_hints(&mut self, expected: impl IntoIterator<Item = Square>) {
                let capture_hints_map = self.capture_hints_map();

                let expected =
                    expected.into_iter().map(|sq| capture_hints_map.at(sq)).collect::<HashSet<_>>();

                let mut q = self
                    .world_mut()
                    .query_filtered::<Entity, (With<CaptureHint>, With<EnabledHint>)>();
                let actual = q.iter(self.world()).collect::<HashSet<_>>();

                assert_eq!(actual, expected, "enabled capture hint entities");
            }

            #[track_caller]
            fn assert_last_move(&mut self, expected: impl IntoIterator<Item = Square>) {
                let highlights_map = self.highlights_map();

                let expected =
                    expected.into_iter().map(|sq| highlights_map.at(sq)).collect::<HashSet<_>>();

                let mut q = self
                    .world_mut()
                    .query_filtered::<Entity, (With<HighlightTile>, With<LastMove>)>();
                let actual = q.iter(self.world()).collect::<HashSet<_>>();

                assert_eq!(expected, actual, "highlight tile entities of the last move");
            }

            #[track_caller]
            fn assert_piece_on_tile(&mut self, sq: Square, color: PieceColor, typ: PieceType) {
                let piece = self.pieces_map().at(sq);
                let tile = self.tiles_map().at(sq);
                let piece = self.world().entity(piece);
                let piece_typ = piece.get::<PieceMeta>();
                assert_eq!(
                    piece_typ,
                    Some(&PieceMeta::new(color, typ)),
                    "piece at {sq} in pieces map is not a {color} {typ}"
                );
                let piece_parent =
                    piece.get::<ChildOf>().cloned().map(|c| self.entity_debug_name(c.parent()));
                assert_eq!(
                    piece_parent,
                    Some(self.entity_debug_name(tile)),
                    "piece at {sq} in pieces map is not a child of tile {sq}"
                );
            }
        }
    }
    use utils::*;

    #[test]
    fn unselected_is_initial_state() {
        let app = build_app();

        app.assert_state(SelectionState::Unselected);
    }

    #[test]
    fn unselected_starts_dragging_on_mouse_down_on_piece() {
        let mut app = build_app();
        // The white pawn on `d4` can move to `d5` and capture on `e5`
        let board = parse_board("4k3/8/8/4p3/3P4/8/8/4K3 w - - 0 1").unwrap();
        app.world_mut().trigger(LoadGame::in_game(board));
        app.update();

        app.world_mut().write_message(MouseSelectionEvent::MouseDown(Square::D4));
        app.update();

        app.assert_state(SelectionState::SelectingDragging(Square::D4));
        app.assert_piece_has_dragging(Square::D4);
        app.assert_selected(Some(Square::D4));
        app.assert_move_hints([Square::D5]);
        app.assert_capture_hints([Square::E5]);
    }

    #[test]
    fn unselected_does_nothing_on_mouse_down_when_not_on_piece() {
        let mut app = build_app();

        app.world_mut().write_message(MouseSelectionEvent::MouseDown(Square::D4));
        app.update();

        app.assert_state(SelectionState::Unselected);
        app.assert_selected(None);
        app.assert_move_hints([]);
        app.assert_capture_hints([]);
    }

    #[test]
    fn unselected_does_nothing_on_mouse_up() {
        let mut app = build_app();

        app.world_mut().write_message(MouseSelectionEvent::MouseUp(Some(Square::A1)));
        app.update();

        app.assert_state(SelectionState::Unselected);
        app.assert_selected(None);
        app.assert_move_hints([]);
        app.assert_capture_hints([]);
    }

    #[test]
    fn selecting_dragging_makes_move_on_mouse_up_when_on_valid_move() {
        let mut app = build_app();
        app.set_state(SelectionState::SelectingDragging(Square::D2));
        app.set_selected(Square::D2);
        app.set_hints([Square::D3, Square::D4]);
        app.set_dragging_piece(Square::D2);

        app.world_mut().write_message(MouseSelectionEvent::MouseUp(Some(Square::D4)));
        app.update();

        app.assert_state(SelectionState::Unselected);
        app.assert_piece_on_tile(Square::D4, PieceColor::WHITE, PieceType::PAWN);
    }

    #[test]
    fn selecting_dragging_selects_on_mouse_up_when_not_a_move() {
        let mut app = build_app();
        app.set_state(SelectionState::SelectingDragging(Square::D2));
        app.set_selected(Square::D2);
        app.set_hints([Square::D3, Square::D4]);
        app.set_dragging_piece(Square::D2);

        app.world_mut().write_message(MouseSelectionEvent::MouseUp(Some(Square::A8)));
        app.update();

        app.assert_state(SelectionState::Selected(Square::D2));
        app.assert_piece_on_tile(Square::D2, PieceColor::WHITE, PieceType::PAWN);
        app.assert_selected(Some(Square::D2));
        app.assert_move_hints([Square::D3, Square::D4]);
        app.assert_capture_hints([]);
    }

    #[test]
    fn selecting_dragging_selects_on_mouse_up_off_the_board() {
        let mut app = build_app();
        app.set_state(SelectionState::SelectingDragging(Square::D2));
        app.set_selected(Square::D2);
        app.set_hints([Square::D3, Square::D4]);
        app.set_dragging_piece(Square::D2);

        app.world_mut().write_message(MouseSelectionEvent::MouseUp(None));
        app.update();

        app.assert_state(SelectionState::Selected(Square::D2));
        app.assert_piece_on_tile(Square::D2, PieceColor::WHITE, PieceType::PAWN);
        app.assert_selected(Some(Square::D2));
        app.assert_move_hints([Square::D3, Square::D4]);
        app.assert_capture_hints([]);
    }

    #[test]
    fn selected_starts_dragging_on_mouse_down_on_selected_tile() {
        let mut app = build_app();
        app.set_state(SelectionState::Selected(Square::D2));
        app.set_selected(Square::D2);
        app.set_hints([Square::D3, Square::D4]);

        app.world_mut().write_message(MouseSelectionEvent::MouseDown(Square::D2));
        app.update();

        app.assert_state(SelectionState::SelectedDragging(Square::D2));
        app.assert_piece_has_dragging(Square::D2);
        app.assert_selected(Some(Square::D2));
        app.assert_move_hints([Square::D3, Square::D4]);
        app.assert_capture_hints([]);
    }

    #[test]
    fn selected_makes_move_on_mouse_down_when_on_valid_move() {
        let mut app = build_app();
        app.set_state(SelectionState::Selected(Square::D2));
        app.set_selected(Square::D2);
        app.set_hints([Square::D3, Square::D4]);

        app.world_mut().write_message(MouseSelectionEvent::MouseDown(Square::D4));
        app.update();

        app.assert_state(SelectionState::Unselected);
        app.assert_piece_on_tile(Square::D4, PieceColor::WHITE, PieceType::PAWN);
    }

    #[test]
    fn selected_starts_dragging_on_mouse_down_on_different_piece() {
        let mut app = build_app();
        // The white pawn on `d4` can move to `d5` and capture on `e5`, and the white pawn on `g4`
        // can move to `g5` and capture on `h5`
        let board = parse_board("4k3/8/8/4p2p/3P2P1/8/8/4K3 w - - 0 1").unwrap();
        app.world_mut().trigger(LoadGame::in_game(board));
        app.update();
        // Select `d4`
        app.world_mut().write_message(MouseSelectionEvent::MouseDown(Square::D4));
        app.update();
        app.world_mut().write_message(MouseSelectionEvent::MouseUp(Some(Square::D4)));
        app.update();
        app.assert_state(SelectionState::Selected(Square::D4));
        app.assert_selected(Some(Square::D4));
        app.assert_move_hints([Square::D5]);
        app.assert_capture_hints([Square::E5]);

        app.world_mut().write_message(MouseSelectionEvent::MouseDown(Square::G4));
        app.update();

        app.assert_state(SelectionState::SelectingDragging(Square::G4));
        app.assert_piece_on_tile(Square::D4, PieceColor::WHITE, PieceType::PAWN);
        app.assert_piece_has_dragging(Square::G4);
        app.assert_selected(Some(Square::G4));
        app.assert_move_hints([Square::G5]);
        app.assert_capture_hints([Square::H5]);
    }

    #[test]
    fn selected_unselects_on_mouse_down_when_not_on_a_piece() {
        let mut app = build_app();
        // The white pawn on `d4` can move to `d5` and capture on `e5`
        let board = parse_board("4k3/8/8/4p3/3P4/8/8/4K3 w - - 0 1").unwrap();
        app.world_mut().trigger(LoadGame::in_game(board));
        app.update();
        // Select `d4`
        app.world_mut().write_message(MouseSelectionEvent::MouseDown(Square::D4));
        app.update();
        app.world_mut().write_message(MouseSelectionEvent::MouseUp(Some(Square::D4)));
        app.update();
        app.assert_state(SelectionState::Selected(Square::D4));
        app.assert_selected(Some(Square::D4));
        app.assert_move_hints([Square::D5]);
        app.assert_capture_hints([Square::E5]);

        app.world_mut().write_message(MouseSelectionEvent::MouseDown(Square::A1));
        app.update();

        app.assert_state(SelectionState::Unselected);
        app.assert_selected(None);
        app.assert_move_hints([]);
        app.assert_capture_hints([]);
    }

    #[test]
    fn selected_does_nothing_on_mouse_up() {
        let mut app = build_app();
        app.set_state(SelectionState::Selected(Square::D2));
        app.set_selected(Square::D2);
        app.set_hints([Square::D3, Square::D4]);

        app.world_mut().write_message(MouseSelectionEvent::MouseUp(Some(Square::A1)));
        app.update();

        app.assert_state(SelectionState::Selected(Square::D2));
        app.assert_selected(Some(Square::D2));
        app.assert_move_hints([Square::D3, Square::D4]);
        app.assert_capture_hints([]);
    }

    #[test]
    fn selected_dragging_unselects_on_mouse_up_on_selected_tile() {
        let mut app = build_app();
        app.set_state(SelectionState::SelectedDragging(Square::D2));
        app.set_selected(Square::D2);
        app.set_hints([Square::D3, Square::D4]);
        app.set_dragging_piece(Square::D2);

        app.world_mut().write_message(MouseSelectionEvent::MouseUp(Some(Square::D2)));
        app.update();

        app.assert_state(SelectionState::Unselected);
        app.assert_piece_on_tile(Square::D2, PieceColor::WHITE, PieceType::PAWN);
        app.assert_selected(None);
        app.assert_move_hints([]);
        app.assert_capture_hints([]);
    }

    #[test]
    fn selected_dragging_makes_move_on_mouse_up_when_on_valid_move() {
        let mut app = build_app();
        app.set_state(SelectionState::SelectedDragging(Square::D2));
        app.set_selected(Square::D2);
        app.set_hints([Square::D3, Square::D4]);
        app.set_dragging_piece(Square::D2);

        app.world_mut().write_message(MouseSelectionEvent::MouseUp(Some(Square::D4)));
        app.update();

        app.assert_state(SelectionState::Unselected);
        app.assert_piece_on_tile(Square::D4, PieceColor::WHITE, PieceType::PAWN);
    }

    #[test]
    fn selected_dragging_reselects_on_mouse_up_when_not_a_move() {
        let mut app = build_app();
        app.set_state(SelectionState::SelectedDragging(Square::D2));
        app.set_selected(Square::D2);
        app.set_hints([Square::D3, Square::D4]);
        app.set_dragging_piece(Square::D2);

        app.world_mut().write_message(MouseSelectionEvent::MouseUp(Some(Square::A8)));
        app.update();

        app.assert_state(SelectionState::Selected(Square::D2));
        app.assert_piece_on_tile(Square::D2, PieceColor::WHITE, PieceType::PAWN);
        app.assert_selected(Some(Square::D2));
        app.assert_move_hints([Square::D3, Square::D4]);
        app.assert_capture_hints([]);
    }

    #[test]
    fn selected_dragging_reselects_on_mouse_up_off_the_board() {
        let mut app = build_app();
        app.set_state(SelectionState::SelectedDragging(Square::D2));
        app.set_selected(Square::D2);
        app.set_hints([Square::D3, Square::D4]);
        app.set_dragging_piece(Square::D2);

        app.world_mut().write_message(MouseSelectionEvent::MouseUp(None));
        app.update();

        app.assert_state(SelectionState::Selected(Square::D2));
        app.assert_piece_on_tile(Square::D2, PieceColor::WHITE, PieceType::PAWN);
        app.assert_selected(Some(Square::D2));
        app.assert_move_hints([Square::D3, Square::D4]);
        app.assert_capture_hints([]);
    }

    #[test]
    fn dragging_removed_on_piece_move() {
        // Bug reproduction:
        // - Start with a default board
        // - `a3`
        // - `a6`
        // - Start dragging `a3` to move it to `a4` but it isn't reparented to the drag container

        let mut app = build_app();

        // `a3`
        app.world_mut().write_message(MouseSelectionEvent::MouseDown(Square::A2));
        app.update();
        app.assert_piece_has_dragging(Square::A2);
        app.world_mut().write_message(MouseSelectionEvent::MouseUp(Some(Square::A3)));
        app.update();
        app.assert_piece_on_tile(Square::A3, PieceColor::WHITE, PieceType::PAWN);

        // `a6`
        app.world_mut().write_message(MouseSelectionEvent::MouseDown(Square::A7));
        app.update();
        app.assert_piece_has_dragging(Square::A7);
        app.world_mut().write_message(MouseSelectionEvent::MouseUp(Some(Square::A6)));
        app.update();
        app.assert_piece_on_tile(Square::A6, PieceColor::BLACK, PieceType::PAWN);

        // Start dragging `a3`
        app.world_mut().write_message(MouseSelectionEvent::MouseDown(Square::A3));
        app.update();
        app.assert_piece_has_dragging(Square::A3);
    }

    #[test]
    fn dragging_removed_on_move_by_drag() {
        let mut app = build_app();
        app.world_mut().write_message(MouseSelectionEvent::MouseDown(Square::A2));
        app.update();
        app.assert_piece_has_dragging(Square::A2);

        app.world_mut().write_message(MouseSelectionEvent::MouseUp(Some(Square::A3)));
        app.update();

        let pawn = app.pieces_map().at(Square::A3);
        assert_eq!(None, app.world().entity(pawn).get::<Dragging>());
    }

    #[test]
    fn dragging_removed_on_move_that_starts_promotion() {
        // Bug reproduction:
        // - Start with a white pawn on `a7`
        // - Drag it to `a8`, which starts the promotion
        // - The pawn is still dragging, so the cursor stays on the grabbing cursor

        let mut app = build_app();
        let board = parse_board("8/P7/8/8/8/8/8/k6K w - - 0 1").unwrap();
        app.world_mut().trigger(LoadGame::in_game(board));
        app.update();

        app.world_mut().write_message(MouseSelectionEvent::MouseDown(Square::A7));
        app.update();
        app.assert_piece_has_dragging(Square::A7);
        app.world_mut().write_message(MouseSelectionEvent::MouseUp(Some(Square::A8)));
        app.update();

        let pawn = app.pieces_map().at(Square::A7);
        assert!(app.world().entity(pawn).contains::<PromotingPiece>());
        assert_eq!(None, app.world().entity(pawn).get::<Dragging>());
    }

    #[test]
    fn selection_cleared_on_piece_move() {
        let mut app = build_app();
        app.world_mut().write_message(MouseSelectionEvent::MouseDown(Square::D2));
        app.update();
        app.assert_selected(Some(Square::D2));
        app.assert_move_hints([Square::D3, Square::D4]);

        app.world_mut().write_message(MouseSelectionEvent::MouseUp(Some(Square::D4)));
        app.update();

        app.assert_selected(None);
        app.assert_move_hints([]);
    }

    #[test]
    fn last_move_highlighted_on_piece_move() {
        let mut app = build_app();
        // The moves to make, in order.
        let moves = [(Square::D2, Square::D4), (Square::D7, Square::D5)];

        for (from_sq, to_sq) in moves {
            app.world_mut().write_message(MouseSelectionEvent::MouseDown(from_sq));
            app.update();
            app.world_mut().write_message(MouseSelectionEvent::MouseUp(Some(to_sq)));
            app.update();

            // Only the squares of the move that was made last are highlighted.
            app.assert_last_move([from_sq, to_sq]);
        }
    }

    #[test]
    fn selection_cleared_on_move_that_starts_promotion() {
        let mut app = build_app();
        let board = parse_board("8/P7/8/8/8/8/8/k6K w - - 0 1").unwrap();
        app.world_mut().trigger(LoadGame::in_game(board));
        app.update();
        app.world_mut().write_message(MouseSelectionEvent::MouseDown(Square::A7));
        app.update();
        app.assert_selected(Some(Square::A7));
        app.assert_move_hints([Square::A8]);

        app.world_mut().write_message(MouseSelectionEvent::MouseUp(Some(Square::A8)));
        app.update();

        app.assert_selected(None);
        app.assert_move_hints([]);
    }

    #[test]
    fn last_move_kept_on_cancelled_promotion() {
        // Bug reproduction:
        // - Start with a white pawn on `a7`, and black to move
        // - `Kb2`
        // - Drag the pawn to `a8`, which starts the promotion
        // - Cancel the promotion
        // - `a7` and `a8` are highlighted as the last move, although the pawn has not moved

        let mut app = build_app();
        let board = parse_board("8/P7/8/8/8/8/8/k6K b - - 0 1").unwrap();
        app.world_mut().trigger(LoadGame::in_game(board));
        app.update();
        // `Kb2`
        app.world_mut().write_message(MouseSelectionEvent::MouseDown(Square::A1));
        app.update();
        app.world_mut().write_message(MouseSelectionEvent::MouseUp(Some(Square::B2)));
        app.update();
        // Start the promotion
        app.world_mut().write_message(MouseSelectionEvent::MouseDown(Square::A7));
        app.update();
        app.world_mut().write_message(MouseSelectionEvent::MouseUp(Some(Square::A8)));
        app.update();

        // A press that is not on a promotion button cancels the promotion
        let tile = app.tiles_map().at(Square::H8);
        app.press(tile);
        app.update();

        let pawn = app.pieces_map().at(Square::A7);
        assert!(!app.world().entity(pawn).contains::<PromotingPiece>());
        app.assert_last_move([Square::A1, Square::B2]);
    }

    #[test]
    fn last_move_highlighted_on_finished_promotion() {
        let mut app = build_app();
        let board = parse_board("8/P7/8/8/8/8/8/k6K w - - 0 1").unwrap();
        app.world_mut().trigger(LoadGame::in_game(board));
        app.update();
        // Start the promotion
        app.world_mut().write_message(MouseSelectionEvent::MouseDown(Square::A7));
        app.update();
        app.world_mut().write_message(MouseSelectionEvent::MouseUp(Some(Square::A8)));
        app.update();

        // A press on any promotion button promotes the pawn
        let world = app.world_mut();
        let mut q_buttons = world.query_filtered::<Entity, With<PromotionButton>>();
        let button = q_buttons.iter(world).next().unwrap();
        app.press(button);
        app.update();

        assert!(app.pieces_map().has(Square::A8));
        app.assert_last_move([Square::A7, Square::A8]);
    }
}
