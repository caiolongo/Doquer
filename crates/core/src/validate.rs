//! Validação de tudo que vem da UI. Recusa, nunca corrige.

use crate::CoreError;

type Result = std::result::Result<(), CoreError>;

fn check(ok: bool, field: &'static str) -> Result {
    if ok {
        Ok(())
    } else {
        Err(CoreError::Invalid { field })
    }
}

fn is_lower_hex(s: &str) -> bool {
    s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_lower_alnum(b: u8) -> bool {
    b.is_ascii_lowercase() || b.is_ascii_digit()
}

pub fn container_id(s: &str) -> Result {
    check(
        (12..=64).contains(&s.len()) && is_lower_hex(s),
        "id do container",
    )
}

/// A API devolve ids de imagem como `sha256:<64 hex>`; a forma curta não tem prefixo.
pub fn image_id(s: &str) -> Result {
    let hex = s.strip_prefix("sha256:").unwrap_or(s);
    check(
        (12..=64).contains(&hex.len()) && is_lower_hex(hex),
        "id da imagem",
    )
}

pub fn container_name(s: &str) -> Result {
    let b = s.as_bytes();
    check(
        (1..=128).contains(&b.len())
            && b[0].is_ascii_alphanumeric()
            && b.iter()
                .all(|&c| c.is_ascii_alphanumeric() || b"_.-".contains(&c)),
        "nome do container",
    )
}

/// Nome de distro do WSL. Não começa com '-', para nunca virar opção do `wsl.exe`.
pub fn distro(s: &str) -> Result {
    check(
        s.len() <= 64
            && s.starts_with(|c: char| c.is_ascii_alphanumeric())
            && s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c)),
        "distro",
    )
}

/// Usuário ou host do ssh. Começa por letra ou número, então nunca vira opção.
pub fn is_ssh_word(s: &str) -> bool {
    s.len() <= 255
        && s.starts_with(|c: char| c.is_ascii_alphanumeric())
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
}

/// Nome que o usuário dá a um engine remoto. "local" é reservado.
pub fn host_name(s: &str) -> Result {
    check(
        is_ssh_word(s) && s.len() <= 40 && s != "local",
        "nome do host",
    )
}

/// Host de registry, com porta opcional.
pub fn registry(s: &str) -> Result {
    let named = s.contains(['.', ':']) || s == "localhost";
    check(
        s.len() <= 255 && named && is_registry(s) && s == s.to_ascii_lowercase(),
        "registry",
    )
}

pub fn registry_user(s: &str) -> Result {
    check(
        (1..=255).contains(&s.len()) && !s.contains(|c: char| c.is_control() || c == ':'),
        "usuário do registry",
    )
}

/// O cofre do Windows guarda até 2.560 bytes em UTF-16.
pub fn registry_password(s: &str) -> Result {
    check(
        !s.is_empty() && s.encode_utf16().count() <= 1280,
        "senha do registry (até 1.280 caracteres)",
    )
}

pub fn terminal_size(cols: u16, rows: u16) -> Result {
    let range = 1..=1000;
    check(
        range.contains(&cols) && range.contains(&rows),
        "tamanho do terminal",
    )
}

pub fn volume_name(s: &str) -> Result {
    check(
        s.len() <= 255
            && s.split_at_checked(1).is_some_and(|(first, rest)| {
                first.as_bytes()[0].is_ascii_alphanumeric()
                    && rest
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
            }),
        "nome do volume",
    )
}

/// Mesmo formato do id de container.
pub fn network_id(s: &str) -> Result {
    check(s.len() == 64 && is_lower_hex(s), "id da rede")
}

pub fn compose_project(s: &str) -> Result {
    let b = s.as_bytes();
    check(
        (1..=63).contains(&b.len())
            && is_lower_alnum(b[0])
            && b.iter().all(|&c| is_lower_alnum(c) || b"_-".contains(&c)),
        "projeto compose",
    )
}

pub fn log_tail(n: u32) -> Result {
    check((1..=10_000).contains(&n), "tail")
}

/// `[registry[:porta]/]caminho[:tag][@sha256:digest]`
pub fn image_reference(s: &str) -> Result {
    check(is_image_reference(s), "referência de imagem")
}

fn is_image_reference(s: &str) -> bool {
    let (rest, digest) = match s.split_once('@') {
        Some((rest, digest)) => (rest, Some(digest)),
        None => (s, None),
    };
    if let Some(digest) = digest {
        match digest.strip_prefix("sha256:") {
            Some(hex) if hex.len() == 64 && is_lower_hex(hex) => {}
            _ => return false,
        }
    }
    // Os dois-pontos só indicam tag depois da última barra; antes dela, são porta.
    let last = rest.rfind('/').map_or(0, |i| i + 1);
    let (name, tag) = match rest[last..].find(':') {
        Some(i) => (&rest[..last + i], Some(&rest[last + i + 1..])),
        None => (rest, None),
    };
    if tag.is_some_and(|t| !is_tag(t)) || name.is_empty() || name.len() > 255 {
        return false;
    }
    let path = match name.split_once('/') {
        Some((first, path)) if first.contains(['.', ':']) || first == "localhost" => {
            if !is_registry(first) {
                return false;
            }
            path
        }
        _ => name,
    };
    path.split('/').all(is_path_component)
}

