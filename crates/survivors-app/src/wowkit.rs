//! The client's own frame art for the mode's windows: `UI-DialogBox-Border` and
//! `UI-Tooltip-Border` as eight-piece `Backdrop`s over their tiled backgrounds, read from the
//! archives at run time like every other UI texture. The pieces are the glue screens' own
//! ([`benilla_app::survivors_host::glue::backdrop`]); this only dresses a node in them.
//!
//! Put [`WowFrame`] on a node; once the archives are readable [`skin_frames`] strips its flat
//! fill and edge and seats the Backdrop behind its content. Until then (or without game data) the
//! node keeps what it was spawned with.

use bevy::prelude::*;
use bevy::ui::FocusPolicy;

use benilla_app::survivors_host::glue::backdrop::{
    backdrop_border, backdrop_edges, tiled_bg_node, BackdropEdges,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum FrameKind {
    /// `UI-DialogBox-Border`, edge 32, over `UI-DialogBox-Background` (insets 11/12/12/11).
    Dialog,
    /// `UI-Tooltip-Border`, edge 16, over `UI-Tooltip-Background` tinted 0.09/0.09/0.19.
    Tooltip,
}

#[derive(Component)]
pub(crate) struct WowFrame(pub(crate) FrameKind);

#[derive(Component)]
pub(crate) struct WowSkinned;

pub(crate) struct Set {
    edges: BackdropEdges,
    bg: Handle<Image>,
}

/// `UI-Panel-Button-Up`/`-Down`/`-Disabled`, cropped to the drawn 80x22 (the file is 128x32).
pub(crate) struct Buttons {
    up: Handle<Image>,
    down: Handle<Image>,
    off: Handle<Image>,
}

#[derive(Resource, Default)]
pub(crate) struct WowArt {
    tried: bool,
    dialog: Option<Set>,
    tooltip: Option<Set>,
    buttons: Option<Buttons>,
}

/// A `UIPanelButtonTemplate`: marks a kit button for [`skin_buttons`].
#[derive(Component)]
pub(crate) struct WowButton;

/// The button states [`crate::kit`] picks between.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum BtnState {
    Up,
    Down,
    Off,
}

impl WowArt {
    pub(crate) fn button(&self, state: BtnState) -> Option<Handle<Image>> {
        let b = self.buttons.as_ref()?;
        Some(match state {
            BtnState::Up => b.up.clone(),
            BtnState::Down => b.down.clone(),
            BtnState::Off => b.off.clone(),
        })
    }
}

/// The 12 | stretch | 12 slicing of the button art.
pub(crate) fn button_mode() -> NodeImageMode {
    NodeImageMode::Sliced(bevy::sprite::TextureSlicer {
        border: bevy::sprite::BorderRect {
            min_inset: Vec2::new(12.0, 4.0),
            max_inset: Vec2::new(12.0, 4.0),
        },
        center_scale_mode: bevy::sprite::SliceScaleMode::Stretch,
        sides_scale_mode: bevy::sprite::SliceScaleMode::Stretch,
        max_corner_scale: 1.0,
    })
}

fn crop_button(assets: &mut benilla_assets::WorldAssets, images: &mut Assets<Image>, name: &str) -> Option<Handle<Image>> {
    let (w, _h, rgba) = assets.decode_rgba(&format!("Interface\\Buttons\\UI-Panel-Button-{name}"))?;
    let (cw, ch) = (80usize, 22usize);
    let mut out = Vec::with_capacity(cw * ch * 4);
    for y in 0..ch {
        let i = (y * w as usize) * 4;
        out.extend_from_slice(&rgba[i..i + cw * 4]);
    }
    Some(images.add(benilla_assets::sprite_image(cw as u32, ch as u32, out)))
}

