//! The vault's settings, `.ipse/vault.toml` (`docs/spec/vault.md`, section 8).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use jiff::tz::TimeZone;
use jiff::{SignedDuration, Span, SpanRelativeTo};
use serde::Deserialize;

use super::lang::Language;
use super::state::Topic;
use crate::{Error, Result};

/// Version of the vault format this Ipse reads and writes.
pub const FORMAT: u32 = 1;

/// The settings of one vault.
#[derive(Debug, Clone)]
pub struct Settings {
    language: Language,
    time_zone_name: String,
    time_zone: TimeZone,
    /// State windows set by the person, by topic.
    freshness: BTreeMap<String, SignedDuration>,
    /// Categories the person declared, by name (`docs/spec/rights.md`, section 1.1).
    categories: BTreeMap<String, CustomCategory>,
    /// The categories whose files are encrypted, sorted (decision 0021).
    encrypted: Vec<String>,
    /// The journal sources whose records are encrypted, sorted: those whose records all
    /// go to encrypted categories.
    encrypted_journals: Vec<String>,
    /// The public key they are encrypted to, `age1…`: set the first time a category is
    /// encrypted, and kept since.
    recipient: Option<String>,
}

/// A category the person declared in `[categories.<name>]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomCategory {
    /// The name shown in the interface, if given.
    pub label: Option<String>,
    /// Denied to every AI until allowed one by one. When left out, the category is
    /// sensitive: a category nobody said was safe to share stays closed.
    pub sensitive: bool,
    /// The person wrote `sensitive`; when not, the interface says that it was left out.
    pub said: bool,
}

#[derive(Deserialize)]
struct Raw {
    format: Option<i64>,
    language: Option<String>,
    time_zone: Option<String>,
    #[serde(default)]
    freshness: BTreeMap<String, String>,
    #[serde(default)]
    categories: BTreeMap<String, RawCategory>,
    #[serde(default)]
    encrypted: Vec<String>,
    #[serde(default)]
    encrypted_journals: Vec<String>,
    recipient: Option<String>,
}

#[derive(Deserialize)]
struct RawCategory {
    name: Option<String>,
    sensitive: Option<bool>,
}

impl Settings {
    /// Settings with this language and IANA time zone. Returns `None` for an unknown
    /// time zone name.
    #[must_use]
    pub fn new(language: Language, time_zone_name: &str) -> Option<Self> {
        let time_zone = TimeZone::get(time_zone_name).ok()?;
        Some(Self {
            language,
            time_zone_name: time_zone_name.to_owned(),
            time_zone,
            freshness: BTreeMap::new(),
            categories: BTreeMap::new(),
            encrypted: Vec::new(),
            encrypted_journals: Vec::new(),
            recipient: None,
        })
    }

    /// The computer's language and time zone, falling back to English and UTC.
    #[must_use]
    pub fn from_system() -> Self {
        let language = sys_locale::get_locale()
            .and_then(|locale| Language::parse(&locale))
            .unwrap_or_default();
        TimeZone::try_system()
            .ok()
            .and_then(|tz| tz.iana_name().map(str::to_owned))
            .and_then(|name| Self::new(language, &name))
            .unwrap_or_else(|| Self {
                language,
                time_zone_name: "UTC".to_owned(),
                time_zone: TimeZone::UTC,
                freshness: BTreeMap::new(),
                categories: BTreeMap::new(),
                encrypted: Vec::new(),
                encrypted_journals: Vec::new(),
                recipient: None,
            })
    }

