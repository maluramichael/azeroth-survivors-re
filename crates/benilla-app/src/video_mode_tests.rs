//! Fork-owned: the display mode reaching the window, the playbook's case 3 (section 22), on a
//! window entity with no OS window behind it. The OS half (the popup style over the monitor,
//! winit's `Fullscreen::Borderless`) is winit's and needs a real window.

use super::*;

fn app_with_window(size: UVec2) -> (App, Entity) {
    let mut app = App::new();
    app.insert_resource(VideoConfig {
        vsync: true,
        display: DisplayMode::Windowed,
        maximize: false,
        windowed: size,
    })
    .init_resource::<GxRestarts>()
    .add_systems(Update, apply_window_mode);
    let window = app
        .world_mut()
        .spawn((
            Window {
                mode: WindowMode::Windowed,
                resolution: WindowResolution::new(size.x, size.y).with_scale_factor_override(1.0),
                ..default()
            },
            PrimaryWindow,
        ))
        .id();
    app.update();
    (app, window)
}

#[test]
fn fullscreen_is_borderless_and_windowed_comes_back_at_its_size() {
    let (mut app, window) = app_with_window(UVec2::new(1600, 900));
    let mode = |app: &App| app.world().get::<Window>(window).unwrap().mode;
    assert_eq!(mode(&app), WindowMode::Windowed);

    // `gxWindow 0`, as Alt+Enter or the Options window commits it.
    app.world_mut().resource_mut::<VideoConfig>().display = display_from_flag(0.0);
    app.update();
    assert_eq!(
        mode(&app),
        WindowMode::BorderlessFullscreen(MonitorSelection::Current),
        "fullscreen is the borderless window over the monitor the window is on"
    );

    // Entering fullscreen overwrites the resolution with the monitor's; leaving restores it.
    app.world_mut()
        .get_mut::<Window>(window)
        .unwrap()
        .resolution
        .set(2560.0, 1440.0);
    app.world_mut().resource_mut::<VideoConfig>().display = display_from_flag(1.0);
    app.update();
    let w = app.world().get::<Window>(window).unwrap();
    assert_eq!(w.mode, WindowMode::Windowed);
    assert_eq!(
        (w.resolution.width(), w.resolution.height()),
        (1600.0, 900.0)
    );
}

#[test]
fn a_maximized_window_is_borderless_too() {
    let (mut app, window) = app_with_window(UVec2::new(1280, 720));
    app.world_mut().resource_mut::<VideoConfig>().maximize = true;
    app.update();
    assert_eq!(
        app.world().get::<Window>(window).unwrap().mode,
        WindowMode::BorderlessFullscreen(MonitorSelection::Current)
    );
}

#[test]
fn an_unchanged_config_leaves_the_window_alone() {
    let (mut app, window) = app_with_window(UVec2::new(1280, 720));
    // The player drags the edge; no config change, so nothing snaps it back.
    app.world_mut()
        .get_mut::<Window>(window)
        .unwrap()
        .resolution
        .set(1000.0, 600.0);
    app.update();
    assert_eq!(
        app.world()
            .get::<Window>(window)
            .unwrap()
            .resolution
            .width(),
        1000.0
    );
}
