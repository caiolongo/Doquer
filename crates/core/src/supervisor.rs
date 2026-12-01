use std::{
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use bollard::{
    Docker,
    models::{EventMessage, EventMessageTypeEnum as Type},
    query_parameters::EventsOptionsBuilder,
};
use futures_util::StreamExt;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use tokio::{
    sync::Notify,
    time::{Instant, sleep, sleep_until},
};

use crate::{
    Config, CoreError, CoreEvent,
    connection::{self, within},
    containers, images,
    keepalive::KeepAlive,
    model::{ContainerInfo, EngineStatus, ImageInfo, NetworkInfo, ProjectInfo, VolumeInfo},
    networks,
    shared::Shared,
    volumes,
};

const DEBOUNCE: Duration = Duration::from_millis(150);
const CALL_TIMEOUT: Duration = Duration::from_secs(10);

/// A UI não está mais ouvindo: o supervisor deve terminar.
struct Closed;

/// O keep-alive vem de fora e sobrevive à troca de engine: olhar um servidor remoto não pode
/// parar os containers desta máquina.
pub async fn run(
    config: Config,
    shared: Shared,
    reconnect: Arc<Notify>,
    keepalive: Arc<Mutex<KeepAlive>>,
) {
    let ensure_distro = || {
        if let Some(distro) = &config.wsl_distro {
            keepalive
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .ensure(distro);
        }
    };
    // Liga a distro na abertura e a cada reconexão pedida. Não nas tentativas automáticas:
    // quem rodou `wsl --shutdown` não quer que o app desfaça isso.
    ensure_distro();

    let mut attempt = 0;
    loop {
        if send(&shared, EngineStatus::Connecting).await.is_err() {
            return;
        }
        let result = match connection::connect(&config).await {
            Err(error) => Err(error),
            Ok(docker) => session(&config, &docker, &shared, &mut attempt).await,
        };
        // Antes de avisar a UI: nada mais pode usar esta conexão.
        shared.disconnected();
        let error = match result {
            Ok(Closed) => return,
            Err(error) => error,
        };
        let wait = connection::backoff(attempt);
        attempt = attempt.saturating_add(1);
        let offline = EngineStatus::Offline {
            error: error.to_string(),
            retry_in_ms: wait.as_millis() as u64,
            needs_setup: config.wsl_distro.is_some() && matches!(error, CoreError::MissingCert(_)),
        };
        if send(&shared, offline).await.is_err() {
            return;
        }
        tokio::select! {
            _ = sleep(wait) => {}
            _ = shared.tx.closed() => return,
            _ = reconnect.notified() => {
                attempt = 0;
                ensure_distro();
            }
        }
    }
}

async fn send(shared: &Shared, status: EngineStatus) -> Result<(), Closed> {
    if shared.publish(CoreEvent::Status(status)).await {
        Ok(())
    } else {
        Err(Closed)
    }
}

/// Se o evento pode mudar alguma das listas.
fn is_relevant(event: &EventMessage) -> bool {
    match event.typ {
        Some(Type::CONTAINER) => {
            // Healthchecks geram exec_* sem parar e não mudam a lista.
            let action = event.action.as_deref().unwrap_or_default();
            !action.starts_with("exec_") && action != "top"
        }
        Some(Type::IMAGE | Type::VOLUME | Type::NETWORK) => true,
        _ => false,
    }
}

#[derive(Default)]
struct Lists {
    containers: Option<Vec<ContainerInfo>>,
    images: Option<Vec<ImageInfo>>,
    volumes: Option<Vec<VolumeInfo>>,
    networks: Option<Vec<NetworkInfo>>,
    projects: Option<Vec<ProjectInfo>>,
}

/// Roda enquanto a conexão estiver de pé. `Ok` só quando a UI foi embora.
async fn session(
    config: &Config,
    docker: &Docker,
    shared: &Shared,
    attempt: &mut u32,
) -> Result<Closed, CoreError> {
    let info = within(CALL_TIMEOUT, docker.info()).await?;
    let version = within(CALL_TIMEOUT, docker.version()).await?;
    let online = EngineStatus::Online {
        host: config.host.clone(),
        version: version.version.unwrap_or_default(),
        api: version.api_version.unwrap_or_default(),
    };

    // O stream parte da hora do engine lida antes do snapshot. Sem isso, o que acontecesse
    // entre carregar as listas e assinar os eventos se perderia.
    let since = engine_seconds(info.system_time.as_deref())?.to_string();
    let options = EventsOptionsBuilder::new().since(&since).build();
    let mut events = docker.events(Some(options));

    shared.connected(docker.clone());
    if send(shared, online).await.is_err() {
        return Ok(Closed);
    }
    let mut lists = Lists::default();
    if load(docker, shared, &mut lists).await?.is_some() {
        return Ok(Closed);
    }
    *attempt = 0;

    // Contado do primeiro evento, não do último: um fluxo contínuo não adia a recarga.
    let mut reload_at: Option<Instant> = None;
    loop {
        tokio::select! {
            event = events.next() => {
                if is_relevant(&event.ok_or(CoreError::StreamEnded)??) {
                    reload_at.get_or_insert_with(|| Instant::now() + DEBOUNCE);
                }
            }
            _ = sleep_until(reload_at.unwrap_or_else(Instant::now)), if reload_at.is_some() => {
                reload_at = None;
                if load(docker, shared, &mut lists).await?.is_some() {
                    return Ok(Closed);
                }
            }
            _ = shared.tx.closed() => return Ok(Closed),
        }
    }
}

fn engine_seconds(system_time: Option<&str>) -> Result<i64, CoreError> {
    system_time
        .and_then(|t| OffsetDateTime::parse(t, &Rfc3339).ok())
        .map(|t| t.unix_timestamp())
        .ok_or(CoreError::BadEngineTime)
}

/// Carrega as listas e emite só as que mudaram. Vêm juntas porque o uso de imagens, volumes
/// e redes depende dos containers; cada chamada custa ~2 ms.
async fn load(
    docker: &Docker,
    shared: &Shared,
    lists: &mut Lists,
) -> Result<Option<Closed>, CoreError> {
    let (containers, images, volumes, networks) = within(CALL_TIMEOUT, async {
        tokio::try_join!(
            containers::list(docker),
            images::list(docker),
            volumes::list(docker),
            networks::list(docker)
        )
    })
    .await?;
    let projects = if !shared.is_local() {
        // Compose só funciona com o engine desta máquina.
        Vec::new()
    } else {
        let mut projects = shared.projects.lock().await;
        // Um inspect lento não derruba a conexão; o que faltar fica para a próxima recarga.
        let _ = tokio::time::timeout(CALL_TIMEOUT, projects.refresh(docker, &containers)).await;
        // Sem conseguir gravar (a UI mostra o motivo), os projetos valem só nesta sessão.
        let _ = shared.settings.update(|s| s.projects = projects.to_save());
        projects.list()
    };
    let used_by = containers::count_by_image(&containers);
    let mut images: Vec<_> = images
        .into_iter()
        .map(|image| images::to_info(image, &used_by))
        .collect();
    images.sort_by(|a, b| b.created.cmp(&a.created).then_with(|| a.id.cmp(&b.id)));
    let mut volumes: Vec<_> = volumes
        .into_iter()
        .map(|v| volumes::to_info(v, &containers))
        .collect();
    volumes.sort_by(|a, b| a.name.cmp(&b.name));
    let networks: Vec<_> = networks
        .into_iter()
        .map(|n| networks::to_info(n, &containers))
        .collect();
    let containers: Vec<_> = containers.iter().map(containers::to_info).collect();

    let sent = emit(
        shared,
        &mut lists.containers,
        containers,
        CoreEvent::Containers,
    )
    .await
        && emit(shared, &mut lists.images, images, CoreEvent::Images).await
        && emit(shared, &mut lists.volumes, volumes, CoreEvent::Volumes).await
        && emit(shared, &mut lists.networks, networks, CoreEvent::Networks).await
        && emit(shared, &mut lists.projects, projects, CoreEvent::Projects).await;
    Ok(if sent { None } else { Some(Closed) })
}

/// `false` quando não há mais quem ouça.
async fn emit<T: PartialEq + Clone>(
    shared: &Shared,
    last: &mut Option<Vec<T>>,
    list: Vec<T>,
    event: impl Fn(Vec<T>) -> CoreEvent,
) -> bool {
    if last.as_ref() == Some(&list) {
        return true;
    }
    *last = Some(list.clone());
    shared.publish(event(list)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(typ: Type, action: &str) -> EventMessage {
        EventMessage {
            typ: Some(typ),
            action: Some(action.into()),
            ..Default::default()
        }
    }

    #[test]
    fn only_relevant_events_trigger_a_reload() {
        let dirty = |typ, action| is_relevant(&event(typ, action));
        assert!(dirty(Type::CONTAINER, "start"));
        assert!(dirty(Type::CONTAINER, "health_status: healthy"));
        assert!(dirty(Type::IMAGE, "pull"));
        assert!(!dirty(Type::CONTAINER, "exec_start: sh -c true"));
        assert!(dirty(Type::NETWORK, "connect"));
        assert!(dirty(Type::VOLUME, "create"));
        assert!(!dirty(Type::DAEMON, "reload"));
    }

    #[test]
    fn engine_time() {
        assert_eq!(
            engine_seconds(Some("1970-01-01T00:01:00.123456789Z")).unwrap(),
            60
        );
        assert!(engine_seconds(Some("ontem")).is_err());
        assert!(engine_seconds(None).is_err());
    }
}
