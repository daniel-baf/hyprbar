# hyprbar

Per-monitor [Waybar](https://github.com/Alexays/Waybar) layouts for [Hyprland](https://hyprland.org), written in Rust.

Waybar can run one bar per output, but its config names outputs by hand (`"output": "DP-3"`), so a rotated
monitor, a laptop and a desktop all need different files. hyprbar asks Hyprland which monitors are connected
and builds the Waybar config for you:

- **Automatic layout per monitor**: rotated (portrait) monitors get the `compact` layout, the rest get `full`.
- **Pick by hand** from a menu (walker, rofi, wofi or fuzzel; also "Hyprbar" in your app launcher) or the CLI; choices are remembered by the monitor's description
  (make, model, serial), so they follow the screen to another port.
- **No battery, no battery module**: `battery` modules are dropped on machines without a battery
  (peripheral batteries such as wireless mice do not count), or forced on/off.
- **Hotplug daemon**: re-applies when a monitor is plugged, unplugged or rotated (Hyprland's event socket,
  no `socat`), restarting Waybar only when the generated config changes.
- One file for your modules, one for your layouts: nothing duplicated per monitor.

## Install

Arch Linux (builds the latest `main`):

```sh
git clone https://github.com/daniel-baf/hyprbar
cd hyprbar/packaging/aur/hyprbar-git
makepkg -si
```

From source: `cargo build --release` and copy `target/release/hyprbar` into your `PATH`.

## Setup

1. Move your module definitions out of `~/.config/waybar/config.jsonc` into `~/.config/waybar/modules.jsonc`
   (a JSON object of `"module-name": { ... }`, exactly as in a Waybar config).
2. Describe your bars in `~/.config/waybar/layouts.json`:

   ```json
   {
     "auto": { "landscape": "full", "portrait": "compact" },
     "bar": { "layer": "top", "position": "top", "height": 40, "spacing": 4 },
     "layouts": {
       "full": {
         "modules-left": ["hyprland/workspaces", "hyprland/window"],
         "modules-center": ["clock"],
         "modules-right": ["pulseaudio", "battery", "tray"]
       },
       "compact": {
         "height": 34,
         "modules-left": ["hyprland/workspaces"],
         "modules-center": ["clock#short"],
         "modules-right": ["pulseaudio", "battery", "tray"]
       }
     }
   }
   ```

   `bar` holds the keys shared by every bar; a layout's own keys win over them. Optional `modules` and `style`
   keys point to other files (defaults: `~/.config/waybar/modules.jsonc` and `~/.config/waybar/style.css`).
   Without a `layouts.json`, built-in layouts with stock Waybar modules are used.
3. Start it with Hyprland instead of `waybar`:

   ```lua
   -- hyprland.lua
   hl.on("hyprland.start", function() hl.exec_cmd("hyprbar daemon") end)
   hl.bind("SUPER + SHIFT + B", hl.dsp.exec_cmd("hyprbar menu"))
   ```

   or in `hyprland.conf`: `exec-once = hyprbar daemon` and `bind = SUPER SHIFT, B, exec, hyprbar menu`.

Each bar gets `"name": "hyprbar-<layout>"`, so CSS can target one layout:
`window#waybar.hyprbar-compact #clock { padding: 0 4px; }`.

## Usage

```text
hyprbar start                 generate the config and (re)start Waybar   (alias: restart)
hyprbar daemon                start, then re-apply on monitor hotplug, rotation or config reload
hyprbar list                  each monitor, its layout and whether it is auto or manual
hyprbar layouts               available layouts
hyprbar set <monitor> <layout|auto|none> [--no-restart]
                              monitor = connector (DP-3), description, or a unique part of it
hyprbar battery <auto|on|off> [--no-restart]
hyprbar menu                  pick with a menu (walker, rofi, wofi or fuzzel)
hyprbar generate [--stdout]   write (or print) the config without touching Waybar
```

```sh
hyprbar set vg24v full     # the ASUS VG24V gets the full bar, whichever port it is on
hyprbar set DP-3 none      # no bar on DP-3
```

Files: generated config `~/.local/state/hyprbar/config.jsonc`, choices `~/.local/state/hyprbar/state.json`
(machine specific, keep them out of your dotfiles).

### Environment

| Variable                   | Default                     | Use                                  |
|----------------------------|-----------------------------|--------------------------------------|
| `HYPRBAR_LAUNCHERS`        | `walker rofi wofi fuzzel`   | launchers `menu` tries, first installed wins |
| `HYPRBAR_MENU`             | —                           | full launcher command instead; the prompt is appended (`"rofi -dmenu -i -p"`) |
| `HYPRBAR_LAYOUTS`          | `~/.config/waybar/layouts.json` | layouts file                     |
| `HYPRBAR_WAYBAR`           | `waybar`                    | Waybar binary                        |
| `HYPRBAR_MONITORS`         | Hyprland IPC                | a `hyprctl monitors -j` JSON file (testing) |
| `HYPRBAR_POWER_SUPPLY_DIR` | `/sys/class/power_supply`   | battery detection (testing)          |

## Tests

```sh
cargo test
```

The CLI tests replace Hyprland, Waybar, the menu and `/sys` with files and stubs.

## License

MIT
