//! Interactive picker on top of a dmenu-style launcher (walker by default;
//! `$HYPRBAR_MENU` replaces it, e.g. "fuzzel --dmenu -p" or "rofi -dmenu -p").
//! The prompt is appended as the last argument.

use crate::generate::{resolve, Choice};
use crate::layouts::{AUTO, NONE};
use crate::state::BatteryMode;
use crate::Context;
use anyhow::{Context as _, Result};
use std::env;
use std::io::Write;
use std::process::{Command, Stdio};

fn menu_command() -> Vec<String> {
    let cmd = env::var("HYPRBAR_MENU")
        .ok()
        .filter(|s| !s.trim().is_empty());
    cmd.unwrap_or_else(|| "walker --dmenu -p".into())
        .split_whitespace()
        .map(String::from)
        .collect()
}

/// Shows `items`; returns the index picked, or None when cancelled.
pub fn pick(prompt: &str, items: &[String]) -> Result<Option<usize>> {
    let cmd = menu_command();
    let mut child = Command::new(&cmd[0])
        .args(&cmd[1..])
        .arg(prompt)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("cannot run menu '{}'", cmd[0]))?;
    if let Some(mut stdin) = child.stdin.take() {
        // A launcher that exits early closes the pipe; that is a cancel.
        let _ = stdin.write_all(items.join("\n").as_bytes());
        let _ = stdin.write_all(b"\n");
    }
    let out = child.wait_with_output()?;
    let picked = String::from_utf8_lossy(&out.stdout);
    let picked = picked.trim_end_matches(['\n', '\r']);
    Ok(items.iter().position(|i| i == picked))
}

fn describe(choice: &Choice) -> String {
    match choice {
        Choice::Layout { name, auto: true } => format!("{name} (auto)"),
        Choice::Layout { name, auto: false } => name.clone(),
        Choice::None => "no bar".into(),
    }
}

/// Main menu: monitors, battery, reset. Returns true when something changed.
pub fn run(ctx: &mut Context) -> Result<bool> {
    let mut items: Vec<String> = ctx
        .monitors
        .iter()
        .map(|m| {
            let choice = resolve(m, &ctx.layouts, &ctx.state);
            let desc = m.short_description();
            let desc = if desc.is_empty() {
                String::new()
            } else {
                format!(" · {desc}")
            };
            format!("󰍹  {}{desc}  →  {}", m.name, describe(&choice))
        })
        .collect();
    let detected = if ctx.battery_present {
        "detected"
    } else {
        "not detected"
    };
    items.push(format!(
        "󰁹  Battery modules: {} ({detected})",
        ctx.state.battery.as_str()
    ));
    items.push("󰑓  Reset every monitor to auto".into());

    let Some(i) = pick("Waybar: pick a monitor", &items)? else {
        return Ok(false);
    };
    let n = ctx.monitors.len();
    if i < n {
        monitor_menu(ctx, i)
    } else if i == n {
        battery_menu(ctx)
    } else {
        ctx.state.monitors.clear();
        Ok(true)
    }
}

fn monitor_menu(ctx: &mut Context, index: usize) -> Result<bool> {
    let monitor = ctx.monitors[index].clone();
    let mut choices = vec![AUTO.to_string()];
    choices.extend(ctx.layouts.names().iter().map(|s| s.to_string()));
    choices.push(NONE.to_string());
    let items: Vec<String> = choices
        .iter()
        .map(|c| match c.as_str() {
            AUTO => format!("auto ({})", ctx.layouts.auto_for(&monitor)),
            NONE => "none (no bar)".into(),
            name => name.to_string(),
        })
        .collect();
    let Some(i) = pick(&format!("Bar for {}", monitor.name), &items)? else {
        return Ok(false);
    };
    ctx.state.set(monitor.key(), &choices[i]);
    Ok(true)
}

fn battery_menu(ctx: &mut Context) -> Result<bool> {
    let modes = [BatteryMode::Auto, BatteryMode::On, BatteryMode::Off];
    let items: Vec<String> = vec![
        "auto (show only if this machine has a battery)".into(),
        "on (always show)".into(),
        "off (never show)".into(),
    ];
    let Some(i) = pick("Battery modules", &items)? else {
        return Ok(false);
    };
    ctx.state.battery = modes[i];
    Ok(true)
}
