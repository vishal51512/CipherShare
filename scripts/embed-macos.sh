#!/bin/bash
set -eu
app=(ui/build/macos/Build/Products/Release/*.app)
test -d "$app"
lib="$app/Contents/Frameworks/libciphershare.dylib"
cp target/release/libciphershare.dylib "$lib"
codesign --force --sign - "$lib"
codesign --force --sign - --entitlements ui/macos/Runner/Release.entitlements "$app"
