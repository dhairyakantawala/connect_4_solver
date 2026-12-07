#!/usr/bin/env bash
# Build for Windows and install on hub (http://hub:4444). Run on the Mac while on the tailnet.
# Needs: rustup target x86_64-pc-windows-gnu, cargo-zigbuild + zig on PATH, the hub repo next to this one.
set -euo pipefail
cd "$(dirname "$0")/.."
HUB_RUN="${HUB_RUN:-../hub/scripts/hub-run.sh}"
mkdir -p book
[ -f book/7x6.book ] || curl -fL -o book/7x6.book https://github.com/PascalPons/connect4/releases/download/book/7x6.book
RUSTFLAGS="-C target-cpu=x86-64-v3" cargo zigbuild --release --target x86_64-pc-windows-gnu --bin connect4-server

MAC=$(tailscale ip -4); S=$(mktemp -d); R=$(openssl rand -hex 12)
mkdir -p "$S/$R" "$S/app/book"
cp target/x86_64-pc-windows-gnu/release/connect4-server.exe deploy/run.ps1 "$S/app/"
cp book/7x6.book openings/*.book "$S/app/book/"
COPYFILE_DISABLE=1 tar -C "$S/app" -czf "$S/$R/app.tgz" .
cp deploy/install.ps1 "$S/$R/"
python3 -m http.server 8767 --bind "$MAC" --directory "$S" >/dev/null 2>&1 & SRV=$!
trap 'kill $SRV 2>/dev/null; rm -rf "$S"' EXIT
sleep 1
B="http://$MAC:8767/$R"
"$HUB_RUN" "Invoke-WebRequest -UseBasicParsing $B/install.ps1 -OutFile C:\\Windows\\Temp\\connect4-install.ps1; & C:\\Windows\\Temp\\connect4-install.ps1 -Base $B" "connect4: deploy"
curl -fsS --max-time 10 "http://hub:4444/" >/dev/null && echo "==> http://hub:4444 is up"
