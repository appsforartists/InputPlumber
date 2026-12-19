use std::collections::HashMap;

use evdev::{AbsInfo, AbsoluteAxisCode, EventType, InputEvent};

use crate::{
    config::capability_map::CapabilityMapConfig,
    input::{
        capability::{Capability, Gamepad, GamepadButton},
        event::{dbus::Action, evdev::translator::EventTranslator, value::InputValue},
    },
};

fn make_translator(mapping_yaml: &str, axes: &[(AbsoluteAxisCode, i32, i32)]) -> EventTranslator {
    let yaml =
        format!("version: 2\nkind: CapabilityMap\nname: Test\nid: test\nmapping:\n{mapping_yaml}");
    let CapabilityMapConfig::V2(map) = CapabilityMapConfig::from_yaml(yaml).unwrap() else {
        panic!("Expected v2 capability map");
    };
    let abs_info = axes
        .iter()
        .map(|&(code, min, max)| (code, AbsInfo::new(0, min, max, 0, 0, 0)))
        .collect::<HashMap<_, _>>();
    EventTranslator::new(&map, abs_info)
}

fn abs_event(code: AbsoluteAxisCode, value: i32) -> InputEvent {
    InputEvent::new(EventType::ABSOLUTE.0, code.0, value)
}

#[test]
fn test_axis_direction_button_releases_across_zero() {
    let mut translator = make_translator(
        r#"
  - name: Negative Tilt
    source_events:
      - evdev:
          event_type: ABS
          event_code: ABS_RY
          value_type: button
          axis_direction: negative
    target_event:
      gamepad:
        button: RightBumper
"#,
        &[(AbsoluteAxisCode::ABS_RY, -500, 500)],
    );

    let events = translator.translate(&abs_event(AbsoluteAxisCode::ABS_RY, -400));
    assert_eq!(events.len(), 1);
    assert_eq!(
        events[0].as_capability(),
        Capability::Gamepad(Gamepad::Button(GamepadButton::RightBumper))
    );
    assert_eq!(events[0].get_value(), InputValue::Bool(true));

    // Crossing straight to a positive value must release the button.
    let events = translator.translate(&abs_event(AbsoluteAxisCode::ABS_RY, 100));
    assert_eq!(events.len(), 1);
    assert_eq!(
        events[0].as_capability(),
        Capability::Gamepad(Gamepad::Button(GamepadButton::RightBumper))
    );
    assert_eq!(events[0].get_value(), InputValue::Bool(false));
}

#[test]
fn test_axis_direction_same_button_press_not_canceled_by_opposite_side() {
    let mut translator = make_translator(
        r#"
  - name: Positive Tilt
    source_events:
      - evdev:
          event_type: ABS
          event_code: ABS_RY
          value_type: button
          axis_direction: positive
    target_event:
      gamepad:
        button: RightBumper
  - name: Negative Tilt
    source_events:
      - evdev:
          event_type: ABS
          event_code: ABS_RY
          value_type: button
          axis_direction: negative
    target_event:
      gamepad:
        button: RightBumper
"#,
        &[(AbsoluteAxisCode::ABS_RY, -500, 500)],
    );

    let events = translator.translate(&abs_event(AbsoluteAxisCode::ABS_RY, -400));
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].get_value(), InputValue::Bool(true));

    let events = translator.translate(&abs_event(AbsoluteAxisCode::ABS_RY, 400));
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].get_value(), InputValue::Bool(true));

    let events = translator.translate(&abs_event(AbsoluteAxisCode::ABS_RY, 0));
    assert_eq!(events.len(), 2);
    assert!(events
        .iter()
        .all(|e| e.get_value() == InputValue::Bool(false)));
}

#[test]
fn test_axis_direction_non_button_does_not_emit_false_on_wrong_side() {
    let mut translator = make_translator(
        r#"
  - name: DBus Action
    source_events:
      - evdev:
          event_type: ABS
          event_code: ABS_RY
          value_type: button
          axis_direction: negative
    target_event:
      dbus: ui_guide
"#,
        &[(AbsoluteAxisCode::ABS_RY, -500, 500)],
    );

    let events = translator.translate(&abs_event(AbsoluteAxisCode::ABS_RY, -400));
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].as_capability(), Capability::DBus(Action::Guide));
    assert_eq!(events[0].get_value(), InputValue::Bool(true));

    let events = translator.translate(&abs_event(AbsoluteAxisCode::ABS_RY, 100));
    assert!(events.is_empty());
}

#[test]
fn test_deadzone_override_on_axis_button() {
    let mut translator = make_translator(
        r#"
  - name: Tilt
    source_events:
      - evdev:
          event_type: ABS
          event_code: ABS_RY
          value_type: button
          axis_direction: negative
          deadzone: 0.215
    target_event:
      gamepad:
        button: RightBumper
"#,
        &[(AbsoluteAxisCode::ABS_RY, -500, 500)],
    );

    // -107 / 500 = -0.214 -> below 0.215 threshold
    let events = translator.translate(&abs_event(AbsoluteAxisCode::ABS_RY, -107));
    assert_eq!(events[0].get_value(), InputValue::Bool(false));

    // -108 / 500 = -0.216 -> above 0.215 threshold
    let events = translator.translate(&abs_event(AbsoluteAxisCode::ABS_RY, -108));
    assert_eq!(events[0].get_value(), InputValue::Bool(true));
}