    /// Reads and checks the settings file at `path`.
    ///
    /// # Errors
    ///
    /// [`Error::Io`] when the file cannot be read; [`Error::UnsupportedVersion`] when
    /// its format is newer than this Ipse; [`Error::Invalid`] when it is not valid TOML
    /// or a key is missing or wrong.
    pub fn read(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).map_err(|source| Error::Io {
            action: "read",
            path: path.to_owned(),
            source,
        })?;
        Self::parse(path, &text)
    }

    /// Parses the text of a settings file. `path` is used in error messages.
    ///
    /// # Errors
    ///
    /// As [`Settings::read`], without [`Error::Io`].
    pub fn parse(path: &Path, text: &str) -> Result<Self> {
        let invalid = |line: Option<u32>, problem: &str| Error::Invalid {
            path: path.to_owned(),
            line,
            problem: problem.to_owned(),
        };
        let raw: Raw = toml::from_str(text).map_err(|e| {
            let line = e.span().map(|span| line_at(text, span.start));
            invalid(
                line,
                "the settings are not valid TOML here: check quotes and `=` signs",
            )
        })?;

        match raw.format {
            None => return Err(invalid(None, "the `format` key is missing")),
            Some(format) if format > i64::from(FORMAT) => {
                return Err(Error::UnsupportedVersion {
                    what: "this memory",
                    found: u32::try_from(format).unwrap_or(u32::MAX),
                    supported: FORMAT,
                });
            }
            Some(format) if format < 1 => {
                return Err(invalid(None, "`format` must be 1"));
            }
            Some(_) => {}
        }

        let language = match raw.language {
            None => Language::default(),
            Some(code) => Language::parse(&code)
                .ok_or_else(|| invalid(None, "`language` must be one of: en, fr"))?,
        };
        let time_zone_name = raw.time_zone.unwrap_or_else(|| "UTC".to_owned());
        let mut settings = Self::new(language, &time_zone_name).ok_or_else(|| {
            invalid(
                None,
                "`time_zone` must be a time zone name like Europe/Paris",
            )
        })?;
        for (topic, text) in raw.freshness {
            if Topic::new(&topic).is_none() {
                return Err(invalid(
                    None,
                    "a topic in `[freshness]` must use lowercase letters, digits and dashes",
                ));
            }
            let window = duration(&text).ok_or_else(|| {
                invalid(
                    None,
                    &format!("`freshness.{topic}` must be a duration like \"21d\" or \"15m\""),
                )
            })?;
            settings.freshness.insert(topic, window);
        }
        for (name, raw) in raw.categories {
            if super::Category::new(&name).is_none() {
                return Err(invalid(
                    None,
                    "a category in `[categories]` must use lowercase letters, digits and dashes",
                ));
            }
            let category = CustomCategory {
                label: raw
                    .name
                    .map(|n| n.trim().to_owned())
                    .filter(|n| !n.is_empty()),
                sensitive: raw.sensitive.unwrap_or(true),
                said: raw.sensitive.is_some(),
            };
            settings.categories.insert(name, category);
        }
        settings.read_encryption(path, raw.encrypted, raw.encrypted_journals, raw.recipient)?;
        Ok(settings)
    }

    /// Reads the keys of encryption (decision 0021) into these settings.
    fn read_encryption(
        &mut self,
        path: &Path,
        encrypted: Vec<String>,
        journals: Vec<String>,
        recipient: Option<String>,
    ) -> Result<()> {
        let invalid = |problem: &str| Error::Invalid {
            path: path.to_owned(),
            line: None,
            problem: problem.to_owned(),
        };
        for name in encrypted {
            if super::Category::new(&name).is_none() {
                return Err(invalid(
                    "a category in `encrypted` must use lowercase letters, digits and dashes",
                ));
            }
            if !self.encrypted.contains(&name) {
                self.encrypted.push(name);
            }
        }
        self.encrypted.sort_unstable();
        for source in journals {
            if !crate::journal::is_source_name(&source) {
                return Err(invalid(
                    "a source in `encrypted_journals` must use lowercase letters, digits and dashes",
                ));
            }
            if !self.encrypted_journals.contains(&source) {
                self.encrypted_journals.push(source);
            }
        }
        self.encrypted_journals.sort_unstable();
        self.recipient = match recipient {
            Some(key) if !crate::seal::is_recipient(&key) => {
                return Err(invalid(
                    "`recipient` must be the public key Ipse wrote, starting with `age1`",
                ));
            }
            other => other,
        };
        if !(self.encrypted.is_empty() && self.encrypted_journals.is_empty())
            && self.recipient.is_none()
        {
            return Err(invalid(
                "`encrypted` needs the `recipient` key Ipse wrote with it: put it back",
            ));
        }
        Ok(())
    }

    /// Sets which categories, and which sources of the journal, are encrypted, to the
    /// key `recipient` (`age1…`), in the settings file at `path`, keeping every other
    /// line, comments included. Returns the settings as they now are.
    ///
    /// # Errors
    ///
    /// Errors of [`Settings::read`]; [`Error::Io`] when the file cannot be written.
    pub fn set_encrypted(
        path: &Path,
        recipient: &str,
        encrypted: &[String],
        journals: &[String],
    ) -> Result<Self> {
        let text = std::fs::read_to_string(path).map_err(|source| Error::Io {
            action: "read",
            path: path.to_owned(),
            source,
        })?;
        let list = serde_json::to_string(encrypted).unwrap_or_else(|_| "[]".to_owned());
        let journals = serde_json::to_string(journals).unwrap_or_else(|_| "[]".to_owned());
        let out = set_top_keys(
            &text,
            &[
                ("encrypted", format!("encrypted = {list}")),
                (
                    "encrypted_journals",
                    format!("encrypted_journals = {journals}"),
                ),
                ("recipient", format!("recipient = \"{recipient}\"")),
            ],
        );
        let settings = Self::parse(path, &out)?;
        super::write_atomic(path, out.as_bytes())?;
        crate::seal::forget_settings();
        Ok(settings)
    }

    /// Declares the category `name` in the settings file at `path`, with the name
    /// `label` shown in the interface, by adding a `[categories.<name>]` table at its
    /// end: the rest of the file, comments included, is kept as it is. Returns the
    /// settings as they now are.
    ///
    /// # Errors
    ///
    /// [`Error::Refused`] when `name` is not lowercase letters, digits and dashes, or
    /// is already declared; errors of [`Settings::read`]; [`Error::Io`] when the file
    /// cannot be written.
    pub fn declare_category(
        path: &Path,
        name: &str,
        label: Option<&str>,
        sensitive: bool,
    ) -> Result<Self> {
        if super::Category::new(name).is_none() {
            return Err(Error::Refused(
                "A category's name uses lowercase letters, digits and dashes.".to_owned(),
            ));
        }
        let mut text = std::fs::read_to_string(path).map_err(|source| Error::Io {
            action: "read",
            path: path.to_owned(),
            source,
        })?;
        if Self::parse(path, &text)?.categories.contains_key(name) {
            return Err(Error::Refused(format!(
                "There is already a category `{name}`."
            )));
        }
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        let _ = write!(text, "\n[categories.{name}]\n");
        if let Some(label) = label.map(str::trim).filter(|l| !l.is_empty()) {
            // A JSON string is a TOML basic string; parsed again below before writing.
            let quoted = serde_json::to_string(label).unwrap_or_else(|_| "\"\"".to_owned());
            let _ = writeln!(text, "name = {quoted}");
        }
        let _ = writeln!(text, "sensitive = {sensitive}");
        let settings = Self::parse(path, &text)?;
        super::write_atomic(path, text.as_bytes())?;
        Ok(settings)
    }

    /// Sets the memory's `language` and `time_zone` in the settings file at `path`,
    /// keeping every other line, comments included. Returns the settings as they now
    /// are.
    ///
    /// # Errors
    ///
    /// [`Error::Refused`] for a time zone that is not an IANA name like Europe/Paris;
    /// errors of [`Settings::read`]; [`Error::Io`] when the file cannot be written.
    pub fn change(path: &Path, language: Language, time_zone: &str) -> Result<Self> {
        let time_zone = time_zone.trim();
        if TimeZone::get(time_zone).is_err() {
            return Err(Error::Refused(
                "The time zone must be a name like Europe/Paris.".to_owned(),
            ));
        }
        let text = std::fs::read_to_string(path).map_err(|source| Error::Io {
            action: "read",
            path: path.to_owned(),
            source,
        })?;
        let out = set_top_keys(
            &text,
            &[
                ("language", format!("language = \"{language}\"")),
                ("time_zone", format!("time_zone = \"{time_zone}\"")),
            ],
        );
        let settings = Self::parse(path, &out)?;
        super::write_atomic(path, out.as_bytes())?;
        Ok(settings)
    }

    /// The text of the settings file.
    #[must_use]
    pub fn render(&self) -> String {
        format!(
            "# Settings of this Ipse memory. See docs/spec/vault.md, section 8.\n\
             format = {FORMAT}\n\
             language = \"{}\"\n\
             time_zone = \"{}\"\n",
            self.language, self.time_zone_name
        )
    }

    /// The language of the words Ipse writes in files.
    #[must_use]
    pub fn language(&self) -> Language {
        self.language
    }

    /// The vault's time zone.
    #[must_use]
    pub fn time_zone(&self) -> &TimeZone {
        &self.time_zone
    }

    /// The vault's time zone name, like `Europe/Paris`.
    #[must_use]
    pub fn time_zone_name(&self) -> &str {
        &self.time_zone_name
    }

    /// The categories the person declared, by name.
    #[must_use]
    pub fn categories(&self) -> &BTreeMap<String, CustomCategory> {
        &self.categories
    }

    /// The categories whose files are encrypted, sorted (decision 0021).
    #[must_use]
    pub fn encrypted(&self) -> &[String] {
        &self.encrypted
    }

    /// The journal sources whose records are encrypted, sorted (decision 0021).
    #[must_use]
    pub fn encrypted_journals(&self) -> &[String] {
        &self.encrypted_journals
    }

    /// The public key encrypted files are encrypted to, `age1…`, once one was made.
    #[must_use]
    pub fn recipient(&self) -> Option<&str> {
        self.recipient.as_deref()
    }

    /// How long a state of `topic` stays current: the person's setting, else the spec's
    /// default. `None` for a topic with neither.
    #[must_use]
    pub fn window(&self, topic: &Topic) -> Option<SignedDuration> {
        self.freshness
            .get(topic.as_str())
            .copied()
            .or_else(|| topic.default_window())
    }
}

