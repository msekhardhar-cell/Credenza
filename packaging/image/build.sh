#!/bin/bash
# Makes the image of a machine that is Credenza, to be written to a drive (ADR-0098):
#   build.sh            target/image/credenza-<version>-x86_64.img.xz
#   build.sh --quick    only target/image/credenza.raw, for a virtual machine, and larger
# Needs podman. Everything goes in target/image, but the programs are built by scripts/vm/build.sh, and RetroArch in
# target/retroarch.
set -euo pipefail
quick=
if [ "${1:-}" = --quick ]; then quick=yes; fi
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/../.." && pwd)
main=$(dirname "$(git -C "$root" rev-parse --path-format=absolute --git-common-dir)")
work=$root/target/image
version=$(sed -nE '/^\[workspace.package\]/,/^\[/s/^version = "(.*)"$/\1/p' "$root/Cargo.toml")
# What the compressed image may be at most, so that it does not grow unseen.
most=1200

"$root/scripts/vm/build.sh" build --release --locked -p hub-desktop -p hub-compositor -p music-player -p comic-reader -p file-explorer
programs=$main/target/vm/build/release
# Only what has changed is built again.
podman run --rm --security-opt label=disable -v "$root:$root" -w "$root" credenza-builder vendor/retroarch/build.sh

mkdir -p "$work/cache" "$work/packages"
rm -rf "$work/tree"
to=$work/tree/usr/lib/credenza
mkdir -p "$to" "$work/tree/usr/bin" "$work/tree/usr/share/licenses/credenza"
install -t "$to" "$programs"/{hub-desktop,hub-compositor,music-player,comic-reader,file-explorer}
strip "$to"/*
cp -r "$root/crates/hub-display/ui" "$root/crates/hub-library/consoles" "$root/target/retroarch" "$to/"
ln -s ../lib/credenza/hub-desktop "$work/tree/usr/bin/credenza"
cp "$root/LICENSE" "$work/tree/usr/share/licenses/credenza/"

# Pressing it as small as it gets takes minutes.
rm -rf "$work/repart"
cp -r "$here/repart" "$work/repart"
if [ -n "$quick" ]; then sed -i 's/^CompressionLevel=.*/CompressionLevel=1/' "$work/repart/10-root.conf"; fi

podman image exists credenza-image-builder || podman build -t credenza-image-builder "$here"
# --privileged gives no more rights than this user has.
podman run --rm --privileged -v "$root:$root" -w "$here" credenza-image-builder \
    mkosi --force --output-directory "$work" --output credenza --cache-directory "$work/cache" \
    --package-cache-dir "$work/packages" --workspace-directory "$work" --extra-tree "$work/tree" --repart-directory "$work/repart" build
echo "the drive: $(du -m --apparent-size "$work/credenza.raw" | cut -f1) MB"
if [ -n "$quick" ]; then exit; fi

image=$work/credenza-$version-x86_64.img.xz
xz -T0 -6 --stdout "$work/credenza.raw" >"$image"
size=$(($(stat -c %s "$image") / 1000000))
echo "it is $image: $size MB"
[ "$size" -le "$most" ] || { echo "that is more than $most MB" >&2; exit 1; }
