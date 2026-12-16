//! A gamepad plays through the keyboard's keys (ticket #1148).
//!
//! Every frame, after the keyboard has been read, the pad's sticks and buttons are turned into the
//! keys the game already listens to ([`keys_for`]) and pressed on [`ButtonInput<KeyCode>`]; a key
//! the pad let go of is released again. So running, the camera, level-up cards, the pause and the
//! rest work with a pad without a line of their own, and a keyboard keeps working beside it.
//! The stick is read as eight directions, not as a speed. Menu picks (race, class, zone) are still
//! made with the mouse.
//!
//! A device's sticks count only after it has pressed a button once: a racing wheel or a pedal set
//! that the system lists as a pad rests with an axis at an end and would run the hero forever.

use std::collections::HashSet;

use bevy::input::gamepad::{Gamepad, GamepadButton};
use bevy::input::InputSystems;
use bevy::prelude::*;

/// How far a stick must lean before it counts as a key.
const DEAD: f32 = 0.35;

pub(super) fn plugin(app: &mut App) {
    // The engine's boot leaves the pad backend out (the 1.12 client has no pad); this game wants it.
    #[cfg(not(target_arch = "wasm32"))]
    app.add_plugins(bevy::gilrs::GilrsPlugin);
    app.add_systems(PreUpdate, drive_keys.after(InputSystems));
}

/// The keys a pad stands for right now; its sticks only when `armed`.
fn keys_for(pad: &Gamepad, armed: bool) -> Vec<KeyCode> {
    let mut keys = Vec::new();
    let left = if armed { pad.left_stick() } else { Vec2::ZERO };
    if left.y > DEAD {
        keys.push(KeyCode::KeyW);
    }
    if left.y < -DEAD {
        keys.push(KeyCode::KeyS);
    }
    if left.x < -DEAD {
        keys.push(KeyCode::KeyA);
    }
    if left.x > DEAD {
        keys.push(KeyCode::KeyD);
    }
    // The right stick turns the camera, as the arrows do.
    let right = if armed { pad.right_stick() } else { Vec2::ZERO };
    if right.x < -DEAD {
        keys.push(KeyCode::ArrowLeft);
    }
    if right.x > DEAD {
        keys.push(KeyCode::ArrowRight);
    }
    // A also starts a run and goes back to the menu from the results (Enter), and jumps (Space).
    let buttons = [
        (GamepadButton::South, &[KeyCode::Space, KeyCode::Enter][..]),
        (GamepadButton::East, &[KeyCode::KeyF]),
        (GamepadButton::West, &[KeyCode::KeyR]),
        (GamepadButton::North, &[KeyCode::KeyX]),
        (GamepadButton::Start, &[KeyCode::Escape]),
        (GamepadButton::Select, &[KeyCode::KeyC]),
        (GamepadButton::RightThumb, &[KeyCode::KeyT]),
        // The cards of a level-up, left to right and down.
        (GamepadButton::DPadLeft, &[KeyCode::Digit1]),
        (GamepadButton::DPadUp, &[KeyCode::Digit2]),
        (GamepadButton::DPadRight, &[KeyCode::Digit3]),
        (GamepadButton::DPadDown, &[KeyCode::Digit4]),
        // The three world buffs under the clock.
        (GamepadButton::LeftTrigger, &[KeyCode::Digit8]),
        (GamepadButton::RightTrigger, &[KeyCode::Digit9]),
        (GamepadButton::LeftTrigger2, &[KeyCode::Digit0]),
    ];
    for (button, mapped) in buttons {
        if pad.pressed(button) {
            keys.extend_from_slice(mapped);
        }
    }
    keys
}

