use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Choice {
    Ask,
    Direct,
    Ignore,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Entry {
    pub path: String,
    pub choice: Choice,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Settings {
    pub prompts: bool,
    pub entries: Vec<Entry>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            prompts: true,
            entries: Vec::new(),
        }
    }
}

pub fn valid_exe(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() > 7
        && bytes[0].is_ascii_alphabetic()
        && bytes[1..3] == *b":\\"
        && !path[3..].contains([',', '/', ':', '*', '?', '"', '<', '>', '|'])
        && !path.chars().any(char::is_control)
        && path[3..]
            .split('\\')
            .all(|part| !part.is_empty() && !part.ends_with(['.', ' ']))
        && path.to_ascii_lowercase().ends_with(".exe")
}

impl Settings {
    pub fn choice(&self, path: &str) -> Choice {
        self.entries
            .iter()
            .find(|e| e.path.to_lowercase() == path.to_lowercase())
            .map_or(Choice::Ask, |e| e.choice)
    }

    pub fn set(&mut self, path: &str, choice: Choice) {
        if let Some(entry) = self
            .entries
            .iter_mut()
            .find(|e| e.path.to_lowercase() == path.to_lowercase())
        {
            entry.choice = choice;
        } else {
            self.entries.push(Entry {
                path: path.to_owned(),
                choice,
            });
        }
    }

    pub fn rules(&self) -> Vec<String> {
        self.entries
            .iter()
            .filter(|e| e.choice == Choice::Direct && valid_exe(&e.path))
            .map(|e| format!("PROCESS-PATH,{},DIRECT", e.path))
            .collect()
    }
}

#[derive(Default)]
pub struct Launches(BTreeSet<(u32, String)>);

impl Launches {
    pub fn tracked(&self) -> Vec<u32> {
        self.0.iter().map(|(pid, _)| *pid).collect()
    }

    pub fn started(&mut self, active: &[(u32, String)], settings: &Settings) -> Vec<String> {
        let current: BTreeSet<_> = active.iter().cloned().collect();
        let continuing: BTreeSet<_> = current.intersection(&self.0).map(|(_, path)| path).collect();
        let mut paths = BTreeSet::new();
        for (_, path) in current.difference(&self.0) {
            if settings.prompts && settings.choice(path) == Choice::Ask && !continuing.contains(path) {
                paths.insert(path.clone());
            }
        }
        self.0 = current;
        paths.into_iter().collect()
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    const GAME: &str = r"C:\Games\Space War\Game.exe";

    #[test]
    fn only_selected_executables_bypass_the_proxy() {
        let mut settings = Settings::default();
        settings.set(GAME, Choice::Direct);
        settings.set(r"D:\Other\game.exe", Choice::Ignore);
        settings.set(&GAME.to_lowercase(), Choice::Direct);
        assert_eq!(settings.rules(), [format!("PROCESS-PATH,{GAME},DIRECT")]);
        settings.set(GAME, Choice::Ask);
        assert!(settings.rules().is_empty());
    }

    #[test]
    fn dismissal_lasts_until_exit_and_ignore_survives_restart() -> anyhow::Result<()> {
        let mut settings = Settings::default();
        let mut launches = Launches::default();
        let active = [(42, GAME.to_owned())];
        assert_eq!(launches.started(&active, &settings), [GAME]);
        assert!(launches.started(&active, &settings).is_empty());
        launches.started(&[], &settings);
        assert_eq!(launches.started(&active, &settings), [GAME]);
        settings.set(GAME, Choice::Ignore);
        let saved = serde_json::to_string(&settings)?;
        let restored = serde_json::from_str(&saved)?;
        assert!(Launches::default().started(&active, &restored).is_empty());
        Ok(())
    }

    #[test]
    fn never_create_a_rule_for_invalid_or_ambiguous_paths() {
        for path in [
            "game.exe",
            r"C:\Game,REJECT,foo.exe",
            r"C:\dir\..\x.exe",
            r"C:\Game\*",
            r"C:\test.dll",
        ] {
            assert!(!valid_exe(path), "{path}");
        }
        assert!(valid_exe(r"D:\Игры\Тест.EXE"));
    }
}
