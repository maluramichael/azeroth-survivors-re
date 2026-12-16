//! The hero: its body, WASD movement over the terrain, the top-down camera, and its health.

use benilla_world::view::WorldCamera;
use benilla_world::world_point::WorldPoint;
use bevy::input::mouse::{AccumulatedMouseMotion, MouseScrollUnit, MouseWheel};
use bevy::prelude::*;

use super::data::{self, ClassDef};
use super::units::{self, flat, wow_to_bevy, yaw_toward, Fx, Marks, UnitSpec};
use super::worldmap::MapPin;
use super::{HeroState, Phase, Run, Selection};
use benilla_app::survivors_host::creature_anim::{move_flags, MovementState};
use benilla_app::survivors_host::net::{FieldChanged, Guid, ObjectStore};

#[derive(Component)]
pub(super) struct Hero {
    /// Vertical velocity in yards/second while airborne; 0 on the ground.
    pub(super) vy: f32,
    /// Height above the ground while airborne. Kept here, not in the transform: the creature
    /// ground clamp (`net::motion::ground_clamp_creatures`) re-seats every unit on the floor at
    /// the top of the frame, so the arc is re-applied over the ground each frame.
    pub(super) air: f32,
}

/// The body radius enemies stop at.
pub(super) const HERO_RADIUS: f32 = 0.7;

/// The hop's initial upward speed and the gravity that brings it back down — the reference
/// `CMovement` jump seed and gravity (`player/state.rs`'s `JUMP_SPEED` / `GRAVITY`).
const JUMP_SPEED: f32 = 7.955_547;
const GRAVITY: f32 = 19.291_105;

/// Radians of orbit per raw mouse unit while right-dragging.
const ORBIT_RATE: f32 = 0.008;
/// Elevation clamp (radians): ~10°..~83° above the horizon, so the camera never dives underground.
const PITCH_MIN: f32 = 0.18;
const PITCH_MAX: f32 = 1.45;
/// The tilt a run starts at.
const START_PITCH: f32 = 61.0 * std::f32::consts::PI / 180.0;
/// Left and right arrow turn the camera this fast, radians per second: WoW's keyboard turn rate.
const TURN_RATE: f32 = std::f32::consts::PI;
/// Wheel zoom range, yards from the hero's shoulders.
const ZOOM_MIN: f32 = 1.5;
const ZOOM_MAX: f32 = 70.0;
/// The shoulder view (T): the boom this long, the tilt this low (radians), so the horizon shows.
const SHOULDER_DIST: f32 = 5.5;
const SHOULDER_PITCH: f32 = 0.3;

/// The pick screen's idle orbit, radians per second.
const MENU_IDLE_RATE: f32 = 0.06;
/// Seconds after letting go of the drag before the idle orbit starts again, then ramps in over
/// [`MENU_IDLE_RAMP`].
const MENU_IDLE_DELAY: f32 = 3.0;
const MENU_IDLE_RAMP: f32 = 1.5;
/// The pick screen's default camera distance and zoom range, yards from the look-at point.
const MENU_DIST: f32 = 7.0;
const MENU_ZOOM_MIN: f32 = 3.5;
const MENU_ZOOM_MAX: f32 = 12.0;
/// The pick screen's default elevation (2.4 yards up at 7 out, seen from the 1.1 look-at height)
/// and the tilt range a drag may use, radians.
const MENU_PITCH: f32 = 0.184;
const MENU_PITCH_MIN: f32 = 0.05;
const MENU_PITCH_MAX: f32 = 0.5;
/// How fast the menu zoom settles on its target, per second.
const MENU_ZOOM_SMOOTH: f32 = 9.0;

#[derive(Resource)]
pub(super) struct CamRig {
    pub dist: f32,
    pub orbit: f32,
    /// Orbit azimuth (radians) around the hero; right-drag swings it during play.
    pub yaw: f32,
    /// Elevation above the horizon (radians), clamped so the camera never dives underground.
    pub pitch: f32,
    /// Pick-screen camera distance as drawn, easing toward `menu_zoom`; apart from `dist` so the
    /// menu zoom leaves the game camera alone.
    pub menu_dist: f32,
    /// Pick-screen zoom the wheel asks for.
    pub menu_zoom: f32,
    /// Pick-screen elevation (radians); a drag tilts it a little.
    pub menu_pitch: f32,
    /// A left drag that began over the 3D scene is under way at the pick screen.
    pub menu_drag: bool,
    /// Seconds since the pick-screen drag ended; the idle orbit waits for it to pass the delay.
    pub menu_idle: f32,
    /// In the shoulder view, the `(dist, pitch)` of the view to go back to.
    pub shoulder: Option<(f32, f32)>,
}

impl CamRig {
    /// T: from the view as it is to the shoulder view, and back to exactly that view.
    pub(super) fn toggle_shoulder(&mut self) {
        match self.shoulder.take() {
            Some((dist, pitch)) => {
                self.dist = dist;
                self.pitch = pitch;
            }
            None => {
                self.shoulder = Some((self.dist, self.pitch));
                self.dist = SHOULDER_DIST;
                self.pitch = SHOULDER_PITCH;
            }
        }
    }
}

impl Default for CamRig {
    fn default() -> Self {
        Self {
            dist: 30.0,
            orbit: 0.6,
            yaw: 0.0,
            pitch: START_PITCH,
            menu_dist: MENU_DIST,
            menu_zoom: MENU_DIST,
            menu_pitch: MENU_PITCH,
            menu_drag: false,
            menu_idle: MENU_IDLE_DELAY + MENU_IDLE_RAMP,
            shoulder: None,
        }
    }
}

/// Whether the cursor is over a piece of UI: a node that draws something (an image, a visible
/// background) or takes clicks, so panels without buttons count and the empty layout wrappers
/// around them do not. Nodes that cover most of the window (vignettes, fade layers) are not
/// panels and are skipped.
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct UiCover<'w, 's> {
    windows: Query<'w, 's, &'static Window, With<bevy::window::PrimaryWindow>>,
    nodes: Query<'w, 's, UiNode>,
}

/// What [`UiCover`] reads off a UI node to tell a panel from an empty layout wrapper.
type UiNode = (
    &'static ComputedNode,
    &'static bevy::ui::UiGlobalTransform,
    &'static InheritedVisibility,
    Option<&'static BackgroundColor>,
    Option<&'static ImageNode>,
    Option<&'static Interaction>,
);

