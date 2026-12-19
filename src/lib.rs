//! hyprbar: per-monitor Waybar layouts for Hyprland.
//!
//! Waybar can run one bar per output, but its config names outputs by hand.
//! hyprbar asks Hyprland which monitors are connected, picks a layout for each
//! one (automatically: rotated monitors get the compact layout; or the one you
//! chose, remembered by the monitor's description so it follows the screen to
//! another port), drops battery modules on machines without a battery, writes
//! the Waybar config and restarts Waybar. A daemon re-applies it on hotplug.

pub mod daemon;
pub mod generate;
pub mod layouts;
pub mod menu;
pub mod monitors;
pub mod paths;
pub mod power;
pub mod state;
pub mod waybar;

use anyhow::Result;

/// Everything needed to build the Waybar config, loaded from disk and Hyprland.
pub struct Context {
    pub layouts: layouts::Layouts,
    pub monitors: Vec<monitors::Monitor>,
    pub state: state::State,
    pub battery_present: bool,
}

impl Context {
    pub fn load() -> Result<Self> {
        Ok(Context {
            layouts: layouts::Layouts::load()?,
            monitors: monitors::query()?,
            state: state::State::load()?,
            battery_present: power::battery_present(&power::power_supply_dir()),
        })
    }

    pub fn config(&self) -> serde_json::Value {
        generate::build(
            &self.monitors,
            &self.layouts,
            &self.state,
            self.battery_present,
        )
    }

    /// Writes the Waybar config and restarts Waybar.
    pub fn apply(&self) -> Result<()> {
        let path = waybar::write_config(&self.config())?;
        waybar::restart(&path, &self.layouts.style_path())
    }
}
