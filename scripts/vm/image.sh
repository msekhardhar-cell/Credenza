#!/bin/bash
# A virtual machine that starts from the image of packaging/image, as a machine would whose drive it was written to.
#
#   image.sh new [size]       a new drive with the image on it, such as 16G
#   image.sh start | stop     turns it on, without waiting for anything, or off
#   image.sh wait             waits until it can be asked
#   image.sh root <command>   runs it there as root
#   image.sh user <command>   the same as the user who is at the screen
#   image.sh stick <folder>   makes a USB stick with a copy of the folder, which is plugged in from the next start on
#   image.sh plug | unplug    plugs that stick in while the machine runs, or out, whether that is safe or not
#   image.sh cable on | off   the same for the cable of the network
#   image.sh shot | key | type | qmp ...     as with vm.sh
#
# The image has no way in from outside. So systemd is given one more unit from here, a shell at a port that only
# this machine has. Nothing in the image is made for it.
#   IMAGE       what is on the drive, target/image/credenza.raw without it
#   VM_BUS      what the drive is plugged into: nvme, which is usual, sata, usb or virtio
#   VM_SECURE   not empty: Secure Boot is on, with the keys of Microsoft
#   VM_GPU      another graphics card, as for vm.sh
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
here=${VM_DIR:-$root/target/vm-image}
image=${IMAGE:-$root/target/image/credenza.raw}
gpu=${VM_GPU:-'{"driver":"virtio-vga","id":"gpu","xres":1280,"yres":720}'}
firmware=/usr/share/edk2/ovmf
say() { python3 "$root/scripts/vm/qmp.py" "$here/qmp" "$@"; }
ask() { python3 "$root/scripts/vm/shell.py" "$here/shell" "${SECONDS_AT_MOST:-60}" "$1"; }
runs() { [ -f "$here/pid" ] && kill -0 "$(cat "$here/pid")" 2>/dev/null; }
new() {
    stop
    mkdir -p "$here"
    rm -f "$here"/{disk,code,vars}.qcow2
    # The copy that a GPT has at its end is now in the middle, as on a drive that is larger than the image.
    qemu-img create -q -f qcow2 -b "$(realpath "$image")" -F raw "$here/disk.qcow2" "${1:-16G}"
}
unit() {
    base64 -w0 <<'UNIT'
[Unit]
DefaultDependencies=no
After=systemd-user-sessions.service
[Service]
# It ends whenever nobody is at the other side.
ExecStart=/bin/bash -c 'while :; do bash; sleep 0.2; done'
StandardInput=file:/dev/virtio-ports/trial
StandardOutput=file:/dev/virtio-ports/trial
StandardError=journal
UNIT
}
start() {
    if runs; then return; fi
    local kind='' drive bus=(-device qemu-xhci,id=usb)
    local machine=q35,accel=kvm secure=()
    if [ -n "${VM_SECURE:-}" ]; then
        kind=.secboot machine+=,smm=on secure=(-global driver=cfi.pflash01,property=secure,value=on)
    fi
    [ -f "$here/vars.qcow2" ] || cp "$firmware/OVMF_VARS_4M$kind.qcow2" "$here/vars.qcow2"
    case ${VM_BUS:-nvme} in
    nvme) drive=nvme,serial=credenza ;;
    sata) drive=ide-hd ;;
    usb) drive=usb-storage,bus=usb.0 ;;
    virtio) drive=virtio-blk-pci ;;
    esac
    if [ -f "$here/stick.img" ]; then
        bus+=(-blockdev "driver=raw,node-name=stick,file.driver=file,file.filename=$here/stick.img"
            -device usb-storage,bus=usb.0,id=stick,drive=stick,removable=on)
    fi
    rm -f "$here/shell"
    qemu-system-x86_64 -name credenza-image -machine "$machine" -cpu host -smp "${VM_CPUS:-6}" -m "${VM_MEMORY:-4G}" "${secure[@]}" \
        -drive if=pflash,format=qcow2,readonly=on,file="$firmware/OVMF_CODE_4M$kind.qcow2" \
        -drive if=pflash,format=qcow2,file="$here/vars.qcow2" \
        "${bus[@]}" -drive file="$here/disk.qcow2",if=none,id=disk -device "$drive",drive=disk,bootindex=1 \
        -netdev user,id=net -device virtio-net-pci,netdev=net,id=cable -vga none -device "$gpu" -display "${VM_DISPLAY:-none}" \
        -device usb-kbd,bus=usb.0 -device usb-mouse,bus=usb.0 \
        -audiodev none,id=nothing -device ich9-intel-hda -device hda-duplex,audiodev=nothing \
        -device virtio-serial-pci -chardev socket,id=trial,path="$here/shell",server=on,wait=off \
        -device virtserialport,chardev=trial,name=trial \
        -smbios "type=11,value=io.systemd.credential.binary:systemd.extra-unit.trial.service=$(unit)" \
        -smbios "type=11,value=io.systemd.credential:systemd.unit-dropin.multi-user.target=[Unit]
Wants=trial.service" \
        -serial file:"$here/console" -qmp unix:"$here/qmp",server=on,wait=off -pidfile "$here/pid" -daemonize
}
wait_for() {
    for _ in $(seq 60); do
        if SECONDS_AT_MOST=2 ask true >/dev/null 2>&1; then return; fi
        sleep 0.5
    done
    echo "the machine does not answer" >&2
    exit 1
}
stop() {
    if ! runs; then return; fi
    say '{"execute":"system_powerdown"}' >/dev/null || true
    for _ in $(seq 20); do
        if ! runs; then return; fi
        sleep 1
    done
    echo "it did not turn off by itself" >&2
    say '{"execute":"quit"}' >/dev/null || true
}
stick() {
    local size
    mkdir -p "$here"
    size=$(($(du -sm "$1" | cut -f1) * 11 / 10 + 64))
    truncate -s "${size}M" "$here/stick.new"
    mkfs.vfat -F 32 -n STICK "$here/stick.new" >/dev/null
    mcopy -s -Q -i "$here/stick.new" "$1"/* ::/
    mv "$here/stick.new" "$here/stick.img"
}
plug() {
    say '{"execute":"blockdev-add","arguments":{"node-name":"stick","driver":"raw","file":{"driver":"file","filename":"'"$here"'/stick.img"}}}' >/dev/null
    say '{"execute":"device_add","arguments":{"driver":"usb-storage","bus":"usb.0","id":"stick","drive":"stick","removable":true}}' >/dev/null
}
unplug() {
    say '{"execute":"device_del","arguments":{"id":"stick"}}' >/dev/null
    sleep 0.5
    say '{"execute":"blockdev-del","arguments":{"node-name":"stick"}}' >/dev/null
}
cable() {
    local up=true
    if [ "$1" = off ]; then up=false; fi
    say '{"execute":"set_link","arguments":{"name":"cable","up":'$up'}}' >/dev/null
}
case ${1:-} in
new | stick) "$1" "${2:-}" ;;
start | stop | plug | unplug) "$1" ;;
cable) cable "${2:-on}" ;;
wait) wait_for ;;
root) ask "${*:2}" ;;
user) shift; ask "runuser -u credenza -- env XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus HOME=/home/credenza bash -c ${*@Q}" ;;
shot) say shot "$(realpath -m "$2")" "${3:-0}" ;;
key) shift; say key "$@" ;;
type) shift; say type "$@" ;;
qmp) say "$2" ;;
*) sed -n '2,/^set/p' "$0" | grep '^#' | cut -c3-; exit 1 ;;
esac
