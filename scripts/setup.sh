#!/usr/bin/env bash
# Provision a fresh Ubuntu EC2 instance to build, benchmark, and profile the
# 1BRC project. Idempotent: safe to re-run.
set -euo pipefail

echo "==> apt: base build tools"
sudo apt-get update -y
# build-essential -> gcc/make/linker (needed by cargo + the native target-cpu build)
# curl/pkg-config/libssl-dev -> rustup installer + cargo installs
sudo apt-get install -y build-essential curl pkg-config libssl-dev

echo "==> hyperfine"
if ! command -v hyperfine >/dev/null 2>&1; then
    # Available in Ubuntu universe (22.04+); fall back to cargo if missing.
    sudo apt-get install -y hyperfine || true
fi

echo "==> rustup + nightly toolchain"
if ! command -v rustup >/dev/null 2>&1; then
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
        | sh -s -- -y --default-toolchain none
fi
# Load cargo/rustup into this shell for the rest of the script.
source "$HOME/.cargo/env"
# rust-toolchain.toml pins `nightly`; install it explicitly so it's ready.
rustup toolchain install nightly --profile minimal

echo "==> samply (profiler)"
command -v samply >/dev/null 2>&1 || cargo install --locked samply

# hyperfine fallback if apt didn't provide it.
command -v hyperfine >/dev/null 2>&1 || cargo install --locked hyperfine

echo "==> kernel: allow samply/perf_event profiling"
# samply uses perf_event_open; Ubuntu locks this down by default.
# Persist across reboots and apply now.
echo 'kernel.perf_event_paranoid=1' | sudo tee /etc/sysctl.d/99-perf.conf >/dev/null
sudo sysctl -w kernel.perf_event_paranoid=1 >/dev/null

echo ""
echo "==> Done. Versions:"
rustc --version
cargo --version
hyperfine --version
samply --version
echo ""
echo "NOTE: 'measurements.txt' is NOT synced (it's ~14GB). Generate or copy it"
echo "      onto the EC2 at $(pwd)/measurements.txt before running 'make bench'."
