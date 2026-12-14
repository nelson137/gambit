use std::ops;

use bevy::{camera::visibility::VisibilitySystems, prelude::*, ui::UiSystems};

use crate::{assets::embedded_asset_path, utils::text_font};

use super::{
    board::{CaptureState, CaptureSystems, PieceColor, PieceType},
    consts::{CAPTURES_PANEL_HEIGHT, UI_GAP_VAL},
};

pub struct UiPanelsPlugin;

impl Plugin for UiPanelsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CaptureImages>();
        // The capture state is synced with the board state in the same schedule, so sync after it
        // to show a change in the frame that it happens. The observers of the synced components
        // change the layout, the text and the visibility of their entities, so sync before the
        // systems that read those.
        app.add_systems(
            PostUpdate,
            (
                (sync_capture_counts, sync_material_advantages)
                    .run_if(resource_exists_and_changed::<CaptureState>)
                    .after(CaptureSystems)
                    .before(UiSystems::Prepare)
                    .before(VisibilitySystems::VisibilityPropagate),
                captures_images_sizes.before(UiSystems::Layout),
            )
                .chain(),
        );
    }
}

fn panel(
    name: Name,
    color: PieceColor,
    profile_image_path: &'static str,
    profile_label: &'static str,
    margin: UiRect,
) -> impl Scene {
    bsn! {
        name
        Node {
            width: percent(100.0),
            height: px(CAPTURES_PANEL_HEIGHT),
            min_height: px(CAPTURES_PANEL_HEIGHT),
            margin,
        }
        Children [
            #ProfileImage
            ImageNode { image: profile_image_path }
            Node { width: PROFILE_IMAGE_SIZE_VAL, height: PROFILE_IMAGE_SIZE_VAL }
            --
            #PanelInnerContainer
            Node {
                height: percent(100.0),
                margin: { UI_GAP_VAL.left() },
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
                flex_grow: 1.0,
            }
            Children [
                #ProfileLabel
                Text(profile_label)
                @text_font(12., FontWeight::BOLD)
                TextColor(Color::WHITE)
                --
                #CapturesDisplayContainer
                Node {
                    width: percent(100.0),
                    height: percent(100.0),
                    margin: { px(2).top() },
                }
                Children [
                    @CaptureDisplay { color, typ: PieceType::PAWN }
                    --
                    @CaptureDisplay { color, typ: PieceType::KNIGHT }
                    --
                    @CaptureDisplay { color, typ: PieceType::BISHOP }
                    --
                    @CaptureDisplay { color, typ: PieceType::ROOK }
                    --
                    @CaptureDisplay { color, typ: PieceType::QUEEN }
                    --
                    MaterialAdvantageLabel(color)
                    MaterialAdvantage
                    on(MaterialAdvantage::on_insert)
                    @text_font(12., FontWeight::BOLD)
                    Text
                    TextColor(Color::srgba(1.0, 1.0, 1.0, 0.5))
                    Visibility::Hidden
                    Node { margin: UiRect { top: px(2), bottom: px(-2) } }
                ]
            ]
        ]
    }
}

pub fn black_panel() -> impl Scene {
    panel(
        "TopPanel".into(),
        PieceColor::BLACK,
        embedded_asset_path!("images/profiles/black.png"),
        "Black",
        UI_GAP_VAL.bottom(),
    )
}

pub fn white_panel() -> impl Scene {
    panel(
        "BottomPanel".into(),
        PieceColor::WHITE,
        embedded_asset_path!("images/profiles/white.png"),
        "White",
        UI_GAP_VAL.top(),
    )
}

const PROFILE_IMAGE_SIZE: f32 = CAPTURES_PANEL_HEIGHT;
const PROFILE_IMAGE_SIZE_VAL: Val = Val::Px(PROFILE_IMAGE_SIZE);

/// The display of the pieces of one type that a player has captured.
#[derive(SceneComponent, Clone, Default)]
pub struct CaptureDisplay {
    /// The color of the player who made the captures.
    pub color: PieceColor,
    /// The type of the captured pieces.
    pub typ: PieceType,
}

