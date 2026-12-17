#!/usr/bin/env bash
set -euo pipefail

REPO="faizhussain7/orryn"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
umask 077

if [[ $# -gt 0 ]]; then
  FILE="$1"
  read -r -s -p "Password of $(basename "$FILE"): " PASSWORD
  echo
else
  FILE="$HOME/Documents/Orryn-macOS-signing.p12"
  if [[ -e "$FILE" ]]; then
    echo "$FILE already exists. Run this again with its path to use it."
    exit 1
  fi
  PASSWORD="$(/usr/bin/openssl rand -hex 24)"
  cat >"$WORK/certificate.cnf" <<'CNF'
[req]
distinguished_name = name
x509_extensions = use
prompt = no
[name]
CN = Orryn
O = MFH Apps
[use]
basicConstraints = critical, CA:false
keyUsage = critical, digitalSignature
extendedKeyUsage = critical, codeSigning
CNF
  /usr/bin/openssl req -x509 -newkey rsa:2048 -nodes -days 7300 -config "$WORK/certificate.cnf" \
    -keyout "$WORK/key.pem" -out "$WORK/certificate.pem" 2>/dev/null
  PASSWORD="$PASSWORD" /usr/bin/openssl pkcs12 -export -name Orryn -inkey "$WORK/key.pem" \
    -in "$WORK/certificate.pem" -out "$FILE" -passout env:PASSWORD
  echo "Saved $FILE"
  echo "Its password is $PASSWORD"
  echo "Keep both. Every later version has to be signed with this same file."
fi

base64 -i "$FILE" | gh secret set MACOS_CERTIFICATE_BASE64 --repo "$REPO"
printf %s "$PASSWORD" | gh secret set MACOS_CERTIFICATE_PASSWORD --repo "$REPO"
echo "The macOS signing secrets are set."
