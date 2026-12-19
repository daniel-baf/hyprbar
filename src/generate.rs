//! Builds the Waybar config: one bar per monitor.

use crate::layouts::{Layouts, NONE};
use crate::monitors::Monitor;
use crate::state::State;
use serde_json::{Map, Value};

/// What a monitor gets, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    /// A layout; `auto` is true when it was picked automatically.
    Layout { name: String, auto: bool },
    /// No bar on this monitor.
    None,
}

pub fn resolve(monitor: &Monitor, layouts: &Layouts, state: &State) -> Choice {
    match state.monitors.get(monitor.key()).map(String::as_str) {
        Some(NONE) => Choice::None,
        // A remembered layout that no longer exists falls back to auto.
        Some(name) if layouts.contains(name) => Choice::Layout {
            name: name.to_string(),
            auto: false,
        },
        _ => Choice::Layout {
            name: layouts.auto_for(monitor),
            auto: true,
        },
    }
}

fn is_battery_module(name: &str) -> bool {
    name == "battery" || name.starts_with("battery#")
}

fn drop_battery_modules(bar: &mut Map<String, Value>) {
    for side in ["modules-left", "modules-center", "modules-right"] {
        if let Some(Value::Array(list)) = bar.get_mut(side) {
            list.retain(|m| !m.as_str().is_some_and(is_battery_module));
        }
    }
}

pub fn build(
    monitors: &[Monitor],
    layouts: &Layouts,
    state: &State,
    battery_present: bool,
) -> Value {
    let modules = layouts.modules_path();
    let show_battery = state.battery_shown(battery_present);
    let bars = monitors
        .iter()
        .filter_map(|m| {
            let Choice::Layout { name, .. } = resolve(m, layouts, state) else {
                return None;
            };
            let mut bar = layouts.bar.clone();
            bar.insert("output".into(), Value::String(m.name.clone()));
            bar.insert("name".into(), Value::String(format!("hyprbar-{name}")));
            if modules.exists() {
                bar.insert(
                    "include".into(),
                    Value::Array(vec![Value::String(modules.to_string_lossy().into_owned())]),
                );
            }
            if let Some(Value::Object(keys)) = layouts.layouts.get(&name) {
                for (k, v) in keys {
                    bar.insert(k.clone(), v.clone());
                }
            }
            if !show_battery {
                drop_battery_modules(&mut bar);
            }
            Some(Value::Object(bar))
        })
        .collect();
    Value::Array(bars)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_filter_keeps_lookalikes() {
        let mut bar: Map<String, Value> = serde_json::from_str(
            r#"{"modules-right": ["battery", "battery#bat2", "custom/battery-mouse", "tray"]}"#,
        )
        .unwrap();
        drop_battery_modules(&mut bar);
        assert_eq!(
            bar["modules-right"],
            serde_json::json!(["custom/battery-mouse", "tray"])
        );
    }

    #[test]
    fn a_forgotten_layout_falls_back_to_auto() {
        let layouts = Layouts::parse(r#"{"layouts": {"full": {}, "compact": {}}}"#).unwrap();
        let mut state = State::default();
        state.monitors.insert("X".into(), "deleted".into());
        let m = Monitor {
            name: "X".into(),
            description: String::new(),
            transform: 0,
            disabled: false,
        };
        assert_eq!(
            resolve(&m, &layouts, &state),
            Choice::Layout {
                name: "full".into(),
                auto: true
            }
        );
    }
}
