#!/bin/sh
# Launches Initial D The Arcade Season 5 from its dump: the game's own profile
# (systemprofiles/alls/initial-d-the-arcade-season-5.yaml, over the user profile of the same
# name) supplies the Sega ALLS board, the card reader and force feedback.
# Usage: tools/launch-initial-d-season-5.sh [arcade-launcher run options, e.g. --dry-run]
# WAL_IDAC_DUMP: another <dump>/initial-d-the-arcade-season-5.windowsloader (the path below is
# only where this machine keeps it).
set -e
cd "$(dirname "$0")/.."
DEFAULT="/mnt/Games2/Initial D The Arcade Season 5/initial-d-the-arcade-season-5.windowsloader"
DUMP=${WAL_IDAC_DUMP:-$DEFAULT}
if [ ! -f "$DUMP" ]; then
    echo "Initial D dump not found: $DUMP" >&2
    echo "is its drive mounted? set WAL_IDAC_DUMP to the dump's initial-d-the-arcade-season-5.windowsloader" >&2
    exit 1
fi
exec dist/arcade-launcher run "$DUMP" "$@"
