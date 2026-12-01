//! Ícone da bandeja: abrir, favoritos (iniciar/parar) e sair.

use std::sync::Mutex;

use doquer_core::{CoreHandle, model::ContainerInfo};
use tauri::{
    AppHandle, Emitter, Manager, Wry, async_runtime,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

const ID: &str = "doquer";
const TOGGLE: &str = "toggle:";

/// Favoritos e se estão rodando, como estão no menu. Evita refazê-lo a cada evento.
#[derive(Default)]
struct Shown(Mutex<Vec<(String, bool)>>);

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    app.manage(Shown::default());
    let mut builder = TrayIconBuilder::with_id(ID)
        .tooltip("Doquer")
        .menu(&menu(app, &[])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show(app),
            "quit" => app.exit(0),
            id => {
                if let Some(name) = id.strip_prefix(TOGGLE) {
                    toggle(app, name.to_owned());
                }
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

pub fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        let _ = app.emit("window://visible", true);
    }
}

/// Esconde a janela. `false` se não há ícone na bandeja para trazê-la de volta.
pub fn hide(app: &AppHandle) -> bool {
    let (Some(_), Some(window)) = (app.tray_by_id(ID), app.get_webview_window("main")) else {
        return false;
    };
    // A UI encerra logs e stats enquanto ninguém olha.
    let _ = app.emit("window://visible", false);
    window.hide().is_ok()
}

fn menu(app: &AppHandle, favorites: &[(String, bool)]) -> tauri::Result<Menu<Wry>> {
    let item = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
    let menu = Menu::new(app)?;
    menu.append(&item("open", "Abrir Doquer")?)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    for (name, running) in favorites {
        let verb = if *running { "Parar" } else { "Iniciar" };
        menu.append(&item(
            &format!("{TOGGLE}{name}"),
            &format!("{verb} {name}"),
        )?)?;
    }
    if !favorites.is_empty() {
        menu.append(&PredefinedMenuItem::separator(app)?)?;
    }
    menu.append(&item("quit", "Sair e parar os containers")?)?;
    Ok(menu)
}

fn is_running(c: &ContainerInfo) -> bool {
    matches!(c.state.as_str(), "running" | "paused" | "restarting")
}

/// Refaz o menu se os favoritos ou o estado deles mudaram.
pub fn refresh(app: &AppHandle) {
    let core = app.state::<CoreHandle>();
    // Favoritos são desta máquina: um container remoto de mesmo nome não é o favorito.
    let favorites = if core.is_local() {
        core.settings().favorites
    } else {
        Vec::new()
    };
    let list: Vec<_> = core
        .containers()
        .iter()
        .filter(|c| favorites.contains(&c.name))
        .map(|c| (c.name.clone(), is_running(c)))
        .collect();
    let Some(shown) = app.try_state::<Shown>() else {
        return;
    };
    let mut shown = shown.0.lock().unwrap_or_else(|e| e.into_inner());
    if *shown == list {
        return;
    }
    if let (Some(tray), Ok(menu)) = (app.tray_by_id(ID), menu(app, &list))
        && tray.set_menu(Some(menu)).is_ok()
    {
        *shown = list;
    }
}

/// O nome vem do menu; o container é procurado na hora, porque o id pode ter mudado.
fn toggle(app: &AppHandle, name: String) {
    let app = app.clone();
    async_runtime::spawn(async move {
        let core = app.state::<CoreHandle>();
        if !core.is_local() {
            return;
        }
        let Some(c) = core.containers().into_iter().find(|c| c.name == name) else {
            return;
        };
        let result = if is_running(&c) {
            core.container_stop(&c.id).await
        } else {
            core.container_start(&c.id).await
        };
        if let Err(error) = result {
            let _ = app.emit("app://error", format!("{name}: {error}"));
        }
    });
}
