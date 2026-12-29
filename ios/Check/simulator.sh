#!/bin/bash
# On a Mac: starts the app in the simulator (new, connected to a made-up PC, and opened with the address in the PC's code) and takes pictures. simulator.sh <work folder>
set -e; here=$(cd "$(dirname "$0")/../.." && pwd); app=$(python3 "$here/ios/build.py" "$1" --simulator); id=app.voisify.remote
phone=$(xcrun simctl list devices available | grep -oE 'iPhone 17 Pro \([-0-9A-F]+\)' | grep -oE '[-0-9A-F]{36}' | tail -1); xcrun simctl boot "$phone"; xcrun simctl bootstatus "$phone" >/dev/null
picture() { sleep "$2"; xcrun simctl io "$phone" screenshot "$1.png"; }; cd "$1"
xcrun simctl install "$phone" "$app"; xcrun simctl launch "$phone" $id; picture pair 40 # the first start on a slow Mac takes long
xcrun simctl terminate "$phone" $id; picture home 8 # fails when the app has crashed
node "$here/ios/Check/pc.mjs" 43129 > pc.log & trap "kill $!" EXIT
secret=$(printf '\t%.0s' $(seq 32) | base64) # 32 times a tab, which is 9
place=$(printf '{"secret":"%s","port":43129,"hosts":["127.0.0.1"]}' "$secret" | xxd -p | tr -d '\n')
xcrun simctl launch "$phone" $id -place "<$place>"; picture player 15; grep -q '"do":"ping"' pc.log # it did connect
xcrun simctl terminate "$phone" $id; xcrun simctl uninstall "$phone" $id; xcrun simctl install "$phone" "$app"; : > pc.log
xcrun simctl openurl "$phone" "voisify://pair?k=${secret%=}&p=43129&a=127.0.0.1"; picture code 20; cat pc.log
