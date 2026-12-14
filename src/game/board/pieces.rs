use std::{
    collections::{HashMap, hash_map::Entry},
    fmt,
    ops::Not,
};

use bevy::{picking::cursor::EntityCursor, prelude::*, window::SystemCursorIcon};
use shakmaty::{Rank, Role};

use crate::{
    assets::embedded_asset_path,
    game::{LoadGame, consts::z},
};

use super::{ChessBoardExts, TilesMap, square::Square};

macro_rules! asset_path {
    ($color:literal, $type:literal) => {
        embedded_asset_path!(concat!("images/pieces/", $color, "-", $type, ".png"))
    };
}

#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
#[require(ZIndex(z::PIECE))]
pub struct PieceMeta {
    pub color: PieceColor,
    pub typ: PieceType,
}

impl PieceMeta {
    pub fn new(color: PieceColor, typ: PieceType) -> Self {
        Self { color, typ }
    }

    pub fn asset_path(self) -> &'static str {
        match (self.color, self.typ) {
            (PieceColor::BLACK, PieceType::BISHOP) => asset_path!("black", "bishop"),
            (PieceColor::BLACK, PieceType::KING) => asset_path!("black", "king"),
            (PieceColor::BLACK, PieceType::KNIGHT) => asset_path!("black", "knight"),
            (PieceColor::BLACK, PieceType::PAWN) => asset_path!("black", "pawn"),
            (PieceColor::BLACK, PieceType::QUEEN) => asset_path!("black", "queen"),
            (PieceColor::BLACK, PieceType::ROOK) => asset_path!("black", "rook"),
            (PieceColor::WHITE, PieceType::BISHOP) => asset_path!("white", "bishop"),
            (PieceColor::WHITE, PieceType::KING) => asset_path!("white", "king"),
            (PieceColor::WHITE, PieceType::KNIGHT) => asset_path!("white", "knight"),
            (PieceColor::WHITE, PieceType::PAWN) => asset_path!("white", "pawn"),
            (PieceColor::WHITE, PieceType::QUEEN) => asset_path!("white", "queen"),
            (PieceColor::WHITE, PieceType::ROOK) => asset_path!("white", "rook"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PieceColor(pub shakmaty::Color);

impl Default for PieceColor {
    fn default() -> Self {
        Self(shakmaty::Color::White)
    }
}

impl From<shakmaty::Color> for PieceColor {
    fn from(color: shakmaty::Color) -> Self {
        Self(color)
    }
}

impl From<PieceColor> for shakmaty::Color {
    fn from(color: PieceColor) -> Self {
        color.0
    }
}

impl Not for PieceColor {
    type Output = Self;

    fn not(self) -> Self::Output {
        Self(self.0.not())
    }
}

impl PartialEq<shakmaty::Color> for PieceColor {
    fn eq(&self, other: &shakmaty::Color) -> bool {
        self.0.eq(other)
    }
}

impl PartialEq<PieceColor> for shakmaty::Color {
    fn eq(&self, other: &PieceColor) -> bool {
        self.eq(&other.0)
    }
}

impl fmt::Debug for PieceColor {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Debug::fmt(&self.0, f)
    }
}

impl fmt::Display for PieceColor {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Debug::fmt(&self.0, f)
    }
}

impl PieceColor {
    pub const BLACK: Self = Self(shakmaty::Color::Black);
    pub const WHITE: Self = Self(shakmaty::Color::White);

    pub fn to_my_backrank(self) -> Rank {
        self.0.backrank()
    }

    pub fn to_their_backrank(self) -> Rank {
        (!self.0).backrank()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PieceType(pub Role);

impl Default for PieceType {
    fn default() -> Self {
        Self(Role::Pawn)
    }
}

impl From<Role> for PieceType {
    fn from(typ: Role) -> Self {
        Self(typ)
    }
}

impl From<PieceType> for Role {
    fn from(typ: PieceType) -> Self {
        typ.0
    }
}

impl PartialEq<Role> for PieceType {
    fn eq(&self, other: &Role) -> bool {
        self.0.eq(other)
    }
}

impl PartialEq<PieceType> for Role {
    fn eq(&self, other: &PieceType) -> bool {
        self.eq(&other.0)
    }
}

impl fmt::Debug for PieceType {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Debug::fmt(&self.0, f)
    }
}

impl fmt::Display for PieceType {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Debug::fmt(&self.0, f)
    }
}

impl PieceType {
    pub const PAWN: Self = Self(Role::Pawn);
    pub const BISHOP: Self = Self(Role::Bishop);
    pub const KNIGHT: Self = Self(Role::Knight);
    pub const ROOK: Self = Self(Role::Rook);
    pub const QUEEN: Self = Self(Role::Queen);
    pub const KING: Self = Self(Role::King);

