#!/bin/bash
# On a Mac: starts the app in the simulator, once new and once connected to a made-up PC, and takes pictures. simulator.sh <work folder>
set -e; here=$(cd "$(dirname "$0")/../.." && pwd); app=$(python3 "$here/ios/build.py" "$1" --simulator)
phone=$(xcrun simctl list devices available | grep -oE 'iPhone 17 Pro \([-0-9A-F]+\)' | grep -oE '[-0-9A-F]{36}' | tail -1); xcrun simctl boot "$phone"; xcrun simctl bootstatus "$phone" >/dev/null
xcrun simctl install "$phone" "$app"; xcrun simctl launch "$phone" app.voisify.remote; sleep 6; xcrun simctl io "$phone" screenshot "$1/pair.png"; xcrun simctl terminate "$phone" app.voisify.remote
node "$here/ios/Check/pc.mjs" 43129 > "$1/pc.log" & trap "kill $!" EXIT
place=$(printf '{"secret":"%s","port":43129,"hosts":["127.0.0.1"]}' "$(printf '\t%.0s' $(seq 32) | base64)" | xxd -p | tr -d '\n') # 32 times a tab, which is 9
xcrun simctl launch "$phone" app.voisify.remote -place "<$place>"; sleep 8; xcrun simctl io "$phone" screenshot "$1/player.png"
grep -q '"do":"ping"' "$1/pc.log" # it did connect
