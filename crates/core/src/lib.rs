//! Núcleo do Doquer. Não conhece o Tauri: recebe chamadas e devolve [`CoreEvent`] por um canal.

mod connection;
mod containers;
mod error;
mod images;
mod keepalive;
pub mod model;
mod shared;
mod streams;
mod supervisor;
pub mod validate;

pub use connection::Config;
pub use error::CoreError;
pub use model::CoreEvent;

use std::sync::Arc;

use shared::Shared;
use tokio::{
    sync::{Notify, mpsc},
    task::JoinHandle,
};

type Result<T> = std::result::Result<T, CoreError>;

/// Dono do supervisor: ao ser descartado, encerra a conexão e o keep-alive do WSL.
pub struct CoreHandle {
    task: JoinHandle<()>,
    reconnect: Arc<Notify>,
    shared: Shared,
}

impl Drop for CoreHandle {
    fn drop(&mut self) {
        self.task.abort();
        self.shared.disconnected();
    }
}

/// Precisa ser chamado dentro de um runtime do tokio.
pub fn start(config: Config, events: mpsc::Sender<CoreEvent>) -> CoreHandle {
    let reconnect = Arc::new(Notify::new());
    let shared = Shared::new(events);
    let task = tokio::spawn(supervisor::run(config, shared.clone(), reconnect.clone()));
    CoreHandle {
        task,
        reconnect,
        shared,
    }
}

/// Todo método valida os parâmetros antes de falar com o engine.
impl CoreHandle {
    /// Pula a espera atual e, se o WSL foi desligado, liga a distro de novo.
    pub fn reconnect(&self) {
        self.reconnect.notify_one();
    }

    /// Estado atual, para uma UI que acabou de abrir. Cancela os streams da anterior:
    /// recarregar a página não pode deixar logs e stats rodando para ninguém.
    pub fn attach(&self) -> model::Snapshot {
        self.shared.cancel_all();
        self.shared.snapshot()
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

    pub fn logs_subscribe(&self, sub_id: u32, id: String, tail: u32) -> Result<()> {
        validate::container_id(&id)?;
        validate::log_tail(tail)?;
        self.shared.spawn(sub_id, |docker, tx| async move {
            streams::logs(docker, &tx, sub_id, &id, tail).await
        })
    }

    pub fn stats_subscribe(&self, sub_id: u32, id: String) -> Result<()> {
        validate::container_id(&id)?;
        self.shared.spawn(sub_id, |docker, tx| async move {
            streams::stats(docker, &tx, sub_id, &id).await
        })
    }

    pub fn unsubscribe(&self, sub_id: u32) {
        self.shared.cancel(sub_id);
    }

    pub fn image_pull(&self, pull_id: u32, reference: String) -> Result<()> {
        validate::image_reference(&reference)?;
        self.shared.spawn(pull_id, |docker, tx| async move {
            streams::pull(docker, &tx, pull_id, &reference).await
        })
    }

    pub async fn image_remove(&self, id: &str, force: bool) -> Result<()> {
        validate::image_id(id)?;
        images::remove(&self.shared.docker()?, id, force).await
    }

    /// Remove as imagens sem tag e sem uso. Devolve os bytes liberados.
    pub async fn images_prune(&self) -> Result<i64> {
        images::prune(&self.shared.docker()?).await
    }
}