impl UiCover<'_, '_> {
    pub(super) fn cursor_over_ui(&self) -> bool {
        let Ok(window) = self.windows.single() else {
            return false;
        };
        let Some(cursor) = window.physical_cursor_position() else {
            return false;
        };
        let screen = window.physical_size().as_vec2();
        self.nodes.iter().any(|(node, at, shown, fill, image, interaction)| {
            let size = node.size();
            let solid = interaction.is_some()
                || image.is_some_and(|i| i.color.alpha() > 0.0)
                || fill.is_some_and(|f| f.0.alpha() > 0.0);
            shown.get()
                && solid
                && size.x * size.y < 0.7 * screen.x * screen.y
                && node.contains_point(*at, cursor)
        })
    }
}

/// Where a battleground's runs start.
pub(super) fn arena(map: &data::MapDef) -> Vec3 {
    wow_to_bevy(map.center)
}

/// The world is the battleground being stood in ([`Selection::stage`]): entering one on another
/// continent worldports, which raises the loading screen until the new ground is in. The Undying
/// Run keeps the stream window's outer ring wide, so a hero that runs faster than the doodads and
/// WMOs of the next tile load does not hit the "focus not resident" backstop mid-run.
pub(super) fn follow_map(
    selection: Res<Selection>,
    current: Option<ResMut<benilla_world::world_map::CurrentMap>>,
    lookahead: Option<ResMut<benilla_world::terrain_stream::StreamLookahead>>,
) {
    if let Some(mut current) = current {
        let want = selection.stage_def().map;
        if current.0 != want {
            current.0 = want;
        }
    }
    if let Some(mut lookahead) = lookahead {
        let floor = if super::route::route_of(selection.stage).is_some() {
            super::route::ROUTE_STREAM_CHUNKS
        } else {
            0
        };
        if lookahead.outer_floor_chunks != floor {
            lookahead.outer_floor_chunks = floor;
        }
    }
}

/// The hero in the class trainer's look, weapons drawn.
pub(super) fn spawn_hero(
    commands: &mut Commands,
    class: &'static ClassDef,
    display: u32,
    race: u8,
    sex: u8,
    serial: u64,
    pos: Vec3,
) -> Entity {
    let bytes0 = u32::from(race)
        | u32::from(class.id) << 8
        | u32::from(sex) << 16
        | u32::from(class.power) << 24;
    let e = units::spawn_unit(
        commands,
        &UnitSpec {
            serial,
            display,
            scale: 1.0,
            level: 60,
            faction: units::FACTION_FRIENDLY,
            bytes0,
            weapons: class.weapons,
            sheath: class.sheath,
        },
        pos,
        0.0,
    );
    commands
        .entity(e)
        .insert((Hero { vy: 0.0, air: 0.0 }, Marks::buffs()));
    e
}

/// Marks the puppet a co-op host keeps for a guest. It is a body like the hero's but carries no
/// [`Hero`], so none of the systems that expect exactly one hero see it.
#[cfg_attr(not(all(feature = "coop", not(target_arch = "wasm32"))), allow(dead_code))]
#[derive(Component)]
pub(super) struct Peer {
    pub player: u8,
}

#[cfg_attr(not(all(feature = "coop", not(target_arch = "wasm32"))), allow(dead_code))]
/// What a hero of this class and look is built from, as [`spawn_hero`] builds it.
pub(super) fn hero_spec(
    class: &'static ClassDef,
    display: u32,
    race: u8,
    sex: u8,
    serial: u64,
) -> UnitSpec<'static> {
    UnitSpec {
        serial,
        display,
        scale: 1.0,
        level: 60,
        faction: units::FACTION_FRIENDLY,
        bytes0: u32::from(race)
            | u32::from(class.id) << 8
            | u32::from(sex) << 16
            | u32::from(class.power) << 24,
        weapons: class.weapons,
        sheath: class.sheath,
    }
}

/// A co-op guest's puppet on the host: the guest's hero body in the class trainer's look, without
/// [`Hero`]. The host adds its [`HeroState`].
#[cfg_attr(not(all(feature = "coop", not(target_arch = "wasm32"))), allow(dead_code))]
#[allow(clippy::too_many_arguments)]
pub(super) fn spawn_peer(
    commands: &mut Commands,
    class: &'static ClassDef,
    display: u32,
    race: u8,
    sex: u8,
    serial: u64,
    pos: Vec3,
    player: u8,
) -> Entity {
    let e = units::spawn_unit(commands, &hero_spec(class, display, race, sex, serial), pos, 0.0);
    commands
        .entity(e)
        .insert((Peer { player }, Marks::buffs(), MapPin::Ally));
    e
}

/// Midday over the battleground, whatever the clock says.
pub(super) const MINUTE_OF_DAY: u32 = 780;

pub(super) fn daylight(debug: Option<ResMut<benilla_world::dev_state::DebugState>>) {
    let Some(mut debug) = debug else { return };
    if debug.lighting.follow_server_time || debug.lighting.manual_minute != MINUTE_OF_DAY {
        debug.lighting.follow_server_time = false;
        debug.lighting.manual_minute = MINUTE_OF_DAY;
    }
}

/// The ground under the mouse cursor, `None` with the cursor off the window. The aimed mobility
/// spells (Blink, Charge) go toward it.
#[derive(Resource, Default)]
pub(super) struct AimPoint(pub(super) Option<Vec3>);

/// Cast the cursor onto the terrain: the camera ray meets the plane at the hero's height, then the
/// terrain height there, a few times over, which settles on hills within a frame.
pub(super) fn aim_cursor(
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    cams: Query<(&Camera, &Transform), With<WorldCamera>>,
    hero: Query<&Transform, (With<Hero>, Without<WorldCamera>)>,
    world: WorldPoint,
    mut aim: ResMut<AimPoint>,
) {
    let point = (|| {
        let cursor = windows.single().ok()?.cursor_position()?;
        let (cam, tf) = cams.single().ok()?;
        let ray = cam
            .viewport_to_world(&GlobalTransform::from(*tf), cursor)
            .ok()?;
        let mut y = hero.single().ok()?.translation.y;
        let mut at = None;
        for _ in 0..4 {
            if ray.direction.y.abs() < 1e-4 {
                break;
            }
            let t = (y - ray.origin.y) / ray.direction.y;
            if t <= 0.0 {
                break;
            }
            let p = ray.origin + *ray.direction * t;
            at = Some(p);
            match world.terrain_height_under(p) {
                Some(h) if (h - y).abs() > 0.05 => y = h,
                _ => break,
            }
        }
        at
    })();
    if aim.0 != point {
        aim.0 = point;
    }
}

/// The hero's collision capsule: the player's radius, and a height that with [`BODY_LIFT`] reaches
/// the player's 2.03 yd.
const BODY_RADIUS: f32 = 1.0 / 3.0;
const BODY_HEIGHT: f32 = 1.5;
/// How far the capsule's foot hangs above the hero's feet (yd). The height follows the terrain
/// whatever the walls say, so kerbs, steps and ground lumps below this are walked over, and a jump
/// clears more.
const BODY_LIFT: f32 = 0.5;

