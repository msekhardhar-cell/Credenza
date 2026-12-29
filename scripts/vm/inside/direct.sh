#!/bin/bash
# Hub without a desktop. To be started at the console.
#   direct.sh [options and commands of hub-desktop]
. "$(dirname "$0")/env.sh"
unset WAYLAND_DISPLAY DISPLAY
exec hub-desktop "$@" >~/hub.log 2>&1
