use serde::Deserialize;
use std::{
    fs,
    path::{Component, Path, PathBuf},
};

#[derive(Clone)]
pub struct Install {
    pub name: String,
    pub root: PathBuf,
    pub exe: Option<PathBuf>,
    pub cover: Option<PathBuf>,
}

fn fields(data: &str, key: &str) -> Vec<String> {
    let mut chars = data.chars();
    let mut values = Vec::new();
    let mut take = false;
    while chars.any(|c| c == '"') {
        let mut token = String::new();
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' => token.push(chars.next().unwrap_or_default()),
                _ => token.push(c),
            }
        }
        if take {
            values.push(token);
            take = false;
        } else {
            take = token.eq_ignore_ascii_case(key);
        }
    }
    values
}

fn relative(value: &str) -> bool {
    !value.is_empty() && Path::new(value).components().all(|c| matches!(c, Component::Normal(_)))
}

fn steam(apps: &Path, data: &str) -> Option<Install> {
    let folder = fields(data, "installdir").pop()?;
    let name = fields(data, "name").pop()?;
    if !relative(&folder) || folder.contains(['/', '\\']) || name == "Steamworks Common Redistributables" {
        return None;
    }
    Some(Install {
        name,
        root: apps.join("common").join(folder),
        exe: None,
        cover: None,
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Manifest {
    display_name: String,
    install_location: PathBuf,
    launch_executable: String,
}

fn epic(data: &str) -> Option<Install> {
    let manifest: Manifest = serde_json::from_str(data.trim_start_matches('\u{feff}')).ok()?;
    if !relative(&manifest.launch_executable) {
        return None;
    }
    let relative = Path::new(&manifest.launch_executable);
    let exe = candidate(relative).then(|| manifest.install_location.join(relative).components().collect());
    Some(Install {
        name: manifest.display_name,
        root: manifest.install_location,
        exe,
        cover: None,
    })
}

fn files(dir: &Path) -> impl Iterator<Item = PathBuf> + use<> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.path())
}

fn candidate(path: &Path) -> bool {
    let s = path.to_string_lossy().to_lowercase();
    s.ends_with(".exe")
        && ![
            "launcher",
            "unins",
            "setup",
            "crashreport",
            "crashhandler",
            "crashpad",
            "crashdump",
            "start_protected_game",
            "anticheat",
            "anti_cheat",
            "redist",
            "helper",
            "updater",
            "steamweb",
            "battleye",
            "_be.exe",
            "installer",
            "prereq",
        ]
        .iter()
        .any(|word| s.contains(word))
}

fn packaged_game(relative: &Path) -> bool {
    relative
        .components()
        .any(|part| part.as_os_str().eq_ignore_ascii_case("binaries"))
        && relative
            .file_name()
            .is_some_and(|n| n.to_string_lossy().to_ascii_lowercase().ends_with("-shipping.exe"))
}

impl Install {
    pub fn matches(&self, path: &Path) -> bool {
        let lower = path.to_string_lossy().to_lowercase();
        let root = self.root.to_string_lossy().to_lowercase();
        let Ok(relative) = Path::new(&lower).strip_prefix(&root) else {
            return false;
        };
        if !candidate(relative) {
            return false;
        }
        let Some(exe) = &self.exe else {
            return true;
        };
        if Path::new(&exe.to_string_lossy().to_lowercase()) == Path::new(&lower) {
            return true;
        }
        // Unreal launchers often start a separate packaged executable below Binaries.
        packaged_game(relative)
    }
}

fn cover(cache: &Path, id: &str) -> Option<PathBuf> {
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let old = cache.join(format!("{id}_library_600x900.jpg"));
    if old.is_file() {
        return Some(old);
    }
    files(&cache.join(id)).find(|p| {
        p.file_name().is_some_and(|s| s.to_string_lossy().contains("600x900"))
            && p.extension().is_some_and(|s| s == "jpg")
    })
}

// Prefer the actual game over a top-level launcher. Limit probes to the two
// common package layouts rather than walking an entire Steam library.
fn detected_executable(root: &Path, declared: Option<PathBuf>) -> Option<PathBuf> {
    if declared.as_ref().is_some_and(|p| p.parent() != Some(root)) {
        return declared;
    }
    let folders = fs::read_dir(root)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| {
            entry.file_type().is_ok_and(|t| t.is_dir()) && !entry.file_name().eq_ignore_ascii_case("engine")
        })
        .map(|entry| entry.path());
    let mut packaged = std::iter::once(root.to_owned())
        .chain(folders)
        .flat_map(|dir| files(&dir.join("Binaries").join("Win64")))
        .filter(|p| {
            p.strip_prefix(root)
                .is_ok_and(|relative| packaged_game(relative) && candidate(relative))
                && p.is_file()
        });
    if let Some(game) = packaged.next() {
        return packaged.next().is_none().then_some(game);
    }
    declared.or_else(|| {
        let mut candidates = files(root).filter(|path| path.strip_prefix(root).is_ok_and(candidate) && path.is_file());
        let first = candidates.next()?;
        candidates.next().is_none().then_some(first)
    })
}

