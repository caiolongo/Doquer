//! Comandos finos: o núcleo valida e executa; aqui só se traduz o erro para texto.

use doquer_core::{
    CoreError, CoreHandle,
    model::{SettingsView, Snapshot},
    settings::Theme,
};
use tauri::{AppHandle, State};

use crate::{autostart, tray};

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
pub async fn image_pull(core: Core<'_>, host: String, pull_id: u32, reference: String) -> Result {
    core.image_pull(&host, pull_id, reference).map_err(text)
}

#[tauri::command]
pub async fn image_remove(core: Core<'_>, host: String, id: String, force: bool) -> Result {
    core.image_remove(&host, &id, force).await.map_err(text)
}

#[tauri::command]
pub async fn images_prune(core: Core<'_>, host: String) -> Result<i64> {
    core.images_prune(&host).await.map_err(text)
}

#[tauri::command]
pub async fn container_inspect(core: Core<'_>, id: String, reveal: bool) -> Result<String> {
    core.container_inspect(&id, reveal).await.map_err(text)
}

#[tauri::command]
pub async fn volume_remove(core: Core<'_>, host: String, name: String) -> Result {
    core.volume_remove(&host, &name).await.map_err(text)
}

#[tauri::command]
pub async fn network_remove(core: Core<'_>, id: String) -> Result {
    core.network_remove(&id).await.map_err(text)
}

#[tauri::command]
pub async fn compose(core: Core<'_>, host: String, name: String, action: String) -> Result {
    core.compose(&host, &name, &action).await.map_err(text)
}

#[tauri::command]
pub async fn project_forget(core: Core<'_>, host: String, name: String) -> Result {
    core.project_forget(&host, &name).await.map_err(text)
}

#[tauri::command]
pub async fn engine_start(core: Core<'_>) -> Result {
    core.engine_start().await.map_err(text)
}

#[tauri::command]
pub async fn terminal_open(
    core: Core<'_>,
    sub_id: u32,
    id: String,
    cols: u16,
    rows: u16,
) -> Result {
    core.terminal_open(sub_id, id, cols, rows).map_err(text)
}

// Síncronos: os comandos síncronos rodam em ordem, então as teclas não se embaralham.
#[tauri::command]
pub fn terminal_input(core: Core, sub_id: u32, data: String) -> Result {
    core.terminal_input(sub_id, data).map_err(text)
}

#[tauri::command]
pub fn terminal_resize(core: Core, sub_id: u32, cols: u16, rows: u16) -> Result {
    core.terminal_resize(sub_id, cols, rows).map_err(text)
}

#[tauri::command]
pub fn terminal_ack(core: Core, sub_id: u32, bytes: usize) {
    core.terminal_ack(sub_id, bytes);
}

#[tauri::command]
pub fn settings_get(core: Core) -> SettingsView {
    core.settings()
}

#[tauri::command]
pub fn set_preferences(
    core: Core,
    theme: Theme,
    close_to_tray: bool,
    check_updates: bool,
) -> Result<SettingsView> {
    core.set_preferences(theme, close_to_tray, check_updates)
        .map_err(text)?;
    Ok(core.settings())
}

#[tauri::command]
pub fn set_favorite(
    app: AppHandle,
    core: Core,
    name: String,
    favorite: bool,
) -> Result<SettingsView> {
    core.set_favorite(&name, favorite).map_err(text)?;
    tray::refresh(&app);
    Ok(core.settings())
}

#[tauri::command]
pub fn registry_login(
    core: Core,
    host: String,
    username: String,
    password: String,
) -> Result<SettingsView> {
    core.registry_login(&host, &username, &password)
        .map_err(text)?;
    Ok(core.settings())
}

#[tauri::command]
pub fn registry_logout(core: Core, host: String) -> Result<SettingsView> {
    core.registry_logout(&host).map_err(text)?;
    Ok(core.settings())
}

#[tauri::command]
pub fn autostart_get() -> bool {
    autostart::enabled()
}

#[tauri::command]
pub fn autostart_set(on: bool) -> Result<bool> {
    autostart::set(on)?;
    Ok(autostart::enabled())
}

#[tauri::command]
pub async fn host_select(core: Core<'_>, name: String) -> Result<SettingsView> {
    core.host_select(&name).await.map_err(text)?;
    Ok(core.settings())
}

#[tauri::command]
pub fn host_add(core: Core, name: String, url: String) -> Result<SettingsView> {
    core.host_add(&name, &url).map_err(text)?;
    Ok(core.settings())
}

#[tauri::command]
pub async fn host_remove(core: Core<'_>, name: String) -> Result<SettingsView> {
    core.host_remove(&name).await.map_err(text)?;
    Ok(core.settings())
}

#[tauri::command]
pub async fn engine_setup(core: Core<'_>) -> Result {
    core.engine_setup().await.map_err(text)
}

/// A barra de título é da UI. Um comando com ações fixas, em vez de liberar a API de janelas.
#[tauri::command]
pub fn window_action(window: tauri::WebviewWindow, action: &str) -> Result {
    match action {
        "drag" => window.start_dragging(),
        "minimize" => window.minimize(),
        "maximize" if window.is_maximized().unwrap_or(false) => window.unmaximize(),
        "maximize" => window.maximize(),
        // Passa por CloseRequested: a preferência da bandeja continua valendo.
        "close" => window.close(),
        _ => return Err("ação de janela desconhecida".into()),
    }
    .map_err(|e| e.to_string())
}
