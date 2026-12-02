//! The texts of the plugin, in English and French.

/// The text of `key` in the language of the editor.
pub fn t(french: bool, key: &str) -> &'static str {
    let (en, fr) = match key {
        "intro" => (
            "Each language uses the linters it finds ready in the project. Turn Automatic off to choose them, and give the path of a program that is not found by itself.",
            "Chaque langage utilise les linters qu'il trouve prêts dans le projet. Désactivez Automatique pour les choisir, et indiquez le chemin d'un programme qui n'est pas trouvé tout seul.",
        ),
        "automatic" => ("Automatic", "Automatique"),
        "manual" => ("Manual", "Manuel"),
        "disabled" => ("Off", "Désactivé"),
        "enabled" => ("Enabled", "Activé"),
        "filter" => ("Filter the languages…", "Filtrer les langages…"),
        "mode" => ("How the linters are chosen", "Comment les linters sont choisis"),
        "auto_help" => (
            "The linters found ready in the project are used. Nothing to set here.",
            "Les linters trouvés prêts dans le projet sont utilisés. Rien à régler ici.",
        ),
        "auto_none" => (
            "No linter of this language is ready yet.",
            "Aucun linter de ce langage n'est prêt pour l'instant.",
        ),
        "switch_manual" => (
            "To choose the linters or give the path of a program, switch to Manual.",
            "Pour choisir les linters ou donner le chemin d'un programme, passez en Manuel.",
        ),
        "missing_warning" => (
            "is not installed: install it, or give its path.",
            "n'est pas installé : installez-le, ou donnez son chemin.",
        ),
        "no_language" => ("No language matches.", "Aucun langage ne correspond."),
        "language_server" => ("Language server", "Serveur de langage"),
        "ready" => ("ready", "prêt"),
        "no_config" => (
            "installed, no configuration in the project",
            "installé, aucune configuration dans le projet",
        ),
        "missing" => ("not installed", "non installé"),
        "path" => (
            "Path of the program (found by itself if empty)",
            "Chemin du programme (trouvé tout seul si vide)",
        ),
        "saved" => ("Lint settings saved", "Réglages du lint enregistrés"),
        "not_saved" => (
            "The lint settings could not be saved",
            "Les réglages du lint n'ont pas pu être enregistrés",
        ),
        _ => ("", ""),
    };
    if french {
        fr
    } else {
        en
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_exists_in_both_languages() {
        for key in [
            "intro",
            "automatic",
            "manual",
            "disabled",
            "enabled",
            "filter",
            "mode",
            "auto_help",
            "auto_none",
            "switch_manual",
            "missing_warning",
            "no_language",
            "language_server",
            "ready",
            "no_config",
            "missing",
            "path",
            "saved",
            "not_saved",
        ] {
            assert!(
                !t(false, key).is_empty() && !t(true, key).is_empty(),
                "{key}"
            );
        }
    }
}