fn load(art: &mut WowArt, assets: &mut benilla_assets::WorldAssets, images: &mut Assets<Image>) {
    art.tried = true;
    let mut set = |edge: &str, bg: &str| {
        let edges = backdrop_edges(assets, edge, images)?;
        let bg = assets.sprite_texture_tiled(bg, images)?;
        Some(Set { edges, bg })
    };
    art.dialog = set(
        "Interface\\DialogFrame\\UI-DialogBox-Border",
        "Interface\\DialogFrame\\UI-DialogBox-Background",
    );
    art.tooltip = set(
        "Interface\\Tooltips\\UI-Tooltip-Border",
        "Interface\\Tooltips\\UI-Tooltip-Background",
    );
    art.buttons = (|| {
        Some(Buttons {
            up: crop_button(assets, images, "Up")?,
            down: crop_button(assets, images, "Down")?,
            off: crop_button(assets, images, "Disabled")?,
        })
    })();
    if art.dialog.is_none() || art.tooltip.is_none() || art.buttons.is_none() {
        warn!("survivors: window frame art not readable, windows keep their flat look");
    }
}

/// Dress each new [`WowFrame`] node in its Backdrop.
pub(crate) fn skin_frames(
    mut commands: Commands,
    mut art: ResMut<WowArt>,
    assets: Option<ResMut<benilla_assets::WorldAssets>>,
    mut images: ResMut<Assets<Image>>,
    frames: Query<(Entity, &WowFrame), Without<WowSkinned>>,
    buttons: Query<(), (With<WowButton>, Without<WowSkinned>)>,
    mut nodes: Query<&mut Node>,
) {
    if frames.is_empty() && !art.tried && buttons.is_empty() {
        return;
    }
    let Some(mut assets) = assets else { return };
    if !art.tried {
        load(&mut art, &mut assets, &mut images);
    }
    for (e, frame) in &frames {
        let (set, e_px, insets, tint) = match frame.0 {
            FrameKind::Dialog => (&art.dialog, 32.0, UiRect::new(px(11.0), px(12.0), px(12.0), px(11.0)), Color::WHITE),
            FrameKind::Tooltip => (&art.tooltip, 16.0, UiRect::all(px(4.0)), Color::srgb(0.09, 0.09, 0.19)),
        };
        commands.entity(e).insert(WowSkinned);
        let Some(set) = set else { continue };
        if let Ok(mut n) = nodes.get_mut(e) {
            n.border = UiRect::ZERO;
            n.border_radius = BorderRadius::ZERO;
        }
        commands
            .entity(e)
            .remove::<(BackgroundGradient, BackgroundColor, BorderColor, BoxShadow)>()
            .with_children(|p| {
                // A full-bleed layer under the node's own content.
                p.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(0.0),
                        right: px(0.0),
                        top: px(0.0),
                        bottom: px(0.0),
                        ..default()
                    },
                    ZIndex(-1),
                    FocusPolicy::Pass,
                ))
                .with_children(|c| {
                    c.spawn((
                        tiled_bg_node(set.bg.clone(), e_px, 1.0, tint),
                        Node {
                            position_type: PositionType::Absolute,
                            left: insets.left,
                            right: insets.right,
                            top: insets.top,
                            bottom: insets.bottom,
                            ..default()
                        },
                        FocusPolicy::Pass,
                    ));
                    backdrop_border(c, &set.edges, e_px, Color::WHITE);
                });
            });
    }
}

/// The level-up chime, `SoundEntries` "LEVELUPSOUND" (`Sound\\Spells\\LevelUp.wav`), when the
/// picker opens. The glue sound player reads it from the archives.
pub(crate) fn level_up_sound(mut sound: MessageWriter<benilla_app::survivors_host::sound::GlueSound>) {
    sound.write(benilla_app::survivors_host::sound::GlueSound("LEVELUPSOUND"));
}

/// The game menu's open and close sounds (`igMainMenuOpen`, `igMainMenuClose`).
pub(crate) fn menu_open_sound(mut sound: MessageWriter<benilla_app::survivors_host::sound::GlueSound>) {
    sound.write(benilla_app::survivors_host::sound::GlueSound("igMainMenuOpen"));
}

