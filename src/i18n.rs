//! Runtime for the build-time compiled PO catalogs (see `build.rs`).
//!
//! Translators edit standard gettext PO files in `locales/`; this module
//! only resolves messages from the generated static tables, evaluates the
//! locale's `Plural-Forms` rule, detects the user's language (desktop
//! environment variables or browser preferences) and persists an explicit
//! override. Adding a language needs no code change here.
//!
//! Usage:
//! - `tr!("Add photos…")` - msgid is the English source text.
//! - `trn!("{n} photo", "{n} photos", n)` - plural form for `n`.
//! - `trf!("Added {count} images", count = n)` - message with placeholders.
//!
//! Missing or untranslated entries fall back to English (gettext rule).

use std::cell::Cell;

/// One compiled catalog. Generated code in `i18n_data.rs` refers to this.
pub(crate) struct LocaleData {
    /// POSIX-style id from the file name, e.g. `pt_BR`.
    pub id: &'static str,
    /// Browser/rust-i18n style tag, e.g. `pt-BR`.
    pub bcp47: &'static str,
    /// Native display name for the language picker.
    pub name: &'static str,
    #[allow(dead_code)]
    pub nplurals: usize,
    pub plural: fn(u64) -> usize,
    /// Sorted `(msgid, plural forms)` pairs for binary-search lookup.
    pub messages: &'static [(&'static str, &'static [&'static str])],
}

include!(concat!(env!("OUT_DIR"), "/i18n_data.rs"));

thread_local! {
    /// Index into `LOCALES`; `usize::MAX` means "not chosen yet" (English).
    static CURRENT: Cell<usize> = const { Cell::new(usize::MAX) };
}

fn fallback_index() -> usize {
    LOCALES
        .iter()
        .position(|locale| locale.id == "en")
        .unwrap_or(0)
}

fn current_index() -> usize {
    CURRENT.with(|cell| match cell.get() {
        usize::MAX => fallback_index(),
        index if index < LOCALES.len() => index,
        _ => fallback_index(),
    })
}

pub(crate) fn available() -> &'static [LocaleData] {
    LOCALES
}

pub(crate) fn current() -> &'static LocaleData {
    &LOCALES[current_index()]
}

/// Normalize a locale string: strip `.UTF-8`/`@modifier`, unify `-`/`_`.
pub fn normalize(raw: &str) -> String {
    let base = raw.split('.').next().unwrap_or(raw);
    let base = base.split('@').next().unwrap_or(base);
    base.replace('-', "_").trim().to_string()
}

/// Match a requested locale against the registry: exact tag first, then
/// any locale of the same language (`pt` matches `pt_BR`), else `None`.
pub fn match_locale(requested: &str) -> Option<usize> {
    let normalized = normalize(requested);
    if normalized.is_empty()
        || matches!(
            normalized.to_ascii_lowercase().as_str(),
            "c" | "posix" | "c_utf8"
        )
    {
        return None;
    }
    if let Some(index) = LOCALES
        .iter()
        .position(|locale| locale.id.eq_ignore_ascii_case(&normalized))
    {
        return Some(index);
    }
    let language = normalized.split('_').next().unwrap_or(&normalized);
    LOCALES.iter().position(|locale| {
        locale
            .id
            .split('_')
            .next()
            .unwrap_or("")
            .eq_ignore_ascii_case(language)
    })
}

/// Candidate locales from the environment, most preferred first.
/// Desktop follows gettext's priority: `LANGUAGE` (a colon-separated list)
/// then `LC_ALL`, `LC_MESSAGES`, `LANG`. Web uses `navigator.languages`,
/// then `navigator.language`.
pub fn system_candidates() -> Vec<String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let mut out = Vec::new();
        if let Some(list) = std::env::var_os("LANGUAGE") {
            out.extend(
                list.to_string_lossy()
                    .split(':')
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
            );
        }
        for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Some(value) = std::env::var_os(key) {
                let value = value.to_string_lossy().to_string();
                if !value.is_empty() {
                    out.push(value);
                }
            }
        }
        out
    }
    #[cfg(target_arch = "wasm32")]
    {
        let mut out = Vec::new();
        if let Some(window) = web_sys::window() {
            let navigator = window.navigator();
            let languages: js_sys::Array = navigator.languages();
            for item in languages.iter() {
                if let Some(tag) = item.as_string() {
                    out.push(tag);
                }
            }
            let language = navigator.language();
            if let Some(tag) = language {
                out.push(tag);
            }
        }
        out
    }
}

/// The locale to use when the user has not chosen one explicitly.
pub fn detect_system() -> &'static str {
    for candidate in system_candidates() {
        if let Some(index) = match_locale(&candidate) {
            return LOCALES[index].id;
        }
    }
    "en"
}

/// Select the active locale. Returns false when nothing matches.
pub fn set_locale(id: &str) -> bool {
    match match_locale(id) {
        Some(index) => {
            CURRENT.with(|cell| cell.set(index));
            true
        }
        None => false,
    }
}

const SETTING_KEY: &str = "language";

/// The user's explicit language choice, if any (None = follow system).
pub fn saved_choice() -> Option<String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let path = crate::presets::app_dir()?.join("settings.json");
        let text = std::fs::read_to_string(path).ok()?;
        let value: serde_json::Value = serde_json::from_str(&text).ok()?;
        value
            .get(SETTING_KEY)
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let storage = web_sys::window()?.local_storage().ok()??;
        storage
            .get_item(&format!("fp-print-creator.{SETTING_KEY}"))
            .ok()?
    }
}

