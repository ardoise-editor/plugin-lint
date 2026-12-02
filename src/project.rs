//! What a project says of its linters, in `.ardoise/project.json` at its
//! root (the file the editor also reads for the indentation and the
//! formatters): per language group, whether it is looked at and which tools
//! run, over what the Preferences say.
//!
//! ```json
//! { "lint": { "py": { "enabled": true, "tools": ["ruff"] },
//!             "md": { "enabled": false } } }
//! ```

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

const FILE: &str = ".ardoise/project.json";

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Group {
    /// Looked at or not (left out: as the Preferences say).
    pub enabled: Option<bool>,
    /// The tools that run (left out: as the Preferences say). The language
    /// server is `"lsp"`.
    pub tools: Option<Vec<String>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Project {
    lint: BTreeMap<String, Group>,
}

/// What the nearest project file above `path` says of the group `group`
/// (not past the home folder).
pub fn group(path: &Path, group: &str) -> Group {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    for dir in path.ancestors().skip(1).take(30) {
        if Some(dir) == home.as_deref() {
            break;
        }
        if let Ok(text) = std::fs::read_to_string(dir.join(FILE)) {
            return serde_json::from_str::<Project>(&text)
                .ok()
                .and_then(|mut p| p.lint.remove(group))
                .unwrap_or_default();
        }
    }
    Group::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_file_names_what_runs_for_a_group() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".ardoise")).unwrap();
        std::fs::write(
            dir.path().join(FILE),
            r#"{"lint":{"py":{"enabled":true,"tools":["ruff"]},"md":{"enabled":false}}}"#,
        )
        .unwrap();
        let file = dir.path().join("src/a.py");
        let python = group(&file, "py");
        assert_eq!(python.enabled, Some(true));
        assert_eq!(python.tools, Some(vec!["ruff".to_string()]));
        assert_eq!(group(&file, "md").enabled, Some(false));
        assert_eq!(group(&file, "go"), Group::default());
        assert_eq!(group(Path::new("/nowhere/a.py"), "py"), Group::default());
        std::fs::write(dir.path().join(FILE), "nonsense").unwrap();
        assert_eq!(group(&file, "py"), Group::default());
    }
}
