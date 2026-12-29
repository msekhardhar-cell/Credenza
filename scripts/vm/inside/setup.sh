#!/bin/bash
# Says where the content is, once, by the command line of Credenza.
. "$(dirname "$0")/env.sh"
set -e
mkdir -p "$CREDENZA_DATA_DIR"
hub() { hub-desktop "$@"; }
hub config set folders.games ~/content/Games
hub config set folders.video ~/content/Videos
hub config set folders.music ~/content/Music
hub config set folders.comics ~/content/Comics
hub config list | head -60