/// Moves `feet` by `vel` over `dt`, stopped and slid along by the solid world (trees, rocks,
/// buildings, cliffs): the walk of `player/mover.rs`, minus its step and ground logic. Only the
/// horizontal part comes back; the caller owns the height.
fn collide_step(
    collision: &benilla_world::collision::WorldCollision,
    body: &avian3d::prelude::Collider,
    feet: Vec3,
    vel: Vec3,
    dt: std::time::Duration,
) -> Vec3 {
    let from = feet + Vec3::Y * (BODY_LIFT + BODY_HEIGHT * 0.5);
    let out = collision.slide_body(
        body,
        from,
        vel,
        dt,
        &avian3d::character_controller::move_and_slide::MoveAndSlideConfig::default(),
        |_| avian3d::character_controller::move_and_slide::MoveAndSlideHitResponse::Accept,
    );
    feet + Vec3::new(out.position.x - from.x, 0.0, out.position.z - from.z)
}

/// WASD over the terrain within the battleground's [`super::route::Bounds`], and the streaming
/// focus on the hero. The walk is blocked by the world's colliders ([`collide_step`]), auto mode's
/// too.
#[allow(clippy::too_many_arguments)]
pub(super) fn drive_hero(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    phase: Res<State<Phase>>,
    run: Res<Run>,
    selection: Res<Selection>,
    bounds: Res<super::route::Bounds>,
    rig: Res<CamRig>,
    pad: Res<super::pad::PadMove>,
    world: WorldPoint,
    collision: benilla_world::collision::WorldCollision,
    mut body: Local<Option<avian3d::prelude::Collider>>,
    auto: Option<Res<super::auto::Auto>>,
    mut player: ResMut<benilla_app::survivors_host::player::Player>,
    mut hero: Query<(&mut Transform, &mut MovementState, &mut Hero)>,
) {
    let focus = match hero.single_mut() {
        Ok((mut tf, mut mv, mut hm)) => {
            let dt = time.delta_secs();
            let mut dir = Vec3::ZERO;
            // Under the player's keys the hero faces the camera's forward and strafes or
            // backpedals against it; driven, he faces where he runs.
            let mut face = None;
            // A stick's lean is a share of full speed; the keys always run flat out.
            let mut lean = 1.0;
            if let Some(auto) = auto
                .as_deref()
                .filter(|_| *phase.get() == Phase::Playing && run.dead_t.is_none())
            {
                dir = super::auto::steer(auto);
            } else if *phase.get() == Phase::Playing && run.dead_t.is_none() {
                let (d, l, f) = walk_input(&keys, pad.0, rig.yaw);
                (dir, lean, face) = (d, l, Some(f));
            }
            let mut pos = tf.translation;
            if dir != Vec3::ZERO && dt > 0.0 {
                let dir = dir.normalize();
                let speed = run.stats().speed
                    * run.haste_mult()
                    * super::route::travel_speed(&selection)
                    * lean;
                let body = body.get_or_insert_with(|| {
                    avian3d::prelude::Collider::capsule(
                        BODY_RADIUS,
                        BODY_HEIGHT - 2.0 * BODY_RADIUS,
                    )
                });
                pos = collide_step(&collision, body, pos, dir * speed, time.delta());
                mv.speed = speed;
                let look = face.unwrap_or(dir);
                mv.flags = gait(look, dir);
                let target = Quat::from_rotation_y(yaw_toward(look));
                tf.rotation = tf.rotation.slerp(target, (dt * 20.0).min(1.0));
            } else if mv.speed != 0.0 || mv.flags != 0 {
                mv.speed = 0.0;
                mv.flags = 0;
            }
            // Just entered another battleground: start at its centre; else stay inside.
            pos = bounds.hold(pos);
            let ground = world.terrain_height_under(pos).unwrap_or(pos.y);
            let playing = *phase.get() == Phase::Playing && run.dead_t.is_none();
            // Space hops: lift off the terrain, then gravity brings the hero back down.
            if playing && keys.just_pressed(KeyCode::Space) && hm.vy == 0.0 && hm.air == 0.0 {
                hm.vy = JUMP_SPEED;
            }
            if playing && (hm.vy != 0.0 || hm.air > 0.0) {
                hm.vy -= GRAVITY * dt;
                hm.air += hm.vy * dt;
                if hm.air <= 0.0 {
                    hm.air = 0.0;
                    hm.vy = 0.0;
                }
            } else {
                hm.air = 0.0;
                hm.vy = 0.0;
            }
            pos.y = ground + hm.air;
            // Feed the animation driver: `vertical_speed`'s sign and the `FALLING` flag are what
            // select the Jump (37/38) / Fall (40) animation (`creature_anim::select`).
            mv.vertical_speed = hm.vy;
            if hm.vy != 0.0 {
                mv.flags |= move_flags::FALLING;
            }
            if tf.translation != pos {
                tf.translation = pos;
            }
            pos
        }
        Err(_) => {
            let mut p = arena(selection.stage_def());
            if let Some(h) = world.terrain_height_under(p) {
                p.y = h;
            }
            p
        }
    };
    // The terrain streams and the loading screen waits on the ground under this.
    player.active = true;
    player.detached = false;
    player.settling = false;
    player.world_stale = false;
    player.pos = focus;
}

/// The camera's turn for a frame's mouse motion, `(yaw, pitch)` in radians: the raw counts times
/// the rate and the player's sensitivity, linear and unrounded, so a slow drag split over many
/// frames turns as far as one fast motion.
/// What the player asks of the hero: the world direction (not normalised), the share of full speed
/// and where he faces. W and S run, A and D strafe (the left and right arrows turn the camera
/// instead, [`place_camera`]), all against the camera's `yaw`; the left stick's lean `pad` only
/// counts while no key asks, and sets the share of speed.
fn walk_input(keys: &ButtonInput<KeyCode>, pad: Vec2, yaw: f32) -> (Vec3, f32, Vec3) {
    let mut dir = Vec3::ZERO;
    let mut lean = 1.0;
    if keys.any_pressed([KeyCode::KeyW, KeyCode::ArrowUp]) {
        dir.z -= 1.0;
    }
    if keys.any_pressed([KeyCode::KeyS, KeyCode::ArrowDown]) {
        dir.z += 1.0;
    }
    if keys.pressed(KeyCode::KeyA) {
        dir.x -= 1.0;
    }
    if keys.pressed(KeyCode::KeyD) {
        dir.x += 1.0;
    }
    if dir == Vec3::ZERO && pad != Vec2::ZERO {
        dir = Vec3::new(pad.x, 0.0, -pad.y);
        lean = pad.length().min(1.0);
    }
    let (sy, cy) = yaw.sin_cos();
    (
        Vec3::new(dir.x * cy + dir.z * sy, 0.0, dir.z * cy - dir.x * sy),
        lean,
        Vec3::new(-sy, 0.0, -cy),
    )
}

