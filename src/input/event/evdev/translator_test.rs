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
