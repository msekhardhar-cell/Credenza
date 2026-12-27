#!/usr/bin/env bash
# Puts the source of SDL3 in vendor/sdl3-src, from the crate that sdl3-sys builds it from.
#
#     vendor/update-sdl3.sh 3.4.22
#
# The version has to be the one that the sdl3-sys in the workspace's Cargo.toml asks for.
# Nothing in the source is changed; only what no build of Hub needs is left out.
set -euo pipefail

version=${1:?"which version of sdl3-src?"}
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

curl -sSfL "https://index.crates.io/sd/l3/sdl3-src" -o "$work/index"
checksum=$(grep -F "\"vers\":\"$version\"" "$work/index" | sed -E 's/.*"cksum":"([0-9a-f]{64})".*/\1/')
curl -sSfL "https://static.crates.io/crates/sdl3-src/sdl3-src-$version.crate" -o "$work/crate"
actual=$( (sha256sum "$work/crate" 2>/dev/null || shasum -a 256 "$work/crate") | cut -d' ' -f1)
if [ "$checksum" != "$actual" ]; then
    echo "the checksum of sdl3-src $version is wrong" >&2
    exit 1
fi

tar -xzf "$work/crate" -C "$work"
new="$work/sdl3-src-$version"
# Projects for other build tools and platforms, and the manual.
rm -rf "$new"/SDL/{Xcode,VisualC,VisualC-GDK,android-project,docs,.github}
# Rules for working on SDL itself: Git would leave files out here, and agents would take
# the others for rules of this repository.
find "$new" \( -name .gitignore -o -name .gitattributes -o -name CLAUDE.md \
    -o -name .clang-format -o -name .clang-tidy -o -name .editorconfig \) -delete
# What Cargo itself puts in a crate.
rm -f "$new"/{.cargo-ok,.cargo_vcs_info.json,Cargo.lock,Cargo.toml.orig}

rm -rf "$here/sdl3-src"
mv "$new" "$here/sdl3-src"
echo "vendor/sdl3-src is SDL $version now. Run: cargo update -p sdl3-src --precise $version"