/// The arm length after `notches` of wheel (positive away from you, zooming in): each notch is a
/// 12 % step of the length, at most half to one and a half times per event, kept within `lo..=hi`.
fn zoomed(dist: f32, notches: f32, lo: f32, hi: f32) -> f32 {
    (dist * (1.0 - 0.12 * notches).clamp(0.5, 1.5)).clamp(lo, hi)
}

/// How far the pick screen's idle orbit has eased in: 0 until the delay has passed, 1 after the ramp.
fn idle_ease(idle: f32) -> f32 {
    ((idle - MENU_IDLE_DELAY) / MENU_IDLE_RAMP).clamp(0.0, 1.0)
}

pub(super) fn orbit_step(delta: Vec2, sensitivity: f32, invert_pitch: bool) -> Vec2 {
    let rate = ORBIT_RATE * sensitivity;
    let flip = if invert_pitch { -1.0 } else { 1.0 };
    Vec2::new(-delta.x * rate, flip * delta.y * rate)
}

/// Let go of the mouse buttons when the page loses focus or the pointer leaves it. A release that
/// lands elsewhere (alt-tab mid-drag, a browser or OS popup) never reaches the game, so the button
/// would read as held and the unlocked camera would swing with every move until both buttons were
/// clicked again. Survivors only: the engine's mouse-look keeps its buttons across a deactivate,
/// as 1.12.1 does.
pub(super) fn drop_stray_buttons(
    mut focus: MessageReader<bevy::window::WindowFocused>,
    mut left: MessageReader<bevy::window::CursorLeft>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
) {
    let lost = focus.read().any(|f| !f.focused);
    if lost | (left.read().count() > 0) {
        mouse.release_all();
    }
}

/// At the menu a slow orbit the player can take over: a left drag that began over the scene swings
/// and tilts it, the wheel zooms, and the orbit resumes where it was left. In play, a drag with
/// either mouse button swings and tilts it around the hero, as in WoW.
#[allow(clippy::too_many_arguments)]
pub(super) fn place_camera(
    time: Res<Time<Real>>,
    phase: Res<State<Phase>>,
    mut rig: ResMut<CamRig>,
    mut wheel: MessageReader<MouseWheel>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    keys: Res<ButtonInput<KeyCode>>,
    player: Res<benilla_app::survivors_host::player::Player>,
    ui: UiCover,
    world: WorldPoint,
    collision: benilla_world::collision::WorldCollision,
    // The player's camera settings, and the world maps, which take the wheel for their own zoom
    // while open ([`super::worldmap`]).
    (prefs, run_map, hub_map): (
        Res<super::prefs::Prefs>,
        Res<super::worldmap::WorldMapUi>,
        Res<super::worldmap::HubMapUi>,
    ),
    mut shake: ResMut<super::prefs::Shake>,
    // The arm length as drawn, pulled in by obstacles; 0 means "not set yet" and takes the
    // first target as it is.
    mut arm: Local<f32>,
    hero: Query<&Transform, (With<Hero>, Without<WorldCamera>)>,
    mut cams: Query<&mut Transform, With<WorldCamera>>,
) {
    // With no hero yet, the focus `drive_hero` grounded.
    let focus = hero.single().map_or(player.pos, |t| t.translation);
    let menu = *phase.get() == Phase::Menu;
    let dt = time.delta_secs();
    // Multiplicative, so a notch moves as far by eye close in as far out; all the way down to an
    // over-the-shoulder view. At the menu it moves the pick screen's own zoom, and not at all
    // while the cursor is over a panel.
    let over_ui = menu && ui.cursor_over_ui();
    let map_open = run_map.open || (menu && hub_map.open);
    for w in wheel.read() {
        if map_open {
            continue;
        }
        let notches = match w.unit {
            MouseScrollUnit::Line => w.y,
            MouseScrollUnit::Pixel => w.y * 0.02,
        };
        if !menu {
            rig.dist = zoomed(rig.dist, notches, ZOOM_MIN, ZOOM_MAX);
        } else if !over_ui {
            rig.menu_zoom = zoomed(rig.menu_zoom, notches, MENU_ZOOM_MIN, MENU_ZOOM_MAX);
        }
    }
    let (eye, look) = if menu {
        // A drag counts only if the press landed on the scene, and ends with the button.
        if mouse.just_pressed(MouseButton::Left) && !over_ui {
            rig.menu_drag = true;
        }
        if rig.menu_drag && !mouse.pressed(MouseButton::Left) {
            rig.menu_drag = false;
        }
        if rig.menu_drag {
            rig.menu_idle = 0.0;
            let turn = orbit_step(motion.delta, prefs.camera_sensitivity, false);
            rig.orbit += turn.x;
            rig.menu_pitch = (rig.menu_pitch + turn.y).clamp(MENU_PITCH_MIN, MENU_PITCH_MAX);
        } else {
            rig.menu_idle += dt;
            // Ease the idle orbit in, so it does not lurch into motion; the tilt drifts home with it.
            let ease = idle_ease(rig.menu_idle);
            rig.orbit += dt * MENU_IDLE_RATE * ease;
            rig.menu_pitch += (MENU_PITCH - rig.menu_pitch) * (1.0 - (-0.8 * ease * dt).exp());
        }
        rig.menu_dist += (rig.menu_zoom - rig.menu_dist) * (1.0 - (-MENU_ZOOM_SMOOTH * dt).exp());
        let (sy, cy) = rig.orbit.sin_cos();
        let (sp, cp) = rig.menu_pitch.sin_cos();
        let look = focus + Vec3::Y * 1.1;
        let mut eye = look + Vec3::new(cp * sy, sp, cp * cy) * rig.menu_dist;
        // Never under the ground: a low tilt on a slope would bury the lens.
        if let Some(h) = world.terrain_height_under(eye) {
            eye.y = eye.y.max(h + 0.6);
        }
        // The in-run arm starts afresh when the run does.
        *arm = 0.0;
        (eye, look)
    } else {
        // Either mouse button drags the camera around the hero, as in WoW.
        if mouse.any_pressed([MouseButton::Left, MouseButton::Right]) {
            let turn = orbit_step(motion.delta, prefs.camera_sensitivity, prefs.invert_pitch);
            rig.yaw += turn.x;
            rig.pitch = (rig.pitch + turn.y).clamp(PITCH_MIN, PITCH_MAX);
        }
        // The left and right arrows turn it, so one hand runs and strafes on WASD while the
        // other turns.
        if *phase.get() == Phase::Playing {
            if keys.just_pressed(KeyCode::KeyT) {
                rig.toggle_shoulder();
            }
            let turn = f32::from(u8::from(keys.pressed(KeyCode::ArrowLeft)))
                - f32::from(u8::from(keys.pressed(KeyCode::ArrowRight)));
            rig.yaw += turn * TURN_RATE * dt;
        }
        let (sy, cy) = rig.yaw.sin_cos();
        let (sp, cp) = rig.pitch.sin_cos();
        let look = focus + Vec3::Y * 1.4;
        // Trees and buildings between the hero and the lens pull the eye in along the boom: fast
        // in, slowly back out, so passing a trunk does not make the picture flicker.
        let dir = Vec3::new(cp * sy, sp, cp * cy);
        let hit = collision.cast_camera(look, dir * rig.dist, false);
        let target = arm_target(rig.dist, hit);
        *arm = ease_arm(*arm, target, dt);
        let mut eye = look + dir * *arm;
        // Never under the ground: a low tilt on a slope would bury the lens.
        if let Some(h) = world.terrain_height_under(eye) {
            eye.y = eye.y.max(h + 0.6);
        }
        let mut look = look;
        if prefs.camera_shake && shake.trauma > 0.0 {
            let (de, dl) = shake_offsets(shake.trauma, time.elapsed_secs(), *arm);
            eye += de;
            look += dl;
        }
        (eye, look)
    };
    // Always decays, shake on or off, so it never piles up.
    if shake.trauma > 0.0 {
        shake.trauma = (shake.trauma - SHAKE_DECAY * dt).max(0.0);
    }
    let placed = Transform::from_translation(eye).looking_at(look, Vec3::Y);
    for mut cam in &mut cams {
        *cam = placed;
    }
}

