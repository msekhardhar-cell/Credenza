#!/usr/bin/env bash
# Builds the RetroArch that comes with Hub, for the Linux this runs on, and puts it with its
# cores and shaders where Hub looks for it (ADR-0041).
#
#     vendor/retroarch/build.sh [folder]      # target/retroarch without one
#
# Everything has a fixed version: source by its commit, the archive of cores by its checksum.
# What is downloaded is kept in target/retroarch-build. Needs git, cmake, a C and C++ compiler,
# pkg-config, curl and bsdtar, and the development files of Wayland, X11, OpenGL, Vulkan, ALSA,
# udev, xkbcommon and freetype.
#
# RetroArch is under the GPLv3, and this script and the patches beside it are part of its
# source. Each core has a license of its own, which its file in info/ names.
set -euo pipefail

retroarch=69a4f0ea1e8aaf442ae4858f2e7f2b31a1776576 # 1.22.2
sdl=5d249570393f7a37e037abf22cd6012a4cc56a71       # 2.32.10
shaders=3f4b8a3570d77de3f954effe053f62e855350885
info=949b1ff9db5ff6790e78c874c6a16dbe5cf3bb21

# Files that these cores do not work without, from the very source each was built of: a core
# tells its commit as its version.
dolphin=fd1aca3af7db75504ed7512406d8a4cf4187110a
ppsspp=c1581e6c3873331b93868bccd2f53f34a2316f89
pcsx2=14d19f8339e3646b645c1c33e612b1888e632145

# The nightly cores on that server are replaced in place, those of a release are not.
cores_url=https://buildbot.libretro.com/stable/1.22.2/linux/x86_64/RetroArch_cores.7z
cores_sum=4b7ed8dc97d4bf035fce182c64b5658c7662e2e9e5d42129538afbd4b6096307
cores_path=RetroArch-Linux-x86_64/RetroArch-Linux-x86_64.AppImage.home/.config/retroarch/cores

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
target=$(cd "$here/../.." && pwd)/target
work=$target/retroarch-build
to=${1:-$target/retroarch}
mkdir -p "$work" "$to"
to=$(cd "$to" && pwd)

# What Hub uses for some console, by the file that says so.
consoles=$here/../../crates/hub-core/src/system.rs
cores=$(sed -nE 's/^ *core: Some\("([a-z0-9_]+)"\),$/\1/p' "$consoles" | sort -u)
[ -n "$cores" ] || { echo "no cores are named in $consoles" >&2; exit 1; }

