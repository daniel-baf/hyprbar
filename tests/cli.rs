//! End-to-end tests of the `hyprbar` binary. Hyprland, Waybar, walker and
//! /sys are replaced through environment variables, so nothing touches the
//! real session.

use serde_json::Value;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};
use tempfile::TempDir;

const MONITORS: &str = r#"[
  {"id": 0, "name": "HDMI-A-1", "description": "AOC 24B2W1 0x0000194B",
   "width": 1920, "height": 1080, "scale": 1.0, "transform": 0, "disabled": false},
  {"id": 1, "name": "DP-3", "description": "ASUSTek COMPUTER INC ASUS VG24V 0x00016B14",
   "width": 1920, "height": 1080, "scale": 1.0, "transform": 3, "disabled": false}
]"#;

const LAYOUTS: &str = r#"{
  "auto": {"landscape": "full", "portrait": "compact"},
  "bar": {"layer": "top", "height": 40, "spacing": 4},
  "layouts": {
    "full": {
      "modules-left": ["hyprland/workspaces", "hyprland/window"],
      "modules-center": ["clock"],
      "modules-right": ["pulseaudio", "battery", "tray"]
    },
    "compact": {
      "height": 36,
      "modules-left": ["hyprland/workspaces"],
      "modules-center": ["clock#compact"],
      "modules-right": ["pulseaudio", "battery#small", "tray"]
    }
  }
}"#;

struct Env {
    dir: TempDir,
}

impl Env {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let env = Env { dir };
        fs::create_dir_all(env.path("config/waybar")).unwrap();
        fs::create_dir_all(env.path("state")).unwrap();
        fs::create_dir_all(env.path("power")).unwrap();
        fs::create_dir_all(env.path("bin")).unwrap();
        fs::write(env.path("monitors.json"), MONITORS).unwrap();
        fs::write(env.path("config/waybar/layouts.json"), LAYOUTS).unwrap();
        fs::write(env.path("config/waybar/modules.jsonc"), "{}").unwrap();
        fs::write(env.path("config/waybar/style.css"), "").unwrap();
        env
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.dir.path().join(rel)
    }

    fn script(&self, name: &str, body: &str) -> PathBuf {
        let p = self.path(&format!("bin/{name}"));
        fs::write(&p, format!("#!/usr/bin/env bash\n{body}\n")).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    fn battery(&self, name: &str, kind: &str, scope: &str) {
        let d = self.path(&format!("power/{name}"));
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("type"), format!("{kind}\n")).unwrap();
        fs::write(d.join("scope"), format!("{scope}\n")).unwrap();
    }

    fn cmd(&self) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_hyprbar"));
        c.env("HOME", self.path("home"))
            .env("XDG_CONFIG_HOME", self.path("config"))
            .env("XDG_STATE_HOME", self.path("state"))
            .env("HYPRBAR_MONITORS", self.path("monitors.json"))
            .env("HYPRBAR_POWER_SUPPLY_DIR", self.path("power"))
            .env("HYPRBAR_WAYBAR", self.path("bin/fake-waybar"))
            .env("HYPRBAR_MENU", self.path("bin/fake-menu"))
            .env_remove("HYPRBAR_LAYOUTS");
        c
    }

    fn run(&self, args: &[&str]) -> Output {
        self.cmd().args(args).output().unwrap()
    }

    fn generate(&self) -> Value {
        let out = self.run(&["generate", "--stdout"]);
        assert!(out.status.success(), "generate failed: {}", stderr(&out));
        serde_json::from_slice(&out.stdout).unwrap()
    }

    fn state(&self) -> Value {
        serde_json::from_str(&fs::read_to_string(self.path("state/hyprbar/state.json")).unwrap())
            .unwrap()
    }
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn bar<'a>(cfg: &'a Value, output: &str) -> Option<&'a Value> {
    cfg.as_array()
        .unwrap()
        .iter()
        .find(|b| b["output"] == output)
}