/// The closest the boom is pulled in by an obstacle, yards (never past the zoom the player asked
/// for).
const ARM_MIN: f32 = 2.0;
/// Time constants of the arm, seconds: pulled in by an obstacle it settles in about 0.1 s, let
/// out again in about 0.5 s.
const ARM_IN_TAU: f32 = 0.03;
const ARM_OUT_TAU: f32 = 0.17;

/// Largest shake offset of the eye, yards, at full trauma.
const SHAKE_MAX_OFFSET: f32 = 0.35;
/// Largest shake tilt of the view, radians (a degree), at full trauma.
const SHAKE_MAX_ANGLE: f32 = 0.017_5;
/// Trauma lost per second.
const SHAKE_DECAY: f32 = 1.6;

/// The arm length the camera wants: the zoom `dist`, or where the trace `hit` an obstacle (the
/// distance along the boom the probe may reach), but not under [`ARM_MIN`].
fn arm_target(dist: f32, hit: Option<f32>) -> f32 {
    match hit {
        Some(d) => d.max(ARM_MIN.min(dist)).min(dist),
        None => dist,
    }
}

/// One step of the drawn arm length toward `target`: a quick pull in, a slow let out. An `arm` of
/// zero is unset and takes the target at once.
fn ease_arm(arm: f32, target: f32, dt: f32) -> f32 {
    if arm <= 0.0 {
        return target;
    }
    let tau = if target < arm { ARM_IN_TAU } else { ARM_OUT_TAU };
    arm + (target - arm) * (1.0 - (-dt / tau).exp())
}

/// Smooth noise in -1..1 from a sum of three sines; `seed` decorrelates the channels.
fn shake_noise(t: f32, seed: f32) -> f32 {
    0.5 * (t * 13.0 + seed).sin()
        + 0.3 * (t * 21.0 + seed * 1.7).sin()
        + 0.2 * (t * 34.0 + seed * 2.9).sin()
}

/// How far a shake of `trauma` (0..1) moves the eye and the look point at time `t` seconds, for
/// an arm of `arm` yards: scaled by trauma squared, so small knocks barely show. The look point
/// moves by the tilt's worth at that distance. Each axis stays within `trauma^2` times
/// [`SHAKE_MAX_OFFSET`] (eye) or `arm * tan(SHAKE_MAX_ANGLE)` (look).
fn shake_offsets(trauma: f32, t: f32, arm: f32) -> (Vec3, Vec3) {
    let k = trauma.clamp(0.0, 1.0).powi(2);
    let eye = Vec3::new(shake_noise(t, 1.0), shake_noise(t, 2.3), shake_noise(t, 3.7))
        * (k * SHAKE_MAX_OFFSET);
    let look = Vec3::new(shake_noise(t, 4.1), shake_noise(t, 5.9), shake_noise(t, 7.3))
        * (k * arm * SHAKE_MAX_ANGLE.tan());
    (eye, look)
}

/// Damage the hero takes from one blow, after immunity, armour and the shield; returns what got
/// through.
pub(super) fn hurt_hero(hero: &mut HeroState, raw: f32) -> f32 {
    if hero.immune_t > 0.0 || hero.dead_t.is_some() || hero.picking || super::debug::god() {
        return 0.0;
    }
    let mut dmg = (raw - hero.stats().armor).max(1.0);
    if hero.shield_t > 0.0 && hero.shield > 0.0 {
        let absorbed = dmg.min(hero.shield);
        hero.shield -= absorbed;
        dmg -= absorbed;
    }
    hero.hp -= dmg;
    dmg
}

/// This machine's hero is choosing cards while the co-op world goes on ([`HeroState::picking`]).
pub(super) fn mark_picking(
    phase: Res<State<Phase>>,
    role: Res<super::NetRole>,
    mut run: ResMut<Run>,
) {
    let picking = *phase.get() == Phase::LevelUp && *role != super::NetRole::Solo;
    if run.picking != picking {
        run.picking = picking;
    }
}

/// Seconds every hero lies before the run is lost.
const DOWN_SECS: f32 = 3.0;

