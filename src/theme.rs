//! Appearance flavors and desktop-theme following.
//!
//! The visual system itself is GPUI Kit's: the built-in Catppuccin Latte
//! (light) and Catppuccin Mocha (dark) theme files, vendored under
//! `assets/themes/`, are registered at startup and selected here. This
//! module only owns the *choice* of flavor: the user's System/Dark/Light
//! preference, resolved against the desktop appearance read from the XDG
//! settings portal (with `kdeglobals` as fallback), because a window on
//! some Linux compositors does not reliably receive native theme events.

#[cfg(any(feature = "gui", feature = "web"))]
use gpui_kit::component::theme::{Theme, ThemeMode, ThemeRegistry};
#[cfg(any(feature = "gui", feature = "web"))]
use gpui_kit::App;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flavor {
    Mocha,
    Latte,
}

impl Flavor {
    pub fn label(self) -> &'static str {
        match self {
            Self::Mocha => "Mocha · dark",
            Self::Latte => "Latte · light",
        }
    }

    pub fn is_dark(self) -> bool {
        matches!(self, Self::Mocha)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Appearance {
    System,
    Dark,
    Light,
}

impl Appearance {
    pub fn label(self) -> &'static str {
        match self {
            Self::System => crate::tr!("Follow desktop"),
            Self::Dark => crate::tr!("Dark — Mocha"),
            Self::Light => crate::tr!("Light — Latte"),
        }
    }

    pub fn resolve(self, desktop: Option<Flavor>, native: Option<Flavor>) -> Flavor {
        match self {
            Self::System => desktop.or(native).unwrap_or(Flavor::Mocha),
            Self::Dark => Flavor::Mocha,
            Self::Light => Flavor::Latte,
        }
    }
}

/// GPUI Kit theme names vendored in `assets/themes/catppuccin.json`
/// (sourced from the GPUI Kit repository's `themes/` directory).
pub const THEME_LATTE: &str = "Catppuccin Latte";
pub const THEME_MOCHA: &str = "Catppuccin Mocha";

const CATPPUCCIN_THEMES: &str = include_str!("../assets/themes/catppuccin.json");

/// Register the vendored Catppuccin themes and select the flavor's mode.
/// Idempotent: the registry keeps the first registration of each name, and
/// the light/dark slots are re-pointed at the Catppuccin configs each call.
#[cfg(any(feature = "gui", feature = "web"))]
pub fn apply_flavor(cx: &mut App, flavor: Flavor) {
    let _ = ThemeRegistry::global_mut(cx).load_themes_from_str(CATPPUCCIN_THEMES);
    let registry = ThemeRegistry::global(cx);
    let latte = registry.themes().get(THEME_LATTE).cloned();
    let mocha = registry.themes().get(THEME_MOCHA).cloned();
    let (Some(latte), Some(mocha)) = (latte, mocha) else {
        return;
    };
    Theme::update(cx, |theme| {
        theme.light_theme = latte;
        theme.dark_theme = mocha;
    });
    Theme::change(
        if flavor.is_dark() {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        },
        None,
        cx,
    );
}

/// Periodically reads the desktop preference off the UI thread. On XWayland,
/// native theme changes are not always delivered to the window.
#[cfg(not(target_arch = "wasm32"))]
pub fn watch_desktop() -> std::sync::mpsc::Receiver<Option<Flavor>> {
    use std::{sync::mpsc, time::Duration};
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut previous = None;
        loop {
            let current = read_desktop_theme();
            if previous != Some(current) {
                if tx.send(current).is_err() {
                    break;
                }
                previous = Some(current);
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    });
    rx
}

/// `gdbus` is normally provided by GLib on Linux. The XDG portal works even
/// when an app cannot access host KDE configuration (e.g. inside Flatpak).
#[cfg(all(target_os = "linux", not(target_arch = "wasm32")))]
fn read_desktop_theme() -> Option<Flavor> {
    let portal = std::process::Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--timeout",
            "1",
            "--dest",
            "org.freedesktop.portal.Desktop",
            "--object-path",
            "/org.freedesktop/portal/desktop",
            "--method",
            "org.freedesktop.portal.Settings.Read",
            "org.freedesktop.appearance",
            "color-scheme",
        ])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .and_then(|s| parse_portal_scheme(&s));
    portal.or_else(read_kdeglobals)
}

// Desktop-appearance probing is native-only (see watch_desktop); the
// helpers below are exercised by the native build and its unit tests.
#[cfg(not(target_arch = "wasm32"))]
#[cfg(not(all(target_os = "linux", not(target_arch = "wasm32"))))]
fn read_desktop_theme() -> Option<Flavor> {
    None
}

