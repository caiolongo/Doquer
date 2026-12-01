//! Engine remoto por SSH, como o `docker` faz: cada conexão é um `ssh` que roda
//! `docker system dial-stdio` no servidor. Não abre porta nenhuma neste computador, então
//! nenhum outro programa local ganha acesso ao engine remoto.
//!
//! Chaves, agente e servidores conhecidos são os do próprio OpenSSH. Senha interativa não
//! funciona, e servidor desconhecido é recusado: o primeiro acesso é feito no terminal.

use std::{
    env, io,
    path::PathBuf,
    pin::Pin,
    process::Stdio,
    sync::{Arc, Mutex, PoisonError},
    task::{Context, Poll},
    time::Duration,
};

use bollard::{API_DEFAULT_VERSION, Docker};
use hyper::rt::ReadBufCursor;
use hyper_util::{
    client::legacy::{
        Client,
        connect::{Connected, Connection},
    },
    rt::{TokioExecutor, TokioIo, TokioTimer},
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, ReadBuf},
    process::{Child, ChildStdin, ChildStdout, Command},
};

use crate::{CoreError, validate};

const IDLE: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    user: Option<String>,
    host: String,
    port: Option<u16>,
}

impl Target {
    /// `ssh://[usuário@]host[:porta]`, sem caminho.
    pub fn parse(url: &str) -> Result<Self, CoreError> {
        let invalid = || CoreError::Invalid {
            field: "endereço ssh",
        };
        let rest = url.strip_prefix("ssh://").ok_or_else(invalid)?;
        let (user, rest) = match rest.split_once('@') {
            Some((user, rest)) => (Some(user.to_owned()), rest),
            None => (None, rest),
        };
        let (host, port) = match rest.split_once(':') {
            Some((host, port)) if port.bytes().all(|b| b.is_ascii_digit()) => {
                let port: u16 = port.parse().map_err(|_| invalid())?;
                (host, Some(port))
            }
            Some(_) => return Err(invalid()),
            None => (rest, None),
        };
        // Começar por letra ou número impede que vire uma opção do ssh (-oProxyCommand=...).
        if !validate::is_ssh_word(host)
            || user.as_deref().is_some_and(|u| !validate::is_ssh_word(u))
            || port == Some(0)
        {
            return Err(invalid());
        }
        Ok(Self {
            user,
            host: host.to_owned(),
            port,
        })
    }

    fn args(&self) -> Vec<String> {
        let mut args: Vec<String> = [
            "-T",
            "-o",
            "BatchMode=yes",
            "-o",
            "ConnectTimeout=10",
            "-o",
            "ServerAliveInterval=15",
            "-o",
            "ServerAliveCountMax=3",
            "-o",
            "ForwardAgent=no",
            "-o",
            "ClearAllForwardings=yes",
            "-o",
            "PermitLocalCommand=no",
        ]
        .map(String::from)
        .into();
        if let Some(port) = self.port {
            args.extend(["-p".into(), port.to_string()]);
        }
        if let Some(user) = &self.user {
            args.extend(["-l".into(), user.clone()]);
        }
        args.extend(["--", &self.host, "docker", "system", "dial-stdio"].map(String::from));
        args
    }
}

/// O OpenSSH do Windows pelo caminho completo: um `ssh.exe` solto no PATH não é usado.
fn program() -> PathBuf {
    match env::var_os("SystemRoot") {
        Some(root) => PathBuf::from(root).join(r"System32\OpenSSH\ssh.exe"),
        None => "ssh".into(),
    }
}

/// O que o último `ssh` escreveu no stderr. É onde está o motivo de uma falha.
#[derive(Clone, Default)]
pub struct LastError(Arc<Mutex<String>>);

impl LastError {
    pub fn get(&self) -> String {
        let text = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        text.trim().to_owned()
    }

    fn set(&self, text: String) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = text;
    }
}

pub fn client(url: &str, timeout: u64) -> Result<(Docker, LastError), CoreError> {
    let target = Target::parse(url)?;
    client_with(program(), target.args(), timeout)
}