impl CaptureDisplay {
    /// Return the scene that a capture display is spawned with, which starts hidden.
    fn scene() -> impl Scene {
        bsn! {
            CaptureCount
            on(CaptureCount::on_insert)
            ImageNode
            Node { display: Display::None, margin: { UI_GAP_VAL.right() } }
        }
    }
}

/// Cause a capture display to show the count of captured pieces that this component holds.
///
/// When inserted on a capture display, set its image handle to the one for that many pieces and
/// show the capture display, or hide the capture display when the count is zero, or is wrapped to
/// zero.
#[derive(Component, Clone, Copy, Default)]
#[component(immutable)]
pub struct CaptureCount(pub u8);

impl CaptureCount {
    fn on_insert(
        insert: On<Insert<Self>>,
        mut q_data: Query<(&CaptureDisplay, &CaptureCount, &mut Node, &mut ImageNode)>,
        capture_images: Res<CaptureImages>,
    ) {
        let Ok((disp, count, mut node, mut img_node)) = q_data.get_mut(insert.entity) else {
            return;
        };
        let (wrapped_count, handle) = capture_images[disp.color][disp.typ].handle(count.0);
        node.display = match wrapped_count {
            0 => Display::None,
            _ => Display::Flex,
        };
        img_node.image = handle;
    }
}

/// The material advantage label of the player whose color this component holds.
#[derive(Component, Clone, Default, Deref)]
pub struct MaterialAdvantageLabel(PieceColor);

/// Cause a material advantage label to show the material advantage that this component holds.
///
/// When inserted on a material advantage label, set the text of the label to the advantage, such as
/// "+3", and show the label, or hide the label when the advantage is `None`.
#[derive(Component, Clone, Copy, Default, Deref)]
#[component(immutable)]
pub struct MaterialAdvantage(pub Option<u16>);

impl MaterialAdvantage {
    fn on_insert(
        insert: On<Insert<Self>>,
        mut q_data: Query<(&MaterialAdvantage, &mut Visibility, &mut Text)>,
    ) {
        let Ok((adv, mut vis, mut text)) = q_data.get_mut(insert.entity) else { return };
        if let Some(adv) = adv.0 {
            *vis = Visibility::Visible;
            text.0 = format!("+{adv}");
        } else {
            *vis = Visibility::Hidden;
        }
    }
}

/// Set the count of every capture display to that of its player and piece type in the capture
/// state. Run when the capture state has changed.
fn sync_capture_counts(
    mut commands: Commands,
    capture_state: Res<CaptureState>,
    q_capture_displays: Query<(Entity, &CaptureDisplay)>,
) {
    for (entity, display) in &q_capture_displays {
        let count = capture_state[display.color][display.typ].count;
        commands.entity(entity).insert(CaptureCount(count));
    }
}

/// Set the material advantage of every material advantage label to that of its player in the
/// capture state, which is `None` for a player who is not ahead. Run when the capture state has
/// changed.
fn sync_material_advantages(
    mut commands: Commands,
    capture_state: Res<CaptureState>,
    q_labels: Query<(Entity, &MaterialAdvantageLabel)>,
) {
    let advantage = capture_state.get_advantage();
    for (entity, label) in &q_labels {
        let advantage = advantage.and_then(|(color, adv)| (**label == color).then_some(adv));
        commands.entity(entity).insert(MaterialAdvantage(advantage));
    }
}

fn captures_images_sizes(
    image_assets: Res<Assets<Image>>,
    mut q_capture_displays: Query<(&ImageNode, &mut Node, &ComputedNode), With<CaptureDisplay>>,
) {
    for (ImageNode { image, .. }, mut node, computed_node) in &mut q_capture_displays {
        if let Some(img) = image_assets.get(image) {
            let image_size = img.size();
            let size = computed_node.size() * computed_node.inverse_scale_factor();
            let scale = size.y / image_size.y as f32;
            node.width = px(image_size.x as f32 * scale);
        }
    }
}