    /// Return the index of the piece type in the order pawn, knight, bishop, rook, queen, king.
    pub fn to_index(self) -> usize {
        usize::from(self.0) - 1
    }

    pub fn num_pieces(self) -> u8 {
        match self {
            Self::PAWN => 8,
            Self::KNIGHT | Self::BISHOP | Self::ROOK => 2,
            Self::QUEEN | Self::KING => 1,
        }
    }

    pub fn value(self) -> u8 {
        match self {
            Self::PAWN => 1,
            Self::KNIGHT | Self::BISHOP => 3,
            Self::ROOK => 5,
            Self::QUEEN => 9,
            Self::KING => panic!("King has no value as it cannot be captured"),
        }
    }
}

pub(super) fn spawn_pieces_on_load_game(
    load_game: On<LoadGame>,
    mut commands: Commands,
    tiles_map: Res<TilesMap>,
) {
    // Despawn all pieces
    commands.despawn_all::<With<PieceMeta>>();

    for square in shakmaty::Square::ALL.map(Square::new) {
        let Some(info) = load_game.board.get_piece_meta(square) else { continue };
        let tile = tiles_map.at(square);

        commands.spawn_scene(bsn! {
            ChildOf(tile)
            Name::new(format!("Piece ({} {}) ({square})", info.color, info.typ))
            info
            crate::utils::AutoRegister<PiecesMap, _>::new(square)
            square
            ImageNode { image: { info.asset_path() } }
            Node {
                position_type: PositionType::Absolute,
                top: px(0.0),
                left: px(0.0),
                width: percent(100.0),
                height: percent(100.0),
            }
            EntityCursor::System(SystemCursorIcon::Grab)
            on(crate::game::mouse::Dragging::on_add)
            on(crate::game::mouse::Dragging::on_remove)
            on(super::move_piece)
            on(super::unselect_on_move_piece)
            on(Animating::on_remove)
            on(super::on_piece_captured)
            on(super::PromotingPiece::on_add)
            on(super::PromotingPiece::on_remove)
        });
    }
}

#[derive(Resource)]
pub struct PiecesMap(HashMap<Square, Entity>);

impl Default for PiecesMap {
    fn default() -> Self {
        Self(HashMap::with_capacity(32))
    }
}

impl PiecesMap {
    pub fn has(&self, square: Square) -> bool {
        self.0.contains_key(&square)
    }

    pub fn at(&self, square: Square) -> Entity {
        *self.0.get(&square).unwrap_or_else(|| panic!("no piece at {square}"))
    }

    pub fn remove(&mut self, square: Square) -> Option<Entity> {
        self.0.remove(&square)
    }

    pub fn mov(&mut self, to_sq: Square, piece: Entity) -> Option<Entity> {
        self.0.insert(to_sq, piece)
    }

    pub fn move_en_passant(
        &mut self,
        to_sq: Square,
        piece: Entity,
        captured_sq: Square,
    ) -> Option<Entity> {
        self.0.insert(to_sq, piece);
        self.0.remove(&captured_sq)
    }
}

impl crate::utils::EntityRegistry<Square> for PiecesMap {
    fn insert(&mut self, key: Square, entity: Entity) {
        match self.0.entry(key) {
            Entry::Occupied(_) => panic!("piece already registered for {key}"),
            Entry::Vacant(e) => e.insert(entity),
        };
    }

    fn remove(&mut self, entity: Entity) {
        self.0.retain(|_, e| *e != entity);
    }
}

pub struct PieceAnimationPlugin;

impl Plugin for PieceAnimationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<IsPieceAnimationPluginAdded>();
        app.add_systems(Startup, animation_layer.spawn());
        app.add_systems(Update, animate_pieces);
    }
}

#[derive(Default, Resource)]
struct IsPieceAnimationPluginAdded;

#[derive(Component, Clone, Default)]
struct AnimationLayer;

