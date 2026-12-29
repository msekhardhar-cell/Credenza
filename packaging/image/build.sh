#!/bin/bash
# Makes the image of a machine that is Credenza, to be written to a drive (ADR-0098):
#   build.sh            target/image/credenza-<version>-x86_64.img.xz
#   build.sh --quick    only target/image/credenza.raw, for a virtual machine
# Needs podman. Everything goes in target/image. Credenza comes from the packages of packaging/rpm/build.sh, which is
# started first, and so do all later updates of the machine.
set -euo pipefail
quick=
if [ "${1:-}" = --quick ]; then quick=yes; fi
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/../.." && pwd)
work=$root/target/image
version=$(sed -nE '/^\[workspace.package\]/,/^\[/s/^version = "(.*)"$/\1/p' "$root/Cargo.toml")
# What the compressed image may be at most, so that it does not grow unseen.
most=1200

"$root/packaging/rpm/build.sh"
mkdir -p "$work/cache" "$work/packages"

# --privileged gives no more rights than this user has.
podman run --rm --privileged -v "$root:$root" -w "$here" credenza-image-builder \
    mkosi --force --output-directory "$work" --output credenza --cache-directory "$work/cache" \
    --package-cache-dir "$work/packages" --workspace-directory "$work" --volatile-package-directory "$root/target/rpm/repo" --repart-directory "$here/repart" build
echo "the drive: $(du -m --apparent-size "$work/credenza.raw" | cut -f1) MB"
# What is in it. Fedora has the source of each.
mv "$work/credenza.manifest" "$work/credenza-$version-packages.json"
if [ -n "$quick" ]; then exit; fi

image=$work/credenza-$version-x86_64.img.xz
xz -T0 -6 --stdout "$work/credenza.raw" >"$image"
size=$(($(stat -c %s "$image") / 1000000))
echo "it is $image: $size MB"
[ "$size" -le "$most" ] || { echo "that is more than $most MB" >&2; exit 1; }
