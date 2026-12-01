#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod autostart;
mod commands;
mod tray;
mod update;

use std::sync::Arc;

use doquer_core::{
    Config, CoreEvent, CoreHandle,
    settings::{Store, data_dir},
};
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager, WindowEvent, async_runtime};
use tokio::sync::mpsc;

fn main() {
    tauri::Builder::default()
        // Abrir de novo mostra a janela que está na bandeja.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            tray::show(app);
        }))
        .setup(|app| {
            let (tx, mut rx) = mpsc::channel(64);
            let settings = Arc::new(Store::open(data_dir()?.join("config.toml")));
            let config = Config::load(&settings.get())?;
            // start() usa tokio::spawn e precisa do runtime do Tauri como contexto.
            let core = async_runtime::block_on(async { doquer_core::start(config, settings, tx) });
            app.manage(core);
            update::setup(app.handle())?;
            // Sem bandeja o app continua útil: fechar a janela passa a encerrar.
            let tray = tray::create(app.handle()).is_ok();
            let hidden = std::env::args().any(|a| a == autostart::HIDDEN);
            if !(tray && hidden) {
                tray::show(app.handle());
            }
            let app = app.handle().clone();
            async_runtime::spawn(async move {
                while let Some(event) = rx.recv().await {
                    forward(&app, event);
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                if app.state::<CoreHandle>().settings().close_to_tray && tray::hide(app) {
                    api.prevent_close();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::attach,
            commands::window_action,
            commands::engine_reconnect,
            commands::container_start,
            commands::container_stop,
            commands::container_restart,
            commands::container_remove,
            commands::logs_subscribe,
            commands::stats_subscribe,
            commands::stream_unsubscribe,
            commands::image_pull,
            commands::image_remove,
            commands::images_prune,
            commands::container_inspect,
            commands::volume_remove,
            commands::network_remove,
            commands::compose,
            commands::project_forget,
            commands::engine_start,
            commands::engine_setup,
            commands::terminal_open,
            commands::terminal_input,
            commands::terminal_resize,
            commands::terminal_ack,
            commands::settings_get,
            commands::set_preferences,
            commands::set_favorite,
            commands::registry_login,
            commands::registry_logout,
            commands::autostart_get,
            commands::autostart_set,
            commands::host_select,
            commands::host_add,
            commands::host_remove,
            update::update_enabled,
            update::update_check,
            update::update_install,
        ])
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o Doquer");
}

/// O menu da bandeja só pode ser mexido na thread principal.
fn refresh_tray(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || tray::refresh(&handle));
}

/// CoreEvent → evento da UI. Só falha se a janela já foi embora.
fn forward(app: &AppHandle, event: CoreEvent) {
    let _ = match event {
        CoreEvent::Host(name) => {
            refresh_tray(app);
            app.emit("host://changed", name)
        }
        CoreEvent::Status(status) => app.emit("engine://status", status),
        CoreEvent::Containers(list) => {
            let sent = app.emit("containers://changed", list);
            refresh_tray(app);
            sent
        }
        CoreEvent::Terminal { sub_id, text } => app.emit(
            "terminal://data",
            json!({ "subId": sub_id, "size": text.len(), "text": text }),
        ),
        CoreEvent::Volumes(list) => app.emit("volumes://changed", list),
        CoreEvent::Networks(list) => app.emit("networks://changed", list),
        CoreEvent::Projects(list) => app.emit("projects://changed", list),
        CoreEvent::Images(list) => app.emit("images://changed", list),
        CoreEvent::Logs {
            sub_id,
            lines,
            dropped,
        } => app.emit(
            "logs://line",
            json!({ "subId": sub_id, "lines": lines, "dropped": dropped }),
        ),
        CoreEvent::Stats(sample) => app.emit("stats://sample", sample),
        CoreEvent::Pull(progress) => app.emit("pull://progress", progress),
        CoreEvent::Ended { sub_id, error } => {
            app.emit("stream://ended", json!({ "subId": sub_id, "error": error }))
        }
    };
}
