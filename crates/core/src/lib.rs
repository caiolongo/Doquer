//! Núcleo do Doquer. Não conhece o Tauri: recebe chamadas e devolve [`CoreEvent`] por um canal.

mod compose;
mod connection;
mod containers;
mod error;
mod images;
mod keepalive;
pub mod model;
mod networks;
mod registry;
pub mod settings;
mod setup;
mod shared;
mod ssh;
mod streams;
mod supervisor;
mod terminal;
pub mod validate;
mod volumes;

pub use connection::Config;
pub use error::CoreError;
pub use model::CoreEvent;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use keepalive::KeepAlive;
use settings::{Host, LOCAL, Registry, Store, Theme};
use shared::Shared;
use tokio::{
    sync::{Notify, mpsc},
    task::JoinHandle,
};

type Result<T> = std::result::Result<T, CoreError>;

/// Dono do supervisor: ao ser descartado, encerra a conexão e o keep-alive do WSL.
pub struct CoreHandle {
    running: Mutex<Running>,
    /// Uma troca de engine por vez.
    switching: tokio::sync::Mutex<()>,
    shared: Shared,
    keepalive: Arc<Mutex<KeepAlive>>,
}

struct Running {
    task: JoinHandle<()>,
    reconnect: Arc<Notify>,
    distro: Option<String>,
}

fn run(config: Config, shared: &Shared, keepalive: &Arc<Mutex<KeepAlive>>) -> Running {
    let reconnect = Arc::new(Notify::new());
    let distro = config.wsl_distro.clone();
    let task = tokio::spawn(supervisor::run(
        config,
        shared.clone(),
        reconnect.clone(),
        keepalive.clone(),
    ));
    Running {
        task,
        reconnect,
        distro,
    }
}

impl Drop for CoreHandle {
    fn drop(&mut self) {
        self.running().task.abort();
        self.shared.disconnected();
    }
}

/// Precisa ser chamado dentro de um runtime do tokio.
pub fn start(config: Config, settings: Arc<Store>, events: mpsc::Sender<CoreEvent>) -> CoreHandle {
    let shared = Shared::new(settings, events);
    shared.set_host(&config.name);
    let keepalive = Arc::default();
    CoreHandle {
        running: run(config, &shared, &keepalive).into(),
        switching: Default::default(),
        shared,
        keepalive,
    }
}

/// Todo método valida os parâmetros antes de falar com o engine.
impl CoreHandle {
    /// Pula a espera atual e, se o WSL foi desligado, liga a distro de novo.
    pub fn reconnect(&self) {
        self.running().reconnect.notify_one();
    }

    fn running(&self) -> MutexGuard<'_, Running> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Distro do engine local, se é ele que está selecionado.
    fn distro(&self) -> Result<String> {
        self.running().distro.clone().ok_or(CoreError::NotLocal)
    }

    /// Troca o engine que o app mostra.
    pub async fn host_select(&self, name: &str) -> Result<()> {
        let _guard = self.switching.lock().await;
        let mut settings = self.shared.settings.get();
        if name != LOCAL && !settings.hosts.iter().any(|h| h.name == name) {
            return Err(CoreError::UnknownHost);
        }
        if self.shared.snapshot().host == name {
            return Ok(());
        }
        settings.active = name.into();
        let config = Config::load(&settings)?;
        self.shared.settings.update(|s| s.active = name.into())?;
        // Espera o supervisor antigo acabar de fato: depois disso ele não publica mais nada.
        let old = {
            let mut running = self.running();
            running.task.abort();
            std::mem::replace(&mut running.task, tokio::spawn(async {}))
        };
        let _ = old.await;
        self.shared.switch_to(name.into()).await;
        *self.running() = run(config, &self.shared, &self.keepalive);
        Ok(())
    }

    pub fn host_add(&self, name: &str, url: &str) -> Result<()> {
        validate::host_name(name)?;
        ssh::Target::parse(url)?;
        self.shared.settings.update(|s| {
            s.hosts.push(Host {
                name: name.into(),
                url: url.into(),
            });
        })
    }

