use bollard::{
    Docker,
    models::{ContainerSummary, Network},
    query_parameters::ListNetworksOptions,
};

use crate::{CoreError, containers, model::NetworkInfo};

/// Criadas pelo engine; não podem ser removidas.
const BUILTIN: [&str; 3] = ["bridge", "host", "none"];

pub async fn list(docker: &Docker) -> Result<Vec<Network>, CoreError> {
    let mut list = docker.list_networks(None::<ListNetworksOptions>).await?;
    // O engine devolve em ordem variável, o que pareceria uma mudança a cada recarga.
    list.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
    Ok(list)
}

pub fn to_info(network: Network, all: &[ContainerSummary]) -> NetworkInfo {
    let name = network.name.unwrap_or_default();
    let mut containers: Vec<_> = all
        .iter()
        .filter(|c| {
            c.network_settings
                .as_ref()
                .and_then(|s| s.networks.as_ref())
                .is_some_and(|n| n.contains_key(&name))
        })
        .map(containers::name)
        .collect();
    containers.sort();
    NetworkInfo {
        builtin: BUILTIN.contains(&name.as_str()),
        id: network.id.unwrap_or_default(),
        driver: network.driver.unwrap_or_default(),
        internal: network.internal.unwrap_or_default(),
        name,
        containers,
    }
}

pub async fn remove(docker: &Docker, id: &str) -> Result<(), CoreError> {
    Ok(docker.remove_network(id).await?)
}
