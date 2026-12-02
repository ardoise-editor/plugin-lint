//! The page of the settings: the languages in a list, and for the one chosen
//! what the linters of it are.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use ardoise_plugin::ui::*;

use crate::install;
use crate::settings::Settings;
use crate::text::t;
use crate::tools::{self, Availability, Group, GROUPS, LSP};

/// What the page shows and what it needs to draw itself again when an
/// install ends (from a thread of its own).
#[derive(Debug, Clone)]
pub struct Page {
    /// What is changed, kept or not.
    pub draft: Settings,
    /// The language whose detail is shown, and what the list is filtered by.
    pub selected: String,
    pub filter: String,
    /// Where the tools are looked for from.
    pub near: PathBuf,
    pub french: bool,
    /// The tools being installed, and why one did not install.
    pub installing: HashSet<String>,
    pub failed: BTreeMap<String, String>,
}

impl Page {
    pub fn new() -> Self {
        Page {
            draft: Settings::default(),
            selected: GROUPS.first().map(|g| g.id.to_string()).unwrap_or_default(),
            filter: String::new(),
            near: PathBuf::from("/"),
            french: false,
            installing: HashSet::new(),
            failed: BTreeMap::new(),
        }
    }

    fn t(&self, key: &str) -> &'static str {
        t(self.french, key)
    }

    /// How a language is chosen: its pill in the list.
    fn state(&self, group: &Group) -> (&'static str, Tone) {
        if !self.draft.languages.contains(group.id) {
            (self.t("disabled"), Tone::Quiet)
        } else if self.draft.tools.contains_key(group.id) {
            (self.t("manual"), Tone::Accent)
        } else {
            (self.t("auto_short"), Tone::Quiet)
        }
    }

    /// How many languages are looked at, and how many of those by themselves.
    fn counts(&self) -> (usize, usize) {
        let on = GROUPS
            .iter()
            .filter(|g| self.draft.languages.contains(g.id))
            .count();
        let auto = GROUPS
            .iter()
            .filter(|g| self.draft.languages.contains(g.id) && !self.draft.tools.contains_key(g.id))
            .count();
        (on, auto)
    }

    /// The title of a block, with its “?”.
    fn caption(&self, key: &str, help_key: &str) -> Node {
        row([
            text(self.t(key)).style(TextStyle::Caption),
            help(self.t(key), self.t(help_key)),
        ])
        .spacing(8.0)
    }

    /// The page: a title and a count, the languages and the detail of one.
    pub fn view(&self) -> Node {
        let (on, auto) = self.counts();
        let head = row([
            text(self.t("by_language")).style(TextStyle::Bold),
            help(self.t("by_language"), self.t("by_language_help")),
            Node::Fill,
            text(format!(
                "{} {} · {} {}",
                on,
                self.t("languages"),
                auto,
                self.t("in_auto")
            ))
            .style(TextStyle::Muted),
        ])
        .spacing(8.0);
        let needle = self.filter.trim().to_lowercase();
        let items: Vec<Item> = GROUPS
            .iter()
            .filter(|g| needle.is_empty() || g.name.to_lowercase().contains(&needle))
            .map(|g| {
                let (word, tone) = self.state(g);
                let row = item(g.id, g.name).badge(word, tone);
                if self.draft.languages.contains(g.id) {
                    row
                } else {
                    row.dimmed()
                }
            })
            .collect();
        let mut left = vec![input("filter", self.filter.clone(), self.t("filter"))];
        if items.is_empty() {
            left.push(text(self.t("no_language")).style(TextStyle::Muted));
        } else {
            left.push(list("group", items).selected(self.selected.clone()));
        }
        let left = column([card(left).spacing(8.0)]).width(260.0);
        let detail = GROUPS
            .iter()
            .find(|g| g.id == self.selected)
            .map(|g| self.detail(g))
            .unwrap_or_else(|| space(0.0));
        column([head, row([left, detail]).spacing(14.0).top()]).spacing(10.0)
    }

    /// What is chosen for a language.
    fn detail(&self, group: &Group) -> Node {
        let s = &self.draft;
        let on = s.languages.contains(group.id);
        let mut rows = vec![row([
            text(group.name).style(TextStyle::Heading),
            help(group.name, self.t("language_help")),
            Node::Fill,
            text(self.t("enabled")).style(TextStyle::Muted),
            switch(format!("lang:{}", group.id), on),
        ])
        .spacing(8.0)];
        if !on {
            return card(rows).spacing(12.0);
        }
        let by_hand = s.tools.get(group.id);
        rows.push(self.caption("detection", "detection_help"));
        rows.push(
            radios(
                format!("mode:{}", group.id),
                [
                    item("auto", self.t("automatic")).detail(self.t("auto_desc")),
                    item("manual", self.t("manual")).detail(self.t("manual_desc")),
                ],
            )
            .selected(if by_hand.is_some() { "manual" } else { "auto" }),
        );
        match by_hand {
            None => self.found(group, &mut rows),
            Some(chosen) => self.by_hand(group, chosen, &mut rows),
        }
        card(rows).spacing(12.0)
    }

    /// Automatic: the tools found, to read only.
    fn found(&self, group: &Group, rows: &mut Vec<Node>) {
        rows.push(self.caption("detected", "detected_help"));
        let mut lines: Vec<Node> = Vec::new();
        for tool in group.tools.iter().filter_map(|id| tools::tool_by_id(id)) {
            if !tool.auto {
                continue;
            }
            // The page shows what the project has: the programs of its own
            // (`node_modules/.bin`…) count, trusted folder or not. Running
            // them stays the editor's to allow.
            let found = match tools::availability(tool, &self.near, None, true) {
                Availability::Ready(path) | Availability::NoConfig(path) => Some(path),
                Availability::NoProgram => None,
            };
            if !lines.is_empty() {
                lines.push(separator());
            }
            let mut line = vec![
                switch(format!("seen:{}", tool.id), found.is_some()).disabled(),
                text(tool.name).style(TextStyle::Bold),
                match found {
                    Some(_) => badge(self.t("found"), Tone::Good),
                    None => badge(self.t("absent"), Tone::Quiet),
                },
            ];
            if found.is_none() && tool.program.is_empty() {
                line.pop();
            }
            lines.push(column([
                row(line).spacing(10.0),
                text(match &found {
                    Some(path) => where_and_version(path),
                    None => self.t("not_found").to_string(),
                })
                .style(if found.is_some() {
                    TextStyle::Mono
                } else {
                    TextStyle::Muted
                }),
            ]));
        }
        // A language with no tool of its own is left to its server.
        if lines.is_empty() {
            lines.push(text(self.t("auto_none")).style(TextStyle::Muted));
        }
        rows.push(card(lines).spacing(10.0));
        rows.push(notice(self.t("switch_manual"), Tone::Quiet));
    }

    /// Manual: each tool, with its path and what installs it.
    fn by_hand(&self, group: &Group, chosen: &[String], rows: &mut Vec<Node>) {
        let s = &self.draft;
        rows.push(self.caption("tools", "tools_help"));
        let has = |id: &str| chosen.iter().any(|c| c == id);
        let mut lines: Vec<Node> = Vec::new();
        let mut warnings: Vec<Node> = Vec::new();
        for tool in group.tools.iter().filter_map(|id| tools::tool_by_id(id)) {
            if !lines.is_empty() {
                lines.push(separator());
            }
            let typed = s.programs.get(tool.id).cloned().unwrap_or_default();
            let chosen_path = s.programs.get(tool.id).map(String::as_str);
            let availability = tools::availability(tool, &self.near, chosen_path, true);
            let (word, tone) = match availability {
                Availability::Ready(_) => (self.t("installed"), Tone::Good),
                Availability::NoConfig(_) => (self.t("installed_no_config"), Tone::Good),
                Availability::NoProgram => (self.t("not_installed"), Tone::Warn),
            };
            let missing = availability == Availability::NoProgram;
            let mut head = vec![
                switch(format!("tool:{}:{}", group.id, tool.id), has(tool.id)),
                text(tool.name).style(TextStyle::Bold),
                badge(word, tone),
                Node::Fill,
            ];
            if missing {
                head.push(self.install_button(tool.id));
            }
            let mut block = vec![row(head).spacing(10.0)];
            if let Some(error) = self.failed.get(tool.id) {
                block.push(text(error.as_str()).style(TextStyle::Error));
            }
            if !tool.program.is_empty() {
                let found = tools::program_path(tool, &self.near, None, true)
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| self.t("path").to_string());
                block.push(
                    row([
                        input(format!("program:{}", tool.id), typed, found),
                        button(self.t("browse"), format!("browse:{}", tool.id)).icon("folder-open"),
                    ])
                    .spacing(8.0),
                );
            }
            // What more can be given to the tool: arguments, and a
            // configuration file when it takes one.
            let args = s.args.get(tool.id).cloned().unwrap_or_default();
            block.push(input(
                format!("args:{}", tool.id),
                args,
                self.t("args_hint"),
            ));
            if tools::takes_config(tool.id) {
                let config = s.configs.get(tool.id).cloned().unwrap_or_default();
                block.push(
                    input(format!("config:{}", tool.id), config, self.t("config_hint"))
                        .browse(format!("browseconfig:{}", tool.id)),
                );
            }
            lines.push(column(block).spacing(8.0));
            if missing && has(tool.id) {
                warnings.push(notice(
                    format!(
                        "{} {} {}.",
                        tool.name,
                        self.t("missing_warning"),
                        group.name
                    ),
                    Tone::Warn,
                ));
            }
        }
        // The language server of the language.
        lines.push(separator());
        lines.push(
            column([
                row([
                    switch(format!("tool:{}:{LSP}", group.id), has(LSP)),
                    text(self.t("language_server")).style(TextStyle::Bold),
                    badge(
                        if has(LSP) {
                            self.t("active")
                        } else {
                            self.t("inactive")
                        },
                        if has(LSP) { Tone::Good } else { Tone::Quiet },
                    ),
                ])
                .spacing(10.0),
                text(self.t("lsp_hint")).style(TextStyle::Muted),
            ])
            .spacing(8.0),
        );
        rows.push(card(lines).spacing(10.0));
        rows.extend(warnings);
    }

    /// Install: a button, or what goes on, or why it did not work.
    fn install_button(&self, tool: &str) -> Node {
        if self.installing.contains(tool) {
            return text(self.t("installing")).style(TextStyle::Muted);
        }
        match install::installer(tool) {
            Some(_) => button(self.t("install"), format!("install:{tool}"))
                .icon("download")
                .with_label()
                .button_style(ButtonStyle::Accent),
            None => text(self.t("install_by_hand")).style(TextStyle::Muted),
        }
    }
}

