#[cfg(any(windows, test))]
use super::{
    catalog::Install,
    model::{Choice, Settings},
};
use serde::Serialize;
#[cfg(any(windows, test))]
use std::path::Path;

#[derive(Serialize, specta::Type)]
pub struct GameCard {
    pub name: String,
    pub root: Option<String>,
    pub path: Option<String>,
    pub direct: bool,
    pub ignored: bool,
    pub available: bool,
    pub artwork: bool,
}

#[derive(Serialize, specta::Type)]
pub struct GameLibrary {
    pub prompts: bool,
    pub games: Vec<GameCard>,
}

#[cfg(any(windows, test))]
fn card(install: Option<&Install>, path: Option<&str>, choice: Choice) -> GameCard {
    let name = install.map(|i| i.name.clone()).unwrap_or_else(|| {
        path.unwrap_or_default()
            .rsplit('\\')
            .next()
            .unwrap_or_default()
            .rsplit_once('.')
            .map_or_else(String::new, |(stem, _)| stem.to_owned())
    });
    GameCard {
        name,
        root: install.map(|i| i.root.to_string_lossy().into_owned()),
        path: path.map(str::to_owned),
        direct: choice == Choice::Direct,
        ignored: choice == Choice::Ignore,
        available: path.is_some_and(|p| Path::new(p).is_file()),
        artwork: install.is_some_and(|i| i.cover.is_some()),
    }
}

#[cfg(any(windows, test))]
pub fn cards(installs: &[Install], settings: &Settings) -> Vec<GameCard> {
    let mut result = Vec::new();
    let mut assigned = vec![false; installs.len()];
    for entry in &settings.entries {
        let install = installs
            .iter()
            .enumerate()
            .find(|(_, i)| i.matches(Path::new(&entry.path)));
        if let Some((index, _)) = install {
            assigned[index] = true;
        }
        result.push(card(install.map(|(_, i)| i), Some(&entry.path), entry.choice));
    }
    for (i, item) in installs.iter().enumerate() {
        if assigned[i] {
            continue;
        }
        let path = item.exe.as_deref().filter(|p| item.matches(p)).and_then(Path::to_str);
        result.push(card(Some(item), path, Choice::Ask));
    }
    result.sort_by_key(|game| game.name.to_lowercase());
    result
}

#[cfg(any(windows, test))]
pub fn prompt_labels() -> (String, String, String, String) {
    (
        clash_verge_i18n::t!("notifications.gameDetected.question").into_owned(),
        clash_verge_i18n::t!("notifications.gameDetected.bypass").into_owned(),
        clash_verge_i18n::t!("notifications.gameDetected.later").into_owned(),
        clash_verge_i18n::t!("notifications.gameDetected.ignore").into_owned(),
    )
}

#[cfg(any(windows, test))]
pub fn toast_xml(name: &str, exe: &str) -> String {
    let (question, direct, later, ignore) = prompt_labels();
    let escape = |text: &str| {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    let [question, direct, later, ignore] = [question, direct, later, ignore].map(|text| escape(&text));
    let name = escape(name);
    let exe = escape(exe);
    format!(
        r#"<toast><visual><binding template="ToastGeneric"><text>{name}</text><text>{question}</text><text>{exe}</text></binding></visual><actions>
        <action content="{direct}" arguments="direct"/>
        <action content="{later}" arguments="later"/>
        <action content="{ignore}" arguments="ignore"/>
        </actions></toast>"#
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stored_exceptions_stay_visible_after_uninstall() {
        let mut settings = Settings::default();
        settings.set(r"C:\Games\Demo.exe", Choice::Direct);
        let cards = cards(&[], &settings);
        assert_eq!(cards.len(), 1);
        assert!(cards[0].direct);
        assert!(!cards[0].available);
    }

    #[test]
    fn unbound_steam_game_becomes_one_card_after_selection() {
        let installs = [Install {
            name: "Action".into(),
            root: "games/action".into(),
            exe: None,
            cover: None,
        }];
        let mut settings = Settings::default();
        assert!(cards(&installs, &settings)[0].path.is_none());
        settings.set("games/action/game.exe", Choice::Ignore);
        let result = cards(&installs, &settings);
        assert_eq!(result.len(), 1);
        assert!(result[0].ignored);
        assert_eq!(result[0].name, "Action");
    }
    #[test]
    fn escape_manifest_text_in_toasts() {
        let xml = toast_xml("A & B <test>", "game.exe");
        assert!(xml.contains("A &amp; B &lt;test&gt;"));
        assert!(xml.contains("arguments=\"direct\""));
        assert!(!xml.contains("notifications.gameDetected."));
    }
}
