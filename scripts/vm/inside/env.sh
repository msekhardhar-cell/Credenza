# What every trial has in common, to be sourced in the machine: Hub with data of its own, and nothing from the network.
export CREDENZA_DATA_DIR=${CREDENZA_DATA_DIR:-$HOME/data} HUB_DESKTOP_NO_INSTALLS=1 PATH=$HOME/credenza:$PATH
export RUST_LOG=${RUST_LOG:-warn,hub_desktop=info,hub_compositor=info,hub_supervisor=info,hub_recorder=info,hub_audio=info,hub_netmgr=debug,music_player=debug}
export XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR:-/run/user/$(id -u)}
export DBUS_SESSION_BUS_ADDRESS=${DBUS_SESSION_BUS_ADDRESS:-unix:path=$XDG_RUNTIME_DIR/bus}
# No graphics card is there that could.
export HUB_RECORDER_ENCODER="videoconvert ! openh264enc bitrate=6000000"