/// The image handles that the capture displays show.
///
/// The handles are indexed by the color of the player who made the captures, then by the type of
/// the captured pieces, then by the count of those pieces. A player's handles are therefore images
/// of the other color's pieces.
#[derive(Resource, Deref, DerefMut)]
#[component(immutable)]
struct CaptureImages([ColorCaptureImages; 2]);

impl ops::Index<PieceColor> for CaptureImages {
    type Output = ColorCaptureImages;

    fn index(&self, index: PieceColor) -> &Self::Output {
        self.0.index(index.0 as usize)
    }
}

impl ops::IndexMut<PieceColor> for CaptureImages {
    fn index_mut(&mut self, index: PieceColor) -> &mut Self::Output {
        self.0.index_mut(index.0 as usize)
    }
}

/// The image handles that the capture displays of one player show, indexed by the type of the
/// captured pieces.
#[derive(Default, Deref, DerefMut)]
struct ColorCaptureImages([PieceCaptureImages; super::board::CAPTURABLE_PIECES.len()]);

impl ops::Index<PieceType> for ColorCaptureImages {
    type Output = PieceCaptureImages;

    fn index(&self, index: PieceType) -> &Self::Output {
        self.0.index(index.to_index())
    }
}

impl ops::IndexMut<PieceType> for ColorCaptureImages {
    fn index_mut(&mut self, index: PieceType) -> &mut Self::Output {
        self.0.index_mut(index.to_index())
    }
}

/// The image handles that one capture display shows, indexed by the count of captured pieces.
///
/// The handle at index zero is the default handle. It stands in for the count of zero, at which the
/// capture display is hidden.
#[derive(Default, Deref, DerefMut)]
struct PieceCaptureImages(Vec<Handle<Image>>);

impl PieceCaptureImages {
    /// Return the count that is shown for the given count of captured pieces, and the image handle
    /// that shows it.
    ///
    /// The shown count is the given count wrapped around the number of handles, so a count past the
    /// last handle starts over at zero.
    fn handle(&self, count: u8) -> (u8, Handle<Image>) {
        let wrapped = count as usize % self.0.len();
        (wrapped as u8, self.0[wrapped].clone())
    }
}