/// The clock, regeneration, the timed buffs and their visuals, death and victory. A co-op guest's
/// puppet on the host lives by the same rules. Alone the run ends when the hero falls; in a party
/// a fallen hero waits to be revived ([`revive`]) and the run ends when all have lain
/// [`DOWN_SECS`].
pub(super) fn hero_vitals(
    time: Res<Time>,
    selection: Res<Selection>,
    mut run: ResMut<Run>,
    mut next: ResMut<NextState<Phase>>,
    mut hero: Query<(Entity, &Guid, &mut ObjectStore, &mut Marks), With<Hero>>,
    mut peers: Query<
        (Entity, &Guid, &mut ObjectStore, &mut Marks, &mut HeroState),
        (With<Peer>, Without<Hero>),
    >,
    mut fields: MessageWriter<FieldChanged>,
    mut fx: Fx,
    mut chat: MessageWriter<super::chatlog::ChatLine>,
    mut mail: ResMut<super::GuestMail>,
    mut all_down: Local<f32>,
) {
    let dt = time.delta_secs();
    for (entity, guid, mut store, mut marks, mut state) in &mut peers {
        if state.dead_t.is_none() {
            tend(&mut state, dt);
            show_buffs(&state, &mut marks);
        }
        marks.flush(entity, guid.0, &mut store, &mut fields);
        if let Some(t) = state.dead_t.as_mut() {
            *t += dt;
        } else if state.hp <= 0.0 {
            fall(&mut state, &mut store, &mut marks);
            marks.flush(entity, guid.0, &mut store, &mut fields);
            mail.0.push((entity, super::Mail::Line(DOWN_LINE.into())));
            info!("survivors: a guest's hero is down");
        }
    }
    let Ok((entity, guid, mut store, mut marks)) = hero.single_mut() else {
        return;
    };
    let party = !peers.is_empty();
    if let Some(t) = run.dead_t.as_mut() {
        *t += dt;
    }
    let standing = run.dead_t.is_none() || peers.iter().any(|(.., s)| s.dead_t.is_none());
    run.party_down = !standing;
    if !party {
        *all_down = 0.0;
        if run.dead_t.is_some_and(|t| t > DOWN_SECS) {
            next.set(Phase::GameOver);
        }
        if run.dead_t.is_some() {
            return;
        }
    } else if !standing {
        *all_down += dt;
        if *all_down > DOWN_SECS {
            next.set(Phase::GameOver);
        }
        return;
    } else {
        *all_down = 0.0;
    }
    // The debug mode's F5 holds the clock with the waves ([`super::debug`]).
    if !super::debug::waves_held() {
        run.elapsed += dt;
    }
    if run.dead_t.is_none() {
        tend(&mut run.me, dt);
        show_buffs(&run.me, &mut marks);
        marks.flush(entity, guid.0, &mut store, &mut fields);
        if run.hp <= 0.0 {
            fall(&mut run.me, &mut store, &mut marks);
            marks.flush(entity, guid.0, &mut store, &mut fields);
            if party {
                chat.write(super::chatlog::ChatLine::system(DOWN_LINE));
                info!("survivors: this hero is down; the party fights on");
            }
            return;
        }
    }
    // A bonus fight past the finale ([`super::Run::encore`]) holds the bell until it ends. A
    // route has no bell: it is won at its end ([`super::route`]).
    if run.elapsed >= data::VICTORY_SECS
        && !run.encore
        && super::route::route_of(selection.stage).is_none()
    {
        run.won = true;
        // A last flourish before the results.
        fx.cast(entity, 642, &[entity], None);
        next.set(Phase::GameOver);
    }
}

/// Said to a hero that fell while others stand.
const DOWN_LINE: &str =
    "You are down. A party member who stands beside you for three seconds gets you back up.";

/// How near a party member must stand to a fallen hero, and how long, to get it back up; and the
/// share of health it gets up with.
const REVIVE_REACH: f32 = 3.0;
const REVIVE_SECS: f32 = 3.0;
const REVIVE_HEALTH: f32 = 0.5;
/// The light that plays on a fallen hero while someone revives it, once a second, and as it gets
/// up: Resurrection's (2006). Unverified against Spell.dbc that its kit shows on the target.
const REVIVE_SPELL: u32 = 2006;

/// One frame of a fallen hero's revival ([`revive_step`]).
#[derive(Debug, PartialEq, Eq)]
enum Revival {
    /// No one beside it, or it stands.
    Idle,
    /// Someone is beside it; `pulse` on the first frame and on each new second.
    Going { pulse: bool },
    /// It gets up now.
    Up,
}

/// `hero` at the end of `dt` with a helper beside it or not: the count runs on, starts over, or
/// gets the hero up with [`REVIVE_HEALTH`] of its health.
fn revive_step(hero: &mut HeroState, helped: bool, dt: f32) -> Revival {
    if hero.dead_t.is_none() || !helped {
        hero.revive = 0.0;
        return Revival::Idle;
    }
    let before = hero.revive;
    hero.revive += dt;
    if hero.revive >= REVIVE_SECS {
        hero.revive = 0.0;
        hero.dead_t = None;
        hero.hp = hero.stats().max_hp * REVIVE_HEALTH;
        return Revival::Up;
    }
    Revival::Going {
        pulse: before == 0.0 || before.floor() < hero.revive.floor(),
    }
}

/// A fallen hero with a standing party member beside it (not one choosing cards) gets up after
/// [`REVIVE_SECS`] with half its health; walking away starts the count over.
pub(super) fn revive(
    time: Res<Time>,
    mut run: ResMut<Run>,
    mut hero: Query<(Entity, &Transform, &mut ObjectStore), With<Hero>>,
    mut peers: Query<(Entity, &Transform, &mut ObjectStore, &mut HeroState), (With<Peer>, Without<Hero>)>,
    mut fx: Fx,
    mut chat: MessageWriter<super::chatlog::ChatLine>,
    mut mail: ResMut<super::GuestMail>,
) {
    let dt = time.delta_secs();
    let Ok((me, my_tf, mut my_store)) = hero.single_mut() else {
        return;
    };
    // Who can help: every standing hero that is not choosing cards.
    let mut helpers: Vec<Vec3> = Vec::new();
    if run.dead_t.is_none() && !run.picking {
        helpers.push(my_tf.translation);
    }
    helpers.extend(
        peers
            .iter()
            .filter(|(.., s)| s.dead_t.is_none() && !s.picking)
            .map(|(_, tf, ..)| tf.translation),
    );
    let helped = |at: Vec3| helpers.iter().any(|h| flat(*h - at).length() <= REVIVE_REACH);
    match revive_step(&mut run.me, helped(my_tf.translation), dt) {
        Revival::Up => {
            units::revive_unit(&mut my_store);
            fx.cast(me, REVIVE_SPELL, &[me], None);
            chat.write(super::chatlog::ChatLine::system("You are back on your feet."));
            info!("survivors: this hero is back on its feet");
        }
        Revival::Going { pulse: true } => fx.impact(me, REVIVE_SPELL),
        Revival::Going { pulse: false } | Revival::Idle => {}
    }
    for (p, tf, mut store, mut state) in &mut peers {
        match revive_step(&mut state, helped(tf.translation), dt) {
            Revival::Up => {
                units::revive_unit(&mut store);
                fx.cast(p, REVIVE_SPELL, &[p], None);
                mail.0.push((p, super::Mail::Line("You are back on your feet.".into())));
                info!("survivors: a guest's hero is back on its feet");
            }
            Revival::Going { pulse: true } => fx.impact(p, REVIVE_SPELL),
            Revival::Going { pulse: false } | Revival::Idle => {}
        }
    }
}

