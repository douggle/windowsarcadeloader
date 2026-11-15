#!/bin/sh
# One launch of the cabinet: the loader, its cab-1 store layer (LAN install server, Aime reader),
# and the cards on douggle.us (WAL_ALLS_TITLE_HOST in the layer). The output goes to a fixed log
# so a desktop launch leaves something to read afterwards.
set -e

cd /home/douggle/windowsarcadeloader
mkdir -p "$HOME/.local/state/idac5"

exec ./target/release/arcade-launcher run "/mnt/Games/Initial D The Arcade Season 5" \
    --profile docs/link/initial-d-the-arcade-season-5-cab1.yaml \
    >"$HOME/.local/state/idac5/launch.log" 2>&1
