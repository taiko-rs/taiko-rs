#!/bin/sh
set -eu

app=/Applications/taiko-rs.app
test "$(uname -s)" = Darwin
test ! -e "$app"
TAIKO_RS_URL="file://$PWD/taiko-rs-macos.tar.gz" sh install.sh --no-launch
codesign --verify --strict "$app"
"$app/Contents/MacOS/taiko-rs" --help
"$app/Contents/MacOS/taiko-rs" &
pid=$!
sleep 8
kill "$pid" 2>/dev/null || true
test -f ~/.config/taiko-rs/config.txt
sh install.sh --uninstall
test ! -e "$app"
