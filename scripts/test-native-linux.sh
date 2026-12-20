#!/usr/bin/env bash
# Run after cargo build and flutter pub get. Use an isolated D-Bus and home.
set -eu
export PUB_CACHE="${PUB_CACHE:-$HOME/.pub-cache}"
exec dbus-run-session -- bash -eu -c '
  export HOME="$(mktemp -d)"
  export XDG_RUNTIME_DIR="$HOME"
  export XDG_DATA_HOME="$HOME/data"
  mkdir -p "$XDG_DATA_HOME/keyrings"
  head -c 32 /dev/urandom | base64 | gnome-keyring-daemon --unlock --components=secrets >/dev/null
  cd ui
  CIPHERSHARE_KEYRING_TEST=1 flutter test --no-pub test/native_test.dart
'
