//! Streams que só existem enquanto a UI pede: logs, stats e pull.

use std::{collections::HashMap, time::Duration};

use bollard::{
    Docker,
    auth::DockerCredentials,
    container::LogOutput,
    models::{ContainerCpuStats, ContainerStatsResponse, CreateImageInfo},
    query_parameters::{CreateImageOptionsBuilder, LogsOptionsBuilder, StatsOptionsBuilder},
};
use futures_util::StreamExt;
use tokio::{
    sync::mpsc,
    time::{Instant, sleep_until},
};

use crate::{
    CoreError, CoreEvent,
    model::{LogLine, LogStream, PullProgress, StatsSample},
};

const LOG_INTERVAL: Duration = Duration::from_millis(50);
/// Intervalo enquanto o container produz mais do que cabe num lote.
const FLOOD_INTERVAL: Duration = Duration::from_millis(250);
const PULL_INTERVAL: Duration = Duration::from_millis(100);
/// Acima disso num mesmo lote, as linhas mais antigas são descartadas e contadas:
/// um container que despeja log sem parar não pode travar a UI.
const MAX_BATCH: usize = 500;
/// Linhas maiores são quebradas.
const MAX_LINE: usize = 8 * 1024;

type Events = mpsc::Sender<CoreEvent>;

/// Junta os pedaços de cada saída em linhas. Containers com TTY mandam pedaços arbitrários.
#[derive(Default)]
struct Lines {
    partial: [Vec<u8>; 2],
    batch: std::collections::VecDeque<LogLine>,
    dropped: usize,
}

impl Lines {
    fn push(&mut self, output: LogOutput) {
        let (stream, message) = match output {
            LogOutput::StdErr { message } => (LogStream::Stderr, message),
            LogOutput::StdOut { message }
            | LogOutput::StdIn { message }
            | LogOutput::Console { message } => (LogStream::Stdout, message),
        };
        for piece in message.split_inclusive(|&b| b == b'\n') {
            let partial = &mut self.partial[stream as usize];
            partial.extend_from_slice(piece);
            if partial.ends_with(b"\n") {
                self.finish(stream);
            } else {
                while self.partial[stream as usize].len() >= MAX_LINE {
                    let rest = self.partial[stream as usize].split_off(MAX_LINE);
                    self.finish(stream);
                    self.partial[stream as usize] = rest;
                }
            }
        }
    }

    fn finish(&mut self, stream: LogStream) {
        let line = std::mem::take(&mut self.partial[stream as usize]);
        for part in line.chunks(MAX_LINE) {
            self.batch.push_back(LogLine {
                stream,
                text: clean(part),
            });
        }
        while self.batch.len() > MAX_BATCH {
            self.batch.pop_front();
            self.dropped += 1;
        }
    }

    fn flush_partials(&mut self) {
        for stream in [LogStream::Stdout, LogStream::Stderr] {
            self.finish(stream);
        }
    }

    fn take(&mut self, sub_id: u32) -> CoreEvent {
        CoreEvent::Logs {
            sub_id,
            lines: std::mem::take(&mut self.batch).into(),
            dropped: std::mem::take(&mut self.dropped),
        }
    }
}

