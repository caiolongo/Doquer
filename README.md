# Doquer

Gerenciador de Docker para Windows, leve e sem o Docker Desktop. O engine roda direto no
WSL2, e o Doquer é só a interface: cerca de 4 MB de instalador e 72 MB de memória parado.

Feito em Rust e Tauri 2, com a interface em HTML, CSS e JavaScript puros.

## O que faz

- Containers: iniciar, parar, reiniciar, remover, logs ao vivo, CPU e memória, inspect e terminal
- Projetos compose: subir, reiniciar e derrubar o projeto inteiro
- Imagens (baixar, remover, limpar), volumes e redes
- Registries privados, com a senha no Gerenciador de Credenciais do Windows
- Engines remotos por SSH
- Ícone na bandeja com os containers favoritos

## Requisitos

- Windows 10 22H2 ou 11, 64 bits
- WSL2 com Ubuntu. Se não tiver, abra o PowerShell como administrador, rode
  `wsl --install -d Ubuntu` e reinicie o computador.

## Instalação

1. Baixe o `Doquer_x.y.z_x64-setup.exe` da
   [última release](https://github.com/caiolongo/Doquer/releases/latest) e execute.
   O instalador não tem certificado de assinatura de código, então o Windows pode avisar que o
   editor é desconhecido.
2. Abra o Doquer e clique em **Configurar engine**. Uma janela mostra cada passo.

A distro tem de se chamar `Ubuntu`. Para usar outra distro Ubuntu, crie
`%APPDATA%\Doquer\config.toml` com `distro = "Ubuntu-24.04"` (o nome que aparece em `wsl -l`).

## Antes de usar, saiba

- **O engine para quando o Doquer é encerrado.** O WSL desliga a distro sozinho quando nenhum
  programa a usa; o Doquer a mantém ligada e, ao sair, para os containers com graça. Fechar a
  janela só o deixa na bandeja: para encerrar, use "Sair". Containers com
  `restart: unless-stopped` ou `always` voltam quando ele abre de novo.
- **Feche o Doquer antes de desligar o Windows ou rodar `wsl --shutdown`**, principalmente com
  bancos de dados em container. Não garantimos uma parada limpa nesses casos.
- **Não use junto com o Docker Desktop na mesma distro.**
- **Configurar o engine** põe o seu usuário da distro no grupo `docker`, que equivale a root nela.
  Um `daemon.json` existente é preservado em `/etc/docker/daemon.json.antes-do-doquer`.
- O Doquer consulta o GitHub ao abrir para ver se há versão nova. Dá para desligar em
  Configurações, e nada é instalado sem um clique seu. Não há telemetria.

## Segurança

Quem controla a API do Docker controla a máquina. Por isso:

- a API só aceita TLS mútuo em `127.0.0.1:2376`, e a chave fica legível só para o seu usuário;
- tudo que vem do Docker (nomes, labels, logs) é tratado como texto, com CSP sem `unsafe-inline`;
- os comandos da interface são específicos e validados no Rust;
- engines remotos são acessados por SSH sem abrir porta local;
- as atualizações são assinadas, e uma assinatura inválida é recusada.

O que isso não protege: outro programa rodando com o seu próprio usuário do Windows consegue
ler a chave do cliente.

Achou uma falha de segurança? Use **Security > Report a vulnerability** no GitHub em vez de
abrir uma issue.

## Desenvolvimento

Precisa de Rust estável, das Build Tools do Visual Studio (C++) e de
`cargo install tauri-cli --version "^2" --locked`. Não precisa de Node.

```powershell
cd crates\app
cargo tauri dev                       # desenvolvimento
cargo tauri build --debug --no-bundle # para testar a CSP, que não vale no modo dev
```

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

| Pasta | Conteúdo |
|---|---|
| `crates/core` | Núcleo, sem dependência do Tauri: conexão, estado, streams, compose, SSH |
| `crates/app` | Aplicativo Tauri: comandos, bandeja, atualização |
| `ui` | Interface, servida sem build |
| `scripts` | Configuração do engine e geração de releases |

Na interface, dados do Docker entram no DOM só por `textContent` ou pelo helper `el()`.
`scripts/release.ps1` gera os instaladores assinados.

## Licença

[MIT](LICENSE). Inclui o [xterm.js](https://github.com/xtermjs/xterm.js), também MIT
(`ui/vendor/xterm/LICENSE`). Os avisos das demais dependências vão na pasta de instalação e são
gerados por `scripts/licenses.ps1`.