fn client_with(
    program: PathBuf,
    args: Vec<String>,
    timeout: u64,
) -> Result<(Docker, LastError), CoreError> {
    let errors = LastError::default();
    let connector = Connector {
        program,
        args: args.into(),
        errors: errors.clone(),
    };
    let client = Client::builder(TokioExecutor::new())
        .pool_timer(TokioTimer::new())
        .pool_idle_timeout(IDLE)
        .pool_max_idle_per_host(4)
        .build(connector);
    let transport = move |request| {
        let response = client.request(request);
        async move { Ok(response.await?) }
    };
    // O endereço só preenche o cabeçalho Host; quem conecta é o ssh.
    let docker = Docker::connect_with_custom_transport(
        transport,
        Some("http://docker"),
        timeout,
        API_DEFAULT_VERSION,
    )?;
    Ok((docker, errors))
}

#[derive(Clone)]
struct Connector {
    program: PathBuf,
    args: Arc<[String]>,
    errors: LastError,
}

impl tower_service::Service<hyper::Uri> for Connector {
    type Response = Pipe;
    type Error = io::Error;
    type Future = std::future::Ready<io::Result<Pipe>>;

    fn poll_ready(&mut self, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, _: hyper::Uri) -> Self::Future {
        std::future::ready(self.spawn())
    }
}

impl Connector {
    fn spawn(&self) -> io::Result<Pipe> {
        let mut command = Command::new(&self.program);
        command
            .args(self.args.iter())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(windows)]
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        let mut child = command.spawn()?;
        let missing = || io::Error::other("ssh sem stdin ou stdout");
        let stdin = child.stdin.take().ok_or_else(missing)?;
        let stdout = child.stdout.take().ok_or_else(missing)?;
        if let Some(mut stderr) = child.stderr.take() {
            let errors = self.errors.clone();
            tokio::spawn(async move {
                let mut text = Vec::new();
                let mut buffer = [0; 1024];
                while let Ok(n @ 1..) = stderr.read(&mut buffer).await {
                    text.extend_from_slice(&buffer[..n]);
                    let start = text.len().saturating_sub(2048);
                    text.drain(..start);
                    errors.set(String::from_utf8_lossy(&text).into_owned());
                }
            });
        }
        Ok(Pipe(TokioIo::new(Process {
            stdin,
            stdout,
            _child: child,
        })))
    }
}

/// stdin e stdout do `ssh` como uma conexão só. Ao ser descartado, encerra o processo.
struct Process {
    stdin: ChildStdin,
    stdout: ChildStdout,
    _child: Child,
}

impl AsyncRead for Process {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stdout).poll_read(cx, buf)
    }
}

impl AsyncWrite for Process {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.stdin).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stdin).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stdin).poll_shutdown(cx)
    }
}

struct Pipe(TokioIo<Process>);

impl Connection for Pipe {
    fn connected(&self) -> Connected {
        Connected::new()
    }
}

impl hyper::rt::Read for Pipe {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: ReadBufCursor<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_read(cx, buf)
    }
}

