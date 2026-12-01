//! Terminal dentro de um container: `exec` com TTY ligado à UI.

use std::sync::Arc;

use bollard::{
    Docker,
    exec::{StartExecOptions, StartExecResults},
    models::ExecConfig,
    query_parameters::ResizeExecOptionsBuilder,
};
use futures_util::StreamExt;
use tokio::{
    io::AsyncWriteExt,
    sync::{Semaphore, mpsc},
};

use crate::{CoreError, CoreEvent};

/// Bytes que podem estar a caminho da UI sem confirmação. Acima disso a leitura espera,
/// e quem segura a saída é o próprio programa no container.
const WINDOW: usize = 256 * 1024;
const CHUNK: usize = 16 * 1024;
pub const MAX_INPUT: usize = 1024 * 1024;
/// Texto fixo: bash se houver, senão sh. Antes, o shell informa o próprio PID (que o `exec`
/// preserva) numa sequência que só o núcleo vê.
const SHELL: &str =
    "printf '\\033]doquer;%s\\007' $$; command -v bash >/dev/null 2>&1 && exec bash || exec sh";

/// O engine não encerra o `exec` quando a conexão cai: o shell ficaria no container para
/// sempre. Ao sair por qualquer caminho, inclusive cancelamento, faz o que um terminal de
/// verdade faz: SIGHUP no líder da sessão, e o kernel avisa o programa em primeiro plano.
struct Hangup {
    docker: Docker,
    container: String,
    pid: Option<u32>,
}

impl Drop for Hangup {
    fn drop(&mut self) {
        let Some(pid) = self.pid else { return };
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let (docker, container) = (self.docker.clone(), self.container.clone());
        runtime.spawn(async move {
            // `pid` é um número: não há o que injetar.
            let kill = format!("kill -HUP {pid}; sleep 1; kill -KILL {pid} 2>/dev/null");
            let config = ExecConfig {
                cmd: Some(["/bin/sh", "-c", &kill].map(String::from).into()),
                ..Default::default()
            };
            let options = StartExecOptions {
                detach: true,
                ..Default::default()
            };
            if let Ok(exec) = docker.create_exec(&container, config).await {
                let _ = docker.start_exec(&exec.id, Some(options)).await;
            }
        });
    }
}

/// Separa o PID do começo da saída. `None` enquanto a sequência não chegou inteira.
fn take_pid(start: &[u8]) -> Option<(Option<u32>, &[u8])> {
    const PREFIX: &[u8] = b"\x1b]doquer;";
    let n = start.len().min(PREFIX.len());
    if start[..n] != PREFIX[..n] || start.len() > 64 {
        return Some((None, start)); // outra coisa: segue tudo para a tela
    }
    let end = start.iter().position(|&b| b == 7)?;
    let pid = std::str::from_utf8(&start[PREFIX.len()..end])
        .ok()?
        .parse()
        .ok();
    // 1 é o processo principal do container: matar ele pararia o container.
    Some((pid.filter(|&p: &u32| p > 1), &start[end + 1..]))
}

pub enum Input {
    Data(String),
    Resize { cols: u16, rows: u16 },
}

/// Lado da UI de um terminal aberto.
pub struct Terminal {
    pub input: mpsc::Sender<Input>,
    credit: Arc<Semaphore>,
}

pub struct Ends {
    input: mpsc::Receiver<Input>,
    credit: Arc<Semaphore>,
}

pub fn pair() -> (Terminal, Ends) {
    let (tx, rx) = mpsc::channel(256);
    let credit = Arc::new(Semaphore::new(WINDOW));
    (
        Terminal {
            input: tx,
            credit: credit.clone(),
        },
        Ends { input: rx, credit },
    )
}

impl Terminal {
    /// A UI desenhou `n` bytes. Nunca passa do tamanho da janela.
    pub fn ack(&self, n: usize) {
        let room = WINDOW.saturating_sub(self.credit.available_permits());
        self.credit.add_permits(n.min(room));
    }
}

