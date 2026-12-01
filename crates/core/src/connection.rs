use std::{
    env,
    path::{Path, PathBuf},
    time::Duration,
};

use bollard::{API_DEFAULT_VERSION, Docker};
use tokio::time::timeout;

use crate::{CoreError, keepalive};

const DEFAULT_HOST: &str = "tcp://127.0.0.1:2376";
const PING_TIMEOUT: Duration = Duration::from_secs(3);
/// Timeout do cliente HTTP, em segundos.
const HTTP_TIMEOUT: u64 = 120;

#[derive(Debug, Clone)]
pub struct Config {
    pub host: String,
    pub certs: PathBuf,
    /// Distro mantida viva enquanto o núcleo roda. `None` quando o engine não é local.
    pub wsl_distro: Option<String>,
}

impl Config {
    /// Usa um único endereço: `DOCKER_HOST` se existir, senão o engine local com TLS.
    /// Não há tentativa em cascata: com o host escolhido fora do ar, cair em outro engine
    /// faria um "remover" acontecer na máquina errada.
    pub fn from_env() -> Result<Self, CoreError> {
        let var = |name| env::var(name).ok().filter(|v| !v.is_empty());
        let certs = match var("DOCKER_CERT_PATH") {
            Some(path) => path.into(),
            None => {
                let appdata = env::var_os("APPDATA").ok_or(CoreError::MissingEnv("APPDATA"))?;
                Path::new(&appdata).join("Doquer").join("certs")
            }
        };
        let custom_host = var("DOCKER_HOST");
        Ok(Self {
            wsl_distro: custom_host
                .is_none()
                .then(|| var("DOQUER_WSL_DISTRO").unwrap_or_else(|| keepalive::DEFAULT.into())),
            host: custom_host.unwrap_or_else(|| DEFAULT_HOST.into()),
            certs,
        })
    }
}

/// TCP é sempre com TLS mútuo: não existe caminho para a API sem autenticação.
pub fn client(config: &Config) -> Result<Docker, CoreError> {
    if config.host.starts_with("npipe://") {
        return Ok(Docker::connect_with_host(&config.host)?);
    }
    if !config.host.starts_with("tcp://") {
        return Err(CoreError::UnsupportedHost(config.host.clone()));
    }
    let [key, cert, ca] = ["key.pem", "cert.pem", "ca.pem"].map(|file| config.certs.join(file));
    for path in [&key, &cert, &ca] {
        if !path.is_file() {
            return Err(CoreError::MissingCert(path.clone()));
        }
    }
    Ok(Docker::connect_with_ssl(
        &config.host,
        &key,
        &cert,
        &ca,
        HTTP_TIMEOUT,
        API_DEFAULT_VERSION,
    )?)
}

/// Aplica um limite de tempo a uma chamada da API.
pub async fn within<T, E: Into<CoreError>>(
    limit: Duration,
    call: impl Future<Output = Result<T, E>>,
) -> Result<T, CoreError> {
    timeout(limit, call)
        .await
        .map_err(|_| CoreError::Timeout(limit))?
        .map_err(Into::into)
}

pub async fn connect(config: &Config) -> Result<Docker, CoreError> {
    let docker = client(config)?;
    within(PING_TIMEOUT, docker.ping()).await?;
    Ok(docker)
}

/// 1, 2, 4, 8 e depois 15 s.
pub fn backoff(attempt: u32) -> Duration {
    Duration::from_secs((1u64 << attempt.min(4)).min(15))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_grows_and_stops_at_15s() {
        let secs: Vec<_> = (0..6).map(|n| backoff(n).as_secs()).collect();
        assert_eq!(secs, [1, 2, 4, 8, 15, 15]);
        assert_eq!(backoff(u32::MAX).as_secs(), 15);
    }

    #[test]
    fn refuses_plain_http_and_missing_certs() {
        let config = |host: &str| Config {
            host: host.into(),
            certs: "nao-existe".into(),
            wsl_distro: None,
        };
        assert!(matches!(
            client(&config("http://127.0.0.1:2375")),
            Err(CoreError::UnsupportedHost(_))
        ));
        assert!(matches!(
            client(&config("tcp://127.0.0.1:2375")),
            Err(CoreError::MissingCert(_))
        ));
    }
}
