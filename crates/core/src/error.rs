use std::{path::PathBuf, time::Duration};

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("valor inválido para {field}")]
    Invalid { field: &'static str },
    #[error("certificado não encontrado: {}. O engine ainda não foi configurado", .0.display())]
    MissingCert(PathBuf),
    #[error("endereço não suportado: {0}")]
    UnsupportedHost(String),
    #[error("variável de ambiente {0} não definida")]
    MissingEnv(&'static str),
    #[error("o engine não respondeu em {} s", .0.as_secs())]
    Timeout(Duration),
    #[error("o caminho do arquivo compose não é conhecido ou não é confiável")]
    NoComposeFile,
    #[error("projeto desconhecido")]
    UnknownProject,
    #[error("compose só funciona com o engine local no WSL")]
    NotLocal,
    #[error("docker compose: {0}")]
    Compose(String),
    #[error("configuração: {0}")]
    Settings(String),
    #[error("Gerenciador de Credenciais: {0}")]
    Credential(String),
    #[error("não foi possível iniciar o engine: {0}")]
    EngineStart(String),
    #[error("o terminal não está aceitando entrada")]
    TerminalBusy,
    #[error("ssh: {0}")]
    Ssh(String),
    #[error("o engine selecionado mudou; confira a tela e tente de novo")]
    HostChanged,
    #[error("host desconhecido")]
    UnknownHost,
    #[error("configuração do engine: {0}")]
    Setup(String),
    #[error("engine offline")]
    Offline,
    #[error("falha ao baixar a imagem: {0}")]
    Pull(String),
    #[error("o engine encerrou a conexão")]
    StreamEnded,
    #[error("hora do engine ausente ou ilegível")]
    BadEngineTime,
    #[error("{}", with_causes(.0))]
    Docker(#[from] bollard::errors::Error),
}

/// O bollard mostra só "client error (Connect)"; a causa útil fica nas fontes do erro.
fn with_causes(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        let cause_text = cause.to_string();
        if !text.contains(&cause_text) {
            text = format!("{text}: {cause_text}");
        }
        source = cause.source();
    }
    text
}
