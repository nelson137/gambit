use std::ops::{Index, IndexMut};

use bevy::prelude::*;

use crate::game::{
    LoadGame,
    board::{PieceColor, PieceType},
};

use super::{BoardPlugin, PieceMeta, PromotedPawn};

#[derive(Debug)]
pub struct CapturePlugin;

impl Plugin for CapturePlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<BoardPlugin>() {
            panic!("Attempted to add plugin without required dependency: {BoardPlugin:?}");
        }

        // Resources
        app.init_resource::<CaptureState>();
        // Observers
        app.add_observer(load_capture_state);
    }
}

pub const CAPTURABLE_PIECES: [PieceType; chess::NUM_PIECES - 1] =
    [PieceType::PAWN, PieceType::KNIGHT, PieceType::BISHOP, PieceType::ROOK, PieceType::QUEEN];

/// The captures of both players.
///
/// The captures are indexed by the color of the player who made them, then by the type of the
/// captured pieces.
#[derive(Resource, Default, Deref, DerefMut)]
pub struct CaptureState([ColorCaptureState; 2]);

impl CaptureState {
    pub fn get_advantage(&self) -> Option<(PieceColor, u8)> {
        match self[PieceColor::WHITE].score as i16 - self[PieceColor::BLACK].score as i16 {
            adv if adv > 0 => Some((PieceColor::WHITE, adv as u8)),
            adv if adv < 0 => Some((PieceColor::BLACK, -adv as u8)),
            _ => None,
        }
    }

    pub fn patch(&mut self, update: CapStateUpdate) {
        let color_caps = &mut self[update.color];
        color_caps[update.typ].patch(update.patch);
        color_caps.score =
            CAPTURABLE_PIECES.into_iter().map(|typ| typ.value() * color_caps[typ].count).sum();
    }

    #[cfg(debug_assertions)]
    #[allow(dead_code)]
    pub fn log_counts(&self) {
        fn log(color: &str, caps: &ColorCaptureState) {
            info!(
                pawns = caps[PieceType::PAWN].count,
                bishops = caps[PieceType::BISHOP].count,
                knights = caps[PieceType::KNIGHT].count,
                rooks = caps[PieceType::ROOK].count,
                queens = caps[PieceType::QUEEN].count,
                "{color} :"
            );
        }
        info!("");
        info!("================== Capture Counts ==================");
        log("White", &self[PieceColor::WHITE]);
        log("Black", &self[PieceColor::BLACK]);
    }
}

impl Index<PieceColor> for CaptureState {
    type Output = ColorCaptureState;

    fn index(&self, index: PieceColor) -> &Self::Output {
        self.0.index(index.0 as usize)
    }
}

impl IndexMut<PieceColor> for CaptureState {
    fn index_mut(&mut self, index: PieceColor) -> &mut Self::Output {
        self.0.index_mut(index.0 as usize)
    }
}

/// The captures of one player, indexed by the type of the captured pieces.
#[derive(Clone, Default, Deref, DerefMut)]
pub struct ColorCaptureState {
    /// The captures of each capturable piece type.
    #[deref]
    piece_captures: [PieceCaptureState; CAPTURABLE_PIECES.len()],
    /// The sum of the values of the captured pieces.
    score: u8,
}

impl Index<PieceType> for ColorCaptureState {
    type Output = PieceCaptureState;

    fn index(&self, index: PieceType) -> &Self::Output {
        self.piece_captures.index(index.0 as usize)
    }
}

impl IndexMut<PieceType> for ColorCaptureState {
    fn index_mut(&mut self, index: PieceType) -> &mut Self::Output {
        self.piece_captures.index_mut(index.0 as usize)
    }
}

/// The captures of one piece type by one player.
#[derive(Clone, Default)]
pub struct PieceCaptureState {
    /// The count of the captured pieces.
    pub count: u8,
}

impl PieceCaptureState {
    /// Apply the given patch to the count.
    fn patch(&mut self, patch: CapStatePatch) {
        match patch {
            CapStatePatch::Increment => self.count += 1,
            CapStatePatch::Set(count) => self.count = count,
        }
    }
}

