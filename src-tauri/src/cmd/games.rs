use super::{CmdResult, StringifyErr as _};
use crate::games::{self, GameAction, library::GameLibrary};

#[tauri::command]
#[specta::specta]
pub async fn game_library(action: GameAction) -> CmdResult<GameLibrary> {
    games::library_snapshot(action).await.stringify_err()
}

#[tauri::command]
#[specta::specta]
pub async fn game_cover(root: String) -> CmdResult<Option<String>> {
    games::cover(root).await.stringify_err()
}
