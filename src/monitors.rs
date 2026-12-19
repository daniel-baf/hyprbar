//! Connected monitors, from Hyprland's IPC socket (or `$HYPRBAR_MONITORS`, a
//! JSON file in `hyprctl monitors -j` format, for tests and debugging).

use anyhow::{bail, Context as _, Result};
use serde::Deserialize;
use std::env;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

#[derive(Debug, Clone, Deserialize)]
pub struct Monitor {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub transform: i64,
    #[serde(default)]
    pub disabled: bool,
}

impl Monitor {
    /// Transforms 1, 3, 5 and 7 rotate the output by 90 or 270 degrees.
    pub fn is_rotated(&self) -> bool {
        self.transform.rem_euclid(2) == 1
    }

    /// Stable identity for remembered choices: the description (make, model
    /// and serial) survives moving the cable to another port; the connector
    /// name is the fallback.
    pub fn key(&self) -> &str {
        if self.description.is_empty() {
            &self.name
        } else {
            &self.description
        }
    }

    /// The description without the trailing serial number, for menus.
    pub fn short_description(&self) -> String {
        let words: Vec<&str> = self.description.split_whitespace().collect();
        match words.split_last() {
            Some((last, rest)) if last.starts_with("0x") && !rest.is_empty() => rest.join(" "),
            _ => words.join(" "),
        }
    }
}

/// Hyprland's runtime directory for this session.
pub fn hypr_dir() -> Result<PathBuf> {
    let sig = env::var("HYPRLAND_INSTANCE_SIGNATURE")
        .context("HYPRLAND_INSTANCE_SIGNATURE is not set: is Hyprland running?")?;
    let runtime = env::var("XDG_RUNTIME_DIR").context("XDG_RUNTIME_DIR is not set")?;
    Ok(PathBuf::from(runtime).join("hypr").join(sig))
}

fn request(command: &str) -> Result<String> {
    let path = hypr_dir()?.join(".socket.sock");
    let mut stream = UnixStream::connect(&path)
        .with_context(|| format!("cannot connect to Hyprland at {}", path.display()))?;
    stream.write_all(command.as_bytes())?;
    let mut reply = String::new();
    stream.read_to_string(&mut reply)?;
    Ok(reply)
}

pub fn parse(json: &str) -> Result<Vec<Monitor>> {
    let all: Vec<Monitor> = serde_json::from_str(json).context("unexpected monitor list")?;
    Ok(all.into_iter().filter(|m| !m.disabled).collect())
}

/// Enabled monitors, in Hyprland's order.
pub fn query() -> Result<Vec<Monitor>> {
    let json = match env::var_os("HYPRBAR_MONITORS") {
        Some(p) if !p.is_empty() => fs::read_to_string(&p)
            .with_context(|| format!("cannot read {}", p.to_string_lossy()))?,
        _ => request("j/monitors")?,
    };
    parse(&json)
}

/// Finds a monitor by connector name, full description, or a unique
/// case-insensitive part of either.
pub fn find<'a>(monitors: &'a [Monitor], query: &str) -> Result<&'a Monitor> {
    if let Some(m) = monitors
        .iter()
        .find(|m| m.name == query || m.description == query)
    {
        return Ok(m);
    }
    let q = query.to_lowercase();
    let matches: Vec<&Monitor> = monitors
        .iter()
        .filter(|m| m.name.to_lowercase().contains(&q) || m.description.to_lowercase().contains(&q))
        .collect();
    match matches.as_slice() {
        [one] => Ok(one),
        [] => {
            let names: Vec<&str> = monitors.iter().map(|m| m.name.as_str()).collect();
            bail!(
                "no monitor matches '{query}' (connected: {})",
                names.join(", ")
            )
        }
        many => {
            let names: Vec<&str> = many.iter().map(|m| m.name.as_str()).collect();
            bail!("'{query}' matches several monitors: {}", names.join(", "))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_monitors_are_skipped() {
        let m = parse(r#"[{"name":"A","disabled":true},{"name":"B"}]"#).unwrap();
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].name, "B");
    }

    #[test]
    fn rotation_detection() {
        let m = |t| Monitor {
            name: "A".into(),
            description: String::new(),
            transform: t,
            disabled: false,
        };
        assert!(!m(0).is_rotated());
        assert!(m(1).is_rotated());
        assert!(!m(2).is_rotated());
        assert!(m(3).is_rotated());
        assert!(m(5).is_rotated());
        assert!(m(7).is_rotated());
    }

    #[test]
    fn short_description_drops_the_serial() {
        let m = Monitor {
            name: "DP-3".into(),
            description: "ASUSTek COMPUTER INC ASUS VG24V 0x00016B14".into(),
            transform: 0,
            disabled: false,
        };
        assert_eq!(m.short_description(), "ASUSTek COMPUTER INC ASUS VG24V");
        assert_eq!(m.key(), "ASUSTek COMPUTER INC ASUS VG24V 0x00016B14");
    }

    #[test]
    fn key_falls_back_to_the_connector_name() {
        let m = Monitor {
            name: "eDP-1".into(),
            description: String::new(),
            transform: 0,
            disabled: false,
        };
        assert_eq!(m.key(), "eDP-1");
        assert_eq!(m.short_description(), "");
    }
}
