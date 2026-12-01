//! Projetos compose. As labels dizem de onde veio o projeto, mas uma imagem também pode trazer
//! labels: se o caminho do arquivo viesse dela, "up" rodaria um compose escolhido por quem fez
//! a imagem. Por isso só valem as labels postas no container, e o comando roda como o usuário
//! comum da distro, que não lê o conteúdo dos volumes.

use std::{
    collections::{BTreeMap, HashMap},
    process::Stdio,
};

use bollard::{Docker, models::ContainerSummary};
use serde::{Deserialize, Serialize};
use tokio::process::Command;

use crate::{CoreError, model::ProjectInfo, validate};

const PROJECT: &str = "com.docker.compose.project";
const FILES: &str = "com.docker.compose.project.config_files";
const DIR: &str = "com.docker.compose.project.working_dir";
const ENV_FILES: &str = "com.docker.compose.project.environment_file";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    files: Vec<String>,
    dir: String,
    #[serde(default)]
    env_files: Vec<String>,
}

impl Project {
    pub fn is_valid(&self) -> bool {
        !self.files.is_empty()
            && self
                .files
                .iter()
                .chain(&self.env_files)
                .chain([&self.dir])
                .all(|p| is_safe_path(p))
    }
}

/// Projetos conhecidos. Um projeto continua aqui depois do "down", e entre aberturas do app,
/// para poder subir de novo.
#[derive(Debug, Default)]
pub struct Projects {
    known: BTreeMap<String, Project>,
    /// Por id de imagem: se ela não traz labels de projeto.
    clean_images: HashMap<String, bool>,
}

impl Projects {
    pub fn new(saved: BTreeMap<String, Project>) -> Self {
        Self {
            known: saved,
            ..Self::default()
        }
    }

    /// Os que dá para subir: só esses vale a pena guardar.
    pub fn to_save(&self) -> BTreeMap<String, Project> {
        let ok = self.known.iter().filter(|(_, p)| p.is_valid());
        ok.map(|(n, p)| (n.clone(), p.clone())).collect()
    }

    pub fn forget(&mut self, name: &str) {
        self.known.remove(name);
    }

    pub async fn refresh(&mut self, docker: &Docker, containers: &[ContainerSummary]) {
        // Do mais antigo para o mais novo: vale a configuração mais recente.
        let mut list: Vec<_> = containers.iter().collect();
        list.sort_by_key(|c| c.created);
        for c in list {
            let Some((name, project)) = c.labels.as_ref().and_then(from_labels) else {
                continue;
            };
            let image = c.image_id.as_deref().unwrap_or_default();
            if project != Project::default() && self.is_clean(docker, image).await {
                self.known.insert(name, project);
            } else {
                // Dá para parar e reiniciar pelo nome, mas não subir.
                self.known.entry(name).or_default();
            }
        }
    }

    async fn is_clean(&mut self, docker: &Docker, image: &str) -> bool {
        if let Some(&clean) = self.clean_images.get(image) {
            return clean;
        }
        // Sem conseguir conferir (imagem removida à força, por exemplo), não confia.
        let Ok(info) = docker.inspect_image(image).await else {
            return false;
        };
        let labels = info.config.and_then(|c| c.labels).unwrap_or_default();
        let clean = ![FILES, DIR, ENV_FILES]
            .iter()
            .any(|l| labels.contains_key(*l));
        self.clean_images.insert(image.to_owned(), clean);
        clean
    }

    pub fn list(&self) -> Vec<ProjectInfo> {
        self.known
            .iter()
            .map(|(name, p)| ProjectInfo {
                name: name.clone(),
                files: p.files.clone(),
                can_up: !p.files.is_empty(),
            })
            .collect()
    }

    pub fn get(&self, name: &str) -> Option<&Project> {
        self.known.get(name)
    }
}

/// Projeto com nome válido; os caminhos só entram se todos forem aceitáveis.
fn from_labels(labels: &HashMap<String, String>) -> Option<(String, Project)> {
    let name = labels.get(PROJECT)?;
    validate::compose_project(name).ok()?;
    let paths = |label| -> Vec<String> {
        labels
            .get(label)
            .map(|v: &String| v.split(',').map(str::to_owned).collect())
            .unwrap_or_default()
    };
    let project = Project {
        files: paths(FILES),
        dir: labels.get(DIR).cloned().unwrap_or_default(),
        env_files: paths(ENV_FILES),
    };
    let ok = project.is_valid();
    Some((name.clone(), if ok { project } else { Project::default() }))
}

/// Caminho Linux absoluto. O `wsl.exe` remonta a linha de comando, então aspas, barras
/// invertidas e `$` ficam de fora: sem eles não há o que reinterpretar.
fn is_safe_path(p: &str) -> bool {
    p.starts_with('/')
        && !p.chars().any(|c| c.is_control() || "\"'\\$`".contains(c))
        && !p.split('/').any(|part| part == "..")
        && !p.starts_with("/var/lib/docker/")
        && !p.starts_with("/proc/")
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    Up,
    Down,
    Restart,
}

