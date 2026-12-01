//! Configuração em `%APPDATA%\Doquer\config.toml`. Nunca guarda senhas.

use std::{
    collections::BTreeMap,
    env, fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
};

use serde::{Deserialize, Serialize};

use crate::{CoreError, compose::Project, model::SettingsView, ssh, validate};

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Registry {
    pub host: String,
    pub username: String,
}

/// Engine remoto.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Host {
    pub name: String,
    /// `ssh://[usuário@]host[:porta]`
    pub url: String,
}

/// Nome do engine desta máquina.
pub const LOCAL: &str = "local";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    /// Vazio usa `DOCKER_HOST` ou o engine local.
    pub host: Option<String>,
    pub distro: String,
    pub theme: Theme,
    /// Fechar a janela deixa o app na bandeja. Se falso, encerra e para os containers.
    pub close_to_tray: bool,
    /// Nomes, e não ids: um container recriado continua favorito.
    pub favorites: Vec<String>,
    pub registries: Vec<Registry>,
    pub hosts: Vec<Host>,
    /// `local` ou o nome de um dos `hosts`.
    pub active: String,
    /// Procurar versão nova ao abrir. Instalar depende sempre de um clique.
    pub check_updates: bool,
    pub projects: BTreeMap<String, Project>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            host: None,
            distro: "Ubuntu".into(),
            theme: Theme::System,
            close_to_tray: true,
            favorites: Vec::new(),
            registries: Vec::new(),
            hosts: Vec::new(),
            active: LOCAL.into(),
            check_updates: true,
            projects: BTreeMap::new(),
        }
    }
}

impl Settings {
    fn check(&self) -> Result<(), CoreError> {
        validate::distro(&self.distro)?;
        for name in &self.favorites {
            validate::container_name(name)?;
        }
        for r in &self.registries {
            validate::registry(&r.host)?;
            validate::registry_user(&r.username)?;
        }
        for (i, h) in self.hosts.iter().enumerate() {
            validate::host_name(&h.name)?;
            ssh::Target::parse(&h.url)?;
            if self.hosts[..i].iter().any(|other| other.name == h.name) {
                return Err(CoreError::Invalid {
                    field: "nome do host (repetido)",
                });
            }
        }
        if self.active != LOCAL && !self.hosts.iter().any(|h| h.name == self.active) {
            return Err(CoreError::UnknownHost);
        }
        for (name, project) in &self.projects {
            validate::compose_project(name)?;
            if !project.is_valid() {
                return Err(CoreError::Invalid {
                    field: "arquivo do projeto compose",
                });
            }
        }
        Ok(())
    }
}

/// Pasta de dados do app.
pub fn data_dir() -> Result<PathBuf, CoreError> {
    let appdata = env::var_os("APPDATA").ok_or(CoreError::MissingEnv("APPDATA"))?;
    Ok(Path::new(&appdata).join("Doquer"))
}

struct Inner {
    settings: Settings,
    /// Arquivo ilegível: o app roda com os padrões e não grava por cima dele.
    error: Option<String>,
}

pub struct Store {
    path: PathBuf,
    inner: Mutex<Inner>,
}

impl Store {
    pub fn open(path: PathBuf) -> Self {
        let read = match fs::read_to_string(&path) {
            Ok(text) => toml::from_str::<Settings>(text.trim_start_matches('\u{feff}'))
                .map_err(|e| e.to_string())
                .and_then(|s| s.check().map(|()| s).map_err(|e| e.to_string())),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Settings::default()),
            Err(e) => Err(e.to_string()),
        };
        let (settings, error) = match read {
            Ok(settings) => (settings, None),
            Err(error) => (Settings::default(), Some(error)),
        };
        Self {
            path,
            inner: Mutex::new(Inner { settings, error }),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn get(&self) -> Settings {
        self.lock().settings.clone()
    }

    pub fn view(&self) -> SettingsView {
        let inner = self.lock();
        SettingsView {
            theme: inner.settings.theme,
            close_to_tray: inner.settings.close_to_tray,
            favorites: inner.settings.favorites.clone(),
            registries: inner.settings.registries.clone(),
            hosts: inner.settings.hosts.clone(),
            check_updates: inner.settings.check_updates,
            path: self.path.display().to_string(),
            error: inner.error.clone(),
        }
    }

    /// Só muda a memória se conseguir gravar. Grava num temporário e renomeia: uma queda no
    /// meio não deixa o arquivo pela metade.
    pub fn update(&self, change: impl FnOnce(&mut Settings)) -> Result<(), CoreError> {
        let mut inner = self.lock();
        if let Some(error) = &inner.error {
            return Err(CoreError::Settings(error.clone()));
        }
        let mut new = inner.settings.clone();
        change(&mut new);
        if new == inner.settings {
            return Ok(());
        }
        new.check()?;
        let fail = |e: &dyn std::fmt::Display| CoreError::Settings(e.to_string());
        let text = toml::to_string_pretty(&new).map_err(|e| fail(&e))?;
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir).map_err(|e| fail(&e))?;
        }
        let temp = self.path.with_extension("toml.tmp");
        fs::write(&temp, text).map_err(|e| fail(&e))?;
        fs::rename(&temp, &self.path).map_err(|e| fail(&e))?;
        inner.settings = new;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("doquer-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn saves_and_reads_back() {
        let path = file("a.toml");
        let store = Store::open(path.clone());
        assert_eq!(store.get(), Settings::default());
        store
            .update(|s| {
                s.theme = Theme::Dark;
                s.favorites = vec!["web".into()];
                s.registries = vec![Registry {
                    host: "ghcr.io".into(),
                    username: "eu".into(),
                }];
            })
            .unwrap();
        assert_eq!(Store::open(path.clone()).get(), store.get());
        assert!(!path.with_extension("toml.tmp").exists());
    }

    #[test]
    fn broken_file_is_never_overwritten() {
        for (i, text) in [
            "theme = ",
            "senha = \"x\"",
            "distro = \"-x\"",
            "favorites = [\"a b\"]",
            "active = \"outro\"",
            "[[hosts]]\nname = \"a\"\nurl = \"ssh://-oProxyCommand=calc\"",
            "[[hosts]]\nname = \"local\"\nurl = \"ssh://a\"",
            "[projects.app]\nfiles = [\"/var/lib/docker/x.yml\"]\ndir = \"/\"\nenv_files = []",
        ]
        .iter()
        .enumerate()
        {
            let path = file(&format!("b{i}.toml"));
            fs::write(&path, text).unwrap();
            let store = Store::open(path.clone());
            assert!(store.view().error.is_some(), "{text}");
            assert!(store.update(|s| s.theme = Theme::Dark).is_err());
            assert_eq!(&fs::read_to_string(&path).unwrap(), text);
        }
    }

    #[test]
    fn invalid_change_is_refused_and_kept_out_of_memory() {
        let store = Store::open(file("c.toml"));
        assert!(store.update(|s| s.favorites.push("a b".into())).is_err());
        assert_eq!(store.get(), Settings::default());
    }
}