fn right(b: &Value) -> Vec<String> {
    b["modules-right"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect()
}

fn wait_for(path: &Path) -> String {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) {
        if let Ok(s) = fs::read_to_string(path) {
            if !s.is_empty() {
                return s;
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("{} was never written", path.display());
}

// ---------------------------------------------------------------------------

#[test]
fn auto_gives_full_to_landscape_and_compact_to_rotated_monitors() {
    let env = Env::new();
    let cfg = env.generate();
    assert_eq!(cfg.as_array().unwrap().len(), 2);
    let hdmi = bar(&cfg, "HDMI-A-1").unwrap();
    let dp = bar(&cfg, "DP-3").unwrap();
    assert_eq!(hdmi["name"], "hyprbar-full");
    assert_eq!(dp["name"], "hyprbar-compact");
    assert_eq!(dp["modules-center"][0], "clock#compact");
}

#[test]
fn shared_bar_keys_are_merged_and_layout_keys_win() {
    let env = Env::new();
    let cfg = env.generate();
    let hdmi = bar(&cfg, "HDMI-A-1").unwrap();
    let dp = bar(&cfg, "DP-3").unwrap();
    assert_eq!(hdmi["layer"], "top");
    assert_eq!(hdmi["height"], 40);
    assert_eq!(dp["height"], 36);
    let modules = env.path("config/waybar/modules.jsonc");
    assert_eq!(hdmi["include"][0], modules.to_str().unwrap());
}

#[test]
fn battery_modules_are_dropped_when_no_battery_is_present() {
    let env = Env::new();
    let cfg = env.generate();
    assert_eq!(
        right(bar(&cfg, "HDMI-A-1").unwrap()),
        ["pulseaudio", "tray"]
    );
    assert_eq!(right(bar(&cfg, "DP-3").unwrap()), ["pulseaudio", "tray"]);
}

#[test]
fn battery_modules_stay_on_a_laptop() {
    let env = Env::new();
    env.battery("BAT0", "Battery", "System");
    let cfg = env.generate();
    assert_eq!(
        right(bar(&cfg, "HDMI-A-1").unwrap()),
        ["pulseaudio", "battery", "tray"]
    );
    assert_eq!(
        right(bar(&cfg, "DP-3").unwrap()),
        ["pulseaudio", "battery#small", "tray"]
    );
}

#[test]
fn a_wireless_mouse_battery_does_not_count() {
    let env = Env::new();
    env.battery("hidpp_battery_0", "Battery", "Device");
    let cfg = env.generate();
    assert_eq!(
        right(bar(&cfg, "HDMI-A-1").unwrap()),
        ["pulseaudio", "tray"]
    );
}

#[test]
fn battery_on_and_off_override_detection() {
    let env = Env::new();
    let out = env.run(&["battery", "on", "--no-restart"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(env.state()["battery"], "on");
    assert!(right(bar(&env.generate(), "HDMI-A-1").unwrap()).contains(&"battery".to_string()));

    env.battery("BAT0", "Battery", "System");
    env.run(&["battery", "off", "--no-restart"]);
    assert!(!right(bar(&env.generate(), "HDMI-A-1").unwrap()).contains(&"battery".to_string()));
}

#[test]
fn set_stores_the_choice_by_monitor_description() {
    let env = Env::new();
    let out = env.run(&["set", "DP-3", "full", "--no-restart"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(
        env.state()["monitors"]["ASUSTek COMPUTER INC ASUS VG24V 0x00016B14"],
        "full"
    );
    assert_eq!(
        bar(&env.generate(), "DP-3").unwrap()["name"],
        "hyprbar-full"
    );
}

#[test]
fn set_survives_the_monitor_moving_to_another_port() {
    let env = Env::new();
    env.run(&["set", "DP-3", "full", "--no-restart"]);
    fs::write(
        env.path("monitors.json"),
        MONITORS.replace("\"DP-3\"", "\"DP-1\""),
    )
    .unwrap();
    assert_eq!(
        bar(&env.generate(), "DP-1").unwrap()["name"],
        "hyprbar-full"
    );
}

#[test]
fn set_matches_part_of_the_description() {
    let env = Env::new();
    let out = env.run(&["set", "vg24v", "full", "--no-restart"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(
        bar(&env.generate(), "DP-3").unwrap()["name"],
        "hyprbar-full"
    );
}

#[test]
fn set_rejects_an_unknown_monitor() {
    let env = Env::new();
    let out = env.run(&["set", "LG", "full", "--no-restart"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("no monitor matches 'LG'"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn set_rejects_an_ambiguous_monitor() {
    let env = Env::new();
    let out = env.run(&["set", "0x0", "full", "--no-restart"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("'0x0' matches several monitors"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn set_rejects_an_unknown_layout() {
    let env = Env::new();
    let out = env.run(&["set", "DP-3", "tiny", "--no-restart"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("unknown layout 'tiny' (available: full, compact, auto, none)"),
        "{}",
        stderr(&out)
    );
    assert!(!env.path("state/hyprbar/state.json").exists());
}

#[test]
fn none_removes_the_bar_and_auto_restores_it() {
    let env = Env::new();
    env.run(&["set", "HDMI-A-1", "none", "--no-restart"]);
    let cfg = env.generate();
    assert!(bar(&cfg, "HDMI-A-1").is_none());
    assert_eq!(cfg.as_array().unwrap().len(), 1);

    env.run(&["set", "HDMI-A-1", "auto", "--no-restart"]);
    assert!(bar(&env.generate(), "HDMI-A-1").is_some());
    assert!(env.state()["monitors"].as_object().unwrap().is_empty());
}

#[test]
fn list_shows_each_monitor_with_its_layout_and_origin() {
    let env = Env::new();
    env.run(&["set", "HDMI-A-1", "compact", "--no-restart"]);
    let out = env.run(&["list"]);
    assert!(out.status.success());
    let text = stdout(&out);
    assert!(text.contains("HDMI-A-1"), "{text}");
    assert!(text.contains("compact (manual)"), "{text}");
    assert!(text.contains("DP-3"), "{text}");
    assert!(text.contains("compact (auto, rotated)"), "{text}");
    assert!(text.contains("battery: auto (not detected)"), "{text}");
}

#[test]
fn layouts_lists_names_in_file_order() {
    let env = Env::new();
    let out = env.run(&["layouts"]);
    assert_eq!(stdout(&out), "full\ncompact\n");
}

#[test]
fn built_in_layouts_are_used_without_a_layouts_file() {
    let env = Env::new();
    fs::remove_file(env.path("config/waybar/layouts.json")).unwrap();
    let out = env.run(&["layouts"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out), "full\ncompact\n");
    assert_eq!(
        bar(&env.generate(), "DP-3").unwrap()["name"],
        "hyprbar-compact"
    );
}

#[test]
fn a_broken_layouts_file_is_reported_with_its_path() {
    let env = Env::new();
    fs::write(env.path("config/waybar/layouts.json"), "{ nope").unwrap();
    let out = env.run(&["layouts"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("layouts.json"), "{}", stderr(&out));
}

#[test]
fn generate_writes_the_config_file() {
    let env = Env::new();
    let out = env.run(&["generate"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let path = env.path("state/hyprbar/config.jsonc");
    assert_eq!(stdout(&out).trim(), path.to_str().unwrap());
    let text = fs::read_to_string(path).unwrap();
    assert!(text.starts_with("// Generated by hyprbar"), "{text}");
    let json: String = text.lines().skip(1).collect::<Vec<_>>().join("\n");
    let cfg: Value = serde_json::from_str(&json).unwrap();
    assert_eq!(cfg.as_array().unwrap().len(), 2);
}

#[test]
fn start_launches_waybar_with_the_generated_config_and_style() {
    let env = Env::new();
    let record = env.path("waybar-args");
    env.script(
        "fake-waybar",
        &format!("echo \"$@\" > '{}'", record.display()),
    );
    let out = env.run(&["start"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let args = wait_for(&record);
    let cfg = env.path("state/hyprbar/config.jsonc");
    let style = env.path("config/waybar/style.css");
    assert_eq!(
        args.trim(),
        format!("-c {} -s {}", cfg.display(), style.display())
    );
}

#[test]
fn menu_assigns_a_layout_to_the_picked_monitor() {
    let env = Env::new();
    // First call: pick the DP-3 entry. Second call: pick "full".
    env.script(
        "fake-menu",
        &format!(
            "n=$(cat '{c}' 2>/dev/null || echo 0); echo $((n+1)) > '{c}'\n\
             if [ \"$n\" = 0 ]; then grep 'DP-3'; else grep -x 'full'; fi",
            c = env.path("menu-count").display()
        ),
    );
    env.script("fake-waybar", "true");
    let out = env.run(&["menu"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(
        env.state()["monitors"]["ASUSTek COMPUTER INC ASUS VG24V 0x00016B14"],
        "full"
    );
}

#[test]
fn cancelling_the_menu_changes_nothing() {
    let env = Env::new();
    env.script("fake-menu", "cat > /dev/null; exit 1");
    let out = env.run(&["menu"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(!env.path("state/hyprbar/state.json").exists());
}

#[test]
fn menu_uses_the_first_installed_launcher() {
    let env = Env::new();
    let record = env.path("rofi-args");
    env.script(
        "rofi",
        &format!("echo \"$@\" > '{}'; cat > /dev/null", record.display()),
    );
    let path = format!(
        "{}:{}",
        env.path("bin").display(),
        std::env::var("PATH").unwrap()
    );
    let out = env
        .cmd()
        .env_remove("HYPRBAR_MENU")
        .env("HYPRBAR_LAUNCHERS", "no-such-launcher rofi wofi")
        .env("PATH", path)
        .arg("menu")
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(
        fs::read_to_string(record).unwrap().trim(),
        "-dmenu -i -p Waybar: pick a monitor"
    );
}

#[test]
fn menu_without_a_launcher_fails() {
    let env = Env::new();
    let out = env
        .cmd()
        .env_remove("HYPRBAR_MENU")
        .env("HYPRBAR_LAUNCHERS", "no-such-launcher")
        .arg("menu")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("no menu launcher found"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn help_lists_the_commands() {
    let env = Env::new();
    let out = env.run(&["--help"]);
    let text = stdout(&out);
    for cmd in [
        "start", "generate", "list", "layouts", "set", "battery", "menu", "daemon",
    ] {
        assert!(text.contains(cmd), "missing {cmd} in help:\n{text}");
    }
}