impl FromWorld for CaptureImages {
    fn from_world(world: &mut World) -> Self {
        let asset_server = world.resource::<AssetServer>();
        let mut state = CaptureImages(default());

        state[PieceColor::BLACK][PieceType::PAWN].extend([
            default(),
            asset_server.load(embedded_asset_path!("images/captures/white-pawns-1.png")),
            asset_server.load(embedded_asset_path!("images/captures/white-pawns-2.png")),
            asset_server.load(embedded_asset_path!("images/captures/white-pawns-3.png")),
            asset_server.load(embedded_asset_path!("images/captures/white-pawns-4.png")),
            asset_server.load(embedded_asset_path!("images/captures/white-pawns-5.png")),
            asset_server.load(embedded_asset_path!("images/captures/white-pawns-6.png")),
            asset_server.load(embedded_asset_path!("images/captures/white-pawns-7.png")),
            asset_server.load(embedded_asset_path!("images/captures/white-pawns-8.png")),
        ]);
        state[PieceColor::BLACK][PieceType::KNIGHT].extend([
            default(),
            asset_server.load(embedded_asset_path!("images/captures/white-knights-1.png")),
            asset_server.load(embedded_asset_path!("images/captures/white-knights-2.png")),
        ]);
        state[PieceColor::BLACK][PieceType::BISHOP].extend([
            default(),
            asset_server.load(embedded_asset_path!("images/captures/white-bishops-1.png")),
            asset_server.load(embedded_asset_path!("images/captures/white-bishops-2.png")),
        ]);
        state[PieceColor::BLACK][PieceType::ROOK].extend([
            default(),
            asset_server.load(embedded_asset_path!("images/captures/white-rooks-1.png")),
            asset_server.load(embedded_asset_path!("images/captures/white-rooks-2.png")),
        ]);
        state[PieceColor::BLACK][PieceType::QUEEN].extend([
            default(),
            asset_server.load(embedded_asset_path!("images/captures/white-queen.png")),
        ]);

        state[PieceColor::WHITE][PieceType::PAWN].extend([
            default(),
            asset_server.load(embedded_asset_path!("images/captures/black-pawns-1.png")),
            asset_server.load(embedded_asset_path!("images/captures/black-pawns-2.png")),
            asset_server.load(embedded_asset_path!("images/captures/black-pawns-3.png")),
            asset_server.load(embedded_asset_path!("images/captures/black-pawns-4.png")),
            asset_server.load(embedded_asset_path!("images/captures/black-pawns-5.png")),
            asset_server.load(embedded_asset_path!("images/captures/black-pawns-6.png")),
            asset_server.load(embedded_asset_path!("images/captures/black-pawns-7.png")),
            asset_server.load(embedded_asset_path!("images/captures/black-pawns-8.png")),
        ]);
        state[PieceColor::WHITE][PieceType::KNIGHT].extend([
            default(),
            asset_server.load(embedded_asset_path!("images/captures/black-knights-1.png")),
            asset_server.load(embedded_asset_path!("images/captures/black-knights-2.png")),
        ]);
        state[PieceColor::WHITE][PieceType::BISHOP].extend([
            default(),
            asset_server.load(embedded_asset_path!("images/captures/black-bishops-1.png")),
            asset_server.load(embedded_asset_path!("images/captures/black-bishops-2.png")),
        ]);
        state[PieceColor::WHITE][PieceType::ROOK].extend([
            default(),
            asset_server.load(embedded_asset_path!("images/captures/black-rooks-1.png")),
            asset_server.load(embedded_asset_path!("images/captures/black-rooks-2.png")),
        ]);
        state[PieceColor::WHITE][PieceType::QUEEN].extend([
            default(),
            asset_server.load(embedded_asset_path!("images/captures/black-queen.png")),
        ]);

        state
    }
}

#[cfg(test)]
mod tests {
    use bevy::asset::AssetPath;

    use crate::{game::board::parse_board, utils::GameTestPlugin};

    use super::*;

    /// A count of how many times the component that a test observes is inserted.
    #[derive(Resource, Default)]
    struct InsertCount(usize);

    /// Build an app with the embedded assets, the capture state, and the panels of both players.
    fn build_app() -> App {
        let mut app = App::new();
        app.add_plugins(GameTestPlugin);
        // The panels load their images from the embedded assets.
        app.add_plugins(crate::assets::GameAssetsPlugin);
        app.add_plugins(UiPanelsPlugin);
        app.init_resource::<CaptureState>();
        app.add_systems(Startup, (black_panel.spawn(), white_panel.spawn()));
        app.update();
        app
    }

    /// Return the capture display of the given piece type for the player of the given color.
    fn find_capture_display(world: &mut World, color: PieceColor, typ: PieceType) -> Entity {
        let mut q_capture_displays = world.query::<(Entity, &CaptureDisplay)>();
        let (entity, _) = q_capture_displays
            .iter(world)
            .find(|(_, display)| display.color == color && display.typ == typ)
            .unwrap();
        entity
    }

    /// Return the material advantage label of the player of the given color.
    fn find_material_advantage_label(world: &mut World, color: PieceColor) -> Entity {
        let mut q_labels = world.query::<(Entity, &MaterialAdvantageLabel)>();
        let (entity, _) = q_labels.iter(world).find(|(_, label)| label.0 == color).unwrap();
        entity
    }

    mod images {
        use std::{thread, time::Duration};

        use bevy::image::{CompressedImageFormats, ImageLoader};

        use super::*;

