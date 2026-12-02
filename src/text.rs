//! The texts of the plugin, in English and French.

/// The text of `key` in the language of the editor.
pub fn t(french: bool, key: &str) -> &'static str {
    let (en, fr) = match key {
        "auto_short" => (
            "Auto",
            "Auto",
        ),
        "by_language" => (
            "One setting per language",
            "Un réglage par langage",
        ),
        "by_language_help" => (
            "Each language is looked at or not, with the linters it finds by itself or the ones you choose.",
            "Chaque langage est surveillé ou non, avec les linters qu'il trouve tout seul ou ceux que vous choisissez.",
        ),
        "languages" => (
            "languages",
            "langages",
        ),
        "in_auto" => (
            "automatic",
            "en automatique",
        ),
        "language_help" => (
            "Whether this language is checked, and with which linters.",
            "Si ce langage est vérifié, et avec quels linters.",
        ),
        "detection" => (
            "Detection of the tools",
            "Détection des outils",
        ),
        "detection_help" => (
            "Automatic: Ardoise uses the linters it finds in the project. Manual: you name the tools yourself and, if need be, the path of the program.",
            "Automatique : Ardoise utilise les linters qu'il trouve dans le projet. Manuel : vous désignez vous-même les outils et, si besoin, le chemin du programme.",
        ),
        "auto_desc" => (
            "Uses the tools found in the project.",
            "Utilise les outils trouvés dans le projet.",
        ),
        "manual_desc" => (
            "You choose the tools and their paths.",
            "Vous choisissez les outils et leurs chemins.",
        ),
        "detected" => (
            "Tools found",
            "Outils détectés",
        ),
        "detected_help" => (
            "What Ardoise found for this language, and where. It is read only: switch to Manual to change it.",
            "Ce qu'Ardoise a trouvé pour ce langage, et où. C'est en lecture seule : passez en Manuel pour le changer.",
        ),
        "tools" => (
            "Tools",
            "Outils",
        ),
        "tools_help" => (
            "The linters run on the files of this language. Give the path of a program that is not found by itself.",
            "Les linters lancés sur les fichiers de ce langage. Donnez le chemin d'un programme qui n'est pas trouvé tout seul.",
        ),
        "found" => (
            "found",
            "trouvé",
        ),
        "absent" => (
            "absent",
            "absent",
        ),
        "not_found" => (
            "Not found in this project: ignored",
            "Non trouvé dans ce projet : ignoré",
        ),
        "installed" => (
            "installed",
            "installé",
        ),
        "installed_no_config" => (
            "installed, no configuration",
            "installé, sans configuration",
        ),
        "not_installed" => (
            "not installed",
            "non installé",
        ),
        "active" => (
            "active",
            "actif",
        ),
        "inactive" => (
            "off",
            "inactif",
        ),
        "lsp_hint" => (
            "Problems reported by the language server.",
            "Problèmes signalés par le serveur de langage.",
        ),
        "install" => (
            "Install",
            "Installer",
        ),
        "installing" => (
            "Installing…",
            "Installation…",
        ),
        "install_by_hand" => (
            "Install it with your system",
            "À installer avec votre système",
        ),
        "browse" => (
            "Choose the program",
            "Choisir le programme",
        ),
        "missing_warning" => (
            "is not installed: it will not run on the files",
            "n'est pas installé : il ne sera pas lancé sur les fichiers",
        ),
        "args_hint" => (
            "More arguments (--max-warnings=0…)",
            "Arguments en plus (--max-warnings=0…)",
        ),
        "config_hint" => (
            "Configuration file of the tool (empty: the project's own)",
            "Fichier de configuration de l'outil (vide : celui du projet)",
        ),
        "config" => ("Configuration file", "Fichier de configuration"),
        "automatic" => ("Automatic", "Automatique"),
        "manual" => ("Manual", "Manuel"),
        "disabled" => ("Off", "Désactivé"),
        "enabled" => ("Enabled", "Activé"),
        "filter" => ("Filter the languages…", "Filtrer les langages…"),
        "auto_none" => (
            "No linter of this language is ready yet.",
            "Aucun linter de ce langage n'est prêt pour l'instant.",
        ),
        "switch_manual" => (
            "To choose another tool or a path, switch to Manual.",
            "Pour choisir un autre outil ou un chemin, passez en mode Manuel.",
        ),
        "no_language" => ("No language matches.", "Aucun langage ne correspond."),
        "language_server" => ("Language server", "Serveur de langage"),
        "path" => (
            "Path of the program (found by itself if empty)",
            "Chemin du programme (trouvé tout seul si vide)",
        ),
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
            "absent",
            "active",
            "args_hint",
            "config",
            "config_hint",
            "auto_desc",
            "auto_none",
            "auto_short",
            "automatic",
            "browse",
            "by_language",
            "by_language_help",
            "detected",
            "detected_help",
            "detection",
            "detection_help",
            "disabled",
            "enabled",
            "filter",
            "found",
            "in_auto",
            "inactive",
            "install",
            "install_by_hand",
            "installed",
            "installed_no_config",
            "installing",
            "language_help",
            "language_server",
            "languages",
            "lsp_hint",
            "manual",
            "manual_desc",
            "missing_warning",
            "no_language",
            "not_found",
            "not_installed",
            "not_saved",
            "path",
            "switch_manual",
            "tools",
            "tools_help",
        ] {
            assert!(
                !t(false, key).is_empty() && !t(true, key).is_empty(),
                "{key}"
            );
        }
    }
}