/// Portal convention: 1=prefer dark, 2=prefer light, 0=no preference.
#[cfg(not(target_arch = "wasm32"))]
fn parse_portal_scheme(output: &str) -> Option<Flavor> {
    let (_, suffix) = output.split_once("uint32")?;
    let number: String = suffix
        .trim_start()
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    match number.as_str() {
        "1" => Some(Flavor::Mocha),
        "2" => Some(Flavor::Latte),
        _ => None,
    }
}

#[cfg(all(target_os = "linux", not(target_arch = "wasm32")))]
fn read_kdeglobals() -> Option<Flavor> {
    use std::path::PathBuf;
    let path = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?
        .join("kdeglobals");
    let text = std::fs::read_to_string(path).ok()?;
    parse_kdeglobals(&text)
}

/// Prefer the actual window background over theme names, which may be custom.
#[cfg(not(target_arch = "wasm32"))]
fn parse_kdeglobals(config: &str) -> Option<Flavor> {
    let mut section = "";
    let mut scheme = None;
    let mut background = None;
    for line in config.lines().map(str::trim) {
        if line.starts_with('[') && line.ends_with(']') {
            section = line;
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            if section == "[Colors:Window]" && key.trim() == "BackgroundNormal" {
                let values = value
                    .split(',')
                    .map(|v| v.trim().parse::<u8>())
                    .collect::<Result<Vec<_>, _>>()
                    .ok();
                if let Some(rgb) = values.filter(|v| v.len() >= 3) {
                    let brightness = 0.2126 * f32::from(rgb[0])
                        + 0.7152 * f32::from(rgb[1])
                        + 0.0722 * f32::from(rgb[2]);
                    background = Some(if brightness < 128.0 {
                        Flavor::Mocha
                    } else {
                        Flavor::Latte
                    });
                }
            }
            if section == "[General]" && key.trim() == "ColorScheme" {
                let name = value.trim().to_ascii_lowercase();
                if name.contains("dark") || name.contains("mocha") || name.contains("macchiato") {
                    scheme = Some(Flavor::Mocha);
                } else if name.contains("light")
                    || name.contains("latte")
                    || name.contains("breeze")
                {
                    scheme = Some(Flavor::Latte);
                }
            }
        }
    }
    background.or(scheme)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portal_variants_are_parsed() {
        assert_eq!(parse_portal_scheme("(<uint32 1>,)"), Some(Flavor::Mocha));
        assert_eq!(parse_portal_scheme("(<uint32 2>,)"), Some(Flavor::Latte));
        assert_eq!(parse_portal_scheme("(<uint32 0>,)"), None);
        assert_eq!(parse_portal_scheme("not a response"), None);
    }

    #[test]
    fn kde_theme_background_takes_precedence_over_name() {
        assert_eq!(
            parse_kdeglobals(
                "[General]\nColorScheme=Breeze\n[Colors:Window]\nBackgroundNormal=27,28,42\n"
            ),
            Some(Flavor::Mocha)
        );
        assert_eq!(
            parse_kdeglobals(
                "[General]\nColorScheme=Breeze\n[Colors:Window]\nBackgroundNormal=240,242,247\n"
            ),
            Some(Flavor::Latte)
        );
        assert_eq!(
            parse_kdeglobals("[General]\nColorScheme=CatppuccinMochaSapphire\n"),
            Some(Flavor::Mocha)
        );
        assert_eq!(
            parse_kdeglobals("[General]\nColorScheme=CatppuccinLatteSapphire\n"),
            Some(Flavor::Latte)
        );
    }

    #[test]
    fn manual_override_takes_priority() {
        assert_eq!(
            Appearance::Dark.resolve(Some(Flavor::Latte), None),
            Flavor::Mocha
        );
        assert_eq!(
            Appearance::Light.resolve(Some(Flavor::Mocha), None),
            Flavor::Latte
        );
        assert_eq!(
            Appearance::System.resolve(None, Some(Flavor::Latte)),
            Flavor::Latte
        );
    }

    #[test]
    fn vendored_catppuccin_themes_parse() {
        let set: serde_json::Value =
            serde_json::from_str(CATPPUCCIN_THEMES).expect("vendored theme JSON parses");
        let names: Vec<&str> = set["themes"]
            .as_array()
            .expect("themes array")
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        assert!(
            names.contains(&THEME_LATTE),
            "missing {THEME_LATTE}: {names:?}"
        );
        assert!(
            names.contains(&THEME_MOCHA),
            "missing {THEME_MOCHA}: {names:?}"
        );
    }
}
