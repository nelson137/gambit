use bevy::{
    asset::{embedded_path, io::embedded::EmbeddedAssetRegistry},
    prelude::*,
};

/// Expand to the asset path of the embedded asset at the given path, which is relative to the
/// `assets` directory.
macro_rules! embedded_asset_path {
    ($asset_path:expr) => {
        concat!("embedded://gambit/assets/", $asset_path)
    };
}
pub(crate) use embedded_asset_path;

macro_rules! asset_data {
    ($asset_path:literal) => {
        (
            embedded_path!(concat!("assets/", $asset_path)),
            include_bytes!(concat!("../assets/", $asset_path)).as_slice(),
        )
    };
}

pub struct GameAssetsPlugin;

impl Plugin for GameAssetsPlugin {
    fn build(&self, app: &mut App) {
        let embedded = app.world_mut().resource_mut::<EmbeddedAssetRegistry>();

        for (virtual_path, bytes) in [
            asset_data!("fonts/Montserrat.ttf"),
            asset_data!("images/captures/black-bishops-1.png"),
            asset_data!("images/captures/black-bishops-2.png"),
            asset_data!("images/captures/black-knights-1.png"),
            asset_data!("images/captures/black-knights-2.png"),
            asset_data!("images/captures/black-pawns-1.png"),
            asset_data!("images/captures/black-pawns-2.png"),
            asset_data!("images/captures/black-pawns-3.png"),
            asset_data!("images/captures/black-pawns-4.png"),
            asset_data!("images/captures/black-pawns-5.png"),
            asset_data!("images/captures/black-pawns-6.png"),
            asset_data!("images/captures/black-pawns-7.png"),
            asset_data!("images/captures/black-pawns-8.png"),
            asset_data!("images/captures/black-queen.png"),
            asset_data!("images/captures/black-rooks-1.png"),
            asset_data!("images/captures/black-rooks-2.png"),
            asset_data!("images/captures/white-bishops-1.png"),
            asset_data!("images/captures/white-bishops-2.png"),
            asset_data!("images/captures/white-knights-1.png"),
            asset_data!("images/captures/white-knights-2.png"),
            asset_data!("images/captures/white-pawns-1.png"),
            asset_data!("images/captures/white-pawns-2.png"),
            asset_data!("images/captures/white-pawns-3.png"),
            asset_data!("images/captures/white-pawns-4.png"),
            asset_data!("images/captures/white-pawns-5.png"),
            asset_data!("images/captures/white-pawns-6.png"),
            asset_data!("images/captures/white-pawns-7.png"),
            asset_data!("images/captures/white-pawns-8.png"),
            asset_data!("images/captures/white-queen.png"),
            asset_data!("images/captures/white-rooks-1.png"),
            asset_data!("images/captures/white-rooks-2.png"),
            asset_data!("images/checkmate/loser-black.png"),
            asset_data!("images/checkmate/loser-white.png"),
            asset_data!("images/checkmate/winner.png"),
            asset_data!("images/draw/draw-black.png"),
            asset_data!("images/draw/draw-white.png"),
            asset_data!("images/hints/capture.png"),
            asset_data!("images/hints/move.png"),
            asset_data!("images/pieces/black-bishop.png"),
            asset_data!("images/pieces/black-king.png"),
            asset_data!("images/pieces/black-knight.png"),
            asset_data!("images/pieces/black-pawn.png"),
            asset_data!("images/pieces/black-queen.png"),
            asset_data!("images/pieces/black-rook.png"),
            asset_data!("images/pieces/white-bishop.png"),
            asset_data!("images/pieces/white-king.png"),
            asset_data!("images/pieces/white-knight.png"),
            asset_data!("images/pieces/white-pawn.png"),
            asset_data!("images/pieces/white-queen.png"),
            asset_data!("images/pieces/white-rook.png"),
            asset_data!("images/profiles/black.png"),
            asset_data!("images/profiles/white.png"),
        ] {
            embedded.insert_asset(Default::default(), &virtual_path, bytes);
        }
    }
}
