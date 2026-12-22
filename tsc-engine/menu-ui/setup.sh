#!/bin/sh
# Fetches the Flash player the menus run in, and applies our changes to it.
set -e
cd "$(dirname "$0")"
dir=../../vendor/ruffle
[ -d "$dir" ] && { echo "$dir is already there; delete it to fetch it again"; exit 0; }
git clone --filter=blob:none https://github.com/ruffle-rs/ruffle.git "$dir"
git -C "$dir" checkout -q 687ebdff
git -C "$dir" apply "$PWD/ruffle.patch"