/// Press what the pads hold and release what they let go of since last frame.
fn drive_keys(
    pads: Query<(Entity, &Gamepad)>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut held: Local<HashSet<KeyCode>>,
    mut armed: Local<HashSet<Entity>>,
) {
    armed.retain(|e| pads.contains(*e));
    let mut now = HashSet::new();
    for (e, pad) in &pads {
        if pad.get_pressed().next().is_some() {
            armed.insert(e);
        }
        now.extend(keys_for(pad, armed.contains(&e)));
    }
    for key in held.difference(&now) {
        keys.release(*key);
    }
    for key in &now {
        keys.press(*key);
    }
    *held = now;
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::gamepad::{GamepadAxis, GamepadInput};

    fn pad() -> Gamepad {
        Gamepad::default()
    }

    fn lean(pad: &mut Gamepad, axis: GamepadAxis, v: f32) {
        pad.analog_mut().set(GamepadInput::Axis(axis), v);
    }

    #[test]
    fn a_resting_pad_presses_nothing() {
        let mut p = pad();
        lean(&mut p, GamepadAxis::LeftStickX, 0.2);
        lean(&mut p, GamepadAxis::LeftStickY, -0.3);
        assert!(keys_for(&p, true).is_empty());
    }

    #[test]
    fn a_stick_does_nothing_until_the_device_has_pressed_a_button() {
        let mut p = pad();
        lean(&mut p, GamepadAxis::LeftStickY, -1.0);
        lean(&mut p, GamepadAxis::RightStickX, 1.0);
        assert!(keys_for(&p, false).is_empty());
        assert_eq!(keys_for(&p, true).len(), 2);
    }

    #[test]
    fn the_left_stick_runs_and_strafes() {
        let mut p = pad();
        lean(&mut p, GamepadAxis::LeftStickY, 1.0);
        lean(&mut p, GamepadAxis::LeftStickX, -0.9);
        let keys = keys_for(&p, true);
        assert!(keys.contains(&KeyCode::KeyW) && keys.contains(&KeyCode::KeyA));
        assert!(!keys.contains(&KeyCode::KeyS) && !keys.contains(&KeyCode::KeyD));
    }

    #[test]
    fn the_right_stick_turns_the_camera() {
        let mut p = pad();
        lean(&mut p, GamepadAxis::RightStickX, 1.0);
        assert_eq!(keys_for(&p, true), vec![KeyCode::ArrowRight]);
    }

    #[test]
    fn the_buttons_stand_for_their_keys() {
        let mut p = pad();
        p.digital_mut().press(GamepadButton::DPadLeft);
        p.digital_mut().press(GamepadButton::Start);
        let keys = keys_for(&p, true);
        assert!(keys.contains(&KeyCode::Digit1) && keys.contains(&KeyCode::Escape));
        assert_eq!(keys.len(), 2);
    }

    /// One frame of `drive_keys` on a world with one pad.
    fn frame(app: &mut App) {
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
        app.update();
    }

    #[test]
    fn a_key_is_pressed_while_the_pad_holds_it_and_released_after() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .add_systems(Update, drive_keys);
        let id = app.world_mut().spawn(pad()).id();
        // The keyboard holds Q on its own: the pad must leave it alone.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyQ);

        app.world_mut()
            .entity_mut(id)
            .get_mut::<Gamepad>()
            .unwrap()
            .digital_mut()
            .press(GamepadButton::South);
        frame(&mut app);
        {
            let keys = app.world().resource::<ButtonInput<KeyCode>>();
            assert!(keys.just_pressed(KeyCode::Enter) && keys.pressed(KeyCode::Space));
        }
        frame(&mut app);
        {
            let keys = app.world().resource::<ButtonInput<KeyCode>>();
            assert!(keys.pressed(KeyCode::Enter) && !keys.just_pressed(KeyCode::Enter));
        }

        app.world_mut()
            .entity_mut(id)
            .get_mut::<Gamepad>()
            .unwrap()
            .digital_mut()
            .release(GamepadButton::South);
        frame(&mut app);
        let keys = app.world().resource::<ButtonInput<KeyCode>>();
        assert!(!keys.pressed(KeyCode::Enter) && !keys.pressed(KeyCode::Space));
        assert!(keys.pressed(KeyCode::KeyQ), "the keyboard's own key stays");
    }
}