        #[test]
        fn every_image_loads_from_embedded_assets() {
            let mut app = build_app();
            // In the game the render plugin adds the image loader. An image waits to be loaded
            // until there is one.
            app.register_asset_loader(ImageLoader::new(CompressedImageFormats::NONE));
            let world = app.world_mut();

            // The profile images of both panels.
            let mut q_images = world.query::<(&Name, &ImageNode)>();
            let mut images: Vec<_> = q_images
                .iter(world)
                .filter(|(name, _)| name.as_str() == "ProfileImage")
                .map(|(_, image_node)| image_node.image.clone())
                .collect();
            assert_eq!(2, images.len());

            // The capture images, without the default handles that stand in for a count of zero.
            for color_images in world.resource::<CaptureImages>().iter() {
                for piece_images in color_images.iter() {
                    images.extend(piece_images.iter().skip(1).cloned());
                }
            }
            assert_eq!(32, images.len());

            for image in &images {
                let path = image.path().unwrap();
                assert_eq!(Some("embedded"), path.source().as_str(), "image: {path}");
            }

            // The asset server loads an image in the background.
            let asset_server = world.resource::<AssetServer>().clone();
            for _ in 0..1000 {
                if images.iter().all(|image| asset_server.is_loaded(image.id())) {
                    break;
                }
                thread::sleep(Duration::from_millis(1));
                app.update();
            }
            for image in &images {
                assert!(asset_server.is_loaded(image.id()), "image: {}", image.path().unwrap());
            }
        }
    }

    mod capture_count {
        use super::*;

        #[test]
        fn shows_image_of_that_many_pieces() {
            let mut app = build_app();
            let display = find_capture_display(app.world_mut(), PieceColor::WHITE, PieceType::PAWN);
            let mut display = app.world_mut().entity_mut(display);

            display.insert(CaptureCount(3));

            let expected_image =
                AssetPath::from(embedded_asset_path!("images/captures/black-pawns-3.png"));
            assert_eq!(Display::Flex, display.get::<Node>().unwrap().display);
            assert_eq!(Some(&expected_image), display.get::<ImageNode>().unwrap().image.path());
        }

        #[test]
        fn hides_capture_display_when_zero() {
            let mut app = build_app();
            let display = find_capture_display(app.world_mut(), PieceColor::WHITE, PieceType::PAWN);
            let mut display = app.world_mut().entity_mut(display);

            display.insert(CaptureCount(3));
            display.insert(CaptureCount(0));

            assert_eq!(Display::None, display.get::<Node>().unwrap().display);
        }

        #[test]
        fn hides_capture_display_when_one_past_last_image() {
            // The queen has one image, so a count of two wraps to zero
            let mut app = build_app();
            let display =
                find_capture_display(app.world_mut(), PieceColor::BLACK, PieceType::QUEEN);
            let mut display = app.world_mut().entity_mut(display);

            display.insert(CaptureCount(1));
            display.insert(CaptureCount(2));

            assert_eq!(Display::None, display.get::<Node>().unwrap().display);
        }

        #[test]
        fn shows_image_of_wrapped_count_when_past_last_image() {
            // The queen has one image, so a count of three wraps to one
            let mut app = build_app();
            let display =
                find_capture_display(app.world_mut(), PieceColor::BLACK, PieceType::QUEEN);
            let mut display = app.world_mut().entity_mut(display);

            display.insert(CaptureCount(3));

            let expected_image =
                AssetPath::from(embedded_asset_path!("images/captures/white-queen.png"));
            assert_eq!(Display::Flex, display.get::<Node>().unwrap().display);
            assert_eq!(Some(&expected_image), display.get::<ImageNode>().unwrap().image.path());
        }
    }

    mod material_advantage {
        use super::*;

        #[test]
        fn shows_label_with_advantage_as_text() {
            let mut app = build_app();
            let label = find_material_advantage_label(app.world_mut(), PieceColor::WHITE);
            let mut label = app.world_mut().entity_mut(label);

            label.insert(MaterialAdvantage(Some(3)));

            assert_eq!(Visibility::Visible, *label.get::<Visibility>().unwrap());
            assert_eq!("+3", label.get::<Text>().unwrap().0);
        }

