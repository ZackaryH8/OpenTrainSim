#!/bin/sh
# Builds the hook and puts it in the game folder. "./install.sh remove" takes it out.
# GAME=/path/to/RailWorks overrides the default Steam location.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
game=${GAME:-$HOME/.local/share/Steam/steamapps/common/RailWorks}
traces=$(cd "$here/../../traces" && pwd)

[ -f "$game/RailWorks64.exe" ] || { echo "no RailWorks64.exe in $game" >&2; exit 1; }
if [ -e "$game/version.dll" ] && ! grep -q tsc-hook.ini "$game/version.dll"; then
    echo "$game/version.dll is not this hook; leaving it alone" >&2
    exit 1
fi

if [ "${1:-}" = remove ]; then
    rm -f "$game/version.dll" "$game/tsc-hook.ini"
    echo "removed"
    exit 0
fi

(cd "$here" && cargo build --release)
cp "$here/target/x86_64-pc-windows-msvc/release/version.dll" "$game/"
if [ ! -e "$game/tsc-hook.ini" ]; then
    {
        echo "# Where captures go."
        printf 'out = Z:%s\n' "$(printf %s "$traces" | tr / '\\')"
        echo "# Functions to log when a script calls them with Call or SysCall; * = all."
        echo "calls = BeginUpdate, EndUpdate, SetControlValue"
    } > "$game/tsc-hook.ini"
fi
echo "installed in $game"
echo "Steam launch options need: WINEDLLOVERRIDES=\"version=n,b\" %command%"
