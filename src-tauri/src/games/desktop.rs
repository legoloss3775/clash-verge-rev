use super::{
    GameAction,
    catalog::Install,
    library::{GameLibrary, cards},
    model::{Choice, Launches, Settings, valid_exe},
    routing, windows,
};
use crate::{
    config::{
        Config,
        snapshot::{capture_config_files, restore_files},
    },
    core::{
        CoreManager,
        handle::Handle,
        notify::{Refresh, announce},
    },
    process::AsyncHandler,
    utils::{dirs, help},
};
use anyhow::{Context as _, Result, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use clash_verge_logging::{Type, logging};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::sync::{Mutex, OnceCell, RwLock};

static CATALOG: Mutex<Option<Arc<Vec<Install>>>> = Mutex::const_new(None);
static SETTINGS: OnceCell<RwLock<Settings>> = OnceCell::const_new();

async fn catalog(refresh: bool) -> Result<Arc<Vec<Install>>> {
    let mut slot = CATALOG.lock().await;
    if !refresh && let Some(cache) = slot.as_ref() {
        return Ok(cache.clone());
    }
    let result = Arc::new(AsyncHandler::spawn_blocking(windows::scan).await?);
    *slot = Some(result.clone());
    Ok(result)
}

fn settings_path() -> Result<PathBuf> {
    Ok(dirs::app_home_dir()?.join("games.yaml"))
}

async fn settings() -> Result<&'static RwLock<Settings>> {
    SETTINGS
        .get_or_try_init(|| async {
            let path = settings_path()?;
            let data = if tokio::fs::try_exists(&path).await? {
                help::read_yaml(&path).await?
            } else {
                Settings::default()
            };
            Ok(RwLock::new(data))
        })
        .await
}

// Only the update task sees uncommitted rules during validation.
tokio::task_local! { static PENDING: Vec<String>; }

pub async fn apply_rules(config: &mut serde_yaml_ng::Mapping) -> Result<()> {
    let rules = match PENDING.try_with(Clone::clone) {
        Ok(rules) => rules,
        Err(_) => match settings().await {
            Ok(state) => state.read().await.rules(),
            Err(error) => {
                logging!(warn, Type::Config, "Cannot read game exceptions: {error}");
                return Ok(());
            }
        },
    };
    routing::prepend(config, rules)
}

async fn change(edit: impl FnOnce(&mut Settings) -> Result<()>) -> Result<()> {
    let write = Config::lock_config_write().await;
    let state = settings().await?;
    let old = state.read().await.clone();
    let mut next = old.clone();
    edit(&mut next)?;
    let path = settings_path()?;
    if next.rules() == old.rules() {
        help::save_yaml(&path, &next, None).await?;
        *state.write().await = next;
        return Ok(());
    }
    let manager = CoreManager::global();
    let update = manager.claim_config_update(&write)?;
    let runtime = Config::runtime().await;
    let original = runtime.data_arc();
    let mut snapshots = capture_config_files().await?;
    let run_path = dirs::app_home_dir()?.join(crate::constants::files::RUNTIME_CONFIG);
    snapshots.retain(|snapshot| snapshot.path == run_path);
    let result = PENDING
        .scope(next.rules(), manager.update_config_in_patch(&update))
        .await;
    if result.is_err() && Arc::ptr_eq(&original, &runtime.data_arc()) {
        runtime.discard();
        restore_files(&snapshots).await?;
        return result;
    }
    if let Err(error) = help::save_yaml(&path, &next, None).await {
        let applied = runtime.data_arc();
        if let Err(restore) = manager.update_config_in_patch(&update).await {
            runtime.discard();
            if Arc::ptr_eq(&applied, &runtime.data_arc()) {
                *state.write().await = next;
            }
            announce(Refresh::Clash);
            return Err(restore).with_context(|| format!("Failed to save games ({error}) and restore previous rules"));
        }
        return Err(error);
    }
    *state.write().await = next;
    announce(Refresh::Clash);
    result
}

