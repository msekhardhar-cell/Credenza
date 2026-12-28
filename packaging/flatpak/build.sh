#!/usr/bin/env bash
# Makes the Flatpak of Hub, one file to install (ADR-0043).
#
#     packaging/flatpak/build.sh      # target/flatpak/credenza-<version>-x86_64.flatpak
#
# Needs flatpak. What it builds with comes from flathub, for this user only, and so does
# flatpak-builder if the system has none. Everything goes in target/flatpak; only what has changed is built again.
set -euo pipefail

id=io.github.magiskboy.Credenza
flathub=https://dl.flathub.org/repo/flathub.flatpakrepo
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/../.." && pwd)
work=$root/target/flatpak
version=$(sed -nE '/^\[workspace.package\]/,/^\[/s/^version = "(.*)"$/\1/p' "$root/Cargo.toml")
file=$work/credenza-$version-x86_64.flatpak

flatpak remote-add --user --if-not-exists flathub "$flathub"
if command -v flatpak-builder >/dev/null; then
    builder=(flatpak-builder)
else
    flatpak info org.flatpak.Builder >/dev/null 2>&1 ||
        flatpak install --user -y --noninteractive flathub org.flatpak.Builder
    builder=(flatpak run --filesystem="$root" org.flatpak.Builder)
fi
mkdir -p "$work"
"${builder[@]}" --user --install-deps-from=flathub \
    --force-clean --disable-rofiles-fuse --state-dir="$work/state" --repo="$work/repo" \
    "$work/build" "$here/$id.yaml"
flatpak build-bundle --runtime-repo="$flathub" "$work/repo" "$file" "$id"
echo "it is $file: $(du -h "$file" | cut -f1)"
