#!/bin/bash
# Hub in a window of a desktop, for which a small compositor stands in. To be started at the console.
#   nested.sh [options and commands of hub-desktop]
. "$(dirname "$0")/env.sh"
mkdir -p ~/.config/labwc
: >~/.config/labwc/rc.xml
printf '<labwc_config></labwc_config>\n' >~/.config/labwc/rc.xml
printf '#!/bin/sh\n. %s/env.sh\nexec hub-desktop %s >~/hub.log 2>&1\n' "$(dirname "$(realpath "$0")")" "$(printf '%q ' "$@")" >~/start-hub
chmod +x ~/start-hub
exec labwc -S ~/start-hub >~/labwc.log 2>&1
