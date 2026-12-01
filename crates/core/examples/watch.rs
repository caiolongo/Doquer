//! Imprime os CoreEvent no terminal. Enter força a reconexão; q + Enter ou Ctrl+C sai.

use std::time::Instant;

use doquer_core::{
    Config, CoreEvent,
    settings::{Store, data_dir},
};
use tokio::sync::mpsc;

#[tokio::main]
async fn main() -> Result<(), doquer_core::CoreError> {
    let (tx, mut rx) = mpsc::channel(64);
    let store = Store::open(data_dir()?.join("config.toml"));
    let core = doquer_core::start(Config::load(&store.get())?, store.into(), tx);
    let start = Instant::now();

    // Thread comum: ler o stdin pelo tokio impediria o processo de sair no Ctrl+C.
    let (enter_tx, mut enter) = mpsc::channel(1);
    std::thread::spawn(move || {
        let mut line = String::new();
        while matches!(std::io::stdin().read_line(&mut line), Ok(n) if n > 0) {
            if enter_tx.blocking_send(line.trim() == "q").is_err() {
                return;
            }
            line.clear();
        }
    });

    loop {
        tokio::select! {
            event = rx.recv() => match event {
                None => break,
                Some(event) => {
                    print!("[{:8.3}s] ", start.elapsed().as_secs_f32());
                    show(event);
                }
            },
            Some(quit) = enter.recv() => {
                if quit {
                    break;
                }
                core.reconnect();
            }
            _ = tokio::signal::ctrl_c() => break,
        }
    }
    Ok(())
}

/// `{:?}` escapa caracteres de controle: nomes vindos do Docker não são confiáveis.
fn show(event: CoreEvent) {
    match event {
        CoreEvent::Host(name) => println!("host: {name:?}"),
        CoreEvent::Status(status) => println!("{status:?}"),
        // Este exemplo não assina streams.
        CoreEvent::Terminal { .. }
        | CoreEvent::Volumes(_)
        | CoreEvent::Networks(_)
        | CoreEvent::Projects(_)
        | CoreEvent::Logs { .. }
        | CoreEvent::Stats(_)
        | CoreEvent::Pull(_)
        | CoreEvent::Ended { .. } => {}
        CoreEvent::Containers(list) => {
            println!("containers: {}", list.len());
            for c in list {
                println!("    {:?} {:?} {:?} {:?}", c.name, c.image, c.state, c.ports);
            }
        }
        CoreEvent::Images(list) => {
            println!("imagens: {}", list.len());
            for i in list {
                println!("    {:?} {} bytes, {} em uso", i.tags, i.size, i.containers);
            }
        }
    }
}