fn animation_layer() -> impl Scene {
    bsn! {
        #AnimationLayer
        AnimationLayer
        GlobalZIndex(z::G_PIECE_MOVE)
        // The layer covers the whole window, so it must not take the pointer from what is below it
        Pickable::IGNORE
        Node {
            top: px(0),
            left: px(0),
            width: percent(100),
            height: percent(100),
        }
    }
}

/// Setup `entity` (the piece) for animation.
///
/// If the `PieceAnimationPlugin` is not added to the app then this is a noop.
pub struct AnimatePiece {
    pub entity: Entity,
    pub from: Square,
    pub to: Square,
}

impl AnimatePiece {
    pub fn new(entity: Entity, from: Square, to: Square) -> Self {
        Self { entity, from, to }
    }
}

impl Command for AnimatePiece {
    type Out = ();

    fn apply(self, world: &mut World) -> Self::Out {
        let Self { entity, from, to } = self;

        let to_entity = world.resource::<TilesMap>().at(self.to);

        if world.get_resource::<IsPieceAnimationPluginAdded>().is_none() {
            warn!(%from, %to, ?entity, "PieceAnimationPlugin is not loaded, skipping animation");
            world.entity_mut(entity).insert(ChildOf(to_entity));
            return;
        }

        let to_transl = if let Ok((transf, computed_node)) =
            world.query::<(&UiGlobalTransform, &ComputedNode)>().get(world, to_entity)
        {
            transf.translation.trunc() * computed_node.inverse_scale_factor()
        } else {
            return;
        };

        let animation_layer =
            world.query_filtered::<Entity, With<AnimationLayer>>().single(world).unwrap();

        let mut entity = world.entity_mut(self.entity);

        entity.insert(ChildOf(animation_layer));

        let computed_node = entity.get::<ComputedNode>().unwrap();
        let inverse_scale_factor = computed_node.inverse_scale_factor();
        let size = computed_node.size() * inverse_scale_factor;
        let ui_world_offset = size / 2.0;

        let transl =
            entity.get::<UiGlobalTransform>().unwrap().translation.trunc() * inverse_scale_factor;
        let from_pos = transl - ui_world_offset;
        let to_pos = to_transl - ui_world_offset;

        let mut node = entity.get_mut::<Node>().unwrap();
        node.left = px(from_pos.x);
        node.top = px(from_pos.y);
        node.width = px(size.x);
        node.height = px(size.y);

        entity.insert(Animating::new(from_pos, to_pos, to_entity));
    }
}

#[derive(Component, Clone)]
#[component(storage = "SparseSet")]
pub(super) struct Animating {
    timer: Timer,
    /// The cubic bezier function that drives the animation.
    ///
    /// See [the CSS easing function specification][1] for more info.
    ///
    /// [1]: https://www.w3.org/TR/css-easing-1/#cubic-bezier-easing-functions
    interpolater: CubicSegment<Vec2>,
    from: Vec2,
    to: Vec2,
    to_entity: Entity,
}

impl Animating {
    fn new(from: Vec2, to: Vec2, to_entity: Entity) -> Self {
        Self {
            timer: Timer::from_seconds(0.07, TimerMode::Once),
            interpolater: CubicSegment::new_bezier_easing((0.42, 0.0), (0.58, 1.0)),
            from,
            to,
            to_entity,
        }
    }
}

impl Animating {
    pub(super) fn on_remove(
        remove: On<Remove<Self>>,
        mut commands: Commands,
        q_animating: Query<&Self>,
        mut q_node: Query<&mut Node>,
    ) {
        let Ok(animating) = q_animating.get(remove.entity) else { return };

        commands.entity(remove.entity).insert(ChildOf(animating.to_entity));

        let mut node = q_node.get_mut(remove.entity).unwrap();
        node.left = px(0.0);
        node.top = px(0.0);
        node.width = percent(100.0);
        node.height = percent(100.0);
    }
}

fn animate_pieces(
    mut commands: Commands,
    time: Res<Time>,
    mut q_animating: Query<(Entity, &mut Animating, &mut Node)>,
) {
    for (entity, mut animating, mut node) in &mut q_animating {
        if animating.timer.is_finished() {
            continue;
        }

        animating.timer.tick(time.delta());

        if animating.timer.just_finished() {
            commands.entity(entity).remove::<Animating>();
        }

        let t = animating.interpolater.ease(animating.timer.fraction());
        let Vec2 { x, y } = animating.from.lerp(animating.to, t);
        node.left = px(x);
        node.top = px(y);
    }
}