    pub async fn host_remove(&self, name: &str) -> Result<()> {
        if self.shared.snapshot().host == name {
            self.host_select(LOCAL).await?;
        }
        self.shared
            .settings
            .update(|s| s.hosts.retain(|h| h.name != name))
    }

    pub fn is_local(&self) -> bool {
        self.shared.is_local()
    }

    /// Estado atual, para uma UI que acabou de abrir. Cancela os streams da anterior:
    /// recarregar a página não pode deixar logs e stats rodando para ninguém.
    pub fn attach(&self) -> model::Snapshot {
        self.shared.cancel_all();
        self.shared.snapshot()
    }

    pub fn containers(&self) -> Vec<model::ContainerInfo> {
        self.shared.snapshot().containers
    }

    pub async fn container_start(&self, id: &str) -> Result<()> {
        validate::container_id(id)?;
        Ok(self.shared.docker()?.start_container(id, None).await?)
    }

    pub async fn container_stop(&self, id: &str) -> Result<()> {
        validate::container_id(id)?;
        Ok(self.shared.docker()?.stop_container(id, None).await?)
    }

    pub async fn container_restart(&self, id: &str) -> Result<()> {
        validate::container_id(id)?;
        Ok(self.shared.docker()?.restart_container(id, None).await?)
    }

    pub async fn container_remove(&self, id: &str, force: bool) -> Result<()> {
        validate::container_id(id)?;
        containers::remove(&self.shared.docker()?, id, force).await
    }

    pub async fn container_inspect(&self, id: &str, reveal: bool) -> Result<String> {
        validate::container_id(id)?;
        containers::inspect(&self.shared.docker()?, id, reveal).await
    }

    pub async fn volume_remove(&self, host: &str, name: &str) -> Result<()> {
        validate::volume_name(name)?;
        volumes::remove(&self.shared.docker_on(host)?, name).await
    }

    pub async fn network_remove(&self, id: &str) -> Result<()> {
        validate::network_id(id)?;
        networks::remove(&self.shared.docker()?, id).await
    }

    /// `up`, `down` ou `restart` do projeto inteiro.
    pub async fn compose(&self, host: &str, name: &str, action: &str) -> Result<()> {
        validate::compose_project(name)?;
        let action = compose::Action::parse(action)?;
        self.shared.docker_on(host)?;
        let distro = self.distro()?;
        let project = self.shared.projects.lock().await.get(name).cloned();
        let project = project.ok_or(CoreError::UnknownProject)?;
        compose::run(&distro, name, &project, action).await
    }

    pub fn logs_subscribe(&self, sub_id: u32, id: String, tail: u32) -> Result<()> {
        validate::container_id(&id)?;
        validate::log_tail(tail)?;
        self.shared.spawn(sub_id, None, |docker, tx| async move {
            streams::logs(docker, &tx, sub_id, &id, tail).await
        })
    }

    pub fn stats_subscribe(&self, sub_id: u32, id: String) -> Result<()> {
        validate::container_id(&id)?;
        self.shared.spawn(sub_id, None, |docker, tx| async move {
            streams::stats(docker, &tx, sub_id, &id).await
        })
    }

    pub fn unsubscribe(&self, sub_id: u32) {
        self.shared.cancel(sub_id);
    }

    pub fn image_pull(&self, host: &str, pull_id: u32, reference: String) -> Result<()> {
        validate::image_reference(&reference)?;
        // A senha só vai para o engine desta máquina, nunca para um servidor remoto.
        let credentials = if self.shared.is_local() {
            registry::credentials(&self.shared.settings.get(), &reference)?
        } else {
            None
        };
        self.shared
            .spawn_on(host, pull_id, None, |docker, tx| async move {
                streams::pull(docker, &tx, pull_id, &reference, credentials).await
            })
    }

    pub async fn image_remove(&self, host: &str, id: &str, force: bool) -> Result<()> {
        validate::image_id(id)?;
        images::remove(&self.shared.docker_on(host)?, id, force).await
    }

    /// Remove as imagens sem tag e sem uso. Devolve os bytes liberados.
    pub async fn images_prune(&self, host: &str) -> Result<i64> {
        images::prune(&self.shared.docker_on(host)?).await
    }

