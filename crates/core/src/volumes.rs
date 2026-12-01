use bollard::{
    Docker,
    models::{ContainerSummary, Volume},
    query_parameters::{ListVolumesOptions, RemoveVolumeOptions},
};

use crate::{CoreError, containers, model::VolumeInfo};

const ANONYMOUS: &str = "com.docker.volume.anonymous";
const PROJECT: &str = "com.docker.compose.project";

pub async fn list(docker: &Docker) -> Result<Vec<Volume>, CoreError> {
    let list = docker.list_volumes(None::<ListVolumesOptions>).await?;
    Ok(list.volumes.unwrap_or_default())
}

pub fn to_info(volume: Volume, all: &[ContainerSummary]) -> VolumeInfo {
    let mut used_by: Vec<_> = all
        .iter()
        .filter(|c| {
            c.mounts
                .iter()
                .flatten()
                .any(|m| m.name.as_ref() == Some(&volume.name))
        })
        .map(containers::name)
        .collect();
    used_by.sort();
    VolumeInfo {
        anonymous: volume.labels.contains_key(ANONYMOUS),
        compose_project: volume.labels.get(PROJECT).cloned(),
        name: volume.name,
        driver: volume.driver,
        used_by,
    }
}

/// Sem `force`: o engine recusa um volume em uso.
pub async fn remove(docker: &Docker, name: &str) -> Result<(), CoreError> {
    Ok(docker
        .remove_volume(name, None::<RemoveVolumeOptions>)
        .await?)
}
