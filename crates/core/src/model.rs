use serde::Serialize;

use crate::settings::{Host, Registry, Theme};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum EngineStatus {
    Connecting,
    Online {
        host: String,
        version: String,
        api: String,
    },
    Offline {
        error: String,
        retry_in_ms: u64,
        /// Faltam os certificados: é a primeira vez nesta máquina.
        needs_setup: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContainerInfo {
    pub id: String,
    pub name: String,
    pub image: String,
    /// running, exited, paused…
    pub state: String,
    /// "Up 3 minutes"
    pub status: String,
    pub created: i64,
    /// "0.0.0.0:8080->80/tcp"
    pub ports: Vec<String>,
    pub compose_project: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageInfo {
    pub id: String,
    pub tags: Vec<String>,
    pub size: i64,
    pub created: i64,
    /// Quantos containers usam a imagem.
    pub containers: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Snapshot {
    /// Nome do engine a que as listas se referem.
    pub host: String,
    pub status: EngineStatus,
    pub containers: Vec<ContainerInfo>,
    pub images: Vec<ImageInfo>,
    pub volumes: Vec<VolumeInfo>,
    pub networks: Vec<NetworkInfo>,
    pub projects: Vec<ProjectInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VolumeInfo {
    pub name: String,
    pub driver: String,
    pub anonymous: bool,
    pub compose_project: Option<String>,
    /// Nomes dos containers que montam o volume, mesmo parados.
    pub used_by: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkInfo {
    pub id: String,
    pub name: String,
    pub driver: String,
    pub internal: bool,
    pub builtin: bool,
    pub containers: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectInfo {
    pub name: String,
    pub files: Vec<String>,
    pub can_up: bool,
}

/// O que a UI vê da configuração. Senhas não existem aqui.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    pub theme: Theme,
    pub close_to_tray: bool,
    pub favorites: Vec<String>,
    pub registries: Vec<Registry>,
    pub hosts: Vec<Host>,
    pub check_updates: bool,
    pub path: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LogStream {
    Stdout,
    Stderr,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LogLine {
    pub stream: LogStream,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatsSample {
    pub sub_id: u32,
    pub cpu_percent: f64,
    pub mem_bytes: u64,
    pub mem_limit: u64,
    pub net_rx: u64,
    pub net_tx: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PullProgress {
    pub pull_id: u32,
    /// Vazio nas mensagens que não são de uma camada.
    pub layer: String,
    pub status: String,
    pub current: Option<i64>,
    pub total: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum CoreEvent {
    Logs {
        sub_id: u32,
        lines: Vec<LogLine>,
        /// Linhas descartadas por excesso antes destas.
        dropped: usize,
    },
    Terminal {
        sub_id: u32,
        text: String,
    },
    Stats(StatsSample),
    Pull(PullProgress),
    /// Um stream (logs, stats ou pull) acabou sem ser cancelado.
    Ended {
        sub_id: u32,
        error: Option<String>,
    },
    /// O engine selecionado mudou. Vem antes de qualquer lista do novo.
    Host(String),
    Status(EngineStatus),
    Containers(Vec<ContainerInfo>),
    Images(Vec<ImageInfo>),
    Volumes(Vec<VolumeInfo>),
    Networks(Vec<NetworkInfo>),
    Projects(Vec<ProjectInfo>),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_matches_the_ui_contract() {
        let json = serde_json::to_string(&EngineStatus::Offline {
            error: "x".into(),
            retry_in_ms: 4000,
            needs_setup: false,
        });
        assert_eq!(
            json.unwrap(),
            r#"{"kind":"offline","error":"x","retryInMs":4000,"needsSetup":false}"#
        );
    }
}
