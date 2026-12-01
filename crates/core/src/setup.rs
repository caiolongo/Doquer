//! Primeira configuração: instala o engine na distro e gera os certificados. Os scripts vão
//! dentro do executável, então funcionam em qualquer instalação e ninguém os troca no disco.

use std::process::Stdio;

use tokio::{
    io::AsyncWriteExt,
    process::Command,
    time::{Duration, timeout},
};

use crate::CoreError;

const SETUP: &str = include_str!("../../../scripts/setup-wsl-engine.sh");
const CERTS: &str = include_str!("../../../scripts/gen-certs.sh");
const STEP: Duration = Duration::from_secs(90);

/// Texto fixo. Apaga a pasta temporária e espera um Enter, para a saída poder ser lida.
const RUN: &str = "bash ./setup-wsl-engine.sh; r=$?; rm -rf -- \"$PWD\"; echo; \
    read -rp 'Pressione Enter para fechar. ' _; exit $r";

fn fail<T>(text: impl ToString) -> Result<T, CoreError> {
    Err(CoreError::Setup(text.to_string().trim().to_owned()))
}

fn wsl(args: &[&str]) -> Command {
    let mut command = Command::new("wsl.exe");
    command
        .args(args)
        .env("WSL_UTF8", "1") // as mensagens do próprio wsl.exe viriam em UTF-16
        .stdin(Stdio::null());
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    command
}

/// Roda e devolve a saída; `input` vai para o stdin.
async fn output(args: &[&str], input: &str) -> Result<String, CoreError> {
    let mut command = wsl(args);
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let run = async {
        let mut child = command.spawn()?;
        if let Some(mut stdin) = child.stdin.take() {
            // Se o outro lado fechou antes, o código de saída conta o motivo.
            let _ = stdin.write_all(input.as_bytes()).await;
        }
        child.wait_with_output().await
    };
    match timeout(STEP, run).await {
        Err(_) => fail("o WSL não respondeu"),
        Ok(Err(e)) => fail(format!("não foi possível rodar o wsl.exe: {e}")),
        Ok(Ok(out)) if out.status.success() => {
            Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
        }
        Ok(Ok(out)) => fail(String::from_utf8_lossy(&[out.stdout, out.stderr].concat())),
    }
}

/// Abre um console com a instalação e espera ela acabar.
pub async fn run(distro: &str) -> Result<(), CoreError> {
    let installed = output(&["-l", "-q"], "").await.unwrap_or_default();
    if !has_distro(&installed, distro) {
        return fail(format!(
            "a distro {distro} não está instalada no WSL. Abra o PowerShell como administrador, \
             rode \"wsl --install -d {distro}\", reinicie o computador e tente de novo"
        ));
    }
    // Pasta só do root, com nome imprevisível: ninguém troca o script antes de ele rodar.
    let root = ["-d", distro, "-u", "root", "--exec"];
    let dir = output(
        &[&root[..], &["mktemp", "-d", "/tmp/doquer-setup.XXXXXXXXXX"]].concat(),
        "",
    )
    .await?;
    if !is_temp_dir(&dir) {
        return fail("pasta temporária inesperada");
    }
    for (name, text) in [("setup-wsl-engine.sh", SETUP), ("gen-certs.sh", CERTS)] {
        let path = format!("{dir}/{name}");
        // O git pode ter convertido as quebras de linha no checkout.
        let text = text.replace('\r', "");
        output(&[&root[..], &["tee", &path]].concat(), &text).await?;
    }
    let mut command = Command::new("wsl.exe");
    command.args([
        "-d", distro, "-u", "root", "--cd", &dir, "--exec", "bash", "-c", RUN,
    ]);
    #[cfg(windows)]
    command.creation_flags(0x0000_0010); // CREATE_NEW_CONSOLE
    match command.status().await {
        Ok(status) if status.success() => Ok(()),
        Ok(_) => fail("a configuração não terminou; o motivo está na janela que abriu"),
        Err(e) => fail(e),
    }
}

fn has_distro(list: &str, distro: &str) -> bool {
    list.lines().any(|l| {
        l.trim_matches(['\0', '\r', ' '])
            .eq_ignore_ascii_case(distro)
    })
}

fn is_temp_dir(dir: &str) -> bool {
    dir.strip_prefix("/tmp/doquer-setup.")
        .is_some_and(|rest| rest.len() == 10 && rest.bytes().all(|b| b.is_ascii_alphanumeric()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_distro_by_exact_name() {
        let list = "Ubuntu-24.04\r\nubuntu\r\ndocker-desktop\r\n";
        assert!(has_distro(list, "Ubuntu"));
        assert!(has_distro(list, "Ubuntu-24.04"));
        assert!(!has_distro(list, "Ubuntu-24"));
        assert!(!has_distro("", "Ubuntu"));
    }

    #[test]
    fn only_its_own_temp_dir() {
        assert!(is_temp_dir("/tmp/doquer-setup.Ab3dEf9hIj"));
        for bad in [
            "",
            "/tmp",
            "/tmp/doquer-setup.",
            "/tmp/doquer-setup.abc/../..",
            "/",
        ] {
            assert!(!is_temp_dir(bad), "{bad}");
        }
    }

    #[test]
    fn scripts_are_inside_the_binary() {
        assert!(SETUP.starts_with("#!/usr/bin/env bash") && SETUP.contains("gen-certs.sh"));
        assert!(CERTS.starts_with("#!/usr/bin/env bash"));
    }
}
