//! Interactive picker on top of a dmenu-style launcher: the first installed
//! of `$HYPRBAR_LAUNCHERS` (default: walker, rofi, wofi, fuzzel), or the full
//! command in `$HYPRBAR_MENU` (e.g. "rofi -dmenu -i -p"). The prompt is
//! appended as the last argument.

use crate::generate::{resolve, Choice};
use crate::layouts::{AUTO, NONE};
use crate::state::BatteryMode;
use crate::Context;
use anyhow::{bail, Context as _, Result};
use std::env;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

const DEFAULT_LAUNCHERS: &str = "walker rofi wofi fuzzel";

/// dmenu-mode arguments of the launchers hyprbar knows, before the prompt.
fn dmenu_args(launcher: &str) -> Option<&'static [&'static str]> {
    match launcher {
        "walker" => Some(&["--dmenu", "-p"]),
        "rofi" => Some(&["-dmenu", "-i", "-p"]),
        "wofi" => Some(&["--dmenu", "-i", "-p"]),
        "fuzzel" => Some(&["--dmenu", "-p"]),
        _ => None,
    }
}

fn in_path(bin: &str) -> bool {
    env::var_os("PATH")
        .map(|paths| env::split_paths(&paths).any(|dir| is_executable(&dir.join(bin))))
        .unwrap_or(false)
}

fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

/// The launcher command, without the prompt.
pub fn menu_command() -> Result<Vec<String>> {
    if let Some(cmd) = env::var("HYPRBAR_MENU")
        .ok()
        .filter(|s| !s.trim().is_empty())
    {
        return Ok(cmd.split_whitespace().map(String::from).collect());
    }
    let order = env::var("HYPRBAR_LAUNCHERS")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_LAUNCHERS.into());
    for launcher in order.split_whitespace() {
        if let Some(args) = dmenu_args(launcher) {
            if in_path(launcher) {
                let mut cmd = vec![launcher.to_string()];
                cmd.extend(args.iter().map(|a| a.to_string()));
                return Ok(cmd);
            }
        }
    }
    bail!("no menu launcher found (install walker, rofi, wofi or fuzzel, or set HYPRBAR_MENU)")
}

/// Shows `items`; returns the index picked, or None when cancelled.
pub fn pick(prompt: &str, items: &[String]) -> Result<Option<usize>> {
    let cmd = menu_command()?;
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
