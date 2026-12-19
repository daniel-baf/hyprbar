use anyhow::Result;
use clap::{Parser, Subcommand};
use hyprbar::generate::{resolve, Choice};
use hyprbar::layouts::Layouts;
use hyprbar::state::BatteryMode;
use hyprbar::{daemon, menu, monitors, waybar, Context};
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "hyprbar",
    version,
    about = "Per-monitor Waybar layouts for Hyprland"
)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Generate the Waybar config and (re)start Waybar
    #[command(alias = "restart")]
    Start,
    /// Generate the Waybar config without touching Waybar
    Generate {
        /// Print the config instead of writing it
        #[arg(long)]
        stdout: bool,
    },
    /// Show each monitor and the layout it gets
    List,
    /// Show the available layouts
    Layouts,
    /// Choose the layout of a monitor: a layout name, auto or none
    Set {
        /// Connector name (DP-3), description, or a unique part of it
        monitor: String,
        /// Layout name, `auto` (by rotation) or `none` (no bar)
        layout: String,
        /// Save the choice without restarting Waybar
        #[arg(long)]
        no_restart: bool,
    },
    /// Show battery modules: auto (if the machine has one), on or off
    Battery {
        mode: BatteryMode,
        /// Save the choice without restarting Waybar
        #[arg(long)]
        no_restart: bool,
    },
    /// Pick layouts from a walker menu
    Menu,
    /// Start Waybar and re-apply when monitors are plugged, unplugged or rotated
    Daemon,
}

fn list(ctx: &Context) {
    for m in &ctx.monitors {
        let layout = match resolve(m, &ctx.layouts, &ctx.state) {
            Choice::Layout { name, auto: true } if m.is_rotated() => {
                format!("{name} (auto, rotated)")
            }
            Choice::Layout { name, auto: true } => format!("{name} (auto)"),
            Choice::Layout { name, auto: false } => format!("{name} (manual)"),
            Choice::None => "no bar (manual)".into(),
        };
        println!("{:<10} {:<24} {}", m.name, layout, m.short_description());
    }
    let detected = if ctx.battery_present {
        "detected"
    } else {
        "not detected"
    };
    println!("battery: {} ({detected})", ctx.state.battery.as_str());
}

fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Cmd::Start => Context::load()?.apply()?,
        Cmd::Generate { stdout } => {
            let config = Context::load()?.config();
            if stdout {
                println!("{}", serde_json::to_string_pretty(&config)?);
            } else {
                println!("{}", waybar::write_config(&config)?.display());
            }
        }
        Cmd::List => list(&Context::load()?),
        Cmd::Layouts => {
            for name in Layouts::load()?.names() {
                println!("{name}");
            }
        }
        Cmd::Set {
            monitor,
            layout,
            no_restart,
        } => {
            let mut ctx = Context::load()?;
            ctx.layouts.check_choice(&layout)?;
            let key = monitors::find(&ctx.monitors, &monitor)?.key().to_string();
            ctx.state.set(&key, &layout);
            ctx.state.save()?;
            if !no_restart {
                ctx.apply()?;
            }
        }
        Cmd::Battery { mode, no_restart } => {
            let mut ctx = Context::load()?;
            ctx.state.battery = mode;
            ctx.state.save()?;
            if !no_restart {
                ctx.apply()?;
            }
        }
        Cmd::Menu => {
            let mut ctx = Context::load()?;
            if menu::run(&mut ctx)? {
                ctx.state.save()?;
                ctx.apply()?;
            }
        }
        Cmd::Daemon => daemon::run()?,
    }
    Ok(())
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("hyprbar: {e:#}");
            ExitCode::FAILURE
        }
    }
}
