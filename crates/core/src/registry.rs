//! Senhas de registry, só no Gerenciador de Credenciais do Windows. Uma senha só sai daqui
//! para o engine, num pull do mesmo registry em que foi cadastrada.

use bollard::auth::DockerCredentials;
use keyring::{Entry, Error};

use crate::{CoreError, settings::Settings};

const SERVICE: &str = "Doquer";
pub const DOCKER_HUB: &str = "docker.io";

fn entry(host: &str) -> Result<Entry, CoreError> {
    Entry::new(SERVICE, host).map_err(fail)
}

/// A mensagem do keyring não contém a senha.
fn fail(error: Error) -> CoreError {
    CoreError::Credential(error.to_string())
}

pub fn save(host: &str, password: &str) -> Result<(), CoreError> {
    entry(host)?.set_password(password).map_err(fail)
}

pub fn delete(host: &str) -> Result<(), CoreError> {
    match entry(host)?.delete_credential() {
        Ok(()) | Err(Error::NoEntry) => Ok(()),
        Err(error) => Err(fail(error)),
    }
}

/// Registry de uma referência já validada. Sem host explícito é o Docker Hub.
pub fn host_of(reference: &str) -> &str {
    match reference.split_once('/') {
        Some((first, _)) if first.contains(['.', ':']) || first == "localhost" => canonical(first),
        _ => DOCKER_HUB,
    }
}

pub fn canonical(host: &str) -> &str {
    match host {
        "index.docker.io" | "registry-1.docker.io" => DOCKER_HUB,
        host => host,
    }
}

pub fn credentials(
    settings: &Settings,
    reference: &str,
) -> Result<Option<DockerCredentials>, CoreError> {
    let host = host_of(reference);
    let Some(registry) = settings.registries.iter().find(|r| r.host == host) else {
        return Ok(None);
    };
    let password = match entry(host)?.get_password() {
        Ok(password) => password,
        Err(Error::NoEntry) => return Ok(None),
        Err(error) => return Err(fail(error)),
    };
    let address = match host {
        DOCKER_HUB => "https://index.docker.io/v1/",
        host => host,
    };
    Ok(Some(DockerCredentials {
        username: Some(registry.username.clone()),
        password: Some(password),
        serveraddress: Some(address.into()),
        ..Default::default()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_only_goes_to_its_registry() {
        for (reference, host) in [
            ("nginx", DOCKER_HUB),
            ("eu/app:1", DOCKER_HUB),
            ("index.docker.io/eu/app", DOCKER_HUB),
            ("ghcr.io/eu/app", "ghcr.io"),
            ("ghcr.io.evil.com/eu/app", "ghcr.io.evil.com"),
            ("ghcr.io:8443/eu/app", "ghcr.io:8443"),
            ("localhost/app", "localhost"),
            ("evil.com/ghcr.io/app", "evil.com"),
        ] {
            assert_eq!(host_of(reference), host);
        }
        // Sem registry cadastrado, o cofre nem é consultado.
        let none = credentials(&Settings::default(), "ghcr.io/eu/app").unwrap();
        assert!(none.is_none());
    }
}