pub(crate) fn menu_close_sound(mut sound: MessageWriter<benilla_app::survivors_host::sound::GlueSound>) {
    sound.write(benilla_app::survivors_host::sound::GlueSound("igMainMenuClose"));
}

/// Dress each new [`WowButton`] in the client's panel-button art.
pub(crate) fn skin_buttons(
    mut commands: Commands,
    art: Res<WowArt>,
    mut buttons: Query<(Entity, &mut Node), (With<WowButton>, Without<WowSkinned>)>,
) {
    for (e, mut node) in &mut buttons {
        let Some(up) = art.button(BtnState::Up) else { continue };
        node.border = UiRect::ZERO;
        node.border_radius = BorderRadius::ZERO;
        commands
            .entity(e)
            .insert((
                WowSkinned,
                ImageNode {
                    image: up,
                    image_mode: button_mode(),
                    ..default()
                },
            ))
            .remove::<(BackgroundGradient, BackgroundColor, BorderColor, BoxShadow)>();
    }
}

/// Hover and press for a skinned button that is not a kit button (the pause menu's): the same
/// tint [`super::kit::kit_visuals`] gives the kit's.
pub(crate) fn plain_button_tint(
    mut buttons: Query<
        (&Interaction, &mut ImageNode),
        (With<WowButton>, Without<super::kit::KitButton>, Changed<Interaction>),
    >,
) {
    for (interaction, mut img) in &mut buttons {
        img.color = match interaction {
            Interaction::None => Color::WHITE,
            Interaction::Hovered => Color::linear_rgb(1.5, 1.35, 1.35),
            Interaction::Pressed => Color::linear_rgb(0.8, 0.8, 0.8),
        };
    }
}

/// `MainMenuBar`: the 1024x43 bar art in four 256-wide pieces on the bottom edge, with the two
/// 128x128 end caps hanging 96 units over its ends (`MainMenuBar.xml`). Under the HUD's XP bar
/// and spell row.
pub(crate) fn spawn_bar(root: &mut ChildSpawnerCommands) {
    use super::hud::UiArt;
    const BAR: &str = "Interface\\MainMenuBar\\UI-MainMenuBar-Human";
    const CAP: &str = "Interface\\MainMenuBar\\UI-MainMenuBar-EndCap-Human";
    // Each piece's strip of the 256x256 sheet (left, right, top, bottom).
    const ART: [(f32, f32); 4] = [(0.832_031_25, 1.0), (0.582_031_25, 0.75), (0.332_031_25, 0.5), (0.082_031_25, 0.25)];
    let abs = |left: f32, w: f32, h: f32| Node {
        position_type: PositionType::Absolute,
        left: Val::Px(left),
        bottom: Val::Px(0.0),
        width: Val::Px(w),
        height: Val::Px(h),
        ..default()
    };
    let blank = || ImageNode {
        color: Color::NONE,
        ..default()
    };
    root.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Percent(50.0),
            bottom: Val::Px(0.0),
            margin: UiRect::left(Val::Px(-512.0)),
            width: Val::Px(1024.0),
            height: Val::Px(128.0),
            ..default()
        },
        bevy::ui::FocusPolicy::Pass,
    ))
    .with_children(|bar| {
        for (i, (t, b)) in ART.into_iter().enumerate() {
            bar.spawn((abs(256.0 * i as f32, 256.0, 43.0), blank(), UiArt::crop(BAR, [0.0, 1.0, t, b])));
        }
        bar.spawn((abs(-96.0, 128.0, 128.0), blank(), UiArt::crop(CAP, [0.0, 1.0, 0.0, 1.0])));
        let mut right = blank();
        right.flip_x = true;
        bar.spawn((abs(992.0, 128.0, 128.0), right, UiArt::crop(CAP, [0.0, 1.0, 0.0, 1.0])));
    });
}