pub async fn run(
    docker: Docker,
    tx: &mpsc::Sender<CoreEvent>,
    sub_id: u32,
    id: &str,
    mut ends: Ends,
) -> Result<(), CoreError> {
    let config = ExecConfig {
        attach_stdin: Some(true),
        attach_stdout: Some(true),
        attach_stderr: Some(true),
        tty: Some(true),
        env: Some(vec!["TERM=xterm-256color".into()]),
        cmd: Some(["/bin/sh", "-c", SHELL].map(String::from).into()),
        ..Default::default()
    };
    let exec = docker.create_exec(id, config).await?.id;
    let options = StartExecOptions {
        tty: true,
        output_capacity: Some(CHUNK),
        ..Default::default()
    };
    let StartExecResults::Attached {
        mut output,
        mut input,
    } = docker.start_exec(&exec, Some(options)).await?
    else {
        return Err(CoreError::StreamEnded);
    };

    let mut hangup = Hangup {
        docker: docker.clone(),
        container: id.to_owned(),
        pid: None,
    };
    // Leitura e escrita andam separadas: com a saída cheia, uma escrita parada não pode
    // impedir a leitura que a destravaria.
    let reader = async {
        let mut decoder = Decoder::default();
        let mut start: Option<Vec<u8>> = Some(Vec::new());
        while let Some(chunk) = output.next().await {
            let mut bytes = chunk?.into_bytes().to_vec();
            if let Some(buffer) = &mut start {
                buffer.append(&mut bytes);
                let Some((pid, rest)) = take_pid(buffer) else {
                    continue;
                };
                hangup.pid = pid;
                bytes = rest.to_vec();
                start = None;
            }
            for part in bytes.chunks(CHUNK) {
                let text = decoder.push(part);
                if text.is_empty() {
                    continue;
                }
                // Conta o texto enviado, que é o que a UI confirma.
                let size = text.len() as u32;
                if let Ok(permit) = ends.credit.acquire_many(size).await {
                    permit.forget();
                }
                let _ = tx.send(CoreEvent::Terminal { sub_id, text }).await;
            }
        }
        // O shell já saiu: o PID pode ser reaproveitado e não deve ser tocado.
        hangup.pid = None;
        Ok(())
    };
    let writer = async {
        while let Some(message) = ends.input.recv().await {
            match message {
                Input::Data(text) => {
                    let sent = async {
                        input.write_all(text.as_bytes()).await?;
                        input.flush().await
                    };
                    if sent.await.is_err() {
                        break;
                    }
                }
                Input::Resize { cols, rows } => {
                    let size = ResizeExecOptionsBuilder::new()
                        .w(cols.into())
                        .h(rows.into())
                        .build();
                    let _ = docker.resize_exec(&exec, size).await;
                }
            }
        }
    };
    tokio::select! {
        result = reader => result,
        () = writer => Ok(()),
    }
}

/// UTF-8 incremental: um caractere pode vir partido entre dois pedaços.
#[derive(Default)]
struct Decoder {
    rest: Vec<u8>,
}

impl Decoder {
    fn push(&mut self, bytes: &[u8]) -> String {
        self.rest.extend_from_slice(bytes);
        // Se só falta o fim do último caractere, ele espera; byte inválido vira "�".
        let keep = match std::str::from_utf8(&self.rest) {
            Err(e) if e.error_len().is_none() => self.rest.len() - e.valid_up_to(),
            Err(_) => incomplete_tail(&self.rest),
            Ok(_) => 0,
        };
        let tail = self.rest.split_off(self.rest.len() - keep);
        let text = String::from_utf8_lossy(&self.rest).into_owned();
        self.rest = tail;
        text
    }
}

/// Tamanho do caractere incompleto no fim, se houver.
fn incomplete_tail(bytes: &[u8]) -> usize {
    (1..=bytes.len().min(3))
        .find(|&n| {
            let tail = &bytes[bytes.len() - n..];
            tail[0] >= 0xC0
                && matches!(std::str::from_utf8(tail), Err(e) if e.error_len().is_none())
        })
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_split_characters() {
        let text = "ação 🐳 fim";
        for size in 1..6 {
            let mut d = Decoder::default();
            let out: String = text.as_bytes().chunks(size).map(|c| d.push(c)).collect();
            assert_eq!(out, text);
        }
        let mut d = Decoder::default();
        assert_eq!(d.push(b"a\xffb\xc3"), "a\u{fffd}b");
        assert_eq!(d.push(b"\xa7"), "ç");
    }

    #[test]
    fn pid_comes_out_of_the_start_only() {
        assert_eq!(take_pid(b"\x1b]doq"), None);
        assert_eq!(take_pid(b"\x1b]doquer;42"), None);
        assert_eq!(
            take_pid(b"\x1b]doquer;42\x07/ # "),
            Some((Some(42), &b"/ # "[..]))
        );
        assert_eq!(take_pid(b"/ # oi"), Some((None, &b"/ # oi"[..])));
        for hostile in ["1", "0", "-1", "1;id", "99999999999", ""] {
            let text = format!("\x1b]doquer;{hostile}\x07");
            assert_eq!(take_pid(text.as_bytes()).unwrap().0, None, "{hostile}");
        }
        assert_eq!(
            take_pid(&[b"\x1b]doquer;".as_slice(), &[b'1'; 80]].concat())
                .unwrap()
                .0,
            None
        );
    }

    #[test]
    fn ack_never_exceeds_the_window() {
        let (terminal, ends) = pair();
        terminal.ack(usize::MAX);
        assert_eq!(ends.credit.available_permits(), WINDOW);
        ends.credit.try_acquire_many(1000).unwrap().forget();
        terminal.ack(400);
        assert_eq!(ends.credit.available_permits(), WINDOW - 600);
    }
}
