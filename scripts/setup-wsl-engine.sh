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

[ "$(. /etc/os-release; echo "$ID")" = ubuntu ] || { echo "erro: este script só conhece o Ubuntu" >&2; exit 1; }
# Com a integração do Docker Desktop, o "docker" desta distro é o dele; instalar por cima quebraria os dois.
if command -v docker >/dev/null && readlink -f "$(command -v docker)" | grep -q '^/mnt/wsl/docker-desktop'; then
  echo "erro: esta distro usa o Docker Desktop. Desligue a integração dela nas configurações do Desktop" >&2
  exit 1
fi

if ! command -v dockerd >/dev/null; then
echo "==> Instalando Docker Engine pelo repositório oficial"
sudo apt-get update
sudo apt-get install -y ca-certificates curl openssl python3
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
# Caminho completo: o PATH pode ter outro programa de mesmo nome (o whoami.exe do Git, por exemplo).
sys=/mnt/c/Windows/System32
# SID em vez do nome, e saída em UTF-16 (/u): nomes com acento se perderiam na página de código.
# whoami.exe é programa externo, sem /u, mas o SID é só ASCII.
win_user=$(cd /mnt/c && $sys/whoami.exe /user /fo csv /nh | tr -d '\r' | grep -oE 'S-1-[0-9-]+' | tail -1 || true)
appdata=$(cd /mnt/c && $sys/cmd.exe /u /c 'echo %APPDATA%' | iconv -f UTF-16LE -t UTF-8 | tr -d '\r\n')
[ -n "$win_user" ] && [[ "$appdata" == ?:\\* ]] || die "não consegui ler o usuário do Windows"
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
(cd /mnt/c && $sys/icacls.exe "$win_certs" /inheritance:r /grant:r "*$win_user:(OI)(CI)F" >/dev/null) || die "icacls falhou"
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

# O compose do Doquer roda como o usuário comum da distro, que precisa alcançar o docker.sock.
user=$(awk -F= '/^[ \t]*\[/ { u = ($0 ~ /\[user\]/) } u && /^[ \t]*default[ \t]*=/ { gsub(/[ \t\r]/, "", $2); print $2 }' /etc/wsl.conf 2>/dev/null | tail -1 || true)
[ -n "$user" ] || user=$(getent passwd 1000 | cut -d: -f1 || true)
if [ -n "$user" ] && [ "$user" != root ]; then usermod -aG docker "$user"; fi

systemctl reset-failed docker.service docker.socket 2>/dev/null || true
systemctl restart docker || { journalctl -u docker -n 20 --no-pager >&2; die "o docker não subiu"; }
docker version --format 'Engine {{.Server.Version}} pronto em tcp://127.0.0.1:2376 (TLS mútuo)'