impl hyper::rt::Write for Pipe {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.0).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_addresses() {
        let t = Target::parse("ssh://eu@srv.exemplo.com:2222").unwrap();
        let args = t.args();
        assert_eq!(
            args[args.len() - 9..],
            [
                "-p",
                "2222",
                "-l",
                "eu",
                "--",
                "srv.exemplo.com",
                "docker",
                "system",
                "dial-stdio"
            ]
        );
        assert!(Target::parse("ssh://servidor").is_ok());
    }

    #[test]
    fn refuses_anything_that_could_become_an_option_or_a_command() {
        for bad in [
            "",
            "ssh://",
            "ssh://-oProxyCommand=calc",
            "ssh://-l@host",
            "ssh://a b",
            "ssh://host/caminho",
            "ssh://host:22:22",
            "ssh://host:0",
            "ssh://host:99999",
            "ssh://host:-p",
            "ssh://a@b@c",
            "ssh://host;id",
            "ssh://$(id)",
            "ssh://host\nid",
            "tcp://host",
        ] {
            assert!(Target::parse(bad).is_err(), "{bad:?}");
        }
    }

    /// Precisa do engine local no ar: usa o `wsl.exe` no lugar do `ssh`, com o mesmo
    /// `docker system dial-stdio` do outro lado.
    #[tokio::test]
    #[ignore = "precisa do engine local"]
    async fn talks_to_a_real_engine_over_stdio() {
        let args = ["-d", "Ubuntu", "--exec", "docker", "system", "dial-stdio"];
        let (docker, _) = client_with("wsl.exe".into(), args.map(String::from).into(), 30).unwrap();
        assert_eq!(docker.ping().await.unwrap(), "OK");
        let calls = (0..6).map(|_| docker.version());
        for version in futures_util::future::join_all(calls).await {
            assert!(version.unwrap().version.is_some());
        }
    }

    /// Precisa de um servidor SSH com docker. Opções extras do ssh (chave, known_hosts) em
    /// `DOQUER_TEST_SSH`, separadas por `|`; o endereço em `DOQUER_TEST_SSH_URL`.
    #[tokio::test]
    #[ignore = "precisa de um servidor ssh"]
    async fn works_over_a_real_ssh() {
        use bollard::exec::StartExecResults;
        use bollard::models::ExecConfig;
        use bollard::query_parameters::ListContainersOptionsBuilder;
        use futures_util::StreamExt;
        use tokio::io::AsyncWriteExt;

        let var = |name| env::var(name).unwrap();
        let mut args: Vec<String> = var("DOQUER_TEST_SSH")
            .split('|')
            .map(String::from)
            .collect();
        args.extend(Target::parse(&var("DOQUER_TEST_SSH_URL")).unwrap().args());
        let (docker, errors) = client_with(program(), args, 30).unwrap();
        let ping = docker.ping().await;
        assert!(ping.is_ok(), "{ping:?} {}", errors.get());

        let options = ListContainersOptionsBuilder::new().all(true).build();
        let calls = (0..4).map(|_| docker.list_containers(Some(options.clone())));
        let mut lists = futures_util::future::join_all(calls).await;
        let list = lists.remove(0).unwrap();
        assert!(lists.into_iter().all(|l| l.is_ok()));
        // Não o próprio servidor ssh, se ele for um container: o teste reinicia o alvo.
        let is_web = |c: &&bollard::models::ContainerSummary| {
            c.names.iter().flatten().any(|n| n == "/dq-web")
        };
        let target = list.iter().find(is_web).unwrap().id.clone().unwrap();

        // Conexão sequestrada (terminal) por cima do ssh, nos dois sentidos.
        let config = ExecConfig {
            attach_stdin: Some(true),
            attach_stdout: Some(true),
            tty: Some(true),
            cmd: Some(vec!["sh".into()]),
            ..Default::default()
        };
        let mut events = docker.events(None);
        let exec = docker.create_exec(&target, config).await.unwrap().id;
        let StartExecResults::Attached {
            mut output,
            mut input,
        } = docker.start_exec(&exec, None).await.unwrap()
        else {
            panic!("sem attach")
        };
        input.write_all(b"echo r-$((40+2)); exit\n").await.unwrap();
        input.flush().await.unwrap();
        let mut text = String::new();
        while let Some(Ok(chunk)) = output.next().await {
            text += &chunk.to_string();
        }
        assert!(text.contains("r-42"), "{text}");

        // O /events fica aberto numa conexão própria enquanto as outras trabalham.
        let wait = Duration::from_secs(20);
        tokio::spawn({
            let docker = docker.clone();
            async move {
                tokio::time::sleep(Duration::from_secs(2)).await;
                let _ = docker.restart_container(&target, None).await;
            }
        });
        let event = tokio::time::timeout(wait, events.next()).await.unwrap();
        assert!(event.unwrap().is_ok());

        if env::var_os("DOQUER_TEST_HOLD").is_some() {
            println!("HOLDING");
            while events.next().await.is_some() {}
        }
    }
}
