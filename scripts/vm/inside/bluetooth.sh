#!/bin/bash
# Bluetooth that is not there, as root: two radios that only the kernel has and that hear each other. The
# first is that of the machine, and the second plays a device, by device.py.
#   bluetooth.sh build | on [le] | off
# With "le" they are of the kind that saves energy, where a code can also be typed on the device.
# "build" makes the program for that out of the source of BlueZ, which no package has.
set -euo pipefail
version=5.88 sum=6952c39eb5f8b0ee712cc50ab3bcff03be17c410dd97ca640f4849d9a1653ba3
virtual=/usr/local/bin/btvirt
case ${1:-} in
build)
    dnf -y -q install bluez gcc make glib2-devel dbus-devel xz python3-dbus python3-gobject
    cd "$(mktemp -d)"
    curl -sSfO "https://www.kernel.org/pub/linux/bluetooth/bluez-$version.tar.xz"
    echo "$sum  bluez-$version.tar.xz" | sha256sum -c
    tar xf "bluez-$version.tar.xz"
    cd "bluez-$version"
    ./configure --enable-testing --disable-{systemd,udev,cups,obex,client,manpages,monitor,tools} >/dev/null
    make -s -j"$(nproc)" emulator/btvirt
    install emulator/btvirt "$virtual"
    ;;
on)
    modprobe hci_vhci
    systemd-run -q --unit=btvirt "$virtual" -l2 ${2:+-L}
    for _ in $(seq 50); do
        if busctl tree org.bluez 2>/dev/null | grep -q hci1; then
            # It is remembered that they were off.
            rfkill unblock bluetooth
            exit
        fi
        sleep 0.2
    done
    echo "there are no radios"
    exit 1
    ;;
off)
    systemctl stop btvirt bluetooth
    rm -rf /var/lib/bluetooth/*
    ;;
*) sed -n '2,/^set/p' "$0" | grep '^#' | cut -c3-; exit 1 ;;
esac