# Puts a commit of a repository into a folder, without anything that was changed there. With
# more arguments, only those folders of it.
fetch() {
    local folder=$work/$1 url=$2 commit=$3
    shift 3
    if [ "$(git -C "$folder" rev-parse HEAD 2>/dev/null)" != "$commit" ]; then
        git init -q "$folder"
        git -C "$folder" remote remove origin 2>/dev/null || true
        git -C "$folder" remote add origin "$url"
        if [ $# -gt 0 ]; then
            git -C "$folder" sparse-checkout set "$@"
            git -C "$folder" fetch -q --depth 1 --filter=blob:none origin "$commit"
        else
            git -C "$folder" fetch -q --depth 1 origin "$commit"
        fi
        git -C "$folder" checkout -qf FETCH_HEAD
    fi
}

fetch_cores() {
    local archive=$work/cores-${cores_sum:0:12}.7z
    if [ ! -f "$archive" ]; then
        curl -sSfL "$cores_url" -o "$archive.part"
        mv "$archive.part" "$archive"
    fi
    echo "$cores_sum  $archive" | sha256sum -c --quiet || {
        echo "the checksum of $archive is wrong" >&2
        return 1
    }
    rm -rf "$work/cores"
    mkdir -p "$work/cores"
    local wanted=() core
    for core in $cores; do
        wanted+=("$cores_path/${core}_libretro.so")
    done
    bsdtar -xf "$archive" -C "$work/cores" --strip-components 5 "${wanted[@]}"
}

build_retroarch() {
    cd "$work/retroarch"
    git checkout -qf "$retroarch"
    git apply "$here"/patches/*.patch
    export PKG_CONFIG_PATH=$work/sdl-$sdl/lib/pkgconfig
    # Sound goes through ALSA, which leads to PipeWire or PulseAudio where there is one. What is
    # found on the machine that builds must not decide what is in the program.
    ./configure --enable-wayland --enable-x11 --enable-egl --enable-kms --enable-vulkan \
        --enable-alsa --enable-udev --enable-sdl2 --enable-freetype --enable-builtinzlib \
        --disable-sdl --disable-qt --disable-xmb --disable-materialui --disable-ozone \
        --disable-ffmpeg --disable-ssa --disable-v4l2 --disable-microphone --disable-cdrom \
        --disable-pulse --disable-pipewire --disable-jack --disable-oss --disable-roar \
        --disable-rsound --disable-tinyalsa --disable-parport --disable-libusb \
        --disable-blissbox --disable-xvideo --disable-crtswitchres --disable-accessibility \
        --disable-nvda --disable-translate --disable-discord --disable-networking \
        --disable-command --disable-online_updater --disable-update_cores \
        --disable-update_core_info --disable-update_assets >"$work/configure.log" 2>&1 ||
        { tail -20 "$work/configure.log" >&2; exit 1; }
    make -j"$(nproc)" >"$work/make.log" 2>&1 || { tail -30 "$work/make.log" >&2; exit 1; }
}

echo "downloading"
fetch retroarch https://github.com/libretro/RetroArch "$retroarch" & jobs=($!)
fetch sdl https://github.com/libsdl-org/SDL "$sdl" & jobs+=($!)
fetch shaders https://github.com/libretro/slang-shaders "$shaders" & jobs+=($!)
fetch info https://github.com/libretro/libretro-core-info "$info" & jobs+=($!)
fetch dolphin https://github.com/libretro/dolphin "$dolphin" Data/Sys LICENSES & jobs+=($!)
fetch ppsspp https://github.com/hrydgard/ppsspp "$ppsspp" assets & jobs+=($!)
fetch pcsx2 https://git.libretro.com/libretro/ps2.git "$pcsx2" bin/resources & jobs+=($!)
fetch_cores & jobs+=($!)
for job in "${jobs[@]}"; do wait "$job"; done

echo "building SDL"
# Only for gamepads, and inside the program, so that there is nothing to install.
if [ ! -f "$work/sdl-$sdl/lib/pkgconfig/sdl2.pc" ]; then
    cmake -S "$work/sdl" -B "$work/sdl-build" -DCMAKE_BUILD_TYPE=Release \
        -DCMAKE_INSTALL_PREFIX="$work/sdl-$sdl" -DCMAKE_INSTALL_LIBDIR=lib \
        -DSDL_SHARED=OFF -DSDL_STATIC=ON -DSDL_TEST=OFF -DSDL2_DISABLE_SDL2MAIN=ON \
        -DSDL_VIDEO=OFF -DSDL_RENDER=OFF -DSDL_AUDIO=OFF >"$work/sdl.log"
    cmake --build "$work/sdl-build" --parallel >>"$work/sdl.log"
    cmake --install "$work/sdl-build" >>"$work/sdl.log"
fi

# Not again when nothing that decides it has changed.
state=$({ declare -f build_retroarch; echo "$retroarch $sdl"; cat "$here"/patches/*.patch; } | sha256sum)
if [ "$(cat "$work/built" 2>/dev/null)" != "$state" ]; then
    echo "building RetroArch"
    build_retroarch
    echo "$state" >"$work/built"
fi

echo "putting it together"
strip -o "$to/retroarch" "$work/retroarch/retroarch"
cp "$work/retroarch/COPYING" "$to/LICENSE"
rm -rf "$to/cores" "$to/info" "$to/shaders"
cp -r "$work/cores" "$to/cores"
mkdir -p "$to/info"
for core in $cores; do
    cp "$work/info/${core}_libretro.info" "$to/info/"
done
cp -r "$work/shaders" "$to/shaders"
rm -rf "$to/shaders/.git"

# system/<core> is what Hub copies to where the core looks for BIOS files, again whenever the
# version beside it is another.
rm -rf "$to/system"
system() {
    local core=$1 version=$2 from=$3 place=$to/system/$1/$4
    mkdir -p "$place"
    cp -r "$work/$core/$from/." "$place"
    echo "$version" >"$to/system/$core.version"
}
system dolphin "$dolphin" Data/Sys dolphin-emu/Sys
system ppsspp "$ppsspp" assets PPSSPP
system pcsx2 "$pcsx2" bin/resources pcsx2/resources
echo "it is in $to: $(du -sh "$to" | cut -f1), with $(echo "$cores" | wc -l) cores"
