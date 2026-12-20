# Building the native clients

Use a recent stable Rust toolchain with edition 2024 and standard file
locking, Flutter 3.32.8 with Dart 3.8.1, and the native prerequisites
reported by `flutter doctor -v`. The generated bridge is checked in.
Keep it at version 2.11.1 on both sides. Run commands from the repository
root. Build the Rust library before the matching Flutter configuration.

## Linux

Install clang, CMake, Ninja, pkg-config, libgtk-3-dev, a file picker
backend such as Zenity, and a Secret Service provider. Use an unlocked
login session. Linux packaging copies the matching native library into
the bundle.

```sh
cargo build --release --locked
cd ui
flutter pub get
flutter build linux --release
./build/linux/x64/release/bundle/ciphershare
```

For debug builds omit Cargo's release flag and use Flutter's debug flag.
Distribute the whole bundle. Preserve executable bits.

## Windows

Use Visual Studio with Desktop development with C++, MSVC Rust and
Flutter desktop support. Run `cargo build --release --locked`, then
`flutter pub get` and `flutter build windows --release` under ui. Keep the
entire build/windows/x64/runner/Release directory together. The DLL must
match the executable architecture.

## macOS

Install Xcode, command line tools and CocoaPods. Build the Rust library
for the host CPU. Run `flutter pub get` and `flutter build macos --release`
under ui, then `bash scripts/embed-macos.sh` from the repository root.
This produces a host-architecture, ad hoc signed app for local testing.
Universal distribution needs a universal library, Developer ID signing
and notarization. The file picker must grant sandbox access to the
chosen directories.

## Android

Install JDK 17, Android SDK, NDK and cargo-ndk. Set ANDROID_NDK_HOME.
Only an ARM64 debug APK is targeted here. Android 8 or newer is required.

```sh
rustup target add aarch64-linux-android
cargo install cargo-ndk --locked
cargo ndk -t arm64-v8a -p 26 -o ui/android/app/src/main/jniLibs build --lib --locked --release
cd ui
flutter pub get
flutter build apk --debug --target-platform android-arm64
```

The activity initializes the native credential store before Flutter.
Keystore-backed storage, multicast reception, Android scoped storage
and provider-specific file paths need device validation. Only accessible
filesystem paths work. Content URIs and arbitrary document trees may
fail. There is no background service. Keep the app open while sharing.
Configure private signing separately before a release.

## Linux archive

From the repository root, run `bash scripts/package-linux.sh debug`
after building both debug targets. Use `release` for matching release
targets. The script verifies that the bundle contains the exact native
library from Cargo, then creates a tar.gz in target and prints its
SHA-256 checksum. Extract into a private directory. Launch
`./desktop/ciphershare` or run `./bin/ciphershare --help`.
A debug archive is for development only. Keep debug service ports local.
