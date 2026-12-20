//! Saved print-job presets ("profiles"), with one optional default.
//!
//! Storage per platform:
//! - native outside Flatpak: `$XDG_CONFIG_HOME/fp-print-creator/presets.json`
//!   (default `~/.config/fp-print-creator/presets.json`);
//! - native inside Flatpak: `$XDG_DATA_HOME/fp-print-creator/presets.json`
//!   (inside the sandbox that is `~/.var/app/<app-id>/data/...`);
//! - web: `localStorage["fp-print-creator.presets"]`.
//!
//! Presets are the same `PrintJob` JSON the CLI `render` subcommand reads, so
//! a preset can be exported to a file and used headlessly. The file format is
//! `{"version": 1, "default": "<name or absent>", "presets": [{"name", "job"}]}`.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::model::PrintJob;

pub const APP_DIR_NAME: &str = "fp-print-creator";
#[cfg(not(target_arch = "wasm32"))]
const PRESETS_FILE: &str = "presets.json";
#[cfg(target_arch = "wasm32")]
const WEB_STORAGE_KEY: &str = "fp-print-creator.presets";

#[derive(Clone, Debug)]
pub struct Preset {
    pub name: String,
    pub job: PrintJob,
}

#[derive(Default, Clone, Debug)]
pub struct PresetStore {
    pub presets: Vec<Preset>,
    pub default_name: Option<String>,
    /// Set when loading failed (corrupt file etc.), so the UI can say so.
    pub load_error: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct PresetFile {
    version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    default: Option<String>,
    presets: Vec<PresetEntry>,
}

#[derive(Serialize, Deserialize)]
struct PresetEntry {
    name: String,
    job: PrintJob,
}

impl PresetStore {
    /// Directories used on this platform, for display in the UI.
    pub fn storage_description() -> String {
        #[cfg(target_arch = "wasm32")]
        {
            "this browser's local storage".to_string()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            match presets_path() {
                Some(path) => path.display().to_string(),
                None => "unavailable (no home directory)".to_string(),
            }
        }
    }

    pub fn load() -> Self {
        match load_text() {
            Ok(None) => Self::default(),
            Ok(Some(text)) => match Self::from_json(&text) {
                Ok(store) => store,
                Err(e) => Self {
                    load_error: Some(format!("Couldn't read saved presets. {e:#}")),
                    ..Self::default()
                },
            },
            Err(e) => Self {
                load_error: Some(format!("Couldn't read saved presets. {e:#}")),
                ..Self::default()
            },
        }
    }

    pub fn from_json(text: &str) -> Result<Self> {
        let file: PresetFile = serde_json::from_str(text).context("invalid presets file")?;
        Ok(Self {
            presets: file
                .presets
                .into_iter()
                .map(|entry| Preset {
                    name: entry.name,
                    job: entry.job,
                })
                .collect(),
            default_name: file.default,
            load_error: None,
        })
    }

    pub fn to_json(&self) -> Result<String> {
        let file = PresetFile {
            version: 1,
            default: self
                .default_name
                .clone()
                .filter(|name| self.presets.iter().any(|p| &p.name == name)),
            presets: self
                .presets
                .iter()
                .map(|p| PresetEntry {
                    name: p.name.clone(),
                    job: p.job.clone(),
                })
                .collect(),
        };
        Ok(serde_json::to_string_pretty(&file)?)
    }

    /// Write through the platform backend. Creates the directory on demand.
    pub fn save(&self) -> Result<()> {
        let text = self.to_json()?;
        save_text(&text)
    }

    pub fn names(&self) -> Vec<String> {
        self.presets.iter().map(|p| p.name.clone()).collect()
    }

    pub fn get(&self, name: &str) -> Option<&Preset> {
        self.presets.iter().find(|p| p.name == name)
    }

    pub fn is_default(&self, name: &str) -> bool {
        self.default_name.as_deref() == Some(name)
    }

    /// Insert or replace a preset by name; optionally make it the default.
    pub fn upsert(&mut self, name: &str, job: PrintJob, make_default: bool) {
        let name = name.trim().to_string();
        if name.is_empty() {
            return;
        }
        match self.presets.iter_mut().find(|p| p.name == name) {
            Some(existing) => existing.job = job,
            None => self.presets.push(Preset {
                name: name.clone(),
                job,
            }),
        }
        if make_default {
            self.default_name = Some(name);
        }
    }

    pub fn remove(&mut self, name: &str) {
        self.presets.retain(|p| p.name != name);
        if self.is_default(name) {
            self.default_name = None;
        }
    }

    /// Toggle the default: setting a preset as default replaces any other.
    pub fn toggle_default(&mut self, name: &str) {
        if self.is_default(name) {
            self.default_name = None;
        } else {
            self.default_name = Some(name.to_string());
        }
    }