/// One frame of a standing hero's timers and healing.
fn tend(hero: &mut HeroState, dt: f32) {
    let stats = hero.stats();
    for t in [&mut hero.shield_t, &mut hero.immune_t, &mut hero.thorns_t] {
        *t = (*t - dt).max(0.0);
    }
    let mut heal = stats.regen * dt;
    if hero.heal_t > 0.0 {
        heal += hero.heal_rate * dt.min(hero.heal_t);
        hero.heal_t = (hero.heal_t - dt).max(0.0);
    }
    hero.hp = (hero.hp + heal).min(stats.max_hp);
}

/// The buffs show as their own state kits: the shield bubble, the immunity glow, the orbs.
fn show_buffs(hero: &HeroState, marks: &mut Marks) {
    let mut shown: Vec<u32> = Vec::new();
    if hero.shield_t > 0.0 && hero.shield > 0.0 {
        shown.push(17);
    }
    if hero.immune_t > 0.0 {
        shown.push(642);
    }
    if hero.thorns_t > 0.0 {
        shown.push(hero.thorns_spell);
    }
    if hero.heal_t > 0.0 {
        shown.push(774);
    }
    for owned in &hero.abilities {
        if owned.def.key == "lightning_shield" {
            shown.push(owned.def.spell);
        }
    }
    if hero.passives.iter().any(|(p, _)| p.key == "renew") {
        shown.push(139);
    }
    marks.set(&shown);
}

/// The hero falls: the body plays its death and the buffs go.
fn fall(hero: &mut HeroState, store: &mut ObjectStore, marks: &mut Marks) {
    hero.hp = 0.0;
    hero.dead_t = Some(0.0);
    units::kill_unit(store);
    marks.clear();
}

/// The movement flags for running `dir` while facing `look`: forward, backpedal or strafe, by
/// which quarter the run falls in, so the walk, backpedal and strafe animations play.
fn gait(look: Vec3, dir: Vec3) -> u32 {
    let ahead = look.dot(dir);
    // Positive when `dir` is to the hero's left: WoW faces -Z with +X on the right.
    let left = look.cross(dir).y;
    let quarter = std::f32::consts::FRAC_1_SQRT_2;
    if ahead >= quarter {
        move_flags::FORWARD
    } else if ahead <= -quarter {
        move_flags::BACKWARD
    } else if left > 0.0 {
        move_flags::STRAFE_LEFT
    } else {
        move_flags::STRAFE_RIGHT
    }
}

