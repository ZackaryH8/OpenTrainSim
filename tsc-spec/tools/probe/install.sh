#!/bin/sh
# Adds the probes to the stock Class 166 and to the stock wagon script (used by the 16t mineral
# wagon, for example): "./install.sh", "./install.sh remove".
# Writes a new .out file (original script + probe) beside the .lua original, which is
# left alone. Refuses to touch a .out that it did not write.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
game=${GAME:-$HOME/.local/share/Steam/steamapps/common/RailWorks}
stock="$game/Assets/Kuju/RailSimulator"
mark="-- OpenTrainSim probe"

add() { # script without extension, probe
    out="$stock/$1.out"
    if [ -e "$out" ] && ! head -1 "$out" | grep -q -e "$mark"; then
        echo "$out is not the probe; leaving it alone" >&2
        exit 1
    fi
    if [ "$action" = remove ]; then
        rm -f "$out"
    else
        { echo "$mark"; cat "$stock/$1.lua"; echo; cat "$here/$2"; } > "$out"
    fi
}

action=${1:-}
# PROBE=brake.lua installs the brake probe in the Class 166 only; the default is the S01 / T13 probe.
add RailVehicles/Diesel/Class166/Default/MOS/Class166EngineScript "${PROBE:-probe.lua}" # all three cars load this one
if [ -z "${PROBE:-}" ]; then add System/Wagon_script wagon.lua; fi
echo "done"
