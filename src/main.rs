//! The Lint plugin of Ardoise: the problems that linters (ESLint, ruff,
//! ShellCheck, Clippy…) find in a file, with their fixes. The editor shows
//! them, with those of its language servers.

mod install;
mod page;
mod parse;
mod project;
mod run;
mod settings;
mod sys;
mod text;
mod tools;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use ardoise_plugin::lint::{FixParams, FixResult, LintParams, LintResult};
use ardoise_plugin::protocol::{InitializeParams, Settings as EditorSettings, UiEvent};
use ardoise_plugin::{run, Host, Plugin};

use page::Page;
use settings::Settings;
use text::t;
use tools::GROUPS;

/// The panel of its settings, in Preferences › Plugins.
const SETTINGS: &str = "settings";

struct Lint {
    /// What was kept: what the linting follows.
    settings: Settings,
    /// What the panel shows and changes (its draft is kept in `settings` on
    /// Apply only, with an editor that keeps the changes waiting).
    page: Arc<Mutex<Page>>,
    /// The editor keeps the changes of the settings waiting for Apply.
    waits: bool,
    data_dir: PathBuf,
    runtime: tokio::runtime::Runtime,
}

fn ext_of(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

impl Lint {
    fn new() -> Self {
        Lint {
            settings: Settings::default(),
            page: Arc::new(Mutex::new(Page::new())),
            waits: false,
            data_dir: PathBuf::new(),
            runtime: tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("a runtime"),
        }
    }

    fn page(&self) -> MutexGuard<'_, Page> {
        self.page.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The tools to run on a file and whether the language server is wanted
    /// (nothing for a language that is off).
    fn plan(&self, path: &Path, trusted: bool) -> Option<tools::Plan> {
        let ext = ext_of(path);
        let group = tools::group_of(&ext)?;
        // The project's own file comes over the Preferences.
        let mine = project::group(path, group.id);
        let on = mine
            .enabled
            .unwrap_or_else(|| self.settings.languages.contains(group.id));
        if !on {
            return None;
        }
        let manual = mine
            .tools
            .as_deref()
            .or_else(|| self.settings.tools.get(group.id).map(Vec::as_slice));
        Some(tools::plan(
            path,
            &ext,
            manual,
            &self.settings.programs,
            trusted,
        ))
    }

    /// The file being linted is where the page looks for the tools from.
    fn look_from(&self, path: &Path) {
        let mut page = self.page();
        if page.near != path {
            page.near = path.to_path_buf();
        }
    }

    fn lint_file(&self, params: &LintParams) -> LintResult {
        self.look_from(&params.path);
        let Some(plan) = self.plan(&params.path, params.trusted) else {
            return LintResult::default();
        };
        // The tools that read the disk say nothing of text not saved yet.
        let (now, later): (Vec<_>, Vec<_>) = plan
            .tools
            .into_iter()
            .partition(|(tool, _)| tool.stdin || !params.dirty);
        let skipped: Vec<String> = later.iter().map(|(t, _)| t.name.to_string()).collect();
        let mut ran: Vec<String> = now.iter().map(|(t, _)| t.name.to_string()).collect();
        ran.extend(skipped.iter().cloned());
        let job = run::Job {
            path: params.path.clone(),
            text: params.text.clone(),
        };
        let (diagnostics, failed) = self.runtime.block_on(run::all(now, job));
        LintResult {
            diagnostics,
            failed,
            ran,
            skipped,
            language_server: plan.lsp,
        }
    }

    fn fix_file(&self, params: &FixParams) -> FixResult {
        let Some(mut plan) = self.plan(&params.path, params.trusted) else {
            return FixResult::default();
        };
        // The tools that read the disk would fix another text.
        if params.dirty {
            plan.tools.retain(|(tool, _)| tool.stdin);
        }
        let (fixed, language_server) = self.runtime.block_on(run::fix(
            plan.tools,
            plan.lsp,
            &params.path,
            &params.text,
            params.level,
            params.source.as_deref(),
        ));
        FixResult {
            text: (fixed != params.text).then_some(fixed),
            language_server,
        }
    }

    /// Applies what was done on the settings page; `false` if it was not
    /// one of its controls.
    fn apply(&mut self, event: &UiEvent) -> bool {
        let parts: Vec<&str> = event.action.splitn(3, ':').collect();
        let checked = event.checked().unwrap_or(false);
        let known_group = |g: &str| GROUPS.iter().any(|x| x.id == g);
        let mut page = self.page();
        match parts.as_slice() {
            ["filter"] => page.filter = event.text().unwrap_or_default().to_string(),
            ["group"] => match event.text() {
                Some(group) if known_group(group) => page.selected = group.to_string(),
                _ => return false,
            },
            ["lang", group] if known_group(group) => page.draft.set_language(group, checked),
            ["mode", group] if known_group(group) => {
                page.draft.set_auto(group, event.text() != Some("manual"))
            }
            ["tool", group, tool] if known_group(group) => {
                page.draft.set_tool(group, tool, checked)
            }
            ["program", tool] if tools::tool_by_id(tool).is_some() => page
                .draft
                .set_program(tool, event.text().unwrap_or_default()),
            ["args", tool] if tools::tool_by_id(tool).is_some() => {
                page.draft.set_args(tool, event.text().unwrap_or_default())
            }
            ["config", tool] if tools::tool_by_id(tool).is_some() => page
                .draft
                .set_config(tool, event.text().unwrap_or_default()),
            _ => return false,
        }
        true
    }

    /// What is changed and not kept yet.
    fn pending(&self) -> usize {
        self.settings.changes(&self.page().draft)
    }

    /// Keeps the draft.
    fn keep(&mut self, host: &Host) {
        let kept = self.page().draft.clone();
        self.settings = kept;
        run::set_extras(&self.settings.args, &self.settings.configs);
        if self.settings.save(&self.data_dir).is_err() {
            host.error(t(self.page().french, "not_saved"));
        }
    }

    fn tell_pending(&self, host: &Host) {
        host.settings_pending(SETTINGS, self.pending());
    }

    fn draw(&self, host: &Host) {
        host.render(SETTINGS, self.page().view());
    }

    /// Installs a tool in the background: the page shows it goes on, and
    /// says how it ended.
    fn install(&self, host: &Host, tool: &str) {
        let Some(installer) = install::installer(tool) else {
            return;
        };
        {
            let mut page = self.page();
            if !page.installing.insert(tool.to_string()) {
                return;
            }
            page.failed.remove(tool);
        }
        let (page, host, tool) = (self.page.clone(), host.clone(), tool.to_string());
        let root = self.data_dir.join("tools");
        std::thread::spawn(move || {
            let done = install::run(&tool, installer, &root);
            let mut shown = page.lock().unwrap_or_else(|e| e.into_inner());
            shown.installing.remove(&tool);
            if let Err(error) = done {
                shown.failed.insert(tool, error);
            }
            host.render(SETTINGS, shown.view());
        });
    }

    /// The program of a tool, chosen in a dialog.
    fn browse(&mut self, host: &Host, tool: &str, config: bool) {
        let title = t(self.page().french, if config { "config" } else { "path" });
        if let Ok(Some(path)) = host.pick_file(title, &[]) {
            let path = path.display().to_string();
            let mut page = self.page();
            if config {
                page.draft.set_config(tool, &path);
            } else {
                page.draft.set_program(tool, &path);
            }
        }
    }
}

impl Plugin for Lint {
    fn initialize(&mut self, _: &Host, params: &InitializeParams) {
        self.data_dir = params.data_dir.clone();
        install::set_data_dir(&self.data_dir);
        self.settings = Settings::load(&self.data_dir);
        run::set_extras(&self.settings.args, &self.settings.configs);
        let mut page = self.page();
        page.draft = self.settings.clone();
        page.french = params.settings.locale.starts_with("fr");
        if let Some(dir) = params.workspace.first() {
            // A file in it: the tools are looked for from there up.
            page.near = dir.join("_");
        }
    }

    fn panel_opened(&mut self, host: &Host, panel: &str) {
        if panel == SETTINGS {
            self.draw(host);
        }
    }

    fn ui_event(&mut self, host: &Host, event: &UiEvent) {
        if event.panel != SETTINGS {
            return;
        }
        if let Some(tool) = event.action.strip_prefix("install:") {
            self.install(host, tool);
            self.draw(host);
            return;
        }
        if let Some(tool) = event.action.strip_prefix("browse:") {
            if tools::tool_by_id(tool).is_some() {
                self.browse(host, tool, false);
            }
        } else if let Some(tool) = event.action.strip_prefix("browseconfig:") {
            if tools::tool_by_id(tool).is_some() {
                self.browse(host, tool, true);
            }
        } else if !self.apply(event) {
            return;
        }
        if self.waits {
            self.tell_pending(host);
        } else if !matches!(event.action.as_str(), "filter" | "group") {
            // An editor that does not wait for Apply: it is kept at once.
            self.keep(host);
        }
        // A field is not drawn again at each key typed.
        if !event.action.starts_with("program:") {
            self.draw(host);
        }
    }

    fn settings_mode(&mut self, host: &Host, draft: bool) {
        self.waits = draft;
        if draft {
            self.tell_pending(host);
        }
    }

    fn settings_apply(&mut self, host: &Host, panel: &str) {
        if panel != SETTINGS {
            return;
        }
        self.keep(host);
        self.tell_pending(host);
        self.draw(host);
    }

    fn settings_cancel(&mut self, host: &Host, panel: &str) {
        if panel != SETTINGS {
            return;
        }
        let kept = self.settings.clone();
        self.page().draft = kept;
        self.tell_pending(host);
        self.draw(host);
    }

    fn settings_reset(&mut self, host: &Host, panel: &str) {
        if panel != SETTINGS {
            return;
        }
        self.page().draft = Settings::default();
        self.tell_pending(host);
        self.draw(host);
    }

    fn settings_changed(&mut self, host: &Host, settings: &EditorSettings) {
        self.page().french = settings.locale.starts_with("fr");
        self.draw(host);
    }

    fn lint(&mut self, _: &Host, params: &LintParams) -> Result<LintResult, String> {
        Ok(self.lint_file(params))
    }

    fn fix(&mut self, _: &Host, params: &FixParams) -> Result<FixResult, String> {
        Ok(self.fix_file(params))
    }
}

fn main() -> std::io::Result<()> {
    run(Lint::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn event(action: &str, value: serde_json::Value) -> UiEvent {
        UiEvent {
            panel: SETTINGS.into(),
            action: action.into(),
            value: Some(value),
        }
    }

    #[test]
    fn json_is_checked_as_typed_and_a_language_turned_off_is_not() {
        let mut lint = Lint::new();
        let params = LintParams {
            path: PathBuf::from("/tmp/none/a.json"),
            text: "{\"a\": }".into(),
            dirty: true,
            trusted: false,
        };
        let found = lint.lint_file(&params);
        assert_eq!(found.diagnostics.len(), 1);
        assert_eq!(found.ran, vec!["JSON".to_string()]);
        assert!(found.language_server);
        assert!(lint.apply(&event("lang:json", json!(false))));
        // Not kept yet: the linting follows what was kept.
        assert_eq!(lint.lint_file(&params).diagnostics.len(), 1);
        let kept = lint.page().draft.clone();
        lint.settings = kept;
        assert_eq!(lint.lint_file(&params), LintResult::default());
        // A file of no language is left to the editor.
        let other = LintParams {
            path: PathBuf::from("/tmp/none/a.zzz"),
            ..params
        };
        assert_eq!(lint.lint_file(&other), LintResult::default());
    }

    #[test]
    fn the_settings_page_changes_the_settings() {
        let mut lint = Lint::new();
        assert!(lint.apply(&event("group", json!("py"))));
        assert!(lint.apply(&event("mode:py", json!("manual"))));
        assert!(lint.apply(&event("tool:py:mypy", json!(true))));
        assert!(lint.apply(&event("program:mypy", json!("/opt/mypy"))));
        assert_eq!(lint.page().draft.programs["mypy"], "/opt/mypy");
        assert!(lint.page().draft.tools["py"].contains(&"mypy".to_string()));
        assert!(!lint.apply(&event("tool:nothing:x", json!(true))));
        assert!(!lint.apply(&event("group", json!("nothing"))));
        assert!(!lint.apply(&event("other", json!(true))));
        // The page shows the tools of a language chosen by hand.
        let page = serde_json::to_string(&lint.page().view()).unwrap();
        assert!(page.contains("tool:py:mypy") && page.contains("program:mypy"));
        assert!(!page.contains("tool:js:eslint"));
    }

    #[test]
    fn a_tool_that_is_not_there_offers_to_be_installed_and_says_when_it_is_chosen() {
        let mut lint = Lint::new();
        lint.apply(&event("group", json!("py")));
        lint.apply(&event("mode:py", json!("manual")));
        lint.apply(&event("program:ruff", json!("/no/such/place/ruff")));
        let page = serde_json::to_string(&lint.page().view()).unwrap();
        assert!(page.contains("install:ruff") && page.contains("not installed"));
        // The one chosen and missing is warned of.
        assert!(page.contains("will not run"));
        // A tool no installer knows says so instead of a button.
        lint.apply(&event("group", json!("sh")));
        lint.apply(&event("mode:sh", json!("manual")));
        let page = serde_json::to_string(&lint.page().view()).unwrap();
        assert!(!page.contains("install:shellcheck"));
        // What goes on is shown, then what went wrong.
        lint.page().installing.insert("ruff".into());
        lint.apply(&event("group", json!("py")));
        let page = serde_json::to_string(&lint.page().view()).unwrap();
        assert!(page.contains("Installing") && !page.contains("install:ruff"));
        lint.page().installing.clear();
        lint.page()
            .failed
            .insert("ruff".into(), "no network".into());
        let page = serde_json::to_string(&lint.page().view()).unwrap();
        assert!(page.contains("no network") && page.contains("install:ruff"));
    }

    fn quiet() -> Host {
        Host::to_writer(std::io::sink())
    }

    #[test]
    fn the_list_says_how_each_language_is_chosen_and_the_detail_follows_the_choice() {
        let mut lint = Lint::new();
        let page = serde_json::to_string(&lint.page().view()).unwrap();
        assert!(page.contains("\"group\"") && page.contains("Automatic"));
        // Off: its detail is only the box.
        assert!(lint.apply(&event("lang:py", json!(false))));
        assert!(lint.apply(&event("group", json!("py"))));
        let page = serde_json::to_string(&lint.page().view()).unwrap();
        assert!(page.contains("lang:py") && !page.contains("mode:py"));
        // On, automatic: what is found, read only, no program field.
        assert!(lint.apply(&event("lang:py", json!(true))));
        let page = serde_json::to_string(&lint.page().view()).unwrap();
        assert!(page.contains("mode:py") && !page.contains("program:ruff"));
        // The filter keeps the languages that match.
        assert!(lint.apply(&event("group", json!("rs"))));
        assert!(lint.apply(&event("filter", json!("rust"))));
        let page = serde_json::to_string(&lint.page().view()).unwrap();
        assert!(page.contains("Rust") && !page.contains("Python"));
    }

    #[test]
    fn with_an_editor_that_waits_nothing_is_kept_before_apply_and_cancel_gives_up() {
        let dir = tempfile::tempdir().unwrap();
        let mut lint = Lint::new();
        lint.data_dir = dir.path().to_path_buf();
        let host = quiet();
        lint.settings_mode(&host, true);
        lint.ui_event(&host, &event("lang:py", json!(false)));
        assert_eq!(lint.pending(), 1);
        assert!(!dir.path().join(settings::FILE).exists(), "nothing written");
        assert!(lint.settings.languages.contains("py"));
        lint.settings_cancel(&host, SETTINGS);
        assert_eq!(lint.pending(), 0);
        assert!(lint.page().draft.languages.contains("py"));
        // Reset waits like any change, Apply keeps it.
        lint.ui_event(&host, &event("lang:py", json!(false)));
        lint.settings_reset(&host, SETTINGS);
        assert_eq!(lint.page().draft, Settings::default());
        lint.ui_event(&host, &event("lang:rs", json!(false)));
        lint.settings_apply(&host, SETTINGS);
        assert_eq!(lint.pending(), 0);
        assert!(!Settings::load(dir.path()).languages.contains("rs"));
    }

    #[test]
    fn with_an_editor_that_does_not_wait_a_change_is_kept_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let mut lint = Lint::new();
        lint.data_dir = dir.path().to_path_buf();
        lint.ui_event(&quiet(), &event("lang:py", json!(false)));
        assert!(!Settings::load(dir.path()).languages.contains("py"));
        assert!(!lint.settings.languages.contains("py"));
    }

    /// `DUMP=/tmp/linters.json cargo test dump_the_page -- --ignored`: what the
    /// panel sends, to look at it in the editor.
    #[test]
    #[ignore]
    fn dump_the_page() {
        let Ok(out) = std::env::var("DUMP") else {
            return;
        };
        let mut lint = Lint::new();
        lint.ui_event(&quiet(), &event("group", json!("py")));
        lint.ui_event(&quiet(), &event("mode:py", json!("manual")));
        lint.ui_event(&quiet(), &event("lang:rs", json!(false)));
        std::fs::write(out, serde_json::to_string(&lint.page().view()).unwrap()).unwrap();
    }

    #[test]
    fn a_fix_says_nothing_when_nothing_changes() {
        let lint = Lint::new();
        let params = FixParams {
            path: PathBuf::from("/tmp/none/a.json"),
            text: "{}".into(),
            dirty: false,
            trusted: false,
            level: ardoise_plugin::lint::Level::All,
            source: None,
        };
        let fixed = lint.fix_file(&params);
        assert_eq!(fixed.text, None);
        assert!(fixed.language_server);
    }

    #[test]
    fn the_project_file_turns_a_language_on_or_off_over_the_preferences() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".ardoise")).unwrap();
        let file = dir.path().join("a.py");
        let mut lint = Lint::new();
        lint.settings.languages.remove("py");
        assert!(lint.plan(&file, true).is_none(), "off in the Preferences");
        std::fs::write(
            dir.path().join(".ardoise/project.json"),
            r#"{"lint":{"py":{"enabled":true}}}"#,
        )
        .unwrap();
        assert!(lint.plan(&file, true).is_some(), "on for the project");
        lint.settings.languages.insert("py".into());
        std::fs::write(
            dir.path().join(".ardoise/project.json"),
            r#"{"lint":{"py":{"enabled":false}}}"#,
        )
        .unwrap();
        assert!(lint.plan(&file, true).is_none(), "off for the project");
    }
}
