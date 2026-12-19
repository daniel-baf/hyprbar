//! Battery detection from /sys/class/power_supply (or `$HYPRBAR_POWER_SUPPLY_DIR`).

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub fn power_supply_dir() -> PathBuf {
    match env::var_os("HYPRBAR_POWER_SUPPLY_DIR") {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => PathBuf::from("/sys/class/power_supply"),
    }
}

fn read(path: &Path) -> String {
    fs::read_to_string(path)
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

/// True when the machine itself has a battery. Batteries of peripherals
/// (wireless mice, headsets, controllers) report `scope = Device` and do not
/// count.
pub fn battery_present(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|e| {
        let p = e.path();
        read(&p.join("type")) == "Battery" && read(&p.join("scope")) != "Device"
    })
}