impl Action {
    pub fn parse(s: &str) -> Result<Self, CoreError> {
        match s {
            "up" => Ok(Self::Up),
            "down" => Ok(Self::Down),
            "restart" => Ok(Self::Restart),
            _ => Err(CoreError::Invalid {
                field: "ação do compose",
            }),
        }
    }
}

/// Argumentos do `docker`. `down` nunca leva `-v`: os volumes ficam.
fn args(name: &str, project: &Project, action: Action) -> Result<Vec<String>, CoreError> {
    let mut args: Vec<String> = ["compose", "--ansi", "never", "--progress", "plain", "-p"]
        .map(String::from)
        .into();
    args.push(name.into());
    match action {
        Action::Up => {
            if project.files.is_empty() {
                return Err(CoreError::NoComposeFile);
            }
            args.extend(["--project-directory".into(), project.dir.clone()]);
            for (flag, paths) in [("-f", &project.files), ("--env-file", &project.env_files)] {
                for path in paths {
                    args.extend([flag.into(), path.clone()]);
                }
            }
            args.extend(["up", "-d"].map(String::from));
        }
        // Só pelo nome: funciona mesmo que o arquivo tenha mudado de lugar.
        Action::Down => args.push("down".into()),
        Action::Restart => args.push("restart".into()),
    }
    Ok(args)
}

pub async fn run(
    distro: &str,
    name: &str,
    project: &Project,
    action: Action,
) -> Result<(), CoreError> {
    let mut command = Command::new("wsl.exe");
    command
        // A raiz como pasta atual: nenhum compose.yaml é encontrado por acaso.
        .args(["-d", distro, "--cd", "/", "--exec", "docker"])
        .args(args(name, project, action)?)
        .stdin(Stdio::null());
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let output = command
        .output()
        .await
        .map_err(|e| CoreError::Compose(e.to_string()))?;
    if output.status.success() {
        return Ok(());
    }
    Err(CoreError::Compose(last_lines(&output.stderr)))
}

/// O fim da saída, onde está o erro.
fn last_lines(output: &[u8]) -> String {
    let text = String::from_utf8_lossy(output);
    let lines: Vec<_> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let text = lines[lines.len().saturating_sub(5)..].join("\n");
    match text.char_indices().rev().nth(1000) {
        Some((i, _)) => format!("…{}", &text[i..]),
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(files: &str, dir: &str) -> HashMap<String, String> {
        [(PROJECT, "app"), (FILES, files), (DIR, dir)]
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .into()
    }

    #[test]
    fn reads_project_from_labels() {
        let (name, p) = from_labels(&labels("/h/a/c.yml,/h/a/o.yml", "/h/a")).unwrap();
        assert_eq!(name, "app");
        assert_eq!(p.files, ["/h/a/c.yml", "/h/a/o.yml"]);
        let mut bad = labels("/a/c.yml", "/a");
        bad.insert(PROJECT.into(), "<img src=x>".into());
        assert!(from_labels(&bad).is_none());
    }

    #[test]
    fn refuses_unsafe_paths() {
        for path in [
            "",
            "relativo/c.yml",
            "C:\\x\\c.yml",
            "/a/$(id)/c.yml",
            "/a/`id`",
            "/a/\"b",
            "/a/'b",
            "/a\nb",
            "/a/../b",
            "/var/lib/docker/volumes/x/_data/c.yml",
            "/proc/1/root/c.yml",
            "/a/c.yml,",
        ] {
            let (_, p) = from_labels(&labels(path, "/a")).unwrap();
            assert_eq!(p, Project::default(), "{path:?}");
        }
        assert!(is_safe_path("/home/eu/meu projeto/compose.yml"));
    }

    #[test]
    fn builds_separate_arguments() {
        let (_, p) = from_labels(&labels("/a b/c.yml", "/a b")).unwrap();
        let up = args("app", &p, Action::Up).unwrap();
        assert_eq!(
            up[5..],
            [
                "-p",
                "app",
                "--project-directory",
                "/a b",
                "-f",
                "/a b/c.yml",
                "up",
                "-d"
            ]
        );
        let down = args("app", &p, Action::Down).unwrap();
        assert_eq!(down[5..], ["-p", "app", "down"]);
        assert!(matches!(
            args("app", &Project::default(), Action::Up),
            Err(CoreError::NoComposeFile)
        ));
        assert!(Action::parse("exec").is_err());
    }

    #[test]
    fn error_keeps_the_end_and_respects_utf8() {
        assert_eq!(last_lines(b"1\n2\n\n3\n4\n5\n6\n"), "2\n3\n4\n5\n6");
        assert!(last_lines("ção".repeat(2000).as_bytes()).chars().count() <= 1002);
    }
}
