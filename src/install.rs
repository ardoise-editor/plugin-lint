//! The linters the plugin can install itself, in a folder of its own: npm
//! ones with `npm`, Python ones in an environment of their own (uv, pipx or
//! venv). The programs are linked in `<data>/tools/bin`, which is looked in
//! after the project and the system.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// How long an install may take.
const TIMEOUT: Duration = Duration::from_secs(600);

/// How a tool is installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Installer {
    /// `npm install -g --prefix`, the package.
    Npm(&'static str),
    /// A Python program, in an environment of its own.
    Python(&'static str),
}

/// What installs a tool, when something can.
pub fn installer(tool: &str) -> Option<Installer> {
    Some(match tool {
        "eslint" => Installer::Npm("eslint@9"),
        "stylelint" => Installer::Npm("stylelint@16"),
        "markdownlint" => Installer::Npm("markdownlint-cli@0.43"),
        "ruff" => Installer::Python("ruff"),
        "flake8" => Installer::Python("flake8"),
        "pycodestyle" => Installer::Python("pycodestyle"),
        "pylint" => Installer::Python("pylint"),
        "mypy" => Installer::Python("mypy"),
        "yamllint" => Installer::Python("yamllint"),
        "sqlfluff" => Installer::Python("sqlfluff"),
        _ => return None,
    })
}

static MANAGED: OnceLock<PathBuf> = OnceLock::new();

/// Where the plugin installs: its data folder.
pub fn set_data_dir(dir: &Path) {
    let _ = MANAGED.set(dir.join("tools"));
}

fn root() -> Option<&'static Path> {
    MANAGED.get().map(PathBuf::as_path)
}

/// The program of the plugin's own install, if it made one.
pub fn managed(program: &str) -> Option<PathBuf> {
    let path = root()?.join("bin").join(program);
    path.is_file().then_some(path)
}

/// Installs a tool: what the tool said when it did not work.
pub fn run(tool: &str, installer: Installer, root: &Path) -> Result<(), String> {
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
    match installer {
        Installer::Npm(package) => {
            let mut command = program("npm")?;
            command
                .args(["install", "-g", "--ignore-scripts", "--prefix"])
                .arg(root)
                .arg(package);
            wait(&mut command)
        }
        Installer::Python(name) => python(tool, name, root, &bin),
    }
}

/// A Python program in an environment of its own, linked into `bin`.
fn python(tool: &str, name: &str, root: &Path, bin: &Path) -> Result<(), String> {
    if let Some(uv) = crate::sys::find_executable("uv") {
        let mut command = Command::new(uv);
        command
            .args(["tool", "install", "--force", name])
            .env("UV_TOOL_DIR", root.join("python"))
            .env("UV_TOOL_BIN_DIR", bin);
        return wait(&mut command);
    }
    if let Some(pipx) = crate::sys::find_executable("pipx") {
        let mut command = Command::new(pipx);
        command
            .args(["install", "--force", name])
            .env("PIPX_HOME", root.join("python").join("pipx"))
            .env("PIPX_BIN_DIR", bin);
        return wait(&mut command);
    }
    let environment = root.join("python").join(name);
    let mut create = program("python3")?;
    create.args(["-m", "venv"]).arg(&environment);
    if let Err(error) = wait(&mut create) {
        // What it leaves half made would pass for one.
        let _ = std::fs::remove_dir_all(&environment);
        return Err(error);
    }
    let mut add = Command::new(environment.join("bin").join("pip"));
    add.args(["install", name]);
    wait(&mut add)?;
    let made = environment.join("bin").join(tool);
    let at = bin.join(tool);
    let _ = std::fs::remove_file(&at);
    #[cfg(unix)]
    return std::os::unix::fs::symlink(&made, &at).map_err(|e| e.to_string());
    #[cfg(not(unix))]
    return std::fs::copy(&made, &at)
        .map(|_| ())
        .map_err(|e| e.to_string());
}

/// A command for an installer program, or why it can't run.
fn program(name: &str) -> Result<Command, String> {
    crate::sys::find_executable(name)
        .map(Command::new)
        .ok_or_else(|| format!("{name} is not installed"))
}

/// Runs a command to its end: what it printed on its error output when it
/// failed.
fn wait(command: &mut Command) -> Result<(), String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let started = Instant::now();
    loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) => {
                let mut said = String::new();
                if let Some(mut err) = child.stderr.take() {
                    use std::io::Read;
                    let _ = err.read_to_string(&mut said);
                }
                return if status.success() {
                    Ok(())
                } else {
                    Err(tail(&said))
                };
            }
            None if started.elapsed() > TIMEOUT => {
                let _ = child.kill();
                return Err("timeout".into());
            }
            None => std::thread::sleep(Duration::from_millis(200)),
        }
    }
}

/// The last lines of what a tool said.
fn tail(said: &str) -> String {
    let lines: Vec<&str> = said.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(3)..].join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tools_that_can_be_installed_are_known_ones() {
        for id in [
            "eslint",
            "stylelint",
            "markdownlint",
            "ruff",
            "flake8",
            "pycodestyle",
            "pylint",
            "mypy",
            "yamllint",
            "sqlfluff",
        ] {
            assert!(installer(id).is_some(), "{id}");
            assert!(crate::tools::tool_by_id(id).is_some(), "{id}");
        }
        assert_eq!(installer("shellcheck"), None);
    }

    #[test]
    fn the_end_of_what_a_tool_said_is_kept() {
        assert_eq!(tail("a\n\nb\nc\nd\n"), "b c d");
        assert_eq!(tail(""), "");
    }

    #[test]
    fn nothing_is_managed_before_something_is_installed() {
        assert_eq!(managed("no-such-program-here"), None);
    }
}
