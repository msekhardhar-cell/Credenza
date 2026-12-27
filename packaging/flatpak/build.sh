#!/usr/bin/env bash
# Makes the Flatpak of Hub, one file to install (ADR-0043).
#
#     packaging/flatpak/build.sh      # target/flatpak/credenza-<version>-x86_64.flatpak
#
# Needs flatpak with the remote flathub, from which it installs, for this user only, what it
# builds with. Everything goes in target/flatpak; only what has changed is built again.
set -euo pipefail

id=io.github.magiskboy.Credenza
flathub=https://dl.flathub.org/repo/flathub.flatpakrepo
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/../.." && pwd)
work=$root/target/flatpak
version=$(sed -nE '/^\[workspace.package\]/,/^\[/s/^version = "(.*)"$/\1/p' "$root/Cargo.toml")
file=$work/credenza-$version-x86_64.flatpak

flatpak remote-add --user --if-not-exists flathub "$flathub"
flatpak info org.flatpak.Builder >/dev/null 2>&1 ||
    flatpak install --user -y --noninteractive flathub org.flatpak.Builder
mkdir -p "$work"
flatpak run --filesystem="$root" org.flatpak.Builder --user --install-deps-from=flathub \
    --force-clean --disable-rofiles-fuse --state-dir="$work/state" --repo="$work/repo" \
    "$work/build" "$here/$id.yaml"
flatpak build-bundle --runtime-repo="$flathub" "$work/repo" "$file" "$id"
echo "it is $file: $(du -h "$file" | cut -f1)"