/// The ground-plane distance from the hero, the measure every range in the mode uses.
pub(super) fn reach(hero: Vec3, other: Vec3) -> f32 {
    flat(other - hero).length()
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::window::{CursorLeft, WindowFocused};

    fn held_left() -> World {
        let mut world = World::new();
        world.init_resource::<Messages<WindowFocused>>();
        world.init_resource::<Messages<CursorLeft>>();
        let mut mouse = ButtonInput::<MouseButton>::default();
        mouse.press(MouseButton::Left);
        world.insert_resource(mouse);
        world
    }

    fn left_held(world: &World) -> bool {
        world.resource::<ButtonInput<MouseButton>>().pressed(MouseButton::Left)
    }

    /// Playbook case 8: counts times the setting, and small motions are not lost over frames.
    #[test]
    fn the_camera_turns_by_counts_times_sensitivity() {
        let one = orbit_step(Vec2::new(100.0, 40.0), 1.0, false);
        assert!((one.x + 100.0 * ORBIT_RATE).abs() < 1e-6, "a drag right turns the yaw down");
        assert!((one.y - 40.0 * ORBIT_RATE).abs() < 1e-6);
        let double = orbit_step(Vec2::new(100.0, 40.0), 2.0, false);
        assert!((double - one * 2.0).length() < 1e-6, "the sensitivity scales it");
        let inverted = orbit_step(Vec2::new(100.0, 40.0), 1.0, true);
        assert_eq!(inverted, Vec2::new(one.x, -one.y), "inverted pitch flips only the tilt");
        // A hundred frames of a tenth of a count each turn as far as ten counts at once.
        let slow: Vec2 = (0..100).map(|_| orbit_step(Vec2::splat(0.1), 1.0, false)).sum();
        let fast = orbit_step(Vec2::splat(10.0), 1.0, false);
        assert!((slow - fast).length() < 1e-5, "{slow} vs {fast}");
    }

    #[test]
    fn a_fallen_hero_gets_up_after_three_seconds_beside_a_friend() {
        let class = &data::CLASSES[0];
        let mut hero = HeroState::new(class, 1, Default::default(), Default::default());
        assert_eq!(revive_step(&mut hero, true, 1.0), Revival::Idle, "a standing hero");
        hero.hp = 0.0;
        hero.dead_t = Some(0.0);
        assert_eq!(revive_step(&mut hero, true, 0.5), Revival::Going { pulse: true });
        assert_eq!(revive_step(&mut hero, true, 0.2), Revival::Going { pulse: false });
        assert_eq!(revive_step(&mut hero, true, 0.5), Revival::Going { pulse: true });
        // Walking away starts over.
        assert_eq!(revive_step(&mut hero, false, 0.1), Revival::Idle);
        assert_eq!(hero.revive, 0.0);
        for _ in 0..29 {
            assert_ne!(revive_step(&mut hero, true, 0.1), Revival::Up);
        }
        assert_eq!(revive_step(&mut hero, true, 0.11), Revival::Up);
        assert!(hero.dead_t.is_none());
        assert!((hero.hp / hero.stats().max_hp - REVIVE_HEALTH).abs() < 1e-4);
    }

    #[test]
    fn the_shake_stays_within_its_bounds_and_dies_with_trauma() {
        let arm = 30.0;
        for i in 0..400 {
            let t = i as f32 * 0.05;
            for trauma in [0.2_f32, 0.5, 1.0] {
                let (e, l) = shake_offsets(trauma, t, arm);
                let k = trauma * trauma;
                assert!(e.abs().max_element() <= k * SHAKE_MAX_OFFSET + 1e-4);
                assert!(l.abs().max_element() <= k * arm * SHAKE_MAX_ANGLE.tan() + 1e-4);
            }
            assert_eq!(shake_offsets(0.0, t, arm), (Vec3::ZERO, Vec3::ZERO));
        }
        let (e, _) = shake_offsets(1.0, 0.7, arm);
        assert!(e.length() > 0.0, "a full shake does move the eye");
    }

    #[test]
    fn t_goes_to_the_shoulder_view_and_back_to_the_view_it_left() {
        let mut rig = CamRig {
            dist: 42.0,
            pitch: 0.9,
            ..CamRig::default()
        };
        rig.toggle_shoulder();
        assert_eq!((rig.dist, rig.pitch), (SHOULDER_DIST, SHOULDER_PITCH));
        // Zooming in the shoulder view does not lose the way back.
        rig.dist = 3.0;
        rig.toggle_shoulder();
        assert_eq!((rig.dist, rig.pitch), (42.0, 0.9));
        assert_eq!(rig.shoulder, None);
    }

    #[test]
    fn an_obstacle_pulls_the_arm_in_fast_and_lets_it_out_slowly() {
        assert_eq!(arm_target(30.0, None), 30.0);
        assert_eq!(arm_target(30.0, Some(12.0)), 12.0);
        assert_eq!(arm_target(30.0, Some(0.5)), ARM_MIN, "never closer than the minimum");
        assert_eq!(arm_target(1.5, Some(0.5)), 1.5, "nor past the zoom asked for");
        assert_eq!(arm_target(10.0, Some(40.0)), 10.0);

        assert_eq!(ease_arm(0.0, 12.0, 0.016), 12.0, "unset takes the target");
        let mut a = 30.0;
        for _ in 0..6 {
            a = ease_arm(a, 10.0, 1.0 / 60.0);
        }
        assert!(a < 10.0 + 20.0 * 0.07, "pulled in within about 0.1 s: {a}");
        let mut b = 10.0;
        for _ in 0..6 {
            b = ease_arm(b, 30.0, 1.0 / 60.0);
        }
        assert!(b < 10.0 + 20.0 * 0.5, "let out slower: {b}");
        for _ in 0..40 {
            b = ease_arm(b, 30.0, 1.0 / 60.0);
        }
        assert!(b > 29.0, "but all the way within about 0.7 s: {b}");
    }

    #[test]
    fn a_held_button_is_dropped_when_the_page_loses_focus() {
        let mut world = held_left();
        world.run_system_once(drop_stray_buttons).unwrap();
        assert!(left_held(&world), "nothing happened: the drag goes on");
        world.write_message(WindowFocused { window: Entity::PLACEHOLDER, focused: true });
        world.run_system_once(drop_stray_buttons).unwrap();
        assert!(left_held(&world), "gaining focus is no release");
        world.write_message(WindowFocused { window: Entity::PLACEHOLDER, focused: false });
        world.run_system_once(drop_stray_buttons).unwrap();
        assert!(!left_held(&world));
    }

    #[test]
    fn a_held_button_is_dropped_when_the_pointer_leaves_the_page() {
        let mut world = held_left();
        world.write_message(CursorLeft { window: Entity::PLACEHOLDER });
        world.run_system_once(drop_stray_buttons).unwrap();
        assert!(!left_held(&world));
    }

    #[test]
    fn the_wheel_zooms_by_steps_of_the_distance_within_its_range() {
        // One notch in is 12 % closer, one out 12 % farther, close in as far out.
        assert!((zoomed(10.0, 1.0, ZOOM_MIN, ZOOM_MAX) - 8.8).abs() < 1e-4);
        assert!((zoomed(2.0, 1.0, ZOOM_MIN, ZOOM_MAX) - 1.76).abs() < 1e-4);
        assert!((zoomed(10.0, -1.0, ZOOM_MIN, ZOOM_MAX) - 11.2).abs() < 1e-4);
        // A burst of notches is one capped step, and the range holds at both ends.
        assert!((zoomed(10.0, 40.0, ZOOM_MIN, ZOOM_MAX) - 5.0).abs() < 1e-4);
        let mut d = 40.0;
        for _ in 0..80 {
            d = zoomed(d, 1.0, ZOOM_MIN, ZOOM_MAX);
        }
        assert_eq!(d, ZOOM_MIN, "all the way down to over the shoulder");
        for _ in 0..80 {
            d = zoomed(d, -1.0, ZOOM_MIN, ZOOM_MAX);
        }
        assert_eq!(d, ZOOM_MAX);
    }

    #[test]
    fn the_pick_screen_orbit_waits_for_the_delay_then_eases_in() {
        assert_eq!(idle_ease(0.0), 0.0);
        assert_eq!(idle_ease(MENU_IDLE_DELAY), 0.0);
        let mid = idle_ease(MENU_IDLE_DELAY + MENU_IDLE_RAMP * 0.5);
        assert!((mid - 0.5).abs() < 1e-4);
        assert_eq!(idle_ease(MENU_IDLE_DELAY + MENU_IDLE_RAMP + 1.0), 1.0);
    }

    fn held(keys: &[KeyCode]) -> ButtonInput<KeyCode> {
        let mut b = ButtonInput::default();
        for k in keys {
            b.press(*k);
        }
        b
    }

    #[test]
    fn the_keys_run_and_strafe_against_the_camera() {
        // The camera looks down -Z at yaw 0: W runs ahead, D to the right.
        let (w, lean, face) = walk_input(&held(&[KeyCode::KeyW]), Vec2::ZERO, 0.0);
        assert!((w - Vec3::NEG_Z).length() < 1e-5 && lean == 1.0);
        assert!((face - Vec3::NEG_Z).length() < 1e-5);
        let (d, _, _) = walk_input(&held(&[KeyCode::KeyD]), Vec2::ZERO, 0.0);
        assert!((d - Vec3::X).length() < 1e-5);
        let (s, _, _) = walk_input(&held(&[KeyCode::ArrowDown]), Vec2::ZERO, 0.0);
        assert!((s - Vec3::Z).length() < 1e-5);
        // Turned a quarter, the same W runs the other way, and the hero faces where it runs.
        let quarter = std::f32::consts::FRAC_PI_2;
        let (w, _, face) = walk_input(&held(&[KeyCode::KeyW]), Vec2::ZERO, quarter);
        assert!((w - face).length() < 1e-5, "{w} {face}");
        assert!((w - Vec3::NEG_Z).length() > 1.0);
        // Opposite keys cancel; the arrows to the sides do not strafe.
        let (none, _, _) = walk_input(&held(&[KeyCode::KeyA, KeyCode::KeyD]), Vec2::ZERO, 0.0);
        assert_eq!(none, Vec3::ZERO);
        let (turn, _, _) = walk_input(&held(&[KeyCode::ArrowLeft]), Vec2::ZERO, 0.0);
        assert_eq!(turn, Vec3::ZERO);
    }

    #[test]
    fn the_stick_walks_by_its_lean_and_gives_way_to_the_keys() {
        let (dir, lean, _) = walk_input(&held(&[]), Vec2::new(0.0, 0.5), 0.0);
        assert!((dir - Vec3::NEG_Z * 0.5).length() < 1e-5 && (lean - 0.5).abs() < 1e-6);
        let (_, lean, _) = walk_input(&held(&[]), Vec2::new(1.0, 1.0), 0.0);
        assert_eq!(lean, 1.0, "never past full speed");
        let (dir, lean, _) = walk_input(&held(&[KeyCode::KeyD]), Vec2::new(0.0, 0.5), 0.0);
        assert!((dir - Vec3::X).length() < 1e-5 && lean == 1.0, "a held key wins");
    }
}