fn load_capture_state(load_game: On<LoadGame>, mut commands: Commands) {
    let board = &load_game.board;
    let kings_bb = board.pieces(chess::Piece::King);

    for color in chess::ALL_COLORS {
        let opponent_pieces_bb = *board.color_combined(!color) & !kings_bb;
        let color = PieceColor(color);

        for typ in CAPTURABLE_PIECES {
            let opponent_pieces_of_type = opponent_pieces_bb & *board.pieces(typ.into());
            let captured_count = typ.num_pieces() - opponent_pieces_of_type.popcnt() as u8;
            let patch = CapStatePatch::Set(captured_count);
            commands.queue(CapStateUpdate::new(color, typ, patch));
        }
    }
}

/// Change the count of the pieces of one type that a player has captured.
#[derive(Clone, Copy, Debug)]
pub struct CapStateUpdate {
    /// The color of the player who made the captures.
    color: PieceColor,
    /// The type of the captured pieces.
    typ: PieceType,
    /// The change to the count.
    patch: CapStatePatch,
}

impl CapStateUpdate {
    pub fn new(color: PieceColor, typ: PieceType, patch: CapStatePatch) -> Self {
        Self { color, typ, patch }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum CapStatePatch {
    Increment,
    Set(u8),
}

impl Command for CapStateUpdate {
    type Out = ();

    fn apply(self, world: &mut World) -> Self::Out {
        trace!(side = ?self.color, typ = ?self.typ, action = ?self.patch, "Update capture state");

        world.resource_mut::<CaptureState>().patch(self);
    }
}

#[derive(EntityEvent)]
pub struct Captured(pub Entity);

pub fn on_piece_captured(
    captured: On<Captured>,
    mut commands: Commands,
    mut q_data: Query<(&PieceMeta, Has<PromotedPawn>, &mut Visibility)>,
) {
    let Ok((&PieceMeta { mut color, typ }, is_promoted_pawn, mut vis)) = q_data.get_mut(captured.0)
    else {
        return;
    };
    trace!(?color, ?typ, is_promoted_pawn, "Capture piece");

    // A promoted pawn is captured as the pawn that it started as
    let typ = if is_promoted_pawn { PieceType::PAWN } else { typ };

    *vis = Visibility::Hidden;

    // The count needs to be updated for the player who performed the capture, i.e. the one whose
    // color is the opposite of that of the captured piece.
    color = !color;

    commands.queue(CapStateUpdate::new(color, typ, CapStatePatch::Increment));
}

#[cfg(test)]
mod tests {
    use crate::{
        game::{
            board::{MovePiece, PiecesMap, Square},
            menu::test::TestMenuStateInGamePlugin,
            ui::GameUiPlugin,
        },
        utils::GameTestPlugin,
    };

    use super::*;

    #[test]
    fn captured_promoted_piece_counts_as_pawn() {
        // White has already lost its queen, and Black captures the queen that White promotes to.
        let mut app = App::new();
        app.add_plugins(GameTestPlugin);
        app.add_plugins(TestMenuStateInGamePlugin);
        app.add_plugins(GameUiPlugin);
        app.update();
        let board = "1r5k/P7/8/8/8/8/8/7K w - - 0 1".parse().unwrap();
        app.world_mut().trigger(LoadGame::in_game(board, 0, 1));
        app.update();
        let pawn = app.world().resource::<PiecesMap>().at(Square::A7);
        let rook = app.world().resource::<PiecesMap>().at(Square::B8);
        let promotion = Some(PieceType::QUEEN);
        app.world_mut().trigger(MovePiece::new(pawn, Square::A7, Square::A8, promotion, false));
        app.update();

        app.world_mut().trigger(MovePiece::new(rook, Square::B8, Square::A8, None, false));

        app.update();

        let captures = &app.world().resource::<CaptureState>()[PieceColor::BLACK];
        assert_eq!(8, captures[PieceType::PAWN].count);
        assert_eq!(1, captures[PieceType::QUEEN].count);
    }
}
