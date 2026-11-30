use bevy::{prelude::*, ui::UiSystems};

pub use self::{
    captures::*, highlight_tile::*, hints::*, icons::*, moves::*, pieces::*, promoter::*,
    selection::*, square::*, state::*, tile::*, ui::*,
};

mod captures;
mod highlight_tile;
mod hints;
mod icons;
mod moves;
mod pieces;
mod promoter;
mod selection;
mod square;
mod state;
mod tile;
mod ui;

#[derive(Debug)]
pub struct BoardPlugin;

impl Plugin for BoardPlugin {
    fn build(&self, app: &mut App) {
        // Resources
        app.init_resource::<TilesMap>();
        app.init_resource::<HighlightTilesMap>();
        app.init_resource::<TileHintsMap>();
        app.init_resource::<PiecesMap>();
        app.init_resource::<GameStatus>();
        app.init_resource::<BoardState>();
        // Observers
        app.add_observer(Tile::on_add);
        app.add_observer(Tile::on_remove);
        app.add_observer(HighlightTile::on_add);
        app.add_observer(HighlightTile::on_remove);
        app.add_observer(Hint::on_add);
        app.add_observer(Hint::on_remove);
        app.add_observer(set_board_on_load_game);
        app.add_observer(spawn_pieces_on_load_game);
        app.add_observer(ShowEndGameIcon::handle);
        app.add_observer(ShowCheckmateIcons::handle);
        app.add_observer(ShowDrawIcons::handle);
        app.add_observer(hide_end_game_icons_on_load_game);
        // Systems
        app.add_systems(Startup, (promoters.spawn(), end_game_icons));
        app.add_systems(PostUpdate, end_game_icon_size.before(UiSystems::Layout));
    }
}
