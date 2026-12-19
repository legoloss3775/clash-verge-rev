#[cfg(any(windows, test))]
mod catalog;
#[cfg(windows)]
mod desktop;
pub mod library;
#[cfg(any(windows, test))]
mod model;
#[cfg(any(windows, test))]
mod routing;
#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub use desktop::{apply_rules, start};

use serde::Deserialize;

#[derive(Deserialize, specta::Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum GameAction {
    List,
    Scan,
    Prompts { enabled: bool },
    Select { path: String, direct: bool },
    Forget { path: String },
}

#[cfg(windows)]
pub use desktop::{cover, library_snapshot};

#[cfg(not(windows))]
pub async fn library_snapshot(_: GameAction) -> anyhow::Result<library::GameLibrary> {
    anyhow::bail!("Game detection requires Windows")
}

#[cfg(not(windows))]
pub async fn cover(_: String) -> anyhow::Result<Option<String>> {
    Ok(None)
}
