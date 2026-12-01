#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;

use doquer_core::{Config, CoreEvent};
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager, async_runtime};
use tokio::sync::mpsc;

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let (tx, mut rx) = mpsc::channel(64);
            let config = Config::from_env()?;
            // start() usa tokio::spawn e precisa do runtime do Tauri como contexto.
            let core = async_runtime::block_on(async { doquer_core::start(config, tx) });
            app.manage(core);
            let app = app.handle().clone();
            async_runtime::spawn(async move {
                while let Some(event) = rx.recv().await {
                    forward(&app, event);
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::attach,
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
        ])
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o Doquer");
}

/// CoreEvent → evento da UI. Só falha se a janela já foi embora.
fn forward(app: &AppHandle, event: CoreEvent) {
    let _ = match event {
        CoreEvent::Status(status) => app.emit("engine://status", status),
        CoreEvent::Containers(list) => app.emit("containers://changed", list),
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
