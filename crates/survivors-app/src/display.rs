//! How the window and the mouse behave, the same in every game rebuild: windowed or fullscreen,
//! switched at runtime with Alt+Enter and kept in `config.toml`; the mouse held inside the window
//! while a run is played; and the UI's scale, fitted or whole-numbered.
//!
//! - **Modes.** Windowed (`gxWindow 1`) and fullscreen (`gxWindow 0`), which is the borderless
//!   window over the monitor ([`benilla_app::survivors_host::video`]). There is no exclusive mode:
//!   wgpu never takes DXGI's exclusive fullscreen (`wgpu-hal` dx12 calls `MakeWindowAssociation`
//!   with `DXGI_MWA_NO_ALT_ENTER` and never `SetFullscreenState`), so winit's "exclusive" would
//!   only be a display mode change at the resolution the 3D view already renders at natively.
//! - **Alt+Enter** flips between the two through the same CVars the Options window writes, so the
//!   choice is saved the same way. A launch flag that owns the window (`--windowed`, `WOW_WIN`, a
//!   capture) wins for the session, as it does in the Options window.
//! - **Mouse capture.** While a run is being played and the window has the focus, the cursor is
//!   confined to the window's client area (`CursorGrabMode::Confined`, winit's `ClipCursor`): it
//!   stays visible, since the cursor aims movement spells and picks targets, but a drag to turn
//!   the camera cannot leave the window and click the desktop. A plain window is armed by a click
//!   into it, fullscreen at once ([`capture_decision`]). The pick screen, the pause screen, a
//!   level-up and the Options window free it, and so do losing the focus (Alt+Tab) and minimizing.
//!   Off in [`Prefs::mouse_capture`], in hands-off and background runs and on macOS, whose winit
//!   has no confined mode.
//! - **UI scale.** The HUD is laid out on a canvas 768 units tall. "Fit" scales it to the window's
//!   height exactly; "Integer" uses a whole factor ([`ui_scale`]). The 3D view always renders at
//!   the window's own resolution, so nothing is letterboxed and there are no borders to fill.

use bevy::prelude::*;

use super::prefs::Prefs;
use benilla_app::survivors_host::cvars::Cvars;

/// The height of the canvas the HUD lays out on, the reference's 768-unit screen.
pub(crate) const UI_CANVAS_H: f32 = 768.0;
/// How far a rounded-up whole factor may push the canvas past the window: about 10 percent.
const ROUND_UP_SLACK: f32 = 1.1;
/// A whole factor may shrink the UI to no less than three quarters of the fitted one.
const SHRINK_LIMIT: f32 = 0.75;

pub(super) fn plugin(app: &mut App) {
    #[cfg(not(target_arch = "wasm32"))]
    app.add_systems(
        Update,
        (
            // Before the keys, so the Enter of an Alt+Enter is seen as taken.
            alt_enter.before(super::hud::keys),
            mouse_capture,
        ),
    );
    let _ = app;
}

/// The UI's scale for a window `window_h` logical pixels tall (the playbook's section 5, on the
/// height alone: the HUD anchors to the window's edges and spreads with its width). Fit:
/// `window_h / 768`. Integer: the nearest whole factor, as long as the canvas then sticks out of
/// the window by at most about 10 percent (1440 lines give 2, not 1; 4K gives 3), otherwise the
/// whole factor below; but if that would shrink the UI by more than a quarter (1080 lines: 1.41
/// would become 1), the fitted factor stays. Under 1 the fitted factor stays too.
pub(crate) fn ui_scale(window_h: f32, integer: bool) -> f32 {
    let fit = window_h / UI_CANVAS_H;
    if !integer || fit < 1.0 {
        return fit;
    }
    let (down, up) = (fit.floor(), (fit + 0.5).floor());
    let fits = UI_CANVAS_H * up <= window_h * ROUND_UP_SLACK;
    let whole = if up > down && fits { up } else { down };
    if whole >= SHRINK_LIMIT * fit {
        whole
    } else {
        fit
    }
}

/// Whether the window covers the monitor: `gxWindow` 0, or a maximized windowed window
/// (`video::window_mode`).
pub(crate) fn fullscreen_now(cvars: &Cvars) -> bool {
    cvars.flag("gxWindow") == Some(false) || cvars.flag("gxMaximize") == Some(true)
}

