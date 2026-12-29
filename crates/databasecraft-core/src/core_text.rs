//! Translation of the sentences that core and store write themselves: errors,
//! watchdog alerts, advisor findings, query explanations, import reports.
//!
//! Command results stay English for the CLI, MCP and logs (CRAFT_I18N_STANDARD
//! section 2, rule 10). The window translates them when it draws them. Their
//! wording is in the catalogs as rows with the context `core`; a row may hold
//! `{name}` placeholders, and a sentence belongs to the row whose fixed parts
//! it contains. Text without a row, such as SQLite's own messages, stays as is.

use crate::i18n::{self, Lang};
use std::sync::LazyLock;

/// Placeholders whose value is itself a core sentence.
const NESTED: [&str; 2] = ["error", "what"];
/// Placeholder whose value is a comma-separated list of core sentences.
const LIST: &str = "parts";
/// Window texts insert core sentences under these names.
const INSERTED: [&str; 4] = ["error", "issue", "explanation", "reason"];

struct Template {
    key: &'static str,
    /// Fixed text before, between and after the placeholders: one more than `names`.
    fixed: Vec<&'static str>,
    names: Vec<&'static str>,
}

impl Template {
    fn new(key: &'static str) -> Self {
        let (mut fixed, mut names, mut rest) = (Vec::new(), Vec::new(), key);
        while let Some((before, name, after)) = rest
            .split_once('{')
            .and_then(|(b, r)| r.split_once('}').map(|(n, a)| (b, n, a)))
        {
            fixed.push(before);
            names.push(name);
            rest = after;
        }
        fixed.push(rest);
        Self { key, fixed, names }
    }

    /// The placeholder values if `text` is an instance of this template.
    fn values<'a>(&self, text: &'a str) -> Option<Vec<&'a str>> {
        let (first, others) = self.fixed.split_first()?;
        let mut rest = text.strip_prefix(first)?;
        let Some((last, middle)) = others.split_last() else {
            return rest.is_empty().then(Vec::new);
        };
        let mut values = Vec::with_capacity(self.names.len());
        for part in middle {
            let (value, after) = rest.split_once(part)?;
            values.push(value);
            rest = after;
        }
        values.push(rest.strip_suffix(last)?);
        Some(values)
    }
}

/// Every `core` row, the most specific wording first.
static TEMPLATES: LazyLock<Vec<Template>> = LazyLock::new(|| {
    let mut all: Vec<Template> = i18n::SOURCE
        .lines()
        .filter_map(|l| l.strip_prefix("core\t")?.split('\t').next())
        .map(Template::new)
        .collect();
    all.sort_by_key(|t| std::cmp::Reverse(t.fixed.iter().map(|f| f.len()).sum::<usize>()));
    all
});

/// `text` in `lang` if core or store wrote it, else `text` itself.
pub fn translate(lang: Lang, text: &str) -> String {
    if lang == Lang::En {
        return text.to_string();
    }
    for t in TEMPLATES.iter() {
        let Some(values) = t.values(text) else {
            continue;
        };
        let values: Vec<String> = t
            .names
            .iter()
            .zip(values)
            .map(|(name, value)| {
                if NESTED.contains(name) {
                    translate(lang, value)
                } else if *name == LIST {
                    let parts: Vec<String> =
                        value.split(", ").map(|p| translate(lang, p)).collect();
                    parts.join(", ")
                } else {
                    value.to_string()
                }
            })
            .collect();
        let args: Vec<(&str, &str)> = t
            .names
            .iter()
            .copied()
            .zip(values.iter().map(String::as_str))
            .collect();
        return i18n::fmt(&i18n::tc(lang, "core", t.key), &args);
    }
    text.to_string()
}

/// A value on its way into a window text: under a name that carries a core
/// sentence it is translated, and an error taken straight from a JSON result
/// loses its quotes.
pub fn inserted(lang: Lang, name: &str, value: String) -> String {
    if !INSERTED.contains(&name) {
        return value;
    }
    let plain = serde_json::from_str::<String>(&value).unwrap_or(value);
    translate(lang, &plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sentence_is_matched_filled_and_nested() {
        let xa = |s: &str| translate(Lang::Pseudo, s);
        let s = xa("invalid input: no table named 'orders'");
        assert!(
            s.starts_with("[!! ") && s.contains("[!! ñö täblë ñämëd 'orders'"),
            "{s}"
        );
        let s = xa("Queries table 'orders', where id > 5, sorted descending by id.");
        assert_eq!(s.matches("[!!").count(), 3, "{s}");
        assert_eq!(
            xa("near \"FROM\": syntax error"),
            "near \"FROM\": syntax error"
        );
        assert_eq!(
            translate(Lang::En, "connection closed"),
            "connection closed"
        );
    }

    #[test]
    fn values_keep_their_own_text() {
        // A value that looks like a sentence of its own is still a value.
        let s = translate(Lang::Pseudo, "no table named 'connection closed'");
        assert!(s.contains("'connection closed'"), "{s}");
    }

    #[test]
    fn errors_lose_json_quotes_and_other_values_stay() {
        let quoted = serde_json::json!("near \"x\": syntax error").to_string();
        assert_eq!(
            inserted(Lang::En, "error", quoted.clone()),
            "near \"x\": syntax error"
        );
        assert_eq!(inserted(Lang::En, "sql", quoted.clone()), quoted);
    }
}