    /// The job to start with, when a default preset is configured.
    pub fn default_job(&self) -> Option<(String, PrintJob)> {
        let name = self.default_name.as_ref()?;
        self.get(name).map(|p| (p.name.clone(), p.job.clone()))
    }
}

/// Preset directory from explicit XDG inputs (pure, unit-tested).
/// Flatpak apps get the data dir (writable, backed up as app data);
/// ordinary native installs get the config dir.
pub fn presets_dir_from(
    config_home: Option<&Path>,
    data_home: Option<&Path>,
    home: Option<&Path>,
    flatpak: bool,
) -> Option<PathBuf> {
    let home = home?;
    if flatpak {
        Some(
            data_home
                .map(Path::to_path_buf)
                .unwrap_or_else(|| home.join(".local/share"))
                .join(APP_DIR_NAME),
        )
    } else {
        Some(
            config_home
                .map(Path::to_path_buf)
                .unwrap_or_else(|| home.join(".config"))
                .join(APP_DIR_NAME),
        )
    }
}

/// The app's private storage directory on this platform (config natively,
/// app data inside Flatpak). Shared by presets and settings (i18n).
#[cfg(not(target_arch = "wasm32"))]
pub fn app_dir() -> Option<PathBuf> {
    use std::env;
    let config = env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    let data = env::var_os("XDG_DATA_HOME").map(PathBuf::from);
    let home = env::var_os("HOME").map(PathBuf::from);
    let flatpak = env::var_os("FLATPAK_ID").is_some();
    presets_dir_from(config.as_deref(), data.as_deref(), home.as_deref(), flatpak)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn presets_path() -> Option<PathBuf> {
    app_dir().map(|dir| dir.join(PRESETS_FILE))
}

#[cfg(not(target_arch = "wasm32"))]
fn load_text() -> Result<Option<String>> {
    let Some(path) = presets_path() else {
        return Ok(None);
    };
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn save_text(text: &str) -> Result<()> {
    let path = presets_path().context("no home directory for presets")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    let temp = path.with_extension("json.partial");
    std::fs::write(&temp, text).with_context(|| format!("writing {}", temp.display()))?;
    std::fs::rename(&temp, &path).with_context(|| format!("replacing {}", path.display()))?;
    Ok(())
}

#[cfg(target_arch = "wasm32")]
fn storage() -> Result<Option<web_sys::Storage>> {
    let Some(window) = web_sys::window() else {
        return Ok(None);
    };
    let storage = window
        .local_storage()
        .map_err(|e| anyhow::anyhow!("local storage unavailable: {e:?}"))?;
    Ok(storage)
}

#[cfg(target_arch = "wasm32")]
fn load_text() -> Result<Option<String>> {
    match storage()? {
        Some(storage) => storage
            .get_item(WEB_STORAGE_KEY)
            .map_err(|e| anyhow::anyhow!("reading local storage: {e:?}")),
        None => Ok(None),
    }
}

#[cfg(target_arch = "wasm32")]
fn save_text(text: &str) -> Result<()> {
    match storage()? {
        Some(storage) => storage
            .set_item(WEB_STORAGE_KEY, text)
            .map_err(|e| anyhow::anyhow!("writing local storage (quota full?): {e:?}")),
        None => anyhow::bail!("local storage unavailable in this browser context"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flatpak_uses_data_dir_and_native_uses_config_dir() {
        let config = Path::new("/home/u/.config");
        let data = Path::new("/home/u/.var/app/org.example/data");
        let home = Path::new("/home/u");
        assert_eq!(
            presets_dir_from(Some(config), Some(data), Some(home), true).unwrap(),
            data.join("fp-print-creator")
        );
        assert_eq!(
            presets_dir_from(Some(config), Some(data), Some(home), false).unwrap(),
            config.join("fp-print-creator")
        );
        // Defaults when XDG variables are unset.
        assert_eq!(
            presets_dir_from(None, None, Some(home), true).unwrap(),
            home.join(".local/share/fp-print-creator")
        );
        assert_eq!(
            presets_dir_from(None, None, Some(home), false).unwrap(),
            home.join(".config/fp-print-creator")
        );
        assert_eq!(presets_dir_from(None, None, None, false), None);
    }

    #[test]
    fn json_roundtrip_preserves_presets_and_default() {
        let mut store = PresetStore::default();
        let job = PrintJob::default();
        store.upsert("A4 photo grid", job.clone(), true);
        store.upsert("Passport sheet", job, false);
        assert_eq!(store.default_name.as_deref(), Some("A4 photo grid"));

        let json = store.to_json().unwrap();
        let restored = PresetStore::from_json(&json).unwrap();
        assert_eq!(restored.names(), vec!["A4 photo grid", "Passport sheet"]);
        assert_eq!(restored.default_name.as_deref(), Some("A4 photo grid"));
        assert_eq!(
            serde_json::to_value(&restored.get("Passport sheet").unwrap().job).unwrap(),
            serde_json::to_value(PrintJob::default()).unwrap()
        );
    }

    #[test]
    fn upsert_replaces_by_name_and_ignores_blank_names() {
        let mut store = PresetStore::default();
        let mut job = PrintJob::default();
        store.upsert("p", job.clone(), false);
        job.dpi = 150;
        store.upsert("p", job, false);
        assert_eq!(store.presets.len(), 1);
        assert_eq!(store.presets[0].job.dpi, 150);
        store.upsert("   ", PrintJob::default(), true);
        assert_eq!(store.presets.len(), 1);
    }

    #[test]
    fn toggle_default_is_exclusive_and_removal_clears_it() {
        let mut store = PresetStore::default();
        store.upsert("a", PrintJob::default(), false);
        store.upsert("b", PrintJob::default(), false);
        store.toggle_default("a");
        assert!(store.is_default("a"));
        store.toggle_default("b");
        assert!(store.is_default("b") && !store.is_default("a"));
        store.toggle_default("b");
        assert!(store.default_name.is_none());
        store.toggle_default("a");
        store.remove("a");
        assert!(store.default_name.is_none());
        assert!(store.default_job().is_none());
    }

    #[test]
    fn corrupt_file_is_reported_not_fatal() {
        let store = PresetStore::from_json("{not json");
        assert!(store.is_err());
        let mut store = PresetStore::default();
        store.upsert("x", PrintJob::default(), false);
        let json = store
            .to_json()
            .unwrap()
            .replace("\"version\": 1", "\"version\": 999");
        // Unknown version still parses (forward compatibility is field-based).
        assert!(PresetStore::from_json(&json).is_ok());
    }
}
