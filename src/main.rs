//! The Lint plugin of Ardoise: the problems that linters (ESLint, ruff,
//! ShellCheck, Clippy…) find in a file, with their fixes. The editor shows
//! them, with those of its language servers.

mod parse;
mod run;
mod settings;
mod sys;
mod text;
mod tools;

use std::path::{Path, PathBuf};

use ardoise_plugin::lint::{FixParams, FixResult, LintParams, LintResult};
use ardoise_plugin::protocol::{InitializeParams, Settings as EditorSettings, UiEvent};
use ardoise_plugin::ui::*;
use ardoise_plugin::{run, Host, Plugin};

use settings::Settings;
use text::t;
use tools::{Availability, GROUPS, LSP};

/// The panel of its settings, in Preferences › Plugins.
const SETTINGS: &str = "settings";

struct Lint {
    /// What was kept: what the linting follows.
    settings: Settings,
    /// What the panel shows and changes. With an editor that keeps the
    /// changes waiting, it is kept in `settings` on Apply only.
    draft: Settings,
    /// The editor keeps the changes of the settings waiting for Apply.
    waits: bool,
    /// The language whose detail is shown, and what the list is filtered by.
    selected: String,
    filter: String,
    data_dir: PathBuf,
    /// Where the availability of the tools is shown for.
    near: PathBuf,
    french: bool,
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
            draft: Settings::default(),
            waits: false,
            selected: GROUPS.first().map(|g| g.id.to_string()).unwrap_or_default(),
            filter: String::new(),
            data_dir: PathBuf::new(),
            near: PathBuf::from("/"),
            french: false,
            runtime: tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("a runtime"),
        }
    }

    /// The tools to run on a file and whether the language server is wanted
    /// (nothing for a language that is off).
    fn plan(&self, path: &Path, trusted: bool) -> Option<tools::Plan> {
        let ext = ext_of(path);
        let group = tools::group_of(&ext)?;
        if !self.settings.languages.contains(group.id) {
            return None;
        }
        let manual = self.settings.tools.get(group.id).map(Vec::as_slice);
        Some(tools::plan(
            path,
            &ext,
            manual,
            &self.settings.programs,
            trusted,
        ))
    }

    fn lint_file(&self, params: &LintParams) -> LintResult {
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

    fn state_of(&self, availability: Availability) -> &'static str {
        match availability {
            Availability::Ready(_) => t(self.french, "ready"),
            Availability::NoConfig(_) => t(self.french, "no_config"),
            Availability::NoProgram => t(self.french, "missing"),
        }
    }

    /// The language of the list: its name and how its linters are chosen.
    fn list_item(&self, group: &tools::Group) -> Item {
        let s = &self.draft;
        let state = if !s.languages.contains(group.id) {
            t(self.french, "disabled")
        } else if s.tools.contains_key(group.id) {
            t(self.french, "manual")
        } else {
            t(self.french, "automatic")
        };
        Item {
            id: group.id.to_string(),
            label: group.name.to_string(),
            detail: Some(state.to_string()),
            icon: None,
        }
    }

    /// The settings page: the languages in a list, and for the one chosen
    /// whether it is looked at, how its linters are chosen, and them.
    fn view(&self) -> Node {
        let needle = self.filter.trim().to_lowercase();
        let items: Vec<Item> = GROUPS
            .iter()
            .filter(|g| needle.is_empty() || g.name.to_lowercase().contains(&needle))
            .map(|g| self.list_item(g))
            .collect();
        let mut left = vec![input(
            "filter",
            self.filter.clone(),
            t(self.french, "filter"),
        )];
        if items.is_empty() {
            left.push(text(t(self.french, "no_language")).style(TextStyle::Muted));
        } else {
            left.push(list("group", items).selected(self.selected.clone()));
        }
        let left = column(left).spacing(8.0).width(280.0);
        let detail = GROUPS
            .iter()
            .find(|g| g.id == self.selected)
            .map(|g| self.detail(g))
            .unwrap_or_else(|| space(0.0));
        row([left, detail]).spacing(24.0).top()
    }

    /// What is chosen for a language.
    fn detail(&self, group: &tools::Group) -> Node {
        let s = &self.draft;
        let on = s.languages.contains(group.id);
        let mut rows = vec![
            text(group.name).style(TextStyle::Heading),
            checkbox(format!("lang:{}", group.id), t(self.french, "enabled"), on),
        ];
        if !on {
            return column(rows).spacing(10.0);
        }
        let by_hand = s.tools.get(group.id);
        rows.push(text(t(self.french, "mode")).style(TextStyle::Muted));
        rows.push(
            tiles(
                format!("mode:{}", group.id),
                [
                    Item {
                        id: "auto".into(),
                        label: t(self.french, "automatic").into(),
                        detail: None,
                        icon: None,
                    },
                    Item {
                        id: "manual".into(),
                        label: t(self.french, "manual").into(),
                        detail: None,
                        icon: None,
                    },
                ],
            )
            .selected(if by_hand.is_some() { "manual" } else { "auto" }),
        );
        let Some(chosen) = by_hand else {
            rows.extend(self.found_tools(group));
            return column(rows).spacing(10.0);
        };
        let has = |id: &str| chosen.iter().any(|c| c == id);
        for tool in group.tools.iter().filter_map(|id| tools::tool_by_id(id)) {
            let typed = s.programs.get(tool.id).cloned().unwrap_or_default();
            let chosen_path = s.programs.get(tool.id).map(String::as_str);
            let availability = tools::availability(tool, &self.near, chosen_path, false);
            let state = self.state_of(availability.clone());
            let mut line = vec![
                checkbox(
                    format!("tool:{}:{}", group.id, tool.id),
                    tool.name,
                    has(tool.id),
                ),
                text(state).style(TextStyle::Muted),
            ];
            if !tool.program.is_empty() {
                let found = tools::program_path(tool, &self.near, None, false)
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| t(self.french, "path").to_string());
                line.push(input(format!("program:{}", tool.id), typed, found));
            }
            rows.push(row(line).spacing(16.0));
            if has(tool.id) && availability == Availability::NoProgram {
                rows.push(
                    text(format!(
                        "{} {}",
                        tool.name,
                        t(self.french, "missing_warning")
                    ))
                    .style(TextStyle::Muted),
                );
            }
        }
        rows.push(checkbox(
            format!("tool:{}:{LSP}", group.id),
            t(self.french, "language_server"),
            has(LSP),
        ));
        column(rows).spacing(10.0)
    }

    /// In Automatic: the tools found, and where, to read only.
    fn found_tools(&self, group: &tools::Group) -> Vec<Node> {
        let mut rows = vec![text(t(self.french, "auto_help")).style(TextStyle::Muted)];
        let mut any = false;
        for tool in group.tools.iter().filter_map(|id| tools::tool_by_id(id)) {
            if let Availability::Ready(path) | Availability::NoConfig(path) =
                tools::availability(tool, &self.near, None, false)
            {
                any = true;
                rows.push(row([
                    text(tool.name),
                    text(path.display().to_string()).style(TextStyle::Muted),
                ]));
            }
        }
        if !any {
            rows.push(text(t(self.french, "auto_none")).style(TextStyle::Muted));
        }
        rows.push(text(t(self.french, "switch_manual")).style(TextStyle::Muted));
        rows
    }

    /// Applies what was done on the settings page; `false` if it was not
    /// one of its controls.
    fn apply(&mut self, event: &UiEvent) -> bool {
        let parts: Vec<&str> = event.action.splitn(3, ':').collect();
        let checked = event.checked().unwrap_or(false);
        let known_group = |g: &str| GROUPS.iter().any(|x| x.id == g);
        match parts.as_slice() {
            ["filter"] => self.filter = event.text().unwrap_or_default().to_string(),
            ["group"] => match event.text() {
                Some(group) if known_group(group) => self.selected = group.to_string(),
                _ => return false,
            },
            ["lang", group] if known_group(group) => self.draft.set_language(group, checked),
            ["mode", group] if known_group(group) => {
                self.draft.set_auto(group, event.text() != Some("manual"))
            }
            ["tool", group, tool] if known_group(group) => {
                self.draft.set_tool(group, tool, checked)
            }
            ["program", tool] if tools::tool_by_id(tool).is_some() => self
                .draft
                .set_program(tool, event.text().unwrap_or_default()),
            _ => return false,
        }
        true
    }

    /// What is changed and not kept yet.
    fn pending(&self) -> usize {
        self.settings.changes(&self.draft)
    }

    /// Keeps the draft.
    fn keep(&mut self, host: &Host) {
        self.settings = self.draft.clone();
        if self.settings.save(&self.data_dir).is_err() {
            host.error(t(self.french, "not_saved"));
        }
    }

    fn tell_pending(&self, host: &Host) {
        host.settings_pending(SETTINGS, self.pending());
    }
}

