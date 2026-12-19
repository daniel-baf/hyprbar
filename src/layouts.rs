//! The layouts file: named Waybar bar layouts plus the rules that pick one.
//!
//! Looked up at `$HYPRBAR_LAYOUTS`, then `~/.config/waybar/layouts.json`; the
//! built-in layouts (stock Waybar modules) are used when neither exists.

use crate::monitors::Monitor;
use crate::paths;
use anyhow::{bail, Context as _, Result};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::env;
use std::fs;
use std::path::PathBuf;

pub const BUILT_IN: &str = include_str!("../layouts.default.json");

/// Choice values that are not layout names.
pub const AUTO: &str = "auto";
pub const NONE: &str = "none";

#[derive(Debug, Clone, Deserialize)]
pub struct Auto {
    #[serde(default = "default_landscape")]
    pub landscape: String,
    #[serde(default = "default_portrait")]
    pub portrait: String,
}

fn default_landscape() -> String {
    "full".into()
}
fn default_portrait() -> String {
    "compact".into()
}

impl Default for Auto {
    fn default() -> Self {
        Auto {
            landscape: default_landscape(),
            portrait: default_portrait(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layouts {
    /// Waybar module definitions, added to every bar with `include`.
    #[serde(default)]
    pub modules: Option<String>,
    /// Waybar CSS passed with `-s`.
    #[serde(default)]
    pub style: Option<String>,
    #[serde(default)]
    pub auto: Auto,
    /// Keys shared by every bar (layer, position, height, margins...).
    #[serde(default)]
    pub bar: Map<String, Value>,
    /// Layout name -> bar keys (modules-left/center/right and overrides).
    pub layouts: Map<String, Value>,
}

impl Layouts {
    pub fn path() -> PathBuf {
        match env::var_os("HYPRBAR_LAYOUTS") {
            Some(p) if !p.is_empty() => PathBuf::from(p),
            _ => paths::config_home().join("waybar/layouts.json"),
        }
    }

    pub fn load() -> Result<Self> {
        let path = Self::path();
        if path.exists() {
            let text = fs::read_to_string(&path)
                .with_context(|| format!("cannot read {}", path.display()))?;
            Self::parse(&text).with_context(|| format!("invalid {}", path.display()))
        } else {
            Self::parse(BUILT_IN).context("invalid built-in layouts")
        }
    }

    pub fn parse(text: &str) -> Result<Self> {
        let layouts: Layouts = serde_json::from_str(text)?;
        if layouts.layouts.is_empty() {
            bail!("\"layouts\" is empty");
        }
        for (name, value) in &layouts.layouts {
            if name == AUTO || name == NONE {
                bail!("'{name}' is reserved and cannot be a layout name");
            }
            if !value.is_object() {
                bail!("layout '{name}' must be an object");
            }
        }
        Ok(layouts)
    }

    pub fn names(&self) -> Vec<&str> {
        self.layouts.keys().map(String::as_str).collect()
    }

    pub fn contains(&self, name: &str) -> bool {
        self.layouts.contains_key(name)
    }

    /// The layout `auto` picks for a monitor; the first layout if the
    /// configured one does not exist.
    pub fn auto_for(&self, monitor: &Monitor) -> String {
        let wanted = if monitor.is_rotated() {
            &self.auto.portrait
        } else {
            &self.auto.landscape
        };
        if self.contains(wanted) {
            wanted.clone()
        } else {
            self.names()[0].to_string()
        }
    }

    pub fn modules_path(&self) -> PathBuf {
        match &self.modules {
            Some(p) => paths::expand(p),
            None => paths::config_home().join("waybar/modules.jsonc"),
        }
    }

    pub fn style_path(&self) -> PathBuf {
        match &self.style {
            Some(p) => paths::expand(p),
            None => paths::config_home().join("waybar/style.css"),
        }
    }

    /// Validates a user choice: a layout name, `auto` or `none`.
    pub fn check_choice(&self, choice: &str) -> Result<()> {
        if choice == AUTO || choice == NONE || self.contains(choice) {
            Ok(())
        } else {
            bail!(
                "unknown layout '{choice}' (available: {}, {AUTO}, {NONE})",
                self.names().join(", ")
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(transform: i64) -> Monitor {
        Monitor {
            name: "X".into(),
            description: String::new(),
            transform,
            disabled: false,
        }
    }

    #[test]
    fn built_in_layouts_parse() {
        let l = Layouts::parse(BUILT_IN).unwrap();
        assert_eq!(l.names(), ["full", "compact"]);
    }

    #[test]
    fn auto_falls_back_to_the_first_layout() {
        let l = Layouts::parse(r#"{"layouts": {"only": {}}}"#).unwrap();
        assert_eq!(l.auto_for(&monitor(1)), "only");
        assert_eq!(l.auto_for(&monitor(0)), "only");
    }

    #[test]
    fn reserved_names_are_rejected() {
        let err = Layouts::parse(r#"{"layouts": {"none": {}}}"#).unwrap_err();
        assert!(err.to_string().contains("reserved"));
    }

    #[test]
    fn unknown_top_level_keys_are_rejected() {
        assert!(Layouts::parse(r#"{"layouts": {"a": {}}, "typo": 1}"#).is_err());
    }
}
