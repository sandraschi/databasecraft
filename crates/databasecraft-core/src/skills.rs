//! Bundled agent skills: one source read by MCP clients and the in-app chat.
//!
//! Each skill lives in `skills/<name>/SKILL.md` at the repo root and is
//! compiled into the binary with `include_str!`, so there is nothing to
//! install next to the exe and nothing to go missing.

/// One bundled skill: folder name, one-line description, full body.
#[derive(Debug, Clone, Copy)]
pub struct SkillDoc {
    /// Folder name under `skills/`, also the frontmatter `name`.
    pub name: &'static str,
    /// One-line description from frontmatter (at most 200 chars).
    pub description: &'static str,
    /// Full `SKILL.md` body, embedded at build time.
    pub body: &'static str,
}

/// Every skill folder under `skills/` must appear here.
pub static SKILLS: &[SkillDoc] = &[SkillDoc {
    name: "databasecraft-workflow",
    description: "Ask and shape DatabaseCraft relational data, perspectives, and exports.",
    body: include_str!("../../../skills/databasecraft-workflow/SKILL.md"),
}];

/// Names of all bundled skills, in bundle order.
pub fn skill_names() -> Vec<&'static str> {
    SKILLS.iter().map(|s| s.name).collect()
}

/// Full body of one bundled skill, or `None` for an unknown name.
pub fn skill_read(name: &str) -> Option<&'static str> {
    SKILLS.iter().find(|s| s.name == name).map(|s| s.body)
}

/// Split `SKILL.md` frontmatter into `(name, description)`.
///
/// Returns empty strings when the frontmatter is missing or malformed; the
/// build tests below fail loudly instead of shipping a broken skill.
pub fn frontmatter(body: &str) -> (&str, &str) {
    let mut lines = body.lines();
    if lines.next().unwrap_or("") != "---" {
        return ("", "");
    }
    let mut name = "";
    let mut description = "";
    for line in lines.by_ref() {
        if line == "---" {
            break;
        }
        if let Some(rest) = line.strip_prefix("name:") {
            name = rest.trim();
        } else if let Some(rest) = line.strip_prefix("description:") {
            description = rest.trim();
        }
    }
    (name, description)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn skills_dir() -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("skills")
    }

    #[test]
    fn every_skill_folder_is_bundled() {
        let mut folders = HashSet::new();
        let entries = std::fs::read_dir(skills_dir()).expect("skills dir is readable");
        for entry in entries {
            let entry = entry.expect("dir entry is readable");
            if entry.file_type().expect("file type is readable").is_dir() {
                let name = entry.file_name().to_string_lossy().into_owned();
                folders.insert(name);
            }
        }
        assert!(!folders.is_empty(), "at least one skill folder exists");
        for folder in &folders {
            assert!(
                SKILLS.iter().any(|s| s.name == folder),
                "skill folder '{folder}' is not in SKILLS"
            );
        }
        for skill in SKILLS {
            assert!(
                folders.contains(skill.name),
                "bundled skill '{}' has no folder",
                skill.name
            );
        }
    }

    #[test]
    fn frontmatter_matches_bundle() {
        for skill in SKILLS {
            let (name, description) = frontmatter(skill.body);
            assert_eq!(name, skill.name, "frontmatter name matches folder");
            assert_eq!(
                description, skill.description,
                "frontmatter description matches bundle"
            );
            assert!(!description.is_empty(), "description is present");
            assert!(
                description.chars().count() <= 200,
                "description is at most 200 chars"
            );
        }
    }

    #[test]
    fn skill_size_limits_hold() {
        let mut total = 0usize;
        for skill in SKILLS {
            let len = skill.body.len();
            assert!(
                len <= 12 * 1024,
                "SKILL.md '{}' is at most 12 KB",
                skill.name
            );
            total += len;
        }
        assert!(total <= 40 * 1024, "all skills are at most 40 KB");
    }

    #[test]
    fn skill_text_is_plain_ascii() {
        for skill in SKILLS {
            assert!(
                !skill.body.contains('\u{2014}'),
                "skill '{}' has no em dashes",
                skill.name
            );
            assert!(
                !skill.body.contains('\r'),
                "skill '{}' is LF only",
                skill.name
            );
        }
    }
}
