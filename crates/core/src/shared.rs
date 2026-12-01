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
    settings::{LOCAL, Store},
    terminal::Terminal,
};

struct Stream {
    task: AbortHandle,
    terminal: Option<Terminal>,
}

struct Inner {
    /// Só existe enquanto o engine está Online.
    docker: Option<Docker>,
    snapshot: Snapshot,
    streams: HashMap<u32, Stream>,
}

#[derive(Clone)]
pub struct Shared {
    inner: Arc<Mutex<Inner>>,
    pub projects: Arc<tokio::sync::Mutex<Projects>>,
    pub settings: Arc<Store>,
    pub tx: mpsc::Sender<CoreEvent>,
}

impl Shared {
    pub fn new(settings: Arc<Store>, tx: mpsc::Sender<CoreEvent>) -> Self {
        Self {
            projects: Arc::new(Projects::new(settings.get().projects).into()),
            settings,
            inner: Arc::new(Mutex::new(Inner {
                docker: None,
                snapshot: Snapshot {
                    host: LOCAL.into(),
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

    /// Conexão com o engine para o qual a tela foi desenhada. Nomes de volume e ids de imagem
    /// se repetem entre engines: sem isto, um "apagar" confirmado para um poderia cair no outro.
    pub fn docker_on(&self, host: &str) -> Result<Docker, CoreError> {
        let inner = self.lock();
        if inner.snapshot.host != host {
            return Err(CoreError::HostChanged);
        }
        inner.docker.clone().ok_or(CoreError::Offline)
    }

    pub fn is_local(&self) -> bool {
        self.lock().snapshot.host == LOCAL
    }

    /// Esquece tudo do engine anterior.
    pub async fn switch_to(&self, host: String) {
        self.disconnected();
        {
            let mut inner = self.lock();
            inner.snapshot = Snapshot {
                host: host.clone(),
                status: EngineStatus::Connecting,
                containers: Vec::new(),
                images: Vec::new(),
                volumes: Vec::new(),
                networks: Vec::new(),
                projects: Vec::new(),
            };
        }
        for event in [
            CoreEvent::Host(host),
            CoreEvent::Status(EngineStatus::Connecting),
            CoreEvent::Containers(Vec::new()),
            CoreEvent::Images(Vec::new()),
            CoreEvent::Volumes(Vec::new()),
            CoreEvent::Networks(Vec::new()),
            CoreEvent::Projects(Vec::new()),
        ] {
            let _ = self.tx.send(event).await;
        }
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
            stream.task.abort();
        }
    }

    pub fn cancel_all(&self) {
        for (_, stream) in self.lock().streams.drain() {
            stream.task.abort();
        }
    }

    /// Fala com um terminal aberto; ignora um que já acabou.
    pub fn terminal<T>(&self, id: u32, f: impl FnOnce(&Terminal) -> T) -> Option<T> {
        self.lock().streams.get(&id)?.terminal.as_ref().map(f)
    }

    pub fn set_host(&self, host: &str) {
        self.lock().snapshot.host = host.into();
    }

    /// Como `spawn`, mas só se o engine ainda for `host`.
    pub fn spawn_on<F, T>(
        &self,
        host: &str,
        id: u32,
        terminal: Option<Terminal>,
        task: T,
    ) -> Result<(), CoreError>
    where
        F: Future<Output = Result<(), CoreError>> + Send + 'static,
        T: FnOnce(Docker, mpsc::Sender<CoreEvent>) -> F,
    {
        let inner = self.lock();
        if inner.snapshot.host != host {
            return Err(CoreError::HostChanged);
        }
        self.spawn_locked(inner, id, terminal, task)
    }

    /// Roda `task` até ela acabar ou alguém cancelar. No fim natural, avisa a UI.
    /// O id é escolhido por quem chama, para que nenhum evento chegue antes dele.
    pub fn spawn<F, T>(&self, id: u32, terminal: Option<Terminal>, task: T) -> Result<(), CoreError>
    where
        F: Future<Output = Result<(), CoreError>> + Send + 'static,
        T: FnOnce(Docker, mpsc::Sender<CoreEvent>) -> F,
    {
        self.spawn_locked(self.lock(), id, terminal, task)
    }

    /// O lock cobre a verificação, o spawn e o registro: um disconnect no meio não deixa
    /// stream solto, e um stream que acaba na hora não tenta sair do mapa antes de entrar.
    fn spawn_locked<F, T>(
        &self,
        mut inner: MutexGuard<'_, Inner>,
        id: u32,
        terminal: Option<Terminal>,
        task: T,
    ) -> Result<(), CoreError>
    where
        F: Future<Output = Result<(), CoreError>> + Send + 'static,
        T: FnOnce(Docker, mpsc::Sender<CoreEvent>) -> F,
    {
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
        let task = handle.abort_handle();
        inner.streams.insert(id, Stream { task, terminal });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn destructive_calls_are_bound_to_the_engine_on_screen() {
        let (tx, mut rx) = mpsc::channel(16);
        let shared = Shared::new(Store::open("nao-existe.toml".into()).into(), tx);
        let docker = || Docker::connect_with_host("npipe:////./pipe/nao-existe").unwrap();
        shared.connected(docker());
        assert!(shared.docker_on(LOCAL).is_ok());

        shared.switch_to("remoto".into()).await;
        assert_eq!(rx.recv().await, Some(CoreEvent::Host("remoto".into())));
        // A confirmação foi dada olhando o engine local.
        assert!(matches!(
            shared.docker_on(LOCAL),
            Err(CoreError::HostChanged)
        ));
        let pull = shared.spawn_on(LOCAL, 1, None, |_, _| std::future::pending());
        assert!(matches!(pull, Err(CoreError::HostChanged)));
        // E a conexão do anterior não serve para o novo.
        assert!(matches!(
            shared.docker_on("remoto"),
            Err(CoreError::Offline)
        ));
        shared.connected(docker());
        assert!(shared.docker_on("remoto").is_ok());
    }

    #[tokio::test]
    async fn streams_need_an_engine_and_die_with_it() {
        let (tx, mut rx) = mpsc::channel(4);
        let store = Store::open("nao-existe.toml".into());
        let shared = Shared::new(store.into(), tx);
        let forever = |_, _| std::future::pending();
        assert!(matches!(
            shared.spawn(1, None, forever),
            Err(CoreError::Offline)
        ));

        let docker = Docker::connect_with_host("npipe:////./pipe/nao-existe").unwrap();
        shared.connected(docker);
        shared.spawn(1, None, forever).unwrap();
        assert!(matches!(
            shared.spawn(1, None, forever),
            Err(CoreError::Invalid { .. })
        ));
        shared.spawn(2, None, |_, _| async { Ok(()) }).unwrap();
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
