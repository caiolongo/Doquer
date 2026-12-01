//! Estado que o supervisor escreve e os comandos leem.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use bollard::Docker;
use tokio::{sync::mpsc, task::AbortHandle};

use crate::{
    CoreError, CoreEvent,
    compose::Projects,
    model::{EngineStatus, Snapshot},
};

struct Inner {
    /// Só existe enquanto o engine está Online.
    docker: Option<Docker>,
    snapshot: Snapshot,
    streams: HashMap<u32, AbortHandle>,
}

#[derive(Clone)]
pub struct Shared {
    inner: Arc<Mutex<Inner>>,
    pub projects: Arc<tokio::sync::Mutex<Projects>>,
    pub tx: mpsc::Sender<CoreEvent>,
}

impl Shared {
    pub fn new(tx: mpsc::Sender<CoreEvent>) -> Self {
        Self {
            projects: Arc::default(),
            inner: Arc::new(Mutex::new(Inner {
                docker: None,
                snapshot: Snapshot {
                    status: EngineStatus::Connecting,
                    containers: Vec::new(),
                    images: Vec::new(),
                    volumes: Vec::new(),
                    networks: Vec::new(),
                    projects: Vec::new(),
                },
                streams: HashMap::new(),
            })),
            tx,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn docker(&self) -> Result<Docker, CoreError> {
        self.lock().docker.clone().ok_or(CoreError::Offline)
    }

    pub fn snapshot(&self) -> Snapshot {
        self.lock().snapshot.clone()
    }

    /// Guarda o estado e só então avisa a UI. `false` quando não há mais quem ouça.
    pub async fn publish(&self, event: CoreEvent) -> bool {
        {
            let snapshot = &mut self.lock().snapshot;
            match &event {
                CoreEvent::Status(status) => snapshot.status = status.clone(),
                CoreEvent::Containers(list) => snapshot.containers = list.clone(),
                CoreEvent::Images(list) => snapshot.images = list.clone(),
                CoreEvent::Volumes(list) => snapshot.volumes = list.clone(),
                CoreEvent::Networks(list) => snapshot.networks = list.clone(),
                CoreEvent::Projects(list) => snapshot.projects = list.clone(),
                _ => {}
            }
        }
        self.tx.send(event).await.is_ok()
    }

    pub fn connected(&self, docker: Docker) {
        self.lock().docker = Some(docker);
    }

    pub fn disconnected(&self) {
        self.lock().docker = None;
        self.cancel_all();
    }

    pub fn cancel(&self, id: u32) {
        if let Some(stream) = self.lock().streams.remove(&id) {
            stream.abort();
        }
    }

    pub fn cancel_all(&self) {
        for (_, stream) in self.lock().streams.drain() {
            stream.abort();
        }
    }

    /// Roda `task` até ela acabar ou alguém cancelar. No fim natural, avisa a UI.
    /// O id é escolhido por quem chama, para que nenhum evento chegue antes dele.
    pub fn spawn<F, T>(&self, id: u32, task: T) -> Result<(), CoreError>
    where
        F: Future<Output = Result<(), CoreError>> + Send + 'static,
        T: FnOnce(Docker, mpsc::Sender<CoreEvent>) -> F,
    {
        // O lock cobre a verificação, o spawn e o registro: um disconnect no meio não deixa
        // stream solto, e um stream que acaba na hora não tenta sair do mapa antes de entrar.
        let mut inner = self.lock();
        let docker = inner.docker.clone().ok_or(CoreError::Offline)?;
        if inner.streams.contains_key(&id) {
            return Err(CoreError::Invalid {
                field: "id do stream",
            });
        }
        let work = task(docker, self.tx.clone());
        let shared = self.clone();
        let handle = tokio::spawn(async move {
            let error = work.await.err().map(|e| e.to_string());
            shared.lock().streams.remove(&id);
            let _ = shared.tx.send(CoreEvent::Ended { sub_id: id, error }).await;
        });
        inner.streams.insert(id, handle.abort_handle());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn streams_need_an_engine_and_die_with_it() {
        let (tx, mut rx) = mpsc::channel(4);
        let shared = Shared::new(tx);
        let forever = |_, _| std::future::pending();
        assert!(matches!(shared.spawn(1, forever), Err(CoreError::Offline)));

        let docker = Docker::connect_with_host("npipe:////./pipe/nao-existe").unwrap();
        shared.connected(docker);
        shared.spawn(1, forever).unwrap();
        assert!(matches!(
            shared.spawn(1, forever),
            Err(CoreError::Invalid { .. })
        ));
        shared.spawn(2, |_, _| async { Ok(()) }).unwrap();
        assert_eq!(
            rx.recv().await,
            Some(CoreEvent::Ended {
                sub_id: 2,
                error: None
            })
        );
        assert_eq!(shared.lock().streams.len(), 1);

        shared.disconnected();
        assert!(shared.lock().streams.is_empty());
        assert!(matches!(shared.docker(), Err(CoreError::Offline)));
    }
}