/// Where a program is, and its version when it tells it.
fn where_and_version(path: &Path) -> String {
    match version_of(path) {
        Some(version) => format!("{} · {version}", path.display()),
        None => path.display().to_string(),
    }
}

static VERSIONS: Mutex<Option<HashMap<PathBuf, Option<String>>>> = Mutex::new(None);

/// The version a program says (`--version`), asked once.
fn version_of(path: &Path) -> Option<String> {
    if path.as_os_str().is_empty() {
        return None;
    }
    if let Ok(known) = VERSIONS.lock() {
        if let Some(said) = known.as_ref().and_then(|m| m.get(path)) {
            return said.clone();
        }
    }
    let said = ask_version(path);
    if let Ok(mut known) = VERSIONS.lock() {
        known
            .get_or_insert_with(HashMap::new)
            .insert(path.to_path_buf(), said.clone());
    }
    said
}

fn ask_version(path: &Path) -> Option<String> {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    let mut child = Command::new(path)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let started = Instant::now();
    loop {
        match child.try_wait().ok()? {
            Some(status) if status.success() => break,
            Some(_) => return None,
            None if started.elapsed() > Duration::from_millis(1500) => {
                let _ = child.kill();
                return None;
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    }
    let mut said = String::new();
    use std::io::Read;
    child.stdout.take()?.read_to_string(&mut said).ok()?;
    let line = said.lines().next()?.trim();
    // `ruff 0.6.9`, `v9.1.0`, `Version 1.2`: the number is what is kept.
    let start = line.find(|c: char| c.is_ascii_digit())?;
    let version: String = line[start..]
        .chars()
        .take_while(|c| !c.is_whitespace())
        .collect();
    Some(format!("v{version}"))
}

#[cfg(test)]
mod local_tests {
    use super::*;

    #[test]
    fn a_program_of_the_project_is_shown_as_found_on_the_page() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("node_modules/.bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("eslint"), "#!/bin/sh\n").unwrap();
        std::fs::write(dir.path().join("eslint.config.js"), "export default [];\n").unwrap();
        let mut page = Page::new();
        page.selected = "js".into();
        page.near = dir.path().join("apps/api/src/index.ts");
        let shown = serde_json::to_string(&page.view()).unwrap();
        assert!(
            shown.contains(&bin.join("eslint").display().to_string()),
            "the path found is shown: {shown}"
        );
        assert!(!shown.contains(page.t("absent")), "not shown as missing");
    }
}
