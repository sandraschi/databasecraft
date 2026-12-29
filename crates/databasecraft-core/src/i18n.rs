//! DatabaseCraft interface translations, on `craft-i18n` (storytold/craft-libs).
//!
//! The engine, the TSV row format, CLDR plural rules and locale matching live
//! in `craft-i18n`. This module keeps the small shape the window is written
//! against (`Lang`, `t`, `trn`, `fmt`, `offered`, and the frame-scoped
//! `set_active`/`active`), the same shape DevCraft uses, and supplies the
//! catalogs.
//!
//! Key model: English text is the key (the approved hybrid of
//! CRAFT_I18N_STANDARD section 4, `key_model = "english"`). Catalog rows are
//! `<TAB>English<TAB>Translation`. `en-XA` (pseudo-Latin, expanded) and
//! `ar-XB` (pseudo right-to-left markers) are generated from `en.tsv` by
//! `scripts/pseudo_locales.py`, embedded, and never offered.

use std::cell::Cell;
use std::sync::LazyLock;

/// A locale the window can offer, mapping to a craft-i18n locale code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Lang {
    #[default]
    En,
    De,
    Fr,
    Es,
    Ja,
    Ko,
    Zh,
    /// `en-XA`: every catalog text accented inside `[!! !!]`, so text that
    /// bypasses the catalog stands out. Never offered; `--lang en-XA` shows it.
    Pseudo,
}

impl Lang {
    pub const ALL: [Self; 7] = [
        Self::En,
        Self::De,
        Self::Fr,
        Self::Es,
        Self::Ja,
        Self::Ko,
        Self::Zh,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::De => "de",
            Self::Fr => "fr",
            Self::Es => "es",
            Self::Ja => "ja",
            Self::Ko => "ko",
            Self::Zh => "zh",
            Self::Pseudo => "en-XA",
        }
    }

    /// Name in its own language. CJK names are written in their own script:
    /// the shell installs CJK fallback faces (craft-fonts) and the menu tofu
    /// check in `--smoke` fails if a glyph is missing.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::De => "Deutsch",
            Self::Fr => "Français",
            Self::Es => "Español",
            Self::Ja => "日本語",
            Self::Ko => "한국어",
            Self::Zh => "中文",
            Self::Pseudo => "[!! Pseudo !!]",
        }
    }

    /// Parse a saved code or system tag: case-insensitive, `_` or `-`
    /// separators, region and script stripped. Unknown tags are English.
    pub fn from_code(code: &str) -> Self {
        if code.trim().eq_ignore_ascii_case("en-XA") {
            return Self::Pseudo;
        }
        let base = code
            .trim()
            .split(['-', '_'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        match base.as_str() {
            "de" => Self::De,
            "fr" => Self::Fr,
            "es" => Self::Es,
            "ja" => Self::Ja,
            "ko" => Self::Ko,
            "zh" => Self::Zh,
            _ => Self::En,
        }
    }

    fn to_craft(self) -> craft_i18n::Lang {
        ENGINE
            .from_code(self.code())
            .unwrap_or(craft_i18n::Lang::EN)
    }
}

/// The catalogs, one entry per locale (pseudo-locales last, never offered).
static EMBEDDED: &craft_i18n::Embedded = &[
    ("de", "", include_str!("../i18n/de.tsv")),
    ("fr", "", include_str!("../i18n/fr.tsv")),
    ("es", "", include_str!("../i18n/es.tsv")),
    ("ja", "", include_str!("../i18n/ja.tsv")),
    ("ko", "", include_str!("../i18n/ko.tsv")),
    ("zh", "", include_str!("../i18n/zh.tsv")),
    ("en-XA", "", include_str!("../i18n/en-XA.tsv")),
    ("ar-XB", "", include_str!("../i18n/ar-XB.tsv")),
];

/// The English source catalog: every key the window uses, English on both
/// sides. Not embedded as a locale (English is the source text itself); the
/// tests use it to prove every other catalog carries every key.
pub const SOURCE: &str = include_str!("../i18n/en.tsv");

/// Locales the picker offers.
pub static OFFERED: &[Lang] = &[
    Lang::En,
    Lang::De,
    Lang::Fr,
    Lang::Es,
    Lang::Ja,
    Lang::Ko,
    Lang::Zh,
];

static ENGINE: LazyLock<craft_i18n::I18n> = LazyLock::new(|| {
    let mut offered: Vec<&str> = OFFERED.iter().map(|l| l.code()).collect();
    if cfg!(debug_assertions) {
        // The engine only finds locales on this list; the picker reads OFFERED.
        offered.push(Lang::Pseudo.code());
    }
    let (i18n, problems) = craft_i18n::I18n::new(EMBEDDED, &offered);
    for p in &problems {
        eprintln!("translation catalog: {p}");
    }
    i18n
});

/// Warm the catalogs at startup so the first frame does not pay for parsing.
pub fn init() {
    LazyLock::force(&ENGINE);
}

/// English-as-key lookup. Never fails: a missing row shows the English.
pub fn t(lang: Lang, key: &str) -> String {
    ENGINE.t(lang.to_craft(), key).to_string()
}

/// [`t`] with a context: the row `context<TAB>key`, else the plain one.
pub fn tc(lang: Lang, context: &str, key: &str) -> String {
    ENGINE.tc(lang.to_craft(), context, key).to_string()
}

/// Plural lookup: `one` and `other` are the English forms, `n` picks the
/// locale's CLDR form.
pub fn trn(lang: Lang, one: &str, other: &str, n: i64) -> String {
    let count = u64::try_from(n.max(0)).unwrap_or(0);
    ENGINE.trn(lang.to_craft(), count, one, other)
}

/// Fill `{name}` placeholders in one pass. No bidi isolate marks: egui would
/// draw them, and the offered locales are left-to-right.
pub fn fmt(template: &str, args: &[(&str, &str)]) -> String {
    craft_i18n::fmt_plain(template, args)
}

/// The machine's preferred interface locale, English when nothing matches.
pub fn system_lang() -> Lang {
    Lang::from_code(ENGINE.code(ENGINE.system_lang()))
}

/// The locales the picker offers.
pub fn offered() -> &'static [Lang] {
    OFFERED
}

