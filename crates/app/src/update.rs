//! Atualização assinada. Só existe no build de release (`scripts/release.ps1`), que traz a
//! chave pública e o endereço. Baixar e instalar depende sempre de um clique.

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};
use tokio::sync::Mutex;

/// A versão encontrada fica aqui, para instalar exatamente a que foi mostrada.
#[derive(Default)]
struct Found(Mutex<Option<Update>>);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    current: String,
    /// `None` quando já é a mais nova.
    version: Option<String>,
    notes: Option<String>,
}

/// Registra o atualizador se este build tem chave e endereço.
pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    app.manage(Found::default());
    if enabled(app) {
        app.plugin(tauri_plugin_updater::Builder::new().build())?;
    }
    Ok(())
}

pub fn enabled(app: &AppHandle) -> bool {
    app.config().plugins.0.contains_key("updater")
}

#[tauri::command]
pub fn update_enabled(app: AppHandle) -> bool {
    enabled(&app)
}

#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<UpdateInfo, String> {
    if !enabled(&app) {
        return Err("este build não recebe atualizações".into());
    }
    let updater = app.updater().map_err(|e| e.to_string())?;
    let update = updater.check().await.map_err(|e| e.to_string())?;
    let info = UpdateInfo {
        current: app.package_info().version.to_string(),
        version: update.as_ref().map(|u| u.version.clone()),
        notes: update.as_ref().and_then(|u| u.body.clone()),
    };
    *app.state::<Found>().0.lock().await = update;
    Ok(info)
}

/// Baixa, confere a assinatura e abre o instalador, que fecha o app.
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), String> {
    let state = app.state::<Found>();
    let found = state.0.lock().await;
    let update = found.as_ref().ok_or("procure atualizações antes")?;
    let mut done = 0;
    let mut shown = 0;
    let bytes = update
        .download(
            |chunk, total| {
                done += chunk as u64;
                let percent = total.map_or(0, |t| done * 100 / t.max(1));
                if percent != shown {
                    shown = percent;
                    let _ = app.emit("update://progress", percent);
                }
            },
            || {},
        )
        .await
        .map_err(|e| e.to_string())?;
    update.install(bytes).map_err(|e| e.to_string())
}
