#!/usr/bin/env bash
# Instala o Docker Engine (sem Docker Desktop) numa distro Ubuntu do WSL2
# e expõe a API em tcp://127.0.0.1:2375, acessível pelo Windows.
#
# Uso, dentro do Ubuntu no WSL:  bash setup-wsl-engine.sh
set -euo pipefail

if ! grep -qi microsoft /proc/version; then
  echo "Aviso: isso não parece ser WSL. Continuando mesmo assim."
fi

echo "==> Verificando systemd"
if [ "$(ps -p 1 -o comm=)" != "systemd" ]; then
  echo "systemd não está ativo. Ativando em /etc/wsl.conf..."
  sudo tee /etc/wsl.conf >/dev/null <<'EOF'
[boot]
systemd=true
EOF
  echo
  echo "Feito. No PowerShell do Windows rode:  wsl --shutdown"
  echo "Depois abra o Ubuntu de novo e rode este script outra vez."
  exit 0
fi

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

echo "==> Configurando dockerd para escutar no socket unix e em 127.0.0.1:2375"
sudo mkdir -p /etc/docker /etc/systemd/system/docker.service.d
sudo tee /etc/docker/daemon.json >/dev/null <<'EOF'
{
  "hosts": ["unix:///var/run/docker.sock", "tcp://127.0.0.1:2375"]
}
EOF
# O service padrão passa "-H fd://", que conflita com "hosts" do daemon.json.
sudo tee /etc/systemd/system/docker.service.d/override.conf >/dev/null <<'EOF'
[Service]
ExecStart=
ExecStart=/usr/bin/dockerd --containerd=/run/containerd/containerd.sock
EOF

sudo systemctl daemon-reload
sudo systemctl enable --now docker
sudo systemctl restart docker
sudo usermod -aG docker "$USER" || true

echo "==> Testando"
sudo docker version --format 'Engine {{.Server.Version}} (API {{.Server.APIVersion}})'
curl -fsS http://127.0.0.1:2375/_ping && echo "  <- API respondendo em 127.0.0.1:2375"

echo
echo "Pronto. No Windows, dentro da pasta do spike:  cargo run --release"
