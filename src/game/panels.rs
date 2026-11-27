use bevy::{prelude::*, ui::UiSystems};

use crate::utils::normal_text_font;

use super::{
    board::{PieceColor, PieceType},
    consts::{CAPTURES_PANEL_HEIGHT, UI_GAP_VAL},
};

pub struct UiPanelsPlugin;

impl Plugin for UiPanelsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostUpdate, captures_images_sizes.before(UiSystems::Layout));
    }
}

#[derive(Component, Clone, Default)]
pub struct UiPanel;

#[derive(Component, Clone, Default)]
pub struct ProfileImage;

#[derive(Component, Clone, Default)]
pub struct PanelInnerContainer;

/// The image of the pieces of one type that a player has captured.
#[derive(Component, Clone, Default)]
pub struct CapturesImage {
    /// The color of the player who made the captures.
    pub color: PieceColor,
    /// The type of the captured pieces.
    pub typ: PieceType,
}

const PROFILE_IMAGE_SIZE: f32 = CAPTURES_PANEL_HEIGHT;
const PROFILE_IMAGE_SIZE_VAL: Val = Val::Px(PROFILE_IMAGE_SIZE);

#[derive(Component, Clone, Default, Deref)]
pub struct MaterialAdvantageLabel(PieceColor);

pub fn black_panel() -> impl Scene {
    PanelBuilder {
        name: "Top Panel",
        color: PieceColor::BLACK,
        profile_image_path: "images/profiles/black.png",
        profile_label: "Black",
        margin: UI_GAP_VAL.bottom(),
    }
    .into_scene()
}

pub fn white_panel() -> impl Scene {
    PanelBuilder {
        name: "Bottom Panel",
        color: PieceColor::WHITE,
        profile_image_path: "images/profiles/white.png",
        profile_label: "White",
        margin: UI_GAP_VAL.top(),
    }
    .into_scene()
}

pub struct PanelBuilder {
    pub name: &'static str,
    pub color: PieceColor,
    pub profile_image_path: &'static str,
    pub profile_label: &'static str,
    pub margin: UiRect,
}

impl PanelBuilder {
    fn into_scene(self) -> impl Scene {
        let color = self.color;

        bsn! {
            Name::new(self.name)
            UiPanel
            Node {
                width: percent(100.0),
                height: px(CAPTURES_PANEL_HEIGHT),
                min_height: px(CAPTURES_PANEL_HEIGHT),
                margin: { self.margin },
            }
            Children [
                (
                    #ProfileImage
                    ProfileImage
                    ImageNode { image: { self.profile_image_path } }
                    Node { width: PROFILE_IMAGE_SIZE_VAL, height: PROFILE_IMAGE_SIZE_VAL }
                ),
                (
                    #PanelInnerContainer
                    PanelInnerContainer
                    Node {
                        height: percent(100.0),
                        margin: { UI_GAP_VAL.left() },
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::FlexStart,
                        flex_grow: 1.0,
                    }
                    Children [
                        (
                            #ProfileLabel
                            Text({ self.profile_label.to_string() })
                            normal_text_font(12.)
                            TextColor(Color::WHITE)
                        ),
                        (
                            #CapturesImagesContainer
                            Node {
                                width: percent(100.0),
                                height: percent(100.0),
                                margin: { px(2).top() },
                            }
                            Children [
                                captures_image(color, PieceType::PAWN),
                                captures_image(color, PieceType::KNIGHT),
                                captures_image(color, PieceType::BISHOP),
                                captures_image(color, PieceType::ROOK),
                                captures_image(color, PieceType::QUEEN),
                                (
                                    MaterialAdvantageLabel(color)
                                    normal_text_font(12.)
                                    Text("+6")
                                    TextColor(Color::srgba(1.0, 1.0, 1.0, 0.5))
                                    Visibility::Hidden
                                    Node { margin: UiRect { top: px(2), bottom: px(-2) } }
                                ),
                            ]
                        )
                    ]
                )
            ]
        }
    }
}

/// Return the capture image of the given piece type for the player of the given color, which
/// starts hidden.
fn captures_image(color: PieceColor, typ: PieceType) -> impl Scene {
    bsn! {
        CapturesImage { color, typ }
        ImageNode
        Node { display: Display::None, margin: { UI_GAP_VAL.right() } }
    }
}

fn captures_images_sizes(
    image_assets: Res<Assets<Image>>,
    mut q_captures_images: Query<(&ImageNode, &mut Node, &ComputedNode), With<CapturesImage>>,
) {
    for (ImageNode { image, .. }, mut node, computed_node) in &mut q_captures_images {
        if let Some(img) = image_assets.get(image) {
            let image_size = img.size();
            let size = computed_node.size() * computed_node.inverse_scale_factor();
            let scale = size.y / image_size.y as f32;
            node.width = px(image_size.x as f32 * scale);
        }
    }
}
