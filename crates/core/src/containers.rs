use std::collections::HashMap;

use bollard::{
    Docker,
    models::ContainerSummary,
    models::PortSummary,
    query_parameters::{ListContainersOptionsBuilder, RemoveContainerOptionsBuilder},
};

use crate::{CoreError, model::ContainerInfo};

pub async fn list(docker: &Docker) -> Result<Vec<ContainerSummary>, CoreError> {
    let options = ListContainersOptionsBuilder::new().all(true).build();
    Ok(docker.list_containers(Some(options)).await?)
}

/// Os volumes anônimos ficam: apagar dados exige um pedido próprio (fase 3).
pub async fn remove(docker: &Docker, id: &str, force: bool) -> Result<(), CoreError> {
    let options = RemoveContainerOptionsBuilder::new().force(force).build();
    Ok(docker.remove_container(id, Some(options)).await?)
}

pub fn to_info(c: &ContainerSummary) -> ContainerInfo {
    let id = c.id.clone().unwrap_or_default();
    let mut ports: Vec<_> = c.ports.iter().flatten().map(port).collect();
    ports.sort();
    ContainerInfo {
        // Links antigos geram nomes como "/outro/apelido"; o nome próprio não tem outra barra.
        name: c
            .names
            .iter()
            .flatten()
            .map(|n| n.trim_start_matches('/'))
            .find(|n| !n.contains('/'))
            .unwrap_or_default()
            .to_owned(),
        image: c.image.clone().unwrap_or_default(),
        state: c.state.map(|s| s.to_string()).unwrap_or_default(),
        status: c.status.clone().unwrap_or_default(),
        created: c.created.unwrap_or_default(),
        ports,
        compose_project: c
            .labels
            .as_ref()
            .and_then(|l| l.get("com.docker.compose.project"))
            .cloned(),
        id,
    }
}

fn port(p: &PortSummary) -> String {
    let typ = p.typ.map(|t| t.to_string()).unwrap_or_default();
    let target = format!("{}/{typ}", p.private_port);
    match (p.public_port, p.ip.as_deref().unwrap_or_default()) {
        (None, _) => target,
        (Some(public), ip) if ip.contains(':') => format!("[{ip}]:{public}->{target}"),
        (Some(public), ip) => format!("{ip}:{public}->{target}"),
    }
}

/// Containers por id de imagem.
pub fn count_by_image(list: &[ContainerSummary]) -> HashMap<&str, i64> {
    let mut counts = HashMap::new();
    for id in list.iter().filter_map(|c| c.image_id.as_deref()) {
        *counts.entry(id).or_default() += 1;
    }
    counts
}
