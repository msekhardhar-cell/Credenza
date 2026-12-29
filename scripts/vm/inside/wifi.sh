#!/bin/bash
# Wi-Fi that is not there, as root: a card for the machine, and networks around it that only the kernel
# has. The password of all that have one is "correct horse", but that of "Three" is "Horse #7".
#   wifi.sh on | off | alone
# "alone" also takes the cable out of the hands of NetworkManager, so that the machine has no other network.
set -euo pipefail
here=/run/wifi
off() {
    pkill -F $here/hostapd.pid 2>/dev/null || true
    pkill -F $here/dnsmasq.pid 2>/dev/null || true
    pkill -F $here/portal.pid 2>/dev/null || true
    ip netns del air 2>/dev/null || true
    modprobe -r mac80211_hwsim 2>/dev/null || true
    rm -rf $here /etc/NetworkManager/conf.d/portal.conf
    nmcli device set enp0s1 managed yes 2>/dev/null || true
    systemctl reload NetworkManager
}
# network <interface> <number> <name> [lines for hostapd...]
network() {
    local interface=$1 number=$2 name=$3
    shift 3
    if [ -z "${first:-}" ]; then
        printf 'interface=%s\ndriver=nl80211\nhw_mode=g\nchannel=%s\n' "$interface" "$channel"
        first=no
    else
        printf 'bss=%s\n' "$interface"
    fi
    printf 'bssid=02:00:00:00:%02x:%02x\nssid=%s\n' "$channel" "$number" "$name"
    printf '%s\n' "$@"
}
wpa() { printf '%s\n' wpa=2 "wpa_key_mgmt=$1" rsn_pairwise=CCMP "${@:2}"; }
on() {
    command -v hostapd dnsmasq iw >/dev/null && modinfo mac80211_hwsim >/dev/null 2>&1 ||
        dnf -y -q install hostapd dnsmasq iw "kernel-modules-internal-$(uname -r)"
    off
    mkdir -p $here
    modprobe mac80211_hwsim radios=4
    ip netns add air
    sleep 1
    local phys at=0
    phys=$(basename -a /sys/class/ieee80211/* | sort -V | tail -n +2)
    for phy in $phys; do iw phy "$phy" set netns name air; done
    in_air() { ip netns exec air "$@"; }
    in_air ip link set lo up
    local radios
    radios=($(in_air ls /sys/class/net | grep wlan | sort -V))
    printf '* PEAP,TLS\n' >$here/eap
    for radio in "${radios[@]}"; do
        first='' channel=$((1 + at * 5))
        case $at in
        0)
            network "$radio" 1 "Open Air"
            mapfile -t lines < <(wpa WPA-PSK "wpa_passphrase=correct horse")
            network "${radio}a" 2 "Two" "${lines[@]}"
            ;;
        1)
            mapfile -t lines < <(wpa SAE "sae_password=Horse #7" ieee80211w=2)
            network "$radio" 1 "Three" "${lines[@]}"
            mapfile -t lines < <(wpa WPA-PSK "wpa_passphrase=correct horse" ignore_broadcast_ssid=1)
            network "${radio}a" 2 "hidden" "${lines[@]}"
            ;;
        *)
            mapfile -t lines < <(wpa WPA-EAP ieee8021x=1 eap_server=1 "eap_user_file=$here/eap")
            network "$radio" 1 "Office" "${lines[@]}"
            network "${radio}a" 2 "Sign In"
            ;;
        esac >"$here/$at.conf"
        at=$((at + 1))
    done
    in_air hostapd -B -P $here/hostapd.pid -f $here/hostapd.log $here/*.conf
    sleep 1
    local number=0 ranges=()
    for interface in $(in_air ls /sys/class/net | grep wlan | sort -V); do
        number=$((number + 1))
        in_air ip address add 10.77.$number.1/24 dev "$interface"
        ranges+=("--dhcp-range=$interface,10.77.$number.50,10.77.$number.99,1h")
    done
    in_air dnsmasq --pid-file=$here/dnsmasq.pid --log-facility=$here/dnsmasq.log --log-dhcp --conf-file=/dev/null \
        --no-resolv --no-hosts --address=/#/10.77.1.1 --dhcp-leasefile=$here/leases "${ranges[@]}"
    # Says who is in "Sign In" that they have to do so first, until that file is there.
    in_air python3 - <<'P' >/dev/null 2>&1 &
import http.server, os
class Answer(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/in":
            open("/run/wifi/signed-in", "w").close()
        who = self.client_address[0]
        free = os.path.exists("/run/wifi/signed-in") or not who.startswith("10.77.6.")
        body = b"NetworkManager is online\n" if free else b"<h1>Sign in</h1><a href=/in>I agree</a>"
        self.send_response(200)
        if not free: self.send_header("Content-Type", "text/html")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)
    def log_message(self, *_): pass
open("/run/wifi/portal.pid", "w").write(str(os.getpid()))
http.server.ThreadingHTTPServer(("", 80), Answer).serve_forever()
P
    in_air ip -br address
}
case ${1:-} in
on) on ;;
off) off ;;
alone)
    on
    printf '[connectivity]\nenabled=true\nuri=http://check.example/\ninterval=60\n' \
        >/etc/NetworkManager/conf.d/portal.conf
    systemctl reload NetworkManager
    nmcli device set enp0s1 managed no
    # What the host sends still arrives.
    ip route del default dev enp0s1 2>/dev/null || true
    ;;
*) sed -n '2,/^set/p' "$0" | grep '^#' | cut -c3-; exit 1 ;;
esac
