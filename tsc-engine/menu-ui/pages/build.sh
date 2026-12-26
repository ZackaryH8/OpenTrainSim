#!/bin/sh
# Compiles our page with the compiler that comes with Ruffle. Needs Java, and a build of the menus
# to have been made, which leaves the player's own classes to compile against.
set -e
cd "$(dirname "$0")"
asc=../../../vendor/ruffle/tools/asc/asc.jar
classes=$(ls -t ../target/*/build/ruffle_core*/*/out/playerglobal_import.abc \
    ../target/*/build/ruffle_core*/out/playerglobal_import.abc 2>/dev/null | head -1)
[ -n "$classes" ] || { echo "build menu-ui first"; exit 1; }
java -classpath "$asc" macromedia.asc.embedding.Main -optimize -AS3 -strict \
    -import "$classes" OpenTrainSimMenu.as