impl Plugin for Lint {
    fn initialize(&mut self, _: &Host, params: &InitializeParams) {
        self.data_dir = params.data_dir.clone();
        self.settings = Settings::load(&self.data_dir);
        self.draft = self.settings.clone();
        self.french = params.settings.locale.starts_with("fr");
        if let Some(dir) = params.workspace.first() {
            // A file in it: the tools are looked for from there up.
            self.near = dir.join("_");
        }
    }

    fn panel_opened(&mut self, host: &Host, panel: &str) {
        if panel == SETTINGS {
            host.render(SETTINGS, self.view());
        }
    }

    fn ui_event(&mut self, host: &Host, event: &UiEvent) {
        if event.panel != SETTINGS || !self.apply(event) {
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
            host.render(SETTINGS, self.view());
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
        host.render(SETTINGS, self.view());
    }

    fn settings_cancel(&mut self, host: &Host, panel: &str) {
        if panel != SETTINGS {
            return;
        }
        self.draft = self.settings.clone();
        self.tell_pending(host);
        host.render(SETTINGS, self.view());
    }

    fn settings_reset(&mut self, host: &Host, panel: &str) {
        if panel != SETTINGS {
            return;
        }
        self.draft = Settings::default();
        self.tell_pending(host);
        host.render(SETTINGS, self.view());
    }

    fn settings_changed(&mut self, host: &Host, settings: &EditorSettings) {
        self.french = settings.locale.starts_with("fr");
        host.render(SETTINGS, self.view());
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
        lint.settings = lint.draft.clone();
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
        assert_eq!(lint.draft.programs["mypy"], "/opt/mypy");
        assert!(lint.draft.tools["py"].contains(&"mypy".to_string()));
        assert!(!lint.apply(&event("tool:nothing:x", json!(true))));
        assert!(!lint.apply(&event("group", json!("nothing"))));
        assert!(!lint.apply(&event("other", json!(true))));
        // The page shows the tools of a language chosen by hand.
        let page = serde_json::to_string(&lint.view()).unwrap();
        assert!(page.contains("tool:py:mypy") && page.contains("program:mypy"));
        assert!(!page.contains("tool:js:eslint"));
    }

    fn quiet() -> Host {
        Host::to_writer(std::io::sink())
    }

    #[test]
    fn the_list_says_how_each_language_is_chosen_and_the_detail_follows_the_choice() {
        let mut lint = Lint::new();
        let page = serde_json::to_string(&lint.view()).unwrap();
        assert!(page.contains("\"group\"") && page.contains("Automatic"));
        // Off: its detail is only the box.
        assert!(lint.apply(&event("lang:py", json!(false))));
        assert!(lint.apply(&event("group", json!("py"))));
        let page = serde_json::to_string(&lint.view()).unwrap();
        assert!(page.contains("lang:py") && !page.contains("mode:py"));
        // On, automatic: what is found, read only, no program field.
        assert!(lint.apply(&event("lang:py", json!(true))));
        let page = serde_json::to_string(&lint.view()).unwrap();
        assert!(page.contains("mode:py") && !page.contains("program:ruff"));
        // The filter keeps the languages that match.
        assert!(lint.apply(&event("group", json!("rs"))));
        assert!(lint.apply(&event("filter", json!("rust"))));
        let page = serde_json::to_string(&lint.view()).unwrap();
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
        assert!(lint.draft.languages.contains("py"));
        // Reset waits like any change, Apply keeps it.
        lint.ui_event(&host, &event("lang:py", json!(false)));
        lint.settings_reset(&host, SETTINGS);
        assert_eq!(lint.draft, Settings::default());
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
        std::fs::write(out, serde_json::to_string(&lint.view()).unwrap()).unwrap();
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
}
