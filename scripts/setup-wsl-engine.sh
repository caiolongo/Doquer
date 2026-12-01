#!/usr/bin/env bash
# Instala o Docker Engine (sem Docker Desktop) numa distro Ubuntu do WSL2
# e expõe a API só com TLS mútuo em tcp://127.0.0.1:2376, acessível pelo Windows.
#
# Uso, no PowerShell, na raiz do projeto:
#   wsl -d Ubuntu -u root -- bash scripts/setup-wsl-engine.sh
# Pode ser repetido: cada execução gera certificados novos e REINICIA o engine.
set -euo pipefail

if ! grep -qi microsoft /proc/version; then
  echo "Aviso: isso não parece ser WSL. Continuando mesmo assim."
fi

echo "==> Verificando systemd"
if [ "$(ps -p 1 -o comm=)" != "systemd" ]; then
  echo "systemd não está ativo. Ativando em /etc/wsl.conf..."
  conf=/etc/wsl.conf
  touch "$conf"
  [ -f "$conf.antes-do-doquer" ] || cp -p "$conf" "$conf.antes-do-doquer"
  # Muda só systemd= dentro de [boot]; o resto do arquivo fica como está.
  novo=$(awk '
    { sub(/\r$/, "") }
    /^[ \t]*\[/ { boot = ($0 ~ /^[ \t]*\[[ \t]*boot[ \t]*\]/) }
    boot && /^[ \t]*systemd[ \t]*=/ { next }
    { print }
    boot && /^[ \t]*\[/ && !done { print "systemd=true"; done = 1 }
    END { if (!done) print "[boot]\nsystemd=true" }
  ' "$conf")
  printf '%s\n' "$novo" > "$conf"
  echo
  echo "Feito. No PowerShell do Windows rode:  wsl --shutdown"
  echo "Depois abra o Ubuntu de novo e rode este script outra vez."
  exit 0
fi

if ! command -v dockerd >/dev/null; then
echo "==> Instalando Docker Engine pelo repositório oficial"
sudo apt-get update
sudo apt-get install -y ca-certificates curl
sudo install -m 0755 -d /etc/apt/keyrings
sudo curl -fsSL https://download.docker.com/linux/ubuntu/gpg -o /etc/apt/keyrings/docker.asc
sudo chmod a+r /etc/apt/keyrings/docker.asc
. /etc/os-release
echo "deb [arch=$(dpkg --print-architecture) signed-by=/etc/apt/keyrings/docker.asc] https://download.docker.com/linux/ubuntu ${VERSION_CODENAME} stable" \
  | sudo tee /etc/apt/sources.list.d/docker.list >/dev/null
sudo apt-get update
sudo apt-get install -y docker-ce docker-ce-cli containerd.io docker-compose-plugin
fi

echo "==> Configurando dockerd com TLS mútuo em 127.0.0.1:2376"
die() { echo "erro: $*" >&2; exit 1; }
[ "$(id -u)" = 0 ] || die "rode como root (wsl -u root)"
umask 077
here=$(cd "$(dirname "$0")" && pwd)
win_user=$(cd /mnt/c && cmd.exe /c 'echo %USERDOMAIN%\%USERNAME%' | tr -d '\r')
appdata=$(cd /mnt/c && cmd.exe /c 'echo %APPDATA%' | tr -d '\r')
[ -n "$win_user" ] && [ -n "$appdata" ] || die "não consegui ler o usuário do Windows"
win_certs="$appdata\\Doquer\\certs"
certs=$(wslpath -u "$appdata")/Doquer/certs

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
bash "$here/gen-certs.sh" "$tmp/certs"

# daemon.json novo, preservando outras chaves que existirem. Validado antes de aplicar.
python3 - "$tmp/daemon.json" <<'PY'
import json, os, sys
path = "/etc/docker/daemon.json"
conf = json.load(open(path)) if os.path.exists(path) else {}
d = "/etc/docker/certs/"
conf.update(hosts=["unix:///var/run/docker.sock", "tcp://127.0.0.1:2376"], tls=True, tlsverify=True,
            tlscacert=d + "ca.pem", tlscert=d + "server-cert.pem", tlskey=d + "server-key.pem")
json.dump(conf, open(sys.argv[1], "w"), indent=2)
PY
sed "s#/etc/docker/certs/#$tmp/certs/#" "$tmp/daemon.json" > "$tmp/validar.json"
dockerd --validate --config-file "$tmp/validar.json" >/dev/null

# Cliente no Windows: a permissão da pasta vem antes de a chave chegar nela.
mkdir -p "$certs"
(cd /mnt/c && icacls.exe "$win_certs" /inheritance:r /grant:r "$win_user:(OI)(CI)F" >/dev/null) || die "icacls falhou"
cp "$tmp/certs/ca.pem" "$certs/ca.pem"
cp "$tmp/certs/client-cert.pem" "$certs/cert.pem"
cp "$tmp/certs/client-key.pem" "$certs/key.pem"

install -d -m 0700 /etc/docker/certs
install -m 0600 "$tmp/certs/"{ca,server-cert,server-key}.pem /etc/docker/certs/
bak=/etc/docker/daemon.json.antes-do-doquer
[ ! -f /etc/docker/daemon.json ] || [ -f "$bak" ] || cp /etc/docker/daemon.json "$bak"
install -m 0644 "$tmp/daemon.json" /etc/docker/daemon.json

# O unit padrão passa -H fd://, que conflita com "hosts" no daemon.json.
install -d -m 0755 /etc/systemd/system/docker.service.d
printf '[Service]\nExecStart=\nExecStart=/usr/bin/dockerd --containerd=/run/containerd/containerd.sock\n' \
  > /etc/systemd/system/docker.service.d/override.conf
chmod 0644 /etc/systemd/system/docker.service.d/override.conf
systemctl daemon-reload
systemctl enable --quiet docker
systemctl restart docker || { journalctl -u docker -n 20 --no-pager >&2; die "o docker não subiu"; }
docker version --format 'Engine {{.Server.Version}} pronto em tcp://127.0.0.1:2376 (TLS mútuo)'