fn is_tag(t: &str) -> bool {
    let b = t.as_bytes();
    (1..=128).contains(&b.len())
        && (b[0].is_ascii_alphanumeric() || b[0] == b'_')
        && b.iter()
            .all(|&c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
}

fn is_registry(r: &str) -> bool {
    let (host, port) = match r.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (r, None),
    };
    if let Some(p) = port
        && !(p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u16>().is_ok_and(|n| n > 0))
    {
        return false;
    }
    host.split('.').all(|label| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

/// Trechos `[a-z0-9]+` separados por `.`, `_`, `__` ou qualquer quantidade de `-`.
fn is_path_component(c: &str) -> bool {
    let b = c.as_bytes();
    let (Some(&first), Some(&last)) = (b.first(), b.last()) else {
        return false;
    };
    is_lower_alnum(first)
        && is_lower_alnum(last)
        && b.iter().all(|&x| is_lower_alnum(x) || b"._-".contains(&x))
        && b.split(|&x| is_lower_alnum(x))
            .all(|sep| matches!(sep, b"" | b"." | b"_" | b"__") || sep.iter().all(|&x| x == b'-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEX64: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn ids() {
        assert!(container_id(HEX64).is_ok());
        assert!(container_id(&HEX64[..12]).is_ok());
        for bad in [
            "",
            "abc",
            "0123456789AB",
            "../../etc/pwd",
            "0123456789ab\n",
            "é123456789ab",
        ] {
            assert!(container_id(bad).is_err(), "{bad:?}");
        }
        assert!(container_id(&format!("{HEX64}0")).is_err());
        assert!(container_id(&format!("sha256:{HEX64}")).is_err());
        assert!(image_id(&format!("sha256:{HEX64}")).is_ok());
        assert!(image_id(&HEX64[..12]).is_ok());
        assert!(image_id("sha256:").is_err());
        assert!(image_id("sha512:0123456789ab").is_err());
    }

    #[test]
    fn names() {
        for ok in ["web", "web-1", "A.b_c", "9"] {
            assert!(container_name(ok).is_ok(), "{ok}");
        }
        for bad in ["", "-web", ".x", "a b", "a;rm", "a/b", "a\n", "ação"] {
            assert!(container_name(bad).is_err(), "{bad:?}");
        }
        assert!(container_name(&"a".repeat(128)).is_ok());
        assert!(container_name(&"a".repeat(129)).is_err());
        assert!(compose_project("meu-app_1").is_ok());
        assert!(compose_project(&"a".repeat(63)).is_ok());
        for bad in ["", "Meu", "-x", "a.b", "a b", "a$(x)"] {
            assert!(compose_project(bad).is_err(), "{bad:?}");
        }
        assert!(compose_project(&"a".repeat(64)).is_err());
    }

    #[test]
    fn volumes_and_networks() {
        assert!(volume_name("dados_1").is_ok() && volume_name(HEX64).is_ok());
        for bad in ["", "-a", "../x", "a/b", "a b", "ação", "é"] {
            assert!(volume_name(bad).is_err(), "{bad:?}");
        }
        assert!(network_id(HEX64).is_ok());
        assert!(network_id("bridge").is_err() && network_id(&HEX64[..12]).is_err());
    }

    #[test]
    fn settings_values() {
        assert!(distro("Ubuntu-26.04").is_ok());
        for bad in ["", "-u", "a b", "a;b", "a\"b"] {
            assert!(distro(bad).is_err(), "{bad:?}");
        }
        for ok in ["ghcr.io", "localhost", "localhost:5000", "docker.io"] {
            assert!(registry(ok).is_ok(), "{ok}");
        }
        for bad in [
            "",
            "nginx",
            "GHCR.io",
            "ghcr.io/x",
            "https://ghcr.io",
            "a b.io",
            "ghcr.io:0",
        ] {
            assert!(registry(bad).is_err(), "{bad:?}");
        }
        assert!(registry_user("eu@x.com").is_ok() && registry_user("a:b").is_err());
        assert!(registry_password(&"x".repeat(1280)).is_ok());
        assert!(registry_password(&"x".repeat(1281)).is_err() && registry_password("").is_err());
        assert!(terminal_size(80, 24).is_ok() && terminal_size(0, 24).is_err());
    }

    #[test]
    fn tail() {
        assert!(log_tail(1).is_ok() && log_tail(10_000).is_ok());
        assert!(log_tail(0).is_err() && log_tail(10_001).is_err());
    }

    #[test]
    fn references() {
        for ok in [
            "nginx",
            "nginx:alpine",
            "library/nginx:1.27",
            "ghcr.io/a/b-c:v1",
            "localhost:5000/x",
            "localhost/x",
            "reg.example.com:5000/a/b__c/d--e:T_1",
        ] {
            assert!(image_reference(ok).is_ok(), "{ok}");
        }
        assert!(image_reference(&format!("nginx:alpine@sha256:{HEX64}")).is_ok());
        for bad in [
            "",
            " nginx",
            "nginx ",
            "ng\tinx",
            "nginx\n",
            "Nginx",
            "nginx:",
            ":tag",
            "a//b",
            "/a",
            "a/",
            "a..b",
            "a___b",
            "-a",
            "nginx@",
            "nginx@sha256:abc",
            "nginx:a:b",
            "reg.io:99999/x",
            "reg.io:+80/x",
            "reg.io:/x",
            "-r.io/x",
            "ação",
            "a@b@c",
            "http://x/y",
        ] {
            assert!(image_reference(bad).is_err(), "{bad:?}");
        }
    }
}