pub fn scan(steam_dir: Option<PathBuf>, epic_dir: Option<PathBuf>) -> Vec<Install> {
    let mut games = Vec::new();
    if let Some(base) = steam_dir {
        let cache = base.join("appcache/librarycache");
        let vdf = fs::read_to_string(base.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
        let mut libraries = vec![base];
        libraries.extend(fields(&vdf, "path").into_iter().map(PathBuf::from));
        libraries.sort_by_key(|dir| dir.to_string_lossy().to_lowercase());
        libraries.dedup_by(|a, b| a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase());
        for apps in libraries.into_iter().map(|dir| dir.join("steamapps")) {
            for file in files(&apps).filter(|p| p.extension().is_some_and(|s| s == "acf")) {
                let Ok(data) = fs::read_to_string(file) else {
                    continue;
                };
                if let Some(mut item) = steam(&apps, &data).filter(|i| i.root.is_dir()) {
                    item.cover = fields(&data, "appid").pop().and_then(|id| cover(&cache, &id));
                    games.push(item);
                }
            }
        }
    }
    if let Some(dir) = epic_dir {
        games.extend(
            files(&dir)
                .filter(|p| p.extension().is_some_and(|s| s == "item"))
                .filter_map(|p| epic(&fs::read_to_string(p).ok()?))
                .filter(|i| i.root.is_dir()),
        );
    }
    games.sort_by_key(|i| i.root.to_string_lossy().to_lowercase());
    games.dedup_by(|a, b| a.root.to_string_lossy().to_lowercase() == b.root.to_string_lossy().to_lowercase());
    for item in &mut games {
        item.exe = detected_executable(&item.root, item.exe.take());
    }
    games.sort_by_key(|i| i.name.to_lowercase());
    games
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn steam_libraries_and_titles_support_escaped_paths() -> anyhow::Result<()> {
        let vdf = r#""libraryfolders" { "0" { "path" "C:\\Steam" } "1" { "path" "D:\\Мои игры" } }"#;
        assert_eq!(fields(vdf, "path"), [r"C:\Steam", r"D:\Мои игры"]);
        let acf = r#""AppState" { "appid" "123" "name" "Space War" "installdir" "Space" }"#;
        let item = steam(Path::new("steamapps"), acf).ok_or_else(|| anyhow::anyhow!("Missing Steam game"))?;
        assert_eq!(item.name, "Space War");
        assert_eq!(item.root, Path::new("steamapps/common/Space"));
        assert!(steam(Path::new("steamapps"), &acf.replace("Space\"", "../bin\"")).is_none());
        Ok(())
    }
    #[test]
    fn epic_manifest_selects_only_the_game() -> anyhow::Result<()> {
        let data = r#"{"DisplayName":"Rocket","InstallLocation":"Games/Rocket","LaunchExecutable":"bin/rocket.exe"}"#;
        let item = epic(data).ok_or_else(|| anyhow::anyhow!("Missing Epic game"))?;
        assert!(item.matches(Path::new("Games/Rocket/bin/rocket.exe")));
        assert!(!item.matches(Path::new("Games/Rocket/launcher.exe")));
        assert!(epic(&data.replace("bin/", "../")).is_none());
        Ok(())
    }
    #[test]
    fn steam_detection_rejects_helpers_and_sibling_folders() {
        let item = Install {
            name: "Game".into(),
            root: "games/action".into(),
            exe: None,
            cover: None,
        };
        for path in [
            "games/action2/game.exe",
            "games/action/CrashReportClient.exe",
            "games/action/setup.exe",
            "games/action/Launcher.exe",
            "games/action/EasyAntiCheat/start.exe",
        ] {
            assert!(!item.matches(Path::new(path)), "{path}");
        }
        assert!(item.matches(Path::new("games/action/bin/game.exe")));
    }
    #[test]
    fn library_scanning_resolves_a_single_game_but_never_guesses_between_executables() -> std::io::Result<()> {
        let temp = tempfile::tempdir()?;
        let apps = temp.path().join("steamapps");
        let game = apps.join("common").join("Demo");
        fs::create_dir_all(&game)?;
        fs::write(
            apps.join("appmanifest_42.acf"),
            r#""appid" "42" "name" "Game" "installdir" "Demo""#,
        )?;
        fs::write(game.join("setup.exe"), [])?;
        fs::write(game.join("Game.exe"), [])?;
        let scan_local = || scan(Some(temp.path().to_owned()), None);
        assert_eq!(scan_local()[0].exe, Some(game.join("Game.exe")));
        fs::write(game.join("Other.exe"), [])?;
        assert!(scan_local()[0].exe.is_none());
        let binaries = game.join("Demo").join("Binaries").join("Win64");
        fs::create_dir_all(&binaries)?;
        let packaged = binaries.join("Demo-Win64-Shipping.exe");
        fs::write(&packaged, [])?;
        fs::write(binaries.join("CrashReportClient.exe"), [])?;
        assert_eq!(scan_local()[0].exe, Some(packaged));
        fs::write(binaries.join("Demo2-Win64-Shipping.exe"), [])?;
        assert!(scan_local()[0].exe.is_none());
        Ok(())
    }

    #[test]
    fn epic_launcher_does_not_hide_the_foreground_game() -> anyhow::Result<()> {
        let data = r#"{"DisplayName":"Rally","InstallLocation":"games/Rally","LaunchExecutable":"Launcher.exe"}"#;
        let item = epic(data).ok_or_else(|| anyhow::anyhow!("Missing Epic game"))?;
        assert!(!item.matches(Path::new("games/Rally/Launcher.exe")));
        assert!(item.matches(Path::new("games/Rally/Binaries/Win64/Rally.exe")));
        Ok(())
    }

    #[test]
    fn foreground_game_can_differ_from_the_bootstrap_executable() {
        let item = Install {
            name: "Rally".into(),
            root: "games/Rally".into(),
            exe: Some("games/Rally/Rally.exe".into()),
            cover: None,
        };
        assert!(item.matches(Path::new("games/Rally/Rally/Binaries/Win64/Rally-Win64-Shipping.exe")));
        assert!(!item.matches(Path::new("games/Rally/start_protected_game.exe")));
        assert!(!item.matches(Path::new("games/Rally/Tools/Editor.exe")));
        assert!(!item.matches(Path::new("games/Rally2/Binaries/Other.exe")));
    }

    #[test]
    fn game_titles_can_contain_crash() {
        assert!(candidate(Path::new("CrashBandicoot.exe")));
        assert!(!candidate(Path::new("CrashHandler.exe")));
        assert!(!candidate(Path::new("CrashPad_Handler.exe")));
    }
}
