//! Comandos finos: o núcleo valida e executa; aqui só se traduz o erro para texto.

use doquer_core::{CoreError, CoreHandle, model::Snapshot};
use tauri::State;

type Core<'a> = State<'a, CoreHandle>;
type Result<T = ()> = std::result::Result<T, String>;

fn text(error: CoreError) -> String {
    error.to_string()
}

/// Chamado uma vez por carregamento da página.
#[tauri::command]
pub fn attach(core: Core) -> Snapshot {
    core.attach()
}

#[tauri::command]
pub fn engine_reconnect(core: Core) {
    core.reconnect();
}

#[tauri::command]
pub async fn container_start(core: Core<'_>, id: String) -> Result {
    core.container_start(&id).await.map_err(text)
}

#[tauri::command]
pub async fn container_stop(core: Core<'_>, id: String) -> Result {
    core.container_stop(&id).await.map_err(text)
}

#[tauri::command]
pub async fn container_restart(core: Core<'_>, id: String) -> Result {
    core.container_restart(&id).await.map_err(text)
}

#[tauri::command]
pub async fn container_remove(core: Core<'_>, id: String, force: bool) -> Result {
    core.container_remove(&id, force).await.map_err(text)
}

// Assinar dispara uma task do tokio: precisa ser async para rodar dentro do runtime.
#[tauri::command]
pub async fn logs_subscribe(core: Core<'_>, sub_id: u32, id: String, tail: u32) -> Result {
    core.logs_subscribe(sub_id, id, tail).map_err(text)
}

#[tauri::command]
pub async fn stats_subscribe(core: Core<'_>, sub_id: u32, id: String) -> Result {
    core.stats_subscribe(sub_id, id).map_err(text)
}

#[tauri::command]
pub fn stream_unsubscribe(core: Core, sub_id: u32) {
    core.unsubscribe(sub_id);
}

#[tauri::command]
pub async fn image_pull(core: Core<'_>, pull_id: u32, reference: String) -> Result {
    core.image_pull(pull_id, reference).map_err(text)
}

#[tauri::command]
pub async fn image_remove(core: Core<'_>, id: String, force: bool) -> Result {
    core.image_remove(&id, force).await.map_err(text)
}

#[tauri::command]
pub async fn images_prune(core: Core<'_>) -> Result<i64> {
    core.images_prune().await.map_err(text)
}

#[tauri::command]
pub async fn container_inspect(core: Core<'_>, id: String, reveal: bool) -> Result<String> {
    core.container_inspect(&id, reveal).await.map_err(text)
}

#[tauri::command]
pub async fn volume_remove(core: Core<'_>, name: String) -> Result {
    core.volume_remove(&name).await.map_err(text)
}

#[tauri::command]
pub async fn network_remove(core: Core<'_>, id: String) -> Result {
    core.network_remove(&id).await.map_err(text)
}

#[tauri::command]
pub async fn compose(core: Core<'_>, name: String, action: String) -> Result {
    core.compose(&name, &action).await.map_err(text)
}