    /// Esquece um projeto derrubado.
    pub async fn project_forget(&self, host: &str, name: &str) -> Result<()> {
        validate::compose_project(name)?;
        self.shared.docker_on(host)?;
        let list = {
            let mut projects = self.shared.projects.lock().await;
            projects.forget(name);
            let saved = projects.to_save();
            self.shared.settings.update(|s| s.projects = saved)?;
            projects.list()
        };
        self.shared.publish(CoreEvent::Projects(list)).await;
        Ok(())
    }

    /// Instala e configura o engine numa janela de console, e conecta.
    pub async fn engine_setup(&self) -> Result<()> {
        let distro = self.distro()?;
        setup::run(&distro).await?;
        self.reconnect();
        Ok(())
    }

    /// Liga a distro e o engine e conecta.
    pub async fn engine_start(&self) -> Result<()> {
        let distro = self.distro()?;
        keepalive::start_engine(&distro).await?;
        self.reconnect();
        Ok(())
    }

    pub fn terminal_open(&self, sub_id: u32, id: String, cols: u16, rows: u16) -> Result<()> {
        validate::container_id(&id)?;
        validate::terminal_size(cols, rows)?;
        let (terminal, ends) = terminal::pair();
        let _ = terminal
            .input
            .try_send(terminal::Input::Resize { cols, rows });
        self.shared
            .spawn(sub_id, Some(terminal), |docker, tx| async move {
                terminal::run(docker, &tx, sub_id, &id, ends).await
            })
    }

    /// Síncrono de propósito: as teclas entram na ordem em que foram digitadas.
    pub fn terminal_input(&self, sub_id: u32, data: String) -> Result<()> {
        if data.len() > terminal::MAX_INPUT {
            return Err(CoreError::Invalid {
                field: "entrada do terminal",
            });
        }
        self.terminal_send(sub_id, terminal::Input::Data(data))
    }

    pub fn terminal_resize(&self, sub_id: u32, cols: u16, rows: u16) -> Result<()> {
        validate::terminal_size(cols, rows)?;
        self.terminal_send(sub_id, terminal::Input::Resize { cols, rows })
    }

    fn terminal_send(&self, sub_id: u32, input: terminal::Input) -> Result<()> {
        let sent = self.shared.terminal(sub_id, |t| t.input.try_send(input));
        match sent {
            Some(Err(_)) => Err(CoreError::TerminalBusy),
            _ => Ok(()),
        }
    }

    pub fn terminal_ack(&self, sub_id: u32, bytes: usize) {
        self.shared.terminal(sub_id, |t| t.ack(bytes));
    }

    pub fn settings(&self) -> model::SettingsView {
        self.shared.settings.view()
    }

    pub fn set_preferences(
        &self,
        theme: Theme,
        close_to_tray: bool,
        check_updates: bool,
    ) -> Result<()> {
        self.shared.settings.update(|s| {
            s.theme = theme;
            s.close_to_tray = close_to_tray;
            s.check_updates = check_updates;
        })
    }

    pub fn set_favorite(&self, name: &str, favorite: bool) -> Result<()> {
        validate::container_name(name)?;
        self.shared.settings.update(|s| {
            s.favorites.retain(|n| n != name);
            if favorite {
                s.favorites.push(name.into());
                s.favorites.sort();
            }
        })
    }

    /// Guarda a senha no cofre. A API do engine não é consultada: uma senha errada só
    /// aparece no primeiro pull.
    pub fn registry_login(&self, host: &str, username: &str, password: &str) -> Result<()> {
        validate::registry(host)?;
        validate::registry_user(username)?;
        validate::registry_password(password)?;
        let host = registry::canonical(host);
        // Config primeiro: se ela não puder ser gravada, nenhuma senha fica solta no cofre.
        self.shared.settings.update(|s| {
            s.registries.retain(|r| r.host != host);
            s.registries.push(Registry {
                host: host.into(),
                username: username.into(),
            });
            s.registries.sort_by(|a, b| a.host.cmp(&b.host));
        })?;
        registry::save(host, password)
    }

    pub fn registry_logout(&self, host: &str) -> Result<()> {
        validate::registry(host)?;
        registry::delete(host)?;
        self.shared
            .settings
            .update(|s| s.registries.retain(|r| r.host != host))
    }
}