/// `text` with each top-level `key = …` line of `keys` replaced by its line, the
/// first time it appears before any table; keys missing are added before the first
/// table. Every other line, comments included, is kept.
fn set_top_keys(text: &str, keys: &[(&str, String)]) -> String {
    let mut out = String::with_capacity(text.len() + 80);
    let mut set = vec![false; keys.len()];
    let mut in_table = false;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with('[') {
            in_table = true;
        }
        let key = trimmed.split('=').next().unwrap_or_default().trim();
        if !in_table && let Some(i) = keys.iter().position(|(k, _)| *k == key) {
            if !set[i] {
                set[i] = true;
                out.push_str(&keys[i].1);
                out.push('\n');
            }
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    // Keys missing from an older file go before the first table, after the rest.
    let mut missing = String::new();
    for ((_, line), _) in keys.iter().zip(&set).filter(|(_, set)| !**set) {
        missing.push_str(line);
        missing.push('\n');
    }
    if !missing.is_empty() {
        let at = out.find("\n[").map_or(out.len(), |i| i + 1);
        out.insert_str(at, &missing);
    }
    out
}

/// `21d`, `15m`, `1h30m`, `2 weeks`: a positive duration, days counting 24 hours.
fn duration(text: &str) -> Option<SignedDuration> {
    let span: Span = text.trim().parse().ok()?;
    span.to_duration(SpanRelativeTo::days_are_24_hours())
        .ok()
        .filter(SignedDuration::is_positive)
}

fn line_at(text: &str, offset: usize) -> u32 {
    let before = text.get(..offset).unwrap_or(text);
    u32::try_from(before.matches('\n').count() + 1).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<Settings> {
        Settings::parse(Path::new(".ipse/vault.toml"), text)
    }

    #[test]
    fn round_trip() {
        let settings = Settings::new(Language::Fr, "Europe/Paris").unwrap();
        let back = parse(&settings.render()).unwrap();
        assert_eq!(back.language(), Language::Fr);
        assert_eq!(back.time_zone_name(), "Europe/Paris");
    }

    #[test]
    fn newer_format_is_refused() {
        assert!(matches!(
            parse("format = 2\n"),
            Err(Error::UnsupportedVersion {
                found: 2,
                supported: 1,
                ..
            })
        ));
    }

    #[test]
    fn problems_are_reported_without_content() {
        for (text, expected) in [
            ("language = \"fr\"\n", "`format` key is missing"),
            ("format = 0\n", "`format` must be 1"),
            (
                "format = 1\nlanguage = \"klingon\"\n",
                "`language` must be one of",
            ),
            (
                "format = 1\ntime_zone = \"Mars/Olympus\"\n",
                "`time_zone` must be",
            ),
            ("format = 1\nlanguage = fr\n", "not valid TOML"),
        ] {
            let err = parse(text).unwrap_err().to_string();
            assert!(
                err.contains(expected),
                "{err:?} should contain {expected:?}"
            );
            assert!(!err.contains("klingon") && !err.contains("Mars"), "{err:?}");
        }
    }

    #[test]
    fn toml_error_names_its_line() {
        let Err(Error::Invalid { line, .. }) = parse("format = 1\n\nlanguage = fr\n") else {
            panic!("expected an invalid file")
        };
        assert_eq!(line, Some(3));
    }

    #[test]
    fn defaults_and_unknown_keys() {
        let settings = parse("format = 1\n[categories.studies]\nname = \"Études\"\n").unwrap();
        assert_eq!(settings.language(), Language::En);
        assert_eq!(settings.time_zone_name(), "UTC");
    }

    #[test]
    fn categories_the_person_declared() {
        let settings = parse(
            "format = 1\n[categories.studies]\nname = \"Études\"\nsensitive = false\n[categories.therapy]\n",
        )
        .unwrap();
        let studies = &settings.categories()["studies"];
        assert_eq!(studies.label.as_deref(), Some("Études"));
        assert!(!studies.sensitive);
        assert!(
            settings.categories()["therapy"].sensitive,
            "left out: sensitive"
        );
        assert!(parse("format = 1\n[categories.\"Mes Études\"]\n").is_err());
    }

    #[test]
    fn freshness_windows() {
        let settings = parse(
            "format = 1\n[freshness]\nmusic = \"14d\"\nhome = \"1h30m\"\npodcasts = \"2 weeks\"\n",
        )
        .unwrap();
        let window = |t: &str| settings.window(&Topic::new(t).unwrap());
        assert_eq!(window("music"), Some(SignedDuration::from_hours(14 * 24)));
        assert_eq!(window("home"), Some(SignedDuration::from_mins(90)));
        assert_eq!(
            window("podcasts"),
            Some(SignedDuration::from_hours(14 * 24))
        );
        assert_eq!(
            window("watching"),
            Some(SignedDuration::from_hours(30 * 24)),
            "default"
        );
        assert_eq!(window("unknown"), None);

        for bad in [
            "music = \"soon\"",
            "music = \"-3d\"",
            "music = \"0m\"",
            "Music = \"3d\"",
        ] {
            let err = parse(&format!("format = 1\n[freshness]\n{bad}\n")).unwrap_err();
            assert!(err.to_string().contains("freshness"), "{bad}: {err}");
        }
    }

    #[test]
    fn system_settings_always_work() {
        let settings = Settings::from_system();
        assert!(Settings::new(settings.language(), settings.time_zone_name()).is_some());
    }
}