/// Stage the mode and commit the latch, which `RestartGx` does in the stock panel; the events
/// reach `video::on_cvar` on the next sync.
pub(crate) fn set_display(cvars: &mut Cvars, fullscreen: bool) {
    cvars.set("gxWindow", if fullscreen { "0" } else { "1" });
    cvars.set("gxMaximize", "0");
    cvars.commit_latched();
}

/// Whether the keys this frame are an Alt+Enter.
pub(crate) fn alt_enter_pressed(keys: &ButtonInput<KeyCode>) -> bool {
    keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight])
        && keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter])
}

/// Alt+Enter: windowed to fullscreen and back, unless a launch flag owns the window.
#[cfg(not(target_arch = "wasm32"))]
fn alt_enter(keys: Res<ButtonInput<KeyCode>>, mut cvars: ResMut<Cvars>) {
    if !alt_enter_pressed(&keys) {
        return;
    }
    if benilla_app::survivors_host::video::windowed_env() {
        info!("display: Alt+Enter ignored, a launch option sets the window for this session");
        return;
    }
    let fullscreen = !fullscreen_now(&cvars);
    set_display(&mut cvars, fullscreen);
    info!(
        "display: Alt+Enter, now {}",
        if fullscreen { "fullscreen" } else { "windowed" }
    );
}

/// What the mouse capture looks at, each frame.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct CaptureInput {
    /// The player's switch, and no hands-off or background run.
    pub enabled: bool,
    pub focused: bool,
    pub minimized: bool,
    /// A run is being played, no pause, level-up or results screen.
    pub playing: bool,
    /// The Options window is open over the run.
    pub panel_open: bool,
    /// The window covers the monitor; a plain window is armed by a click instead.
    pub fullscreen: bool,
    /// A mouse button went down in the window this frame.
    pub clicked: bool,
}

/// The capture's decision, `(hold now, armed)`, from this frame's input and whether it was armed.
/// A plain window is armed only by a click into it, so its title bar can still be reached to move
/// it after the focus came back; fullscreen is armed at once. Losing the focus, minimizing, or
/// leaving play disarms it.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) fn capture_decision(i: CaptureInput, armed: bool) -> (bool, bool) {
    let live = i.enabled && i.focused && !i.minimized && i.playing;
    let armed = live && (armed || i.fullscreen || i.clicked);
    (armed && !i.panel_open, armed)
}

