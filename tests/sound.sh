#!/bin/bash
# The equalizer's Windows part under Wine, between two virtual sound cards. Run after: cargo test --target x86_64-pc-windows-gnu --no-run
# Wine gets a clean environment: with a proxy and certificates in it, it falls over.
cd "$(dirname "$0")/.."; exe=$PWD/$(ls -t target/x86_64-pc-windows-gnu/debug/build/voisify/*/out/voisify-*.exe | head -1)
run=$(mktemp -d); home=${WINEHOME:-$run}; clean=(env -i PATH=/usr/bin:/bin HOME="$home" XDG_RUNTIME_DIR="$run" WINEPREFIX="${WINEPREFIX:-$run/wine}" WINEDEBUG=-all)
"${clean[@]}" pulseaudio -n --exit-idle-time=-1 -L module-native-protocol-unix -L "module-null-sink sink_name=PlayerCard sink_properties=device.description=PlayerCard rate=48000" -L "module-null-sink sink_name=Speakers sink_properties=device.description=Speakers rate=48000" >"$run/pa.log" 2>&1 & pa=$!
sleep 1; "${clean[@]}" pactl set-default-sink Speakers; "${clean[@]}" pactl set-default-source Speakers.monitor
"${clean[@]}" VOISIFY_TEST_FROM=PlayerCard RUST_BACKTRACE=1 timeout "${1:-60}" xvfb-run -a wine "$exe" --ignored --nocapture carries_sound 2>&1 | tr -d '\r'; code=${PIPESTATUS[0]}
kill $pa; exit $code
