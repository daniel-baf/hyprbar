//! Choices made with `set`, `battery` or the menu, kept in
//! `~/.local/state/hyprbar/state.json` (machine specific, not dotfiles).

use crate::paths;
use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum BatteryMode {
    /// Show battery modules only when the machine has a battery
    #[default]
    Auto,
    /// Always show them
    On,
    /// Never show them
    Off,
}

impl BatteryMode {
    pub fn as_str(self) -> &'static str {
        match self {
            BatteryMode::Auto => "auto",
            BatteryMode::On => "on",
            BatteryMode::Off => "off",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct State {
    /// Monitor key (description) -> layout name or `none`. Absent = auto.
    #[serde(default)]
    pub monitors: BTreeMap<String, String>,
    #[serde(default)]
    pub battery: BatteryMode,
}

impl State {
    pub fn path() -> PathBuf {
        paths::state_dir().join("state.json")
    }

    pub fn load() -> Result<Self> {
        let path = Self::path();
        if !path.exists() {
            return Ok(State::default());
        }
        let text =
            fs::read_to_string(&path).with_context(|| format!("cannot read {}", path.display()))?;
        serde_json::from_str(&text).with_context(|| format!("invalid {}", path.display()))
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::path();
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(self)? + "\n";
        fs::write(&path, text).with_context(|| format!("cannot write {}", path.display()))
    }

    /// Records a choice; `auto` forgets the monitor.
    pub fn set(&mut self, key: &str, choice: &str) {
        if choice == crate::layouts::AUTO {
            self.monitors.remove(key);
        } else {
            self.monitors.insert(key.to_string(), choice.to_string());
        }
    }

    pub fn battery_shown(&self, present: bool) -> bool {
        match self.battery {
            BatteryMode::Auto => present,
            BatteryMode::On => true,
            BatteryMode::Off => false,
        }
    }
}
