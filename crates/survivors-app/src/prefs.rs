//! The player's own settings beside the CVars: how the camera turns and whether it shakes, the
//! frame-rate cap and the frame-rate readout, the picture settings (anti-aliasing, the grade, hit
//! flashes and death fades), whether the window holds the mouse and how the UI scales, kept in `survivors-prefs.toml` next to the profile. [`Shake`] is the camera's shake for the moment,
//! raised by hits and read by [`super::hero::place_camera`].

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

pub(super) fn plugin(app: &mut App) {
    app.insert_resource(Prefs::load()).init_resource::<Shake>();
}

#[derive(Resource, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Prefs {
    /// Scales how far a mouse drag turns the camera (1.0 is the default rate).
    pub camera_sensitivity: f32,
    /// A drag up tilts the camera down instead of up.
    pub invert_pitch: bool,
    /// Hits shake the camera.
    pub camera_shake: bool,
    /// The frame-rate cap, frames a second; `0` is no cap ([`super::framerate`]).
    pub frame_cap: u32,
    /// The render scale follows the frame times instead of staying at the chosen value.
    pub dynamic_scale: bool,
    /// The corner label with the frame rate.
    pub show_fps: bool,
    /// Post-process edge smoothing on the world camera ([`super::antialias`]).
    pub anti_alias: AntiAlias,
    /// The survivors grade (sharpening, vibrance, contrast; [`super::grade`]).
    pub grade: bool,
    /// The grade's CAS sharpness, 0..1.
    pub sharpness: f32,
    /// A struck enemy flashes ([`super::vfx`]).
    pub hit_flash: bool,
    /// The dead fade and sink instead of vanishing ([`super::vfx`]).
    pub death_fade: bool,
    /// The cursor is held inside the window while a run is played ([`super::display`]).
    pub mouse_capture: bool,
    /// The F-key that opens the options window anywhere in the game, 1..=11 (F12 takes a
    /// screenshot); [`Prefs::menu_key_number`] is the one in effect.
    pub menu_key: u8,
    /// The UI scales by a whole factor instead of fitting the window's height exactly
    /// ([`super::display::ui_scale`]).
    pub ui_integer_scale: bool,
}

pub(crate) const DEFAULT_MENU_KEY: u8 = 10;
const F_KEYS: [KeyCode; 11] = [
    KeyCode::F1,
    KeyCode::F2,
    KeyCode::F3,
    KeyCode::F4,
    KeyCode::F5,
    KeyCode::F6,
    KeyCode::F7,
    KeyCode::F8,
    KeyCode::F9,
    KeyCode::F10,
    KeyCode::F11,
];

/// `$WOW_SURVIVORS_MENU_KEY` (`--menu-key`), when the launch names the menu's key.
pub(crate) fn menu_key_env() -> Option<u8> {
    benilla_app::survivors_host::webenv::var("WOW_SURVIVORS_MENU_KEY")
        .and_then(|v| v.trim().parse().ok())
}

/// The post-process anti-aliasing on the world camera. MSAA is separate: the engine's
/// `gxMultisample` CVar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum AntiAlias {
    #[default]
    Off,
    Fxaa,
    Smaa,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            camera_sensitivity: 1.0,
            invert_pitch: false,
            camera_shake: true,
            frame_cap: 0,
            dynamic_scale: false,
            show_fps: false,
            anti_alias: AntiAlias::Off,
            grade: true,
            sharpness: 0.4,
            hit_flash: true,
            death_fade: true,
            mouse_capture: true,
            ui_integer_scale: false,
            menu_key: DEFAULT_MENU_KEY,
        }
    }
}

impl Prefs {
    /// The menu's F-key: the launch option over the saved one, F10 when that is no F1..F11.
    pub fn menu_key_number(&self) -> u8 {
        let n = menu_key_env().unwrap_or(self.menu_key);
        if (1..=F_KEYS.len() as u8).contains(&n) {
            n
        } else {
            DEFAULT_MENU_KEY
        }
    }

    pub fn menu_keycode(&self) -> KeyCode {
        F_KEYS[self.menu_key_number() as usize - 1]
    }

    fn path() -> Option<std::path::PathBuf> {
        crate::state_home().map(|h| h.join("survivors-prefs.toml"))
    }

    /// The saved settings, or the defaults when there are none or they do not parse.
    pub fn load() -> Self {
        Self::path()
            .and_then(|p| benilla_app::survivors_host::local_state::read_to_string(&p).ok())
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = Self::path() else { return };
        match toml::to_string(self) {
            Ok(text) => {
                if let Err(e) = benilla_app::survivors_host::local_state::write_atomic(&path, &text)
                {
                    warn!("survivors: prefs not saved ({e})");
                }
            }
            Err(e) => warn!("survivors: prefs not serialized ({e})"),
        }
    }
}

/// Camera shake, 0..1: a hit adds to it ([`Shake::add`]), the camera decays it and turns it into
/// an offset. Ignored when [`Prefs::camera_shake`] is off.
#[derive(Resource, Default)]
pub(crate) struct Shake {
    pub trauma: f32,
}

impl Shake {
    pub fn add(&mut self, amount: f32) {
        self.trauma = (self.trauma + amount).min(1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frame_settings_survive_a_save_and_a_load() {
        let prefs = Prefs {
            frame_cap: 144,
            dynamic_scale: true,
            show_fps: true,
            camera_sensitivity: 1.25,
            ..Prefs::default()
        };
        let text = toml::to_string(&prefs).unwrap();
        let back: Prefs = toml::from_str(&text).unwrap();
        assert_eq!(back, prefs);
    }

    #[test]
    fn a_file_from_before_the_frame_settings_loads_with_their_defaults() {
        let old = "camera_sensitivity = 0.5\ninvert_pitch = true\ncamera_shake = false\n";
        let prefs: Prefs = toml::from_str(old).unwrap();
        assert_eq!(prefs.camera_sensitivity, 0.5);
        assert!(prefs.invert_pitch && !prefs.camera_shake);
        assert_eq!(prefs.frame_cap, 0, "no cap unless asked");
        assert!(!prefs.dynamic_scale && !prefs.show_fps);
        assert_eq!(prefs.anti_alias, AntiAlias::Off);
        assert!(prefs.grade && prefs.hit_flash && prefs.death_fade);
    }

    #[test]
    fn the_menu_key_defaults_to_f10_and_survives_a_save() {
        let old: Prefs = toml::from_str("camera_shake = false\n").unwrap();
        assert_eq!(old.menu_keycode(), KeyCode::F10);
        let text = toml::to_string(&Prefs { menu_key: 7, ..old }).unwrap();
        assert_eq!(
            toml::from_str::<Prefs>(&text).unwrap().menu_keycode(),
            KeyCode::F7
        );
        assert_eq!(
            Prefs {
                menu_key: 12,
                ..old
            }
            .menu_keycode(),
            KeyCode::F10
        );
    }

    #[test]
    fn the_picture_settings_survive_a_save_and_a_load() {
        let prefs = Prefs {
            anti_alias: AntiAlias::Smaa,
            grade: false,
            sharpness: 0.7,
            hit_flash: false,
            death_fade: false,
            ..Prefs::default()
        };
        let text = toml::to_string(&prefs).unwrap();
        let back: Prefs = toml::from_str(&text).unwrap();
        assert_eq!(back, prefs);
    }
}
