#!/usr/bin/env bash
# Memasang Mode Code Sweeper di Termux: pasang Rust bila belum ada, build rilis,
# lalu salin binary `sweeper` ke $PREFIX/bin.
# Jalankan dari folder repo: ./scripts/install-termux.sh
set -euo pipefail

if [ -z "${PREFIX:-}" ] || [ ! -d "${PREFIX:-/tidak-ada}" ]; then
  echo "Skrip ini untuk Termux (butuh \$PREFIX)." >&2
  echo "Di Linux biasa pakai: cargo install --path crates/tui" >&2
  exit 1
fi

cd "$(dirname "$0")/.."

if ! command -v cargo >/dev/null 2>&1; then
  echo "Rust belum ada, memasang paket rust lewat pkg…"
  pkg install -y rust
fi
if ! command -v cc >/dev/null 2>&1; then
  echo "Compiler C belum ada, memasang clang dan make…"
  pkg install -y clang make pkg-config
fi

echo "Membangun sweeper-tui (rilis)…"
cargo build --release -p sweeper-tui

mkdir -p "$PREFIX/bin"
cp target/release/sweeper "$PREFIX/bin/sweeper"
chmod 755 "$PREFIX/bin/sweeper"

echo
echo "Terpasang: $PREFIX/bin/sweeper"
echo "Langkah berikutnya:"
echo "  sweeper init              # buat config di ~/.config/sweeper/config.json (0600)"
echo "  sweeper --root ~/proyek   # buka Mode Code di folder proyek"
echo "Sesi dan laporan tersimpan di ~/.local/share/sweeper/."
