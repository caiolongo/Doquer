//! O WSL desliga uma distro ~15 s depois que o último `wsl.exe` sai, mesmo com containers
//! rodando e conexões abertas. Um processo na distro, preso ao nosso stdin, a mantém viva e
//! para o engine (e os containers, com SIGTERM) quando o app fecha ou morre.

use std::process::Stdio;

use tokio::{
    process::{Child, Command},
    time::{Duration, timeout},
};

use crate::CoreError;

const START_TIMEOUT: Duration = Duration::from_secs(60);

/// Texto fixo, sem nada vindo da UI.
/// - O `trap` deixa a parada terminar mesmo se o `wsl.exe` for morto junto com o app.
/// - A trava compartilhada conta as instâncias: só a última a sair para o engine, e quem
///   abre durante uma parada espera ela acabar antes de ligar o engine de novo.
/// - Para o engine inteiro, e não container por container: `docker stop` faria os
///   `restart: unless-stopped` não voltarem na próxima abertura.
/// - O `reset-failed` zera o limite do systemd, que recusa o engine depois de umas quatro
///   partidas em um minuto: abrir e fechar o app em sequência deixaria o engine fora.
const SCRIPT: &str = "trap '' HUP TERM INT; exec 9>/run/doquer.lock; flock -s 9; \
    systemctl reset-failed docker.service docker.socket; \
    systemctl start docker.service; cat >/dev/null; \
    flock -xn 9 && systemctl stop docker.socket docker.service";

const START: &str = "systemctl reset-failed docker.service docker.socket; \
    exec systemctl start docker.service";

/// Liga a distro e o engine. Comando fixo: só a distro vem da configuração, já validada.
pub async fn start_engine(distro: &str) -> Result<(), CoreError> {
    let mut command = Command::new("wsl.exe");
    command
        .args(["-d", distro, "-u", "root", "--exec"])
        .args(["sh", "-c", START])
        .env("WSL_UTF8", "1") // as mensagens do próprio wsl.exe viriam em UTF-16
        .stdin(Stdio::null());
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let fail = |text: String| Err(CoreError::EngineStart(text.trim().to_owned()));
    match timeout(START_TIMEOUT, command.output()).await {
        Err(_) => fail("o systemctl não respondeu".into()),
        Ok(Err(e)) => fail(e.to_string()),
        Ok(Ok(out)) if out.status.success() => Ok(()),
        Ok(Ok(out)) => {
            fail(String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned())
        }
    }
}

#[derive(Default)]
pub struct KeepAlive(Option<Child>);

impl KeepAlive {
    /// Liga a distro se ainda não houver um processo nosso segurando ela.
    pub fn ensure(&mut self, distro: &str) {
        if let Some(child) = &mut self.0
            && matches!(child.try_wait(), Ok(None))
        {
            return;
        }
        let mut command = Command::new("wsl.exe");
        command
            .args(["-d", distro, "-u", "root", "--exec", "sh", "-c", SCRIPT])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // Sem kill_on_drop: ao descartar, o stdin fecha e o script faz a parada.
        #[cfg(windows)]
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        // Sem wsl.exe, o engine pode estar acessível mesmo assim; a conexão dirá.
        self.0 = command.spawn().ok();
    }
}