async fn select(path: String, choice: Choice, from_prompt: bool) -> Result<()> {
    ensure!(valid_exe(&path), "Choose a local .exe file without commas");
    if choice == Choice::Direct {
        ensure!(tokio::fs::metadata(&path).await?.is_file(), "Game file not found");
    }
    change(move |s| {
        if !from_prompt || (s.prompts && s.choice(&path) == Choice::Ask) {
            s.set(&path, choice);
        }
        Ok(())
    })
    .await
}

pub async fn library_snapshot(action: GameAction) -> Result<GameLibrary> {
    let refresh = matches!(action, GameAction::Scan);
    match action {
        GameAction::Prompts { enabled } => {
            change(|s| {
                s.prompts = enabled;
                Ok(())
            })
            .await?
        }
        GameAction::Select { path, direct } => {
            select(path, if direct { Choice::Direct } else { Choice::Ask }, false).await?
        }
        GameAction::Forget { path } => {
            change(|s| {
                s.entries.retain(|e| e.path != path);
                Ok(())
            })
            .await?
        }
        GameAction::List | GameAction::Scan => {}
    }
    let installs = catalog(refresh).await?;
    let state = settings().await?.read().await.clone();
    let prompts = state.prompts;
    let games = AsyncHandler::spawn_blocking(move || cards(&installs, &state)).await?;
    Ok(GameLibrary { prompts, games })
}

pub async fn cover(root: String) -> Result<Option<String>> {
    let installs = catalog(false).await?;
    let Some(file) = installs
        .iter()
        .find(|item| item.root == Path::new(&root))
        .and_then(|item| item.cover.as_ref())
    else {
        return Ok(None);
    };
    if tokio::fs::metadata(file).await?.len() > 2_000_000 {
        return Ok(None);
    }
    let bytes = tokio::fs::read(file).await?;
    Ok(bytes
        .starts_with(&[0xff, 0xd8])
        .then(|| format!("data:image/jpeg;base64,{}", STANDARD.encode(bytes))))
}

async fn ask(name: String, path: String) -> Result<()> {
    let language = Config::verge().await.data_arc().language.clone();
    let ru = clash_verge_i18n::current_language(language.as_deref()).starts_with("ru");
    let id = &Handle::app_handle().config().identifier;
    let answer = match windows::prompt(id, &name, &path, ru).await {
        Ok(answer) => answer,
        Err(error) => {
            logging!(warn, Type::Config, "Game toast unavailable: {error}");
            windows::dialog(&name, &path, ru).await
        }
    };
    if let Some(choice) = answer {
        select(path, choice, true).await?;
    }
    Ok(())
}

async fn poll(launches: &mut Launches, refresh: bool) -> Result<()> {
    let state = settings().await?.read().await.clone();
    if !state.prompts
        || !Config::clash()
            .await
            .data_arc()
            .get_mode()
            .is_some_and(|mode| mode.eq_ignore_ascii_case("rule"))
    {
        return Ok(());
    }
    let installs = catalog(refresh).await?;
    if installs.is_empty() && state.entries.is_empty() {
        return Ok(());
    }
    let known = installs.clone();
    let snapshot = state.clone();
    let tracked = launches.tracked();
    let active = AsyncHandler::spawn_blocking(move || windows::active(&known, &snapshot, tracked)).await?;
    for path in launches.started(&active, &state) {
        let name = installs.iter().find(|i| i.matches(Path::new(&path))).map_or_else(
            || {
                Path::new(&path)
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            },
            |i| i.name.clone(),
        );
        AsyncHandler::spawn(move || async move {
            if let Err(error) = ask(name, path).await {
                logging!(warn, Type::Config, "Game notification failed: {error}");
                rfd::AsyncMessageDialog::new()
                    .set_title("Clash Verge • VPN")
                    .set_description(error.to_string())
                    .show()
                    .await;
            }
        });
    }
    Ok(())
}

pub fn start() {
    AsyncHandler::spawn(|| async {
        let mut launches = Launches::default();
        let mut ticks = 0;
        while !Handle::global().is_exiting() {
            if let Err(error) = poll(&mut launches, ticks == 30).await {
                logging!(warn, Type::Config, "Game detection failed: {error}");
                tokio::time::sleep(Duration::from_secs(30)).await;
            }
            ticks = (ticks + 1) % 31;
            tokio::time::sleep(Duration::from_secs(4)).await;
        }
    });
}