/// Texto sem sequências ANSI nem caracteres de controle (menos a tabulação).
fn clean(line: &[u8]) -> String {
    let text = String::from_utf8_lossy(line);
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => match chars.next() {
                // CSI: termina num caractere de '@' a '~'.
                Some('[') => {
                    for c in chars.by_ref() {
                        if ('@'..='~').contains(&c) {
                            break;
                        }
                    }
                }
                // OSC: termina em BEL ou ESC \.
                Some(']') => {
                    while let Some(c) = chars.next() {
                        if c == '\u{7}' {
                            break;
                        }
                        if c == '\u{1b}' {
                            chars.next_if_eq(&'\\');
                            break;
                        }
                    }
                }
                _ => {}
            },
            '\t' => out.push(c),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

pub async fn logs(
    docker: Docker,
    tx: &Events,
    sub_id: u32,
    id: &str,
    tail: u32,
) -> Result<(), CoreError> {
    let options = LogsOptionsBuilder::new()
        .follow(true)
        .stdout(true)
        .stderr(true)
        .tail(&tail.to_string())
        .build();
    let stream = docker.logs(id, Some(options));
    futures_util::pin_mut!(stream);
    let mut lines = Lines::default();
    let mut interval = LOG_INTERVAL;
    let mut send_at: Option<Instant> = None;
    loop {
        tokio::select! {
            biased;
            _ = sleep_until(send_at.unwrap_or_else(Instant::now)), if send_at.is_some() => {
                send_at = None;
                interval = if lines.dropped > 0 { FLOOD_INTERVAL } else { LOG_INTERVAL };
                let _ = tx.send(lines.take(sub_id)).await;
            }
            item = stream.next() => match item {
                Some(Ok(output)) => {
                    lines.push(output);
                    if !lines.batch.is_empty() {
                        send_at.get_or_insert_with(|| Instant::now() + interval);
                    }
                }
                end => {
                    lines.flush_partials();
                    if !lines.batch.is_empty() {
                        let _ = tx.send(lines.take(sub_id)).await;
                    }
                    return match end {
                        Some(Err(error)) => Err(error.into()),
                        _ => Ok(()),
                    };
                }
            }
        }
    }
}

pub async fn stats(docker: Docker, tx: &Events, sub_id: u32, id: &str) -> Result<(), CoreError> {
    let options = StatsOptionsBuilder::new().stream(true).build();
    let stream = docker.stats(id, Some(options));
    futures_util::pin_mut!(stream);
    while let Some(sample) = stream.next().await {
        let _ = tx.send(CoreEvent::Stats(to_sample(sub_id, &sample?))).await;
    }
    Ok(())
}

fn to_sample(sub_id: u32, s: &ContainerStatsResponse) -> StatsSample {
    let memory = s.memory_stats.as_ref();
    let usage = memory.and_then(|m| m.usage).unwrap_or(0);
    // Como o `docker stats`: o cache de arquivos que pode ser liberado não conta.
    let cache = memory
        .and_then(|m| m.stats.as_ref())
        .and_then(|m| m.get("inactive_file").or(m.get("total_inactive_file")))
        .copied()
        .unwrap_or(0);
    let networks = || s.networks.iter().flat_map(|n| n.values());
    StatsSample {
        sub_id,
        cpu_percent: cpu_percent(s.cpu_stats.as_ref(), s.precpu_stats.as_ref()),
        mem_bytes: usage.saturating_sub(cache),
        mem_limit: memory.and_then(|m| m.limit).unwrap_or(0),
        net_rx: networks().filter_map(|n| n.rx_bytes).sum(),
        net_tx: networks().filter_map(|n| n.tx_bytes).sum(),
    }
}

/// Na primeira amostra não há leitura anterior (`system_cpu_usage` ausente): devolve 0.
fn cpu_percent(now: Option<&ContainerCpuStats>, before: Option<&ContainerCpuStats>) -> f64 {
    let read =
        |s: &ContainerCpuStats| Some((s.cpu_usage.as_ref()?.total_usage?, s.system_cpu_usage?));
    let (Some(now), Some((cpu0, system0))) = (now, before.and_then(read)) else {
        return 0.0;
    };
    let Some((cpu1, system1)) = read(now) else {
        return 0.0;
    };
    let system = system1.saturating_sub(system0);
    if system == 0 {
        return 0.0;
    }
    let cpus = now.online_cpus.unwrap_or(1).max(1);
    cpu1.saturating_sub(cpu0) as f64 / system as f64 * f64::from(cpus) * 100.0
}

/// Sem tag nem digest a API baixaria todas as tags; como o `docker pull`, usa `latest`.
fn with_tag(reference: &str) -> String {
    let last = reference.rsplit('/').next().unwrap_or(reference);
    if last.contains([':', '@']) {
        reference.to_owned()
    } else {
        format!("{reference}:latest")
    }
}

pub async fn pull(
    docker: Docker,
    tx: &Events,
    sub_id: u32,
    reference: &str,
    credentials: Option<DockerCredentials>,
) -> Result<(), CoreError> {
    let options = CreateImageOptionsBuilder::new()
        .from_image(&with_tag(reference))
        .build();
    let stream = docker.create_image(Some(options), None, credentials);
    futures_util::pin_mut!(stream);
    // Só o último estado de cada camada interessa; o engine manda dezenas por segundo.
    let mut layers: HashMap<String, PullProgress> = HashMap::new();
    let mut send_at: Option<Instant> = None;
    loop {
        tokio::select! {
            _ = sleep_until(send_at.unwrap_or_else(Instant::now)), if send_at.is_some() => {
                send_at = None;
                for (_, progress) in layers.drain() {
                    let _ = tx.send(CoreEvent::Pull(progress)).await;
                }
            }
            item = stream.next() => match item {
                Some(item) => {
                    let progress = to_progress(sub_id, item?)?;
                    layers.insert(progress.layer.clone(), progress);
                    send_at.get_or_insert_with(|| Instant::now() + PULL_INTERVAL);
                }
                None => return Ok(()),
            }
        }
    }
}

fn to_progress(pull_id: u32, info: CreateImageInfo) -> Result<PullProgress, CoreError> {
    if let Some(error) = info.error_detail {
        return Err(CoreError::Pull(error.message.unwrap_or_default()));
    }
    let detail = info.progress_detail;
    Ok(PullProgress {
        pull_id,
        layer: info.id.unwrap_or_default(),
        status: info.status.unwrap_or_default(),
        current: detail.as_ref().and_then(|d| d.current),
        total: detail.as_ref().and_then(|d| d.total),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use bollard::models::ContainerCpuUsage;

    fn out(text: &str) -> LogOutput {
        LogOutput::StdOut {
            message: text.as_bytes().to_vec().into(),
        }
    }

    fn texts(lines: &Lines) -> Vec<&str> {
        lines.batch.iter().map(|l| l.text.as_str()).collect()
    }

    #[test]
    fn joins_pieces_and_keeps_streams_apart() {
        let mut lines = Lines::default();
        lines.push(out("meia "));
        lines.push(LogOutput::StdErr {
            message: "erro\n".into(),
        });
        lines.push(out("linha\r\noutra\n\nresto"));
        assert_eq!(texts(&lines), ["erro", "meia linha", "outra", ""]);
        lines.flush_partials();
        assert_eq!(lines.batch.back().unwrap().text, "resto");
    }

    #[test]
    fn utf8_split_between_pieces_survives() {
        let mut lines = Lines::default();
        let (a, b) = "ção\n".as_bytes().split_at(1);
        for part in [a, b] {
            lines.push(LogOutput::Console {
                message: part.to_vec().into(),
            });
        }
        assert_eq!(texts(&lines), ["ção"]);
    }

    #[test]
    fn floods_and_endless_lines_are_bounded() {
        let mut lines = Lines::default();
        for i in 0..MAX_BATCH + 3 {
            lines.push(out(&format!("{i}\n")));
        }
        assert_eq!((lines.batch.len(), lines.dropped), (MAX_BATCH, 3));
        assert_eq!(lines.batch[0].text, "3");

        let mut lines = Lines::default();
        lines.push(out(&"x".repeat(MAX_LINE * 2 + 5)));
        assert_eq!(lines.batch.len(), 2);
        assert_eq!(lines.partial[0].len(), 5);
    }

    #[test]
    fn removes_ansi_and_control_chars_but_not_html() {
        assert_eq!(
            clean(b"\x1b[1;31mvermelho\x1b[0m\x1b]0;titulo\x07 ok\t1\x08\r\n"),
            "vermelho ok\t1"
        );
        assert_eq!(clean(b"\x1b]8;;x\x1b\\link"), "link");
        assert_eq!(clean(b"\x1b[31"), "");
        assert_eq!(clean(b"<img src=x>"), "<img src=x>");
    }

    #[test]
    fn cpu_like_docker_stats() {
        let cpu = |total, system| ContainerCpuStats {
            cpu_usage: Some(ContainerCpuUsage {
                total_usage: Some(total),
                ..Default::default()
            }),
            system_cpu_usage: system,
            online_cpus: Some(4),
            ..Default::default()
        };
        let pct = |a, b| cpu_percent(Some(&a), Some(&b));
        assert_eq!(pct(cpu(200, Some(2000)), cpu(100, Some(1000))), 40.0);
        assert_eq!(pct(cpu(200, Some(2000)), cpu(0, None)), 0.0);
        assert_eq!(pct(cpu(200, Some(1000)), cpu(100, Some(1000))), 0.0);
        assert_eq!(cpu_percent(None, None), 0.0);
    }

    #[test]
    fn pull_defaults_to_latest() {
        assert_eq!(with_tag("nginx"), "nginx:latest");
        assert_eq!(with_tag("localhost:5000/x"), "localhost:5000/x:latest");
        assert_eq!(with_tag("nginx:alpine"), "nginx:alpine");
        assert_eq!(with_tag("nginx@sha256:ab"), "nginx@sha256:ab");
    }
}
