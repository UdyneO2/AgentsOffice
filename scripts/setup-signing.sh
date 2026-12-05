#!/usr/bin/env bash
# Membuat keystore baru dan mengisi 4 GitHub Secrets untuk repo ini. Jalankan sekali.
# Butuh: keytool (JDK), gh (sudah login: gh auth login), openssl.
set -euo pipefail

REPO="${1:-$(gh repo view --json nameWithOwner -q .nameWithOwner)}"
ALIAS="sweeper"
KS="$(mktemp -d)/sweeper.jks"
PASS="$(openssl rand -hex 16)"

if gh secret list --repo "$REPO" | grep -q '^KEYSTORE_BASE64'; then
  echo "Secret KEYSTORE_BASE64 sudah ada di $REPO. Menimpa keystore akan membuat APK lama tidak bisa di-update."
  read -r -p "Tetap timpa? ketik YA: " ans
  [ "$ans" = "YA" ] || { echo "Dibatalkan."; exit 1; }
fi

keytool -genkeypair -v -keystore "$KS" -alias "$ALIAS" -keyalg RSA -keysize 2048 \
  -validity 10000 -storepass "$PASS" -keypass "$PASS" -dname "CN=Sweeper, O=Sweeper"

base64 -w0 "$KS" 2>/dev/null | gh secret set KEYSTORE_BASE64 --repo "$REPO" \
  || base64 "$KS" | tr -d '\n' | gh secret set KEYSTORE_BASE64 --repo "$REPO"
gh secret set KEYSTORE_PASSWORD --repo "$REPO" --body "$PASS"
gh secret set KEY_ALIAS --repo "$REPO" --body "$ALIAS"
gh secret set KEY_PASSWORD --repo "$REPO" --body "$PASS"

mkdir -p "$HOME/sweeper-backup"
cp "$KS" "$HOME/sweeper-backup/sweeper.jks"
echo "$PASS" > "$HOME/sweeper-backup/password.txt"
echo
echo "Selesai. 4 secret terisi di $REPO."
echo "Cadangan keystore dan password ada di $HOME/sweeper-backup (simpan, jangan masuk repo)."
echo "Kehilangan keystore berarti APK tidak bisa di-update dari versi lama."
