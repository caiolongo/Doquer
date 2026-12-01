use serde::Serialize;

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
    pub status: EngineStatus,
    pub containers: Vec<ContainerInfo>,
    pub images: Vec<ImageInfo>,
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
    Stats(StatsSample),
    Pull(PullProgress),
    /// Um stream (logs, stats ou pull) acabou sem ser cancelado.
    Ended {
        sub_id: u32,
        error: Option<String>,
    },
    Status(EngineStatus),
    Containers(Vec<ContainerInfo>),
    Images(Vec<ImageInfo>),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_matches_the_ui_contract() {
        let json = serde_json::to_string(&EngineStatus::Offline {
            error: "x".into(),
            retry_in_ms: 4000,
        });
        assert_eq!(
            json.unwrap(),
            r#"{"kind":"offline","error":"x","retryInMs":4000}"#
        );
    }
}
