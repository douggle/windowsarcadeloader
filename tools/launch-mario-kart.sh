#!/bin/sh
# Launches Mario Kart Arcade GP DX (v1.18.16 English Mod) from its dump: the game's own
# profile (systemprofiles/namcoes3/mario-kart-arcade-gp-dx.yaml) supplies the G29 wheel and
# pedals, Banapass cards, force feedback and the 60 fps limit.
# Usage: tools/launch-mario-kart.sh [arcade-launcher run options, e.g. --dry-run]
# WAL_MKDX_DUMP: another <dump>/mario-kart-arcade-gp-dx.windowsloader (the path below is only
# where this machine keeps it).
set -e
cd "$(dirname "$0")/.."
DEFAULT="/mnt/LinuxShiz/Mario_Kart_Arcade_GP_DX_V1_18_16_English_Mod_1_0_V_M's/Mario Kart Arcade GP DX/mario-kart-arcade-gp-dx.windowsloader"
DUMP=${WAL_MKDX_DUMP:-$DEFAULT}
if [ ! -f "$DUMP" ]; then
    echo "Mario Kart dump not found: $DUMP" >&2
    echo "is its drive mounted? set WAL_MKDX_DUMP to the dump's mario-kart-arcade-gp-dx.windowsloader" >&2
    exit 1
fi
exec dist/arcade-launcher run "$DUMP" "$@"
