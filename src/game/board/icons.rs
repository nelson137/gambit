use bevy::prelude::*;
use shakmaty::{File, Rank};

use crate::{
    assets::embedded_asset_path,
    game::{LoadGame, consts::z},
};

use super::{BoardState, PieceColor, Square, Tile, TilesMap};

#[derive(Component, Clone, Copy, Default)]
#[require(Visibility::Hidden, GlobalZIndex(z::G_END_GAME_ICONS))]
pub(super) enum EndGameIcon {
    #[default]
    Winner,
    LoserBlack,
    LoserWhite,
    DrawBlack,
    DrawWhite,
}

trait PieceColorToLoserIcon {
    fn to_loser_icon(self) -> EndGameIcon;
}

impl PieceColorToLoserIcon for PieceColor {
    fn to_loser_icon(self) -> EndGameIcon {
        match self {
            Self::BLACK => EndGameIcon::LoserBlack,
            Self::WHITE => EndGameIcon::LoserWhite,
        }
    }
}

#[derive(Resource)]
pub(super) struct EndGameIcons {
    winner: Entity,
    loser_black: Entity,
    loser_white: Entity,
    draw_black: Entity,
    draw_white: Entity,
}

impl EndGameIcons {
    fn entity(&self, icon: EndGameIcon) -> Entity {
        match icon {
            EndGameIcon::Winner => self.winner,
            EndGameIcon::LoserBlack => self.loser_black,
            EndGameIcon::LoserWhite => self.loser_white,
            EndGameIcon::DrawBlack => self.draw_black,
            EndGameIcon::DrawWhite => self.draw_white,
        }
    }
}

pub(super) fn end_game_icons(mut commands: Commands) {
    let winner = commands
        .spawn_scene(bsn! {
            #WinnerIcon
            EndGameIcon::Winner
            ImageNode { image: embedded_asset_path!("images/checkmate/winner.png") }
        })
        .id();

    let loser_black = commands
        .spawn_scene(bsn! {
            #BlackLoserIcon
            EndGameIcon::LoserBlack
            ImageNode { image: embedded_asset_path!("images/checkmate/loser-black.png") }
        })
        .id();

    let loser_white = commands
        .spawn_scene(bsn! {
            #WhiteLoserIcon
            EndGameIcon::LoserWhite
            ImageNode { image: embedded_asset_path!("images/checkmate/loser-white.png") }
        })
        .id();

    let draw_black = commands
        .spawn_scene(bsn! {
            #BlackDrawIcon
            EndGameIcon::DrawBlack
            ImageNode { image: embedded_asset_path!("images/draw/draw-black.png") }
        })
        .id();

    let draw_white = commands
        .spawn_scene(bsn! {
            #WhiteDrawIcon
            EndGameIcon::DrawWhite
            ImageNode { image: embedded_asset_path!("images/draw/draw-white.png") }
        })
        .id();

    commands.insert_resource(EndGameIcons {
        winner,
        loser_black,
        loser_white,
        draw_black,
        draw_white,
    });
}

#[derive(Event, Debug)]
pub struct ShowCheckmateIcons;

impl ShowCheckmateIcons {
    pub(super) fn handle(
        _show_checkmate_icons: On<Self>,
        mut commands: Commands,
        board_state: Res<BoardState>,
    ) {
        let loser_color = board_state.side_to_move();
        let loser_square = board_state.king_square(loser_color);

        let winner_color = !loser_color;
        let winner_square = board_state.king_square(winner_color);

        trace!(%winner_square, %loser_square, "Show checkmate icons");

        commands.trigger(ShowEndGameIcon::new(loser_color.to_loser_icon(), loser_square));
        commands.trigger(ShowEndGameIcon::new(EndGameIcon::Winner, winner_square));
    }
}

#[derive(Event)]
pub struct ShowDrawIcons;

impl ShowDrawIcons {
    pub(super) fn handle(
        _show_draw_icons: On<Self>,
        mut commands: Commands,
        board_state: Res<BoardState>,
    ) {
        let black_square = board_state.king_square(PieceColor::BLACK);
        let white_square = board_state.king_square(PieceColor::WHITE);

        trace!(%white_square, %black_square, "Show draw icons");

        commands.trigger(ShowEndGameIcon::new(EndGameIcon::DrawBlack, black_square));
        commands.trigger(ShowEndGameIcon::new(EndGameIcon::DrawWhite, white_square));
    }
}

#[derive(Event, Clone, Copy)]
pub(super) struct ShowEndGameIcon {
    icon: EndGameIcon,
    square: Square,
}

impl ShowEndGameIcon {
    fn new(icon: EndGameIcon, square: Square) -> Self {
        Self { icon, square }
    }

    pub(super) fn handle(
        show_end_game_icons: On<Self>,
        mut commands: Commands,
        tiles_map: Res<TilesMap>,
        end_game_icons: Res<EndGameIcons>,
        mut q_icon: Query<(&mut Visibility, &mut Node)>,
    ) {
        let Self { icon, square } = *show_end_game_icons;
        let tile_entity = tiles_map.at(square);
        let icon_entity = end_game_icons.entity(icon);

        commands.entity(icon_entity).insert(ChildOf(tile_entity));

        let Ok((mut vis, mut node)) = q_icon.get_mut(icon_entity) else { return };

        *vis = Visibility::Visible;

        node.top = percent(if square.get_rank() == Rank::Eighth { 3.0 } else { -14.0 });
        node.left = percent(if square.get_file() == File::H { 57.0 } else { 74.0 });
    }
}

pub(super) fn end_game_icon_size(
    q_tiles: Query<&ComputedNode, With<Tile>>,
    mut q_end_game_icons: Query<&mut Node, With<EndGameIcon>>,
) {
    let Some(tile_computed_node) = q_tiles.iter().next() else { return };
    let tile_size = tile_computed_node.size().x * tile_computed_node.inverse_scale_factor();
    let icon_size = px(tile_size * 0.4);
    for mut node in &mut q_end_game_icons {
        node.width = icon_size;
        node.height = icon_size;
    }
}

pub(super) fn hide_end_game_icons_on_load_game(
    _load_game: On<LoadGame>,
    mut q_end_game_icons: Query<&mut Visibility, With<EndGameIcon>>,
) {
    q_end_game_icons.iter_mut().for_each(|mut vis| *vis = Visibility::Hidden);
}
