#!/usr/bin/env bash
# Gera CA, certificado do servidor (127.0.0.1/localhost) e do cliente.
# Uso: gen-certs.sh <pasta de saída>
# A chave da CA é descartada no fim: para trocar um certificado, gere todos de novo.
set -euo pipefail
umask 077

out=${1:?informe a pasta de saída}
days=3650
mkdir -p "$out"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

key() { openssl ecparam -name prime256v1 -genkey -noout | openssl pkcs8 -topk8 -nocrypt -out "$1"; }

key "$tmp/ca-key.pem"
openssl req -x509 -new -sha256 -days "$days" -key "$tmp/ca-key.pem" -subj "/CN=Doquer local CA" \
  -addext "basicConstraints=critical,CA:TRUE,pathlen:0" \
  -addext "keyUsage=critical,keyCertSign,cRLSign" -out "$out/ca.pem"

leaf() { # arquivo, CN, extensões
  key "$out/$1-key.pem"
  openssl req -new -sha256 -key "$out/$1-key.pem" -subj "/CN=$2" -out "$tmp/$1.csr"
  printf 'basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature\n%s\n' "$3" > "$tmp/$1.ext"
  openssl x509 -req -sha256 -days "$days" -in "$tmp/$1.csr" -CA "$out/ca.pem" \
    -CAkey "$tmp/ca-key.pem" -CAcreateserial -CAserial "$tmp/ca.srl" \
    -extfile "$tmp/$1.ext" -out "$out/$1-cert.pem" 2>/dev/null
  openssl verify -CAfile "$out/ca.pem" "$out/$1-cert.pem" >/dev/null
}

leaf server localhost $'extendedKeyUsage=serverAuth\nsubjectAltName=DNS:localhost,IP:127.0.0.1'
leaf client doquer 'extendedKeyUsage=clientAuth'
