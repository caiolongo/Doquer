//! Núcleo do Doquer. Não conhece o Tauri: recebe chamadas e devolve [`CoreEvent`] por um canal.

mod connection;
mod containers;
mod error;
mod images;
mod keepalive;
pub mod model;
mod supervisor;
pub mod validate;

pub use connection::Config;
pub use error::CoreError;
pub use model::CoreEvent;

use std::sync::Arc;
use tokio::{
    sync::{Notify, mpsc},
    task::JoinHandle,
};

/// Dono do supervisor: ao ser descartado, encerra a conexão e o keep-alive do WSL.
pub struct CoreHandle {
    task: JoinHandle<()>,
    reconnect: Arc<Notify>,
}

impl CoreHandle {
    /// Pula a espera atual e, se o WSL foi desligado, liga a distro de novo.
    pub fn reconnect(&self) {
        self.reconnect.notify_one();
    }
}

impl Drop for CoreHandle {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Precisa ser chamado dentro de um runtime do tokio.
pub fn start(config: Config, events: mpsc::Sender<CoreEvent>) -> CoreHandle {
    let reconnect = Arc::new(Notify::new());
    let task = tokio::spawn(supervisor::run(config, events, reconnect.clone()));
    CoreHandle { task, reconnect }
}
