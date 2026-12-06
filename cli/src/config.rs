//! Where the CLI keeps its settings: the server's address and the tessera
//! token, in `config.json` in the config folder. Environment variables win
//! over the file, so scripts and agents need no file at all.
//!
//! | Setting | Environment     | Default                           |
//! | ------- | --------------- | --------------------------------- |
//! | url     | `SLATE_URL`     | `https://slate.nikhilpaleti.com`  |
//! | token   | `SLATE_TOKEN`   | none: run `slate login`           |
//! | space   | `SLATE_SPACE`   | none: pass `--space`              |
//!
//! The folder is `$SLATE_CONFIG_DIR`, else `$XDG_CONFIG_HOME/slate`, else
//! `~/.config/slate` (`%APPDATA%\slate` on Windows). The file holds a secret,
//! so on Unix it is written readable by you alone.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

pub const DEFAULT_URL: &str = "https://slate.nikhilpaleti.com";

/// The settings saved in `config.json`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Saved {
    pub url: Option<String>,
    pub token: Option<String>,
    pub space: Option<String>,
}

impl Saved {
    fn from_json(v: &Value) -> Self {
        let get = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
        Saved {
            url: get("url"),
            token: get("token"),
            space: get("space"),
        }
    }

    fn to_json(&self) -> Value {
        let mut m = Map::new();
        for (k, v) in [
            ("url", &self.url),
            ("token", &self.token),
            ("space", &self.space),
        ] {
            if let Some(v) = v {
                m.insert(k.into(), Value::String(v.clone()));
            }
        }
        Value::Object(m)
    }
}

/// The settings in force: the file, with the environment on top.
#[derive(Debug, Clone)]
pub struct Config {
    pub dir: PathBuf,
    pub saved: Saved,
    pub url: String,
    pub token: Option<String>,
    pub space: Option<String>,
}

fn env(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

pub fn dir() -> Option<PathBuf> {
    if let Some(d) = env("SLATE_CONFIG_DIR") {
        return Some(d.into());
    }
    if cfg!(windows) {
        return env("APPDATA").map(|d| Path::new(&d).join("slate"));
    }
    if let Some(d) = env("XDG_CONFIG_HOME") {
        return Some(Path::new(&d).join("slate"));
    }
    env("HOME").map(|h| Path::new(&h).join(".config").join("slate"))
}

impl Config {
    pub fn load() -> Result<Self, String> {
        let dir = dir().ok_or("can't find a config folder; set SLATE_CONFIG_DIR")?;
        let path = dir.join("config.json");
        let saved = match fs::read_to_string(&path) {
            Ok(text) => {
                let v: Value = serde_json::from_str(&text)
                    .map_err(|e| format!("{} is not valid JSON: {e}", path.display()))?;
                Saved::from_json(&v)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Saved::default(),
            Err(e) => return Err(format!("can't read {}: {e}", path.display())),
        };
        let url = env("SLATE_URL")
            .or_else(|| saved.url.clone())
            .unwrap_or_else(|| DEFAULT_URL.into());
        Ok(Config {
            token: env("SLATE_TOKEN").or_else(|| saved.token.clone()),
            space: env("SLATE_SPACE").or_else(|| saved.space.clone()),
            url: url.trim_end_matches('/').to_owned(),
            dir,
            saved,
        })
    }

    pub fn path(&self) -> PathBuf {
        self.dir.join("config.json")
    }

    /// Writes `saved` to disk, replacing the file in one step.
    pub fn save(&self, saved: &Saved) -> Result<(), String> {
        let fail = |e: std::io::Error| format!("can't write {}: {e}", self.path().display());
        fs::create_dir_all(&self.dir).map_err(fail)?;
        let tmp = self.dir.join(".config.json.tmp");
        let mut text = serde_json::to_string_pretty(&saved.to_json()).expect("json");
        text.push('\n');
        let mut f = private_file(&tmp).map_err(fail)?;
        f.write_all(text.as_bytes()).map_err(fail)?;
        f.sync_all().map_err(fail)?;
        drop(f);
        fs::rename(&tmp, self.path()).map_err(fail)
    }
}

#[cfg(unix)]
fn private_file(path: &Path) -> std::io::Result<fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    let _ = fs::remove_file(path);
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
}

#[cfg(not(unix))]
fn private_file(path: &Path) -> std::io::Result<fs::File> {
    fs::File::create(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_round_trips_and_skips_empty_fields() {
        let s = Saved {
            url: Some("https://x".into()),
            token: None,
            space: Some("PER".into()),
        };
        assert_eq!(
            s.to_json(),
            serde_json::json!({"url": "https://x", "space": "PER"})
        );
        assert_eq!(Saved::from_json(&s.to_json()), s);
    }
}
