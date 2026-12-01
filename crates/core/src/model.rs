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

#[derive(Debug, Clone, PartialEq)]
pub enum CoreEvent {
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