        #[test]
        fn hides_label_when_none() {
            let mut app = build_app();
            let label = find_material_advantage_label(app.world_mut(), PieceColor::WHITE);
            let mut label = app.world_mut().entity_mut(label);

            label.insert(MaterialAdvantage(Some(3)));
            label.insert(MaterialAdvantage(None));

            assert_eq!(Visibility::Hidden, *label.get::<Visibility>().unwrap());
        }
    }

    mod sync_capture_counts {
        use super::*;

        #[test]
        fn sets_count_of_every_capture_display_from_capture_state() {
            // White has captured three pawns and a knight, and Black five pawns and both rooks.
            let board = parse_board("r1bqkbnr/ppppp3/8/8/8/8/PPP5/1NBQKBN1 w - - 0 1").unwrap();
            let mut app = build_app();
            app.insert_resource(CaptureState::from_board(&board));

            app.update();

            let world = app.world_mut();
            let capture_displays: Vec<_> =
                world.query::<(&CaptureDisplay, &CaptureCount)>().iter(world).collect();
            let capture_state = world.resource::<CaptureState>();
            assert_eq!(10, capture_displays.len());
            for (&CaptureDisplay { color, typ }, count) in capture_displays {
                assert_eq!(capture_state[color][typ].count, count.0, "{color} {typ}");
            }
        }

        #[test]
        fn inserts_no_counts_while_capture_state_is_unchanged() {
            let mut app = build_app();
            app.init_resource::<InsertCount>();
            app.add_observer(|_: On<Insert<CaptureCount>>, mut inserts: ResMut<InsertCount>| {
                inserts.0 += 1;
            });

            app.update();

            assert_eq!(0, app.world().resource::<InsertCount>().0);
        }
    }

    mod sync_material_advantages {
        use super::*;

        /// Test cases for the material advantages that the capture state produces.
        ///
        /// Each case holds:
        ///
        /// 1. A label.
        /// 2. The expected material advantage of White's material advantage label.
        /// 3. The expected material advantage of Black's material advantage label.
        /// 4. The FEN of the board that the capture state is set from.
        ///
        /// The boards build on each other: White takes the lead, Black draws level, and then Black
        /// takes the lead.
        const CASES: [(&str, Option<u16>, Option<u16>, &str); 3] = [
            (
                "White has captured a rook",
                Some(5),
                None,
                "1nbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w - - 0 1",
            ),
            (
                "Black has captured a rook too",
                None,
                None,
                "1nbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBN1 w - - 0 1",
            ),
            (
                "Black has captured a pawn as well",
                None,
                Some(1),
                "1nbqkbnr/pppppppp/8/8/8/8/1PPPPPPP/RNBQKBN1 w - - 0 1",
            ),
        ];

        #[test]
        fn sets_material_advantage_of_both_labels_from_capture_state() {
            let mut app = build_app();
            let white_label = find_material_advantage_label(app.world_mut(), PieceColor::WHITE);
            let black_label = find_material_advantage_label(app.world_mut(), PieceColor::BLACK);

            for (case, expected_white, expected_black, fen) in CASES {
                app.insert_resource(CaptureState::from_board(&parse_board(fen).unwrap()));

                app.update();

                let white = app.world().entity(white_label).get::<MaterialAdvantage>().unwrap();
                let black = app.world().entity(black_label).get::<MaterialAdvantage>().unwrap();
                assert_eq!(expected_white, white.0, "case: {case}");
                assert_eq!(expected_black, black.0, "case: {case}");
            }
        }

        #[test]
        fn inserts_no_material_advantages_while_capture_state_is_unchanged() {
            let mut app = build_app();
            app.init_resource::<InsertCount>();
            app.add_observer(
                |_: On<Insert<MaterialAdvantage>>, mut inserts: ResMut<InsertCount>| {
                    inserts.0 += 1;
                },
            );

            app.update();

            assert_eq!(0, app.world().resource::<InsertCount>().0);
        }
    }
}
