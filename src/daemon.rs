//! Re-applies the layouts when monitors come and go, or when Hyprland reloads
//! its config (a monitor may have been rotated). Listens to Hyprland's event
//! socket; Waybar is only restarted when the generated config changes.

use crate::monitors::hypr_dir;
use crate::{waybar, Context};
use anyhow::{Context as _, Result};
use std::io::{BufRead, BufReader, ErrorKind};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

const DEBOUNCE: Duration = Duration::from_millis(700);

/// Events after which the monitor set or its rotation may have changed.
pub fn is_relevant(line: &str) -> bool {
    let event = line.split(">>").next().unwrap_or("");
    matches!(
        event,
        "monitoradded"
            | "monitoraddedv2"
            | "monitorremoved"
            | "monitorremovedv2"
            | "configreloaded"
    )
}

/// Regenerates the config; restarts Waybar only if it changed or is not running.
pub fn refresh() -> Result<bool> {
    let ctx = Context::load()?;
    let config = ctx.config();
    let unchanged = waybar::read_config(&waybar::config_path()).as_ref() == Some(&config);
    if unchanged && waybar::is_running() {
        return Ok(false);
    }
    ctx.apply()?;
    Ok(true)
}

pub fn run() -> Result<()> {
    Context::load()?.apply()?;

    let path = hypr_dir()?.join(".socket2.sock");
    let stream = UnixStream::connect(&path)
        .with_context(|| format!("cannot connect to Hyprland events at {}", path.display()))?;
    stream.set_read_timeout(Some(Duration::from_millis(200)))?;
    let mut reader = BufReader::new(stream);
    let mut buf = Vec::new();
    let mut pending: Option<Instant> = None;

    loop {
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) => return Ok(()), // Hyprland exited
            Ok(_) => {
                if buf.ends_with(b"\n") {
                    if is_relevant(&String::from_utf8_lossy(&buf)) {
                        pending = Some(Instant::now());
                    }
                    buf.clear();
                }
            }
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(e) => return Err(e).context("lost the Hyprland event socket"),
        }
        if pending.is_some_and(|t| t.elapsed() >= DEBOUNCE) {
            pending = None;
            if let Err(e) = refresh() {
                eprintln!("hyprbar: {e:#}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relevant_events() {
        assert!(is_relevant("monitoradded>>DP-3\n"));
        assert!(is_relevant("monitorremovedv2>>1,DP-3,ASUS VG24V"));
        assert!(is_relevant("configreloaded>>"));
        assert!(!is_relevant("workspace>>2"));
        assert!(!is_relevant("activewindow>>kitty,monitoradded"));
    }
}
