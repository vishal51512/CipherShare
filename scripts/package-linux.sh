#!/usr/bin/env bash
# Collect the complete GTK bundle and the independent CLI, preserving modes.
set -eu
profile="${1:-release}"
case "$profile" in
  debug|release) ;;
  *) echo 'Expected debug or release' >&2; exit 2 ;;
esac
bundle="ui/build/linux/x64/$profile/bundle"
out="target/ciphershare-linux-x64-$profile.tar.gz"
cmp "target/$profile/libciphershare.so" "$bundle/lib/libciphershare.so"
tar -czf "$out" \
    --transform="s|^target/$profile/|bin/|" \
    --transform="s|^$bundle|desktop|" \
    "target/$profile/ciphershare" "$bundle" LICENSE README.md SECURITY.md docs scripts/webrtc.py scripts/webrtc-requirements.txt vendor/i18n-config/LICENSE.txt
tar -tzf "$out" >/dev/null
sha256sum "$out"