/// Every problem found while parsing the catalogs.
pub fn check_all() -> Vec<String> {
    ENGINE.check_all()
}

/// English keys of a catalog text (second column of each data row).
pub fn catalog_keys(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .filter_map(|l| l.split('\t').nth(1))
        .collect()
}

thread_local! {
    /// Per thread, so tests that draw in different languages at the same time do
    /// not disturb each other. Worker threads do not translate.
    static ACTIVE_HERE: Cell<u8> = const { Cell::new(u8::MAX) };
}

/// Stamp the active locale for this frame. View code reads it with [`active`]
/// instead of passing a locale through every signature.
pub fn set_active(lang: Lang) {
    ACTIVE_HERE.with(|a| a.set(lang as u8));
}

/// The locale stamped for this frame, English before the window sets one.
pub fn active() -> Lang {
    match ACTIVE_HERE.with(Cell::get) {
        1 => Lang::De,
        2 => Lang::Fr,
        3 => Lang::Es,
        4 => Lang::Ja,
        5 => Lang::Ko,
        6 => Lang::Zh,
        7 => Lang::Pseudo,
        _ => Lang::En,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CATALOGS: [(&str, &str); 8] = [
        ("de", include_str!("../i18n/de.tsv")),
        ("fr", include_str!("../i18n/fr.tsv")),
        ("es", include_str!("../i18n/es.tsv")),
        ("ja", include_str!("../i18n/ja.tsv")),
        ("ko", include_str!("../i18n/ko.tsv")),
        ("zh", include_str!("../i18n/zh.tsv")),
        ("en-XA", include_str!("../i18n/en-XA.tsv")),
        ("ar-XB", include_str!("../i18n/ar-XB.tsv")),
    ];

    #[test]
    fn catalogs_parse_clean() {
        assert!(check_all().is_empty(), "{:?}", check_all());
    }

    #[test]
    fn every_catalog_has_every_source_key() {
        let source = catalog_keys(SOURCE);
        assert!(source.len() > 50, "source catalog looks empty");
        for (code, text) in CATALOGS {
            let keys: std::collections::HashSet<&str> = catalog_keys(text).into_iter().collect();
            let missing: Vec<&&str> = source.iter().filter(|k| !keys.contains(**k)).collect();
            assert!(missing.is_empty(), "{code} lacks {missing:?}");
        }
    }

    #[test]
    fn placeholders_match_the_source() {
        let names = |s: &str| {
            let mut v: Vec<String> = s
                .split('{')
                .skip(1)
                .filter_map(|p| p.split_once('}').map(|(n, _)| n.to_string()))
                .collect();
            v.sort();
            v
        };
        for (code, text) in CATALOGS {
            for line in text.lines().filter(|l| !l.starts_with('#')) {
                let cols: Vec<&str> = line.split('\t').collect();
                if let ["" | "core", src, tr] = cols[..] {
                    assert_eq!(names(src), names(tr), "{code}: {src}");
                }
            }
        }
    }

    #[test]
    fn every_locale_resolves_and_missing_text_stays_english() {
        for lang in Lang::ALL {
            assert!(!t(lang, "Dashboard").is_empty());
            assert_eq!(t(lang, "No such key anywhere"), "No such key anywhere");
        }
        assert_eq!(t(Lang::De, "Settings"), "Einstellungen");
        assert_ne!(t(Lang::Ja, "Settings"), "Settings");
    }

    #[test]
    fn plurals_come_from_cldr() {
        assert_eq!(trn(Lang::En, "{n} table", "{n} tables", 1), "1 table");
        assert_eq!(trn(Lang::En, "{n} table", "{n} tables", 4), "4 tables");
    }

    #[test]
    fn codes_round_trip_and_unknown_is_english() {
        for lang in Lang::ALL {
            assert_eq!(Lang::from_code(lang.code()), lang);
        }
        assert_eq!(Lang::from_code("de_AT"), Lang::De);
        assert_eq!(Lang::from_code("xx"), Lang::En);
    }

    #[test]
    fn active_locale_round_trips() {
        set_active(Lang::De);
        assert_eq!(active(), Lang::De);
        set_active(Lang::En);
        assert_eq!(active(), Lang::En);
    }

    #[test]
    fn all_nine_tsvs_have_full_parity_native_scripts_and_ascii_hygiene() {
        use std::collections::{HashMap, HashSet};

        fn parse_rows(text: &str) -> Vec<(&str, &str)> {
            text.lines()
                .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
                .filter_map(|l| {
                    let mut it = l.split('\t');
                    let _ctx = it.next()?;
                    let key = it.next()?;
                    let val = it.next()?;
                    Some((key, val))
                })
                .collect()
        }

        let all_nine: [(&str, &str); 9] = [
            ("en", SOURCE),
            ("de", include_str!("../i18n/de.tsv")),
            ("fr", include_str!("../i18n/fr.tsv")),
            ("es", include_str!("../i18n/es.tsv")),
            ("ja", include_str!("../i18n/ja.tsv")),
            ("ko", include_str!("../i18n/ko.tsv")),
            ("zh", include_str!("../i18n/zh.tsv")),
            ("en-XA", include_str!("../i18n/en-XA.tsv")),
            ("ar-XB", include_str!("../i18n/ar-XB.tsv")),
        ];

        let en_rows = parse_rows(SOURCE);
        let en_keys: HashSet<&str> = en_rows.iter().map(|(k, _)| *k).collect();
        assert_eq!(en_rows.len(), en_keys.len(), "en.tsv has duplicate keys");

        let placeholders = |s: &str| -> Vec<String> {
            let mut v: Vec<String> = s
                .split('{')
                .skip(1)
                .filter_map(|p| p.split_once('}').map(|(n, _)| n.to_string()))
                .collect();
            v.sort();
            v.dedup();
            v
        };

        let mut maps: HashMap<&str, HashMap<&str, &str>> = HashMap::new();

        for (code, text) in all_nine {
            assert!(
                !text.contains('\u{2014}'),
                "{code}.tsv contains an em dash (U+2014)"
            );
            let rows = parse_rows(text);
            let keys: HashSet<&str> = rows.iter().map(|(k, _)| *k).collect();
            assert_eq!(rows.len(), keys.len(), "{code}.tsv has duplicate keys");

            let missing: Vec<&&str> = en_keys.difference(&keys).collect();
            let extra: Vec<&&str> = keys.difference(&en_keys).collect();
            assert!(missing.is_empty(), "{code}.tsv missing keys: {missing:?}");
            assert!(extra.is_empty(), "{code}.tsv extra keys: {extra:?}");

            for (k, v) in &rows {
                assert!(!v.is_empty(), "{code}.tsv has empty translation for {k:?}");
                assert_eq!(
                    placeholders(k),
                    placeholders(v),
                    "{code}.tsv placeholder mismatch for {k:?} -> {v:?}"
                );
            }
            maps.insert(code, rows.into_iter().collect());
        }

        // Native scripts in ja / ko / zh.
        let is_ja = |c: char| {
            ('\u{3040}'..='\u{30FF}').contains(&c) || ('\u{4E00}'..='\u{9FFF}').contains(&c)
        };
        let is_ko = |c: char| ('\u{AC00}'..='\u{D7AF}').contains(&c);
        let is_zh = |c: char| ('\u{4E00}'..='\u{9FFF}').contains(&c);

        for (code, pred) in [
            ("ja", is_ja as fn(char) -> bool),
            ("ko", is_ko as fn(char) -> bool),
            ("zh", is_zh as fn(char) -> bool),
        ] {
            let m = &maps[code];
            let native_count = m.values().filter(|v| v.chars().any(pred)).count();
            let ratio = native_count as f64 / m.len() as f64;
            assert!(
                ratio >= 0.85,
                "{code}.tsv native script coverage too low: {native_count}/{} ({:.1}%)",
                m.len(),
                ratio * 100.0
            );
        }

        // Distinct idiomatic translations in de / fr / es (never copied English).
        for code in ["de", "fr", "es"] {
            let m = &maps[code];
            let diff_from_en = m.iter().filter(|(k, v)| *k != *v).count();
            let ratio = diff_from_en as f64 / m.len() as f64;
            assert!(
                ratio >= 0.90,
                "{code}.tsv has too many untranslated English strings: {diff_from_en}/{} ({:.1}%)",
                m.len(),
                ratio * 100.0
            );
        }
        assert_ne!(maps["de"], maps["fr"], "de and fr catalogs are identical");
        assert_ne!(maps["de"], maps["es"], "de and es catalogs are identical");
        assert_ne!(maps["fr"], maps["es"], "fr and es catalogs are identical");
    }
}