#[test]
fn test_invert_on_joystick_and_trigger() {
    let mut translator = make_translator(
        r#"
  - name: Inverted Stick Y
    source_events:
      - evdev:
          event_type: ABS
          event_code: ABS_Y
          value_type: joystick_y
          invert: true
    target_event:
      gamepad:
        axis:
          name: LeftStick
  - name: Inverted Trigger
    source_events:
      - evdev:
          event_type: ABS
          event_code: ABS_HAT1X
          value_type: trigger
          invert: true
    target_event:
      gamepad:
        trigger:
          name: LeftTrigger
"#,
        &[
            (AbsoluteAxisCode::ABS_Y, -32768, 32767),
            (AbsoluteAxisCode::ABS_HAT1X, 0, 15),
        ],
    );

    // Center raw 0 on standard -32768..=32767 must normalize to exact 0.0.
    let events = translator.translate(&abs_event(AbsoluteAxisCode::ABS_Y, 0));
    assert_eq!(
        events[0].get_value(),
        InputValue::Vector2 {
            x: None,
            y: Some(0.0)
        }
    );

    let events = translator.translate(&abs_event(AbsoluteAxisCode::ABS_Y, 32767));
    assert_eq!(
        events[0].get_value(),
        InputValue::Vector2 {
            x: None,
            y: Some(-1.0)
        }
    );

    // Trigger with invert=true on 0..=15: raw 0 -> 1.0, raw 15 -> 0.0.
    let events = translator.translate(&abs_event(AbsoluteAxisCode::ABS_HAT1X, 0));
    assert_eq!(events[0].get_value(), InputValue::Float(1.0));

    let events = translator.translate(&abs_event(AbsoluteAxisCode::ABS_HAT1X, 15));
    assert_eq!(events[0].get_value(), InputValue::Float(0.0));
}

#[test]
fn test_min_max_override_and_invalid_bounds() {
    let mut translator = make_translator(
        r#"
  - name: Whammy
    source_events:
      - evdev:
          event_type: ABS
          event_code: ABS_HAT1X
          value_type: trigger
          min_value: 0
          max_value: 10
    target_event:
      gamepad:
        trigger:
          name: LeftTrigger
  - name: Invalid Trigger Bounds
    source_events:
      - evdev:
          event_type: ABS
          event_code: ABS_Z
          value_type: trigger
          min_value: 10
          max_value: 5
    target_event:
      gamepad:
        trigger:
          name: RightTrigger
  - name: Clamped Stick X
    source_events:
      - evdev:
          event_type: ABS
          event_code: ABS_X
          value_type: joystick_x
          min_value: -100
          max_value: 100
    target_event:
      gamepad:
        axis:
          name: LeftStick
  - name: Invalid Stick Bounds
    source_events:
      - evdev:
          event_type: ABS
          event_code: ABS_RX
          value_type: joystick_x
          min_value: 10
          max_value: 10
    target_event:
      gamepad:
        axis:
          name: RightStick
"#,
        &[
            (AbsoluteAxisCode::ABS_HAT1X, 0, 15),
            (AbsoluteAxisCode::ABS_Z, 0, 255),
            (AbsoluteAxisCode::ABS_X, -255, 255),
            (AbsoluteAxisCode::ABS_RX, -255, 255),
        ],
    );

    let events = translator.translate(&abs_event(AbsoluteAxisCode::ABS_HAT1X, 5));
    assert_eq!(events[0].get_value(), InputValue::Float(0.5));

    // Overshoot past overridden max_value clamps to 1.0.
    let events = translator.translate(&abs_event(AbsoluteAxisCode::ABS_HAT1X, 15));
    assert_eq!(events[0].get_value(), InputValue::Float(1.0));

    // max_value < min_value yields 0.0 instead of inverting (raw < min_value would clamp to 1.0).
    let events = translator.translate(&abs_event(AbsoluteAxisCode::ABS_Z, 0));
    assert_eq!(events[0].get_value(), InputValue::Float(0.0));

    // Signed axis overshoot past overridden bounds clamps to 1.0.
    let events = translator.translate(&abs_event(AbsoluteAxisCode::ABS_X, 200));
    assert_eq!(
        events[0].get_value(),
        InputValue::Vector2 {
            x: Some(1.0),
            y: None
        }
    );

    // Signed axis with max_value <= min_value yields 0.0 instead of NaN.
    let events = translator.translate(&abs_event(AbsoluteAxisCode::ABS_RX, 10));
    assert_eq!(
        events[0].get_value(),
        InputValue::Vector2 {
            x: Some(0.0),
            y: None
        }
    );
}
