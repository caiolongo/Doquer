//! Iniciar com o Windows: um valor em HKCU\...\Run, só do usuário atual.

use std::{env, process::Command};

const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = "Doquer";
pub const HIDDEN: &str = "--hidden";

fn reg(args: &[&str]) -> std::io::Result<bool> {
    let mut command = Command::new("reg.exe");
    command.args(args);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    Ok(command.output()?.status.success())
}

pub fn enabled() -> bool {
    reg(&["query", KEY, "/v", VALUE]).unwrap_or(false)
}

pub fn set(on: bool) -> Result<(), String> {
    if on == enabled() {
        return Ok(());
    }
    let done = if on {
        let exe = env::current_exe().map_err(|e| e.to_string())?;
        let data = format!("\"{}\" {HIDDEN}", exe.display());
        reg(&["add", KEY, "/v", VALUE, "/t", "REG_SZ", "/d", &data, "/f"])
    } else {
        reg(&["delete", KEY, "/v", VALUE, "/f"])
    };
    match done {
        Ok(true) => Ok(()),
        Ok(false) => Err("não foi possível alterar o registro do Windows".into()),
        Err(e) => Err(e.to_string()),
    }
}