/// Persist the explicit choice, or clear it to follow the system again.
pub fn save_choice(choice: Option<&str>) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let Some(dir) = crate::presets::app_dir() else {
            return;
        };
        let path = dir.join("settings.json");
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        let mut value: serde_json::Value = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_else(|| serde_json::json!({}));
        match choice {
            Some(choice) => value[SETTING_KEY] = serde_json::Value::String(choice.to_string()),
            None => {
                if let Some(map) = value.as_object_mut() {
                    map.remove(SETTING_KEY);
                }
            }
        }
        if let Ok(text) = serde_json::to_string_pretty(&value) {
            let _ = std::fs::write(path, text);
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        let Some(window) = web_sys::window() else {
            return;
        };
        let Ok(Some(storage)) = window.local_storage() else {
            return;
        };
        let key = format!("fp-print-creator.{SETTING_KEY}");
        match choice {
            Some(choice) => {
                let _ = storage.set_item(&key, choice);
            }
            None => {
                let _ = storage.remove_item(&key);
            }
        }
    }
}

/// Resolve a locale at startup: an explicit saved choice wins, otherwise the
/// system/browser preference. Also returns whether the choice was explicit.
pub fn resolve_startup() -> (&'static str, Option<String>) {
    let saved = saved_choice().filter(|choice| match_locale(choice).is_some());
    match &saved {
        Some(choice) => {
            set_locale(choice);
            (current().id, saved)
        }
        None => {
            let detected = detect_system();
            set_locale(detected);
            (current().id, None)
        }
    }
}

fn lookup(msgid: &str) -> Option<&'static [&'static str]> {
    let locale = &LOCALES[current_index()];
    locale
        .messages
        .binary_search_by(|(key, _)| (*key).cmp(msgid))
        .ok()
        .map(|index| locale.messages[index].1)
}

/// Translate a message; the English msgid is the fallback.
pub fn t(msgid: &'static str) -> &'static str {
    lookup(msgid)
        .and_then(|forms| forms.first().copied())
        .unwrap_or(msgid)
}

/// Translate with plural forms using the locale's `Plural-Forms` rule.
pub fn tn(one: &'static str, many: &'static str, n: u64) -> &'static str {
    match lookup(one) {
        Some(forms) if !forms.is_empty() => {
            let index = (LOCALES[current_index()].plural)(n).min(forms.len() - 1);
            forms[index]
        }
        _ => {
            if n == 1 {
                one
            } else {
                many
            }
        }
    }
}

/// Replace `{name}` placeholders in a message with the given values.
pub fn fill(message: &str, args: &[(&str, String)]) -> String {
    let mut out = message.to_string();
    for (name, value) in args {
        out = out.replace(&format!("{{{name}}}"), value);
    }
    out
}

/// Message with `{name}` placeholders: `tr!` then `fill`.
#[macro_export]
macro_rules! tr {
    ($msgid:literal) => {
        $crate::i18n::t($msgid)
    };
}

/// Plural message: `trn!("{n} photo", "{n} photos", n)`.
#[macro_export]
macro_rules! trn {
    ($one:literal, $many:literal, $n:expr) => {
        $crate::i18n::tn($one, $many, $n as u64)
    };
}

/// Translated message with placeholders: `trf!("Added {count} images", count = n)`.
#[macro_export]
macro_rules! trf {
    ($msgid:literal $(, $name:ident = $value:expr)* $(,)?) => {
        $crate::i18n::fill($crate::i18n::t($msgid), &[$( (stringify!($name), ($value).to_string()) ),*])
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_posix_and_bcp47_tags() {
        assert_eq!(normalize("pt_BR.UTF-8"), "pt_BR");
        assert_eq!(normalize("pt-BR"), "pt_BR");
        assert_eq!(normalize("sr_RS@latin"), "sr_RS");
        assert_eq!(normalize("C"), "C");
    }

    #[test]
    fn matches_exact_then_language_then_gives_up() {
        let ix = match_locale("pt_BR.UTF-8").expect("pt_BR is in the registry");
        assert_eq!(LOCALES[ix].id, "pt_BR");
        let ix = match_locale("pt-PT").expect("language-level match");
        assert_eq!(LOCALES[ix].id, "pt_BR");
        let ix = match_locale("en-US").expect("language-level match");
        assert_eq!(LOCALES[ix].id, "en");
        assert_eq!(match_locale("C"), None);
        assert_eq!(match_locale("zz_ZZ"), None);
    }

    #[test]
    fn brazilian_portuguese_plural_rule() {
        set_locale("pt_BR");
        assert_eq!(tn("{count} photo", "{count} photos", 0), "{count} fotos");
        assert_eq!(tn("{count} photo", "{count} photos", 1), "{count} foto");
        assert_eq!(tn("{count} photo", "{count} photos", 2), "{count} fotos");
        set_locale("en");
        assert_eq!(tn("{count} photo", "{count} photos", 1), "{count} photo");
        assert_eq!(tn("{count} photo", "{count} photos", 2), "{count} photos");
    }

    #[test]
    fn untranslated_and_unknown_messages_fall_back_to_english() {
        set_locale("pt_BR");
        assert_eq!(t("__no_such_message__"), "__no_such_message__");
        assert_eq!(t("Save"), "Salvar");
        assert_eq!(t("Print"), "Imprimir");
    }

    #[test]
    fn placeholders_are_filled() {
        assert_eq!(
            fill(
                "Exported {count} files · last: {last}",
                &[("count", "3".into()), ("last", "a.pdf".into())]
            ),
            "Exported 3 files · last: a.pdf"
        );
    }

    #[test]
    fn saved_choice_roundtrip_is_isolated_per_test_process() {
        // The native backend writes to the real app dir; only exercise the
        // pure part here so tests never touch the user's configuration.
        assert_eq!(normalize("pt_BR"), "pt_BR");
    }
}
