#!/bin/bash
# Runs cargo in a container that has all headers, so that nothing has to be installed on this machine:
#   build.sh build --release -p hub-desktop
# What comes of it is in target/vm/build, and runs in the virtual machine of vm.sh.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
# One machine and one build for all worktrees.
main=$(dirname "$(git -C "$root" rev-parse --path-format=absolute --git-common-dir)")
podman image exists credenza-builder || podman build -t credenza-builder "$root/scripts/vm"
exec podman run --rm --security-opt label=disable --network "${BUILD_NETWORK:-host}" \
    -v "$main:$main" -v "$HOME/.cargo:$HOME/.cargo" -v "$HOME/.rustup:$HOME/.rustup:ro" -w "$root" \
    -e CARGO_INCREMENTAL=0 -e CARGO_PROFILE_DEV_DEBUG=0 \
    -e HOME="$HOME" -e PATH="$HOME/.cargo/bin:/usr/bin:/bin" -e CARGO_TARGET_DIR="$main/target/vm/build" \
    credenza-builder cargo "$@"