/// Confine the cursor to the window while a run is played with the focus on it, free it otherwise
/// ([`capture_decision`]). Written only on a change, so the window is not asked every frame.
#[cfg(not(target_arch = "wasm32"))]
fn mouse_capture(
    prefs: Res<Prefs>,
    phase: Res<State<super::Phase>>,
    options: Res<super::options::OptionsUi>,
    mouse: Res<ButtonInput<MouseButton>>,
    auto: Option<Res<super::auto::Auto>>,
    mut armed: Local<bool>,
    mut windows: Query<
        (&Window, &mut bevy::window::CursorOptions),
        With<bevy::window::PrimaryWindow>,
    >,
) {
    use bevy::window::{CursorGrabMode, WindowMode};
    let Ok((window, mut cursor)) = windows.single_mut() else {
        return;
    };
    // A hands-off run must not trap the mouse of whoever sits at the machine meanwhile.
    let enabled = prefs.mouse_capture
        && !cfg!(target_os = "macos")
        && auto.is_none()
        && !benilla_world::bgwin::background_run();
    let input = CaptureInput {
        enabled,
        focused: window.focused,
        // A minimized window reports a zero size.
        minimized: window.resolution.physical_height() == 0,
        playing: *phase.get() == super::Phase::Playing,
        panel_open: options.open,
        fullscreen: window.mode != WindowMode::Windowed,
        clicked: mouse.any_just_pressed([MouseButton::Left, MouseButton::Right]),
    };
    let (hold, now_armed) = capture_decision(input, *armed);
    *armed = now_armed;
    let want = if hold {
        CursorGrabMode::Confined
    } else {
        CursorGrabMode::None
    };
    if cursor.grab_mode != want {
        cursor.grab_mode = want;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_is_the_height_over_768() {
        assert_eq!(ui_scale(768.0, false), 1.0);
        assert!((ui_scale(1080.0, false) - 1.40625).abs() < 1e-6);
        assert!((ui_scale(1440.0, false) - 1.875).abs() < 1e-6);
    }

    /// Playbook case 1: the factor table of section 22, column 1024x768 (the HUD's canvas is 768
    /// tall), with the 10 % rule and the 25 % limit. `None` is "fractional": the fitted factor.
    #[test]
    fn integer_follows_the_playbook_table() {
        let table: [(f32, f32, Option<f32>); 10] = [
            (800.0, 600.0, None),
            (1280.0, 720.0, None),
            (1366.0, 768.0, Some(1.0)),
            (1600.0, 900.0, Some(1.0)),
            (1920.0, 1080.0, None),
            (2000.0, 855.0, Some(1.0)),
            (2560.0, 1080.0, None),
            (2560.0, 1440.0, Some(2.0)),
            (3440.0, 1440.0, Some(2.0)),
            (3840.0, 2160.0, Some(3.0)),
        ];
        for (w, h, want) in table {
            let got = ui_scale(h, true);
            let want = want.unwrap_or(h / UI_CANVAS_H);
            assert!((got - want).abs() < 1e-5, "{w}x{h}: {got}, want {want}");
            // Every screen is wide enough for the canvas at that factor.
            assert!(1024.0 * got <= w * ROUND_UP_SLACK, "{w}x{h}");
        }
    }

    #[test]
    fn integer_rounds_up_while_the_canvas_overshoots_by_at_most_ten_percent() {
        // 1380: 1.797 would round to 2, but 1536 is 11.3 % over; 1 is 56 % of 1.797, under the
        // 25 % limit, so it stays fitted.
        assert!((ui_scale(1380.0, true) - 1380.0 / 768.0).abs() < 1e-5);
        // 1700: 2.21 rounds down to 2, 90 % of it.
        assert_eq!(ui_scale(1700.0, true), 2.0);
        // Exactly whole stays whole.
        assert_eq!(ui_scale(1536.0, true), 2.0);
    }

    #[test]
    fn integer_keeps_the_fitted_factor_under_one() {
        assert!((ui_scale(600.0, true) - 600.0 / 768.0).abs() < 1e-6);
    }

    #[test]
    fn alt_enter_needs_both_keys() {
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::Enter);
        assert!(
            !alt_enter_pressed(&keys),
            "Enter alone starts a run, it does not flip the mode"
        );
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::AltLeft);
        keys.clear();
        keys.press(KeyCode::NumpadEnter);
        assert!(alt_enter_pressed(&keys), "Alt held, then Enter");
    }

    /// Release everything, then hold `keys` as pressed this frame.
    fn hold(app: &mut App, keys: &[KeyCode]) {
        let mut input = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        input.release_all();
        input.clear();
        for k in keys {
            input.press(*k);
        }
    }

    /// Alt+Enter through the real system and the real CVar registry: fullscreen (the registered
    /// default) to windowed and back, and Enter alone changes nothing.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn alt_enter_flips_the_display_cvars_and_back() {
        let mut app = App::new();
        app.insert_resource(Cvars::default())
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(Update, alt_enter);
        let fullscreen = |app: &App| fullscreen_now(app.world().resource::<Cvars>());
        assert!(fullscreen(&app), "the registered default is fullscreen");

        hold(&mut app, &[KeyCode::Enter]);
        app.update();
        assert!(fullscreen(&app), "Enter alone");

        hold(&mut app, &[KeyCode::AltLeft, KeyCode::Enter]);
        app.update();
        assert!(!fullscreen(&app), "Alt+Enter leaves fullscreen");
        assert_eq!(app.world().resource::<Cvars>().get("gxWindow"), Some("1"));

        // Held keys do not repeat the switch. The input plugin clears the frame's presses before
        // the next frame; this App has none, so the test does.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear();
        app.update();
        assert!(!fullscreen(&app));

        hold(&mut app, &[KeyCode::AltRight, KeyCode::NumpadEnter]);
        app.update();
        assert!(fullscreen(&app), "and comes back");
    }

    /// The Enter of an Alt+Enter does not act as Enter: on the results screen it would leave for
    /// the menu, at the pick screen it would start a run.
    #[test]
    fn the_enter_of_alt_enter_does_not_leave_the_results() {
        use super::super::Phase;
        let mut app = App::new();
        app.insert_resource(State::new(Phase::GameOver))
            .init_resource::<NextState<Phase>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<super::super::Selection>()
            .init_resource::<super::super::Run>()
            .init_resource::<super::super::profile::Profile>()
            .init_resource::<super::super::trainer::TrainerUi>()
            .init_resource::<super::super::options::OptionsUi>()
            .init_resource::<super::super::talents::TalentsUi>()
            .init_resource::<super::super::collection::CollectionUi>()
            .init_resource::<super::super::loottables::LootUi>()
            .init_resource::<super::super::achievements::AchievementsUi>()
            .init_resource::<super::super::NetRole>()
            .init_resource::<super::super::questlog::QuestLogUi>()
            .init_resource::<super::super::worldmap::WorldMapUi>()
            .init_resource::<super::super::worldmap::HubMapUi>()
            .add_systems(Update, super::super::hud::keys);
        let pending = |app: &App| {
            matches!(
                *app.world().resource::<NextState<Phase>>(),
                NextState::Pending(Phase::Menu)
            )
        };

        hold(&mut app, &[KeyCode::AltLeft, KeyCode::Enter]);
        app.update();
        assert!(!pending(&app), "Alt+Enter stays on the results");

        hold(&mut app, &[KeyCode::Enter]);
        app.update();
        assert!(pending(&app), "Enter alone goes back to the menu");
    }

    /// The mouse capture through the real system on a primary window: held while playing with the
    /// focus, freed by a lost focus, the pause, the Options window and the switch.
    #[cfg(not(any(target_arch = "wasm32", target_os = "macos")))]
    #[test]
    fn the_window_holds_the_cursor_only_while_playing() {
        use super::super::Phase;
        use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
        let mut app = App::new();
        app.insert_resource(Prefs::default())
            .insert_resource(State::new(Phase::Playing))
            .init_resource::<super::super::options::OptionsUi>()
            .init_resource::<ButtonInput<MouseButton>>()
            .add_systems(Update, mouse_capture);
        let click = |app: &mut App| {
            let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            mouse.release_all();
            mouse.clear();
            mouse.press(MouseButton::Left);
        };
        let window = app
            .world_mut()
            .spawn((
                Window {
                    focused: true,
                    ..default()
                },
                CursorOptions::default(),
                PrimaryWindow,
            ))
            .id();
        let grab = |app: &App| app.world().get::<CursorOptions>(window).unwrap().grab_mode;

        app.update();
        assert_eq!(
            grab(&app),
            CursorGrabMode::None,
            "a plain window waits for a click"
        );
        click(&mut app);
        app.update();
        assert_eq!(
            grab(&app),
            CursorGrabMode::Confined,
            "playing with the focus, clicked"
        );
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .clear();

        app.world_mut().get_mut::<Window>(window).unwrap().focused = false;
        app.update();
        assert_eq!(grab(&app), CursorGrabMode::None, "Alt+Tab");

        app.world_mut().get_mut::<Window>(window).unwrap().focused = true;
        app.update();
        assert_eq!(
            grab(&app),
            CursorGrabMode::None,
            "back, the title bar is free until a click"
        );
        click(&mut app);
        app.update();
        assert_eq!(
            grab(&app),
            CursorGrabMode::Confined,
            "clicked into it again"
        );

        app.insert_resource(State::new(Phase::Paused));
        app.update();
        assert_eq!(grab(&app), CursorGrabMode::None, "the pause screen");

        app.insert_resource(State::new(Phase::Playing));
        app.world_mut()
            .resource_mut::<super::super::options::OptionsUi>()
            .open = true;
        app.update();
        assert_eq!(grab(&app), CursorGrabMode::None, "the Options window");

        app.world_mut()
            .resource_mut::<super::super::options::OptionsUi>()
            .open = false;
        app.world_mut().resource_mut::<Prefs>().mouse_capture = false;
        app.update();
        assert_eq!(grab(&app), CursorGrabMode::None, "Hold mouse: Off");
    }

    /// The UI scale the HUD system writes, for a 2560x1440 window: 1.875 fitted, 2 whole.
    #[test]
    fn the_hud_takes_the_whole_factor_when_asked() {
        use bevy::window::{PrimaryWindow, WindowResolution};
        let mut app = App::new();
        app.insert_resource(Prefs::default())
            .init_resource::<UiScale>()
            .add_systems(Update, super::super::hud::apply_ui_scale);
        app.world_mut().spawn((
            Window {
                resolution: WindowResolution::new(2560, 1440).with_scale_factor_override(1.0),
                ..default()
            },
            PrimaryWindow,
        ));
        app.update();
        assert!((app.world().resource::<UiScale>().0 - 1.875).abs() < 1e-5);
        app.world_mut().resource_mut::<Prefs>().ui_integer_scale = true;
        app.update();
        assert_eq!(app.world().resource::<UiScale>().0, 2.0);
    }

    /// Playbook case 5: the capture as a decision, nothing system-wide touched.
    #[test]
    fn the_capture_arms_on_a_click_and_lets_go_on_every_exit() {
        let play = CaptureInput {
            enabled: true,
            focused: true,
            playing: true,
            ..default()
        };
        // A plain window: only a click arms it, then it holds without one.
        assert_eq!(
            capture_decision(play, false),
            (false, false),
            "no click yet"
        );
        let clicked = CaptureInput {
            clicked: true,
            ..play
        };
        assert_eq!(
            capture_decision(clicked, false),
            (true, true),
            "the click arms it"
        );
        assert_eq!(
            capture_decision(play, true),
            (true, true),
            "and it stays armed"
        );
        // Fullscreen is armed at once.
        let full = CaptureInput {
            fullscreen: true,
            ..play
        };
        assert_eq!(capture_decision(full, false), (true, true));
        // Every exit frees and disarms it, so the title bar is reachable when the focus returns.
        for (what, input) in [
            (
                "focus lost (Alt+Tab)",
                CaptureInput {
                    focused: false,
                    ..clicked
                },
            ),
            (
                "minimized",
                CaptureInput {
                    minimized: true,
                    ..clicked
                },
            ),
            (
                "menu, pause, level-up",
                CaptureInput {
                    playing: false,
                    ..clicked
                },
            ),
            (
                "switched off or background run",
                CaptureInput {
                    enabled: false,
                    ..full
                },
            ),
        ] {
            assert_eq!(capture_decision(input, true), (false, false), "{what}");
        }
        // The Options window frees it but keeps it armed for the way back.
        let options = CaptureInput {
            panel_open: true,
            ..play
        };
        assert_eq!(capture_decision(options, true), (false, true));
    }

    /// Playbook case 7: losing the focus lets go of every key, Alt too, through Bevy's input
    /// plugin as the game uses it (winit sends `KeyboardFocusLost` with the lost focus).
    #[test]
    fn a_lost_focus_releases_every_key() {
        use bevy::input::keyboard::{Key, KeyboardFocusLost, KeyboardInput};
        use bevy::input::{ButtonState, InputPlugin};
        let mut app = App::new();
        app.add_plugins(InputPlugin);
        for (code, key) in [
            (KeyCode::AltLeft, Key::Alt),
            (KeyCode::KeyW, Key::Character("w".into())),
        ] {
            app.world_mut().write_message(KeyboardInput {
                key_code: code,
                logical_key: key,
                state: ButtonState::Pressed,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
        }
        app.update();
        let keys = app.world().resource::<ButtonInput<KeyCode>>();
        assert!(keys.pressed(KeyCode::AltLeft) && keys.pressed(KeyCode::KeyW));
        app.world_mut().write_message(KeyboardFocusLost);
        app.update();
        let keys = app.world().resource::<ButtonInput<KeyCode>>();
        assert_eq!(
            keys.get_pressed().count(),
            0,
            "Alt would stick after Alt+Tab"
        );
    }
}
