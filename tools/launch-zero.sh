#!/bin/sh
# One launch of the cabinet: Zero Ver.2 with this cabinet's layer (the store name, the 59.94
# frame pace, the start switch answered), its cards in the run directory. The output goes to a
# fixed log so a desktop launch leaves something to read afterwards.
set -e

cd /home/douggle/windowsarcadeloader
mkdir -p "$HOME/.local/state/idac-zero"

exec ./target/release/arcade-launcher run "/mnt/Gamesdrive/Initial D Arcade Stage Zero Ver.2 (V2.30.00) (V-M's)/Initial D Arcade Stage Zero Ver.2" \
    >"$HOME/.local/state/idac-zero/launch.log" 2>&1
