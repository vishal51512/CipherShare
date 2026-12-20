# Validation and limits

Run from a clean checkout with stable Rust and Python 3. Use a machine
with local UDP and multicast access for discovery. The Python tests
create isolated portable profiles under temporary directories.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked
python3 tests/process.py
python3 tests/network.py
python3 tests/discovery.py
cargo run --example overhead
python3 tests/benchmark.py
cd ui
flutter pub get
flutter analyze
flutter test
```

The opt-in native Linux bridge test requires the debug executable and
shared library, an isolated unlocked Secret Service and
`CIPHERSHARE_KEYRING_TEST=1`. It creates an identity if missing and sends a file to a temporary CLI receiver. The
default widget tests exercise engine failure, navigation, receive mode
and theme changes at widths 390 and 1100.

## What is measured

The transfer benchmark creates a 64 MiB random file before timing.
It measures a complete loopback send from client launch through receiver
exit, including prehash, TLS, disk I/O, reread, history and shutdown.
On the shared Linux debug build, one run took 11.540 seconds (5.55 MiB/s).
The largest individual child peak RSS reported by getrusage was
18,460 KiB. This excludes kernel buffers and is not combined process
memory. Other builds were competing for CPU.

The overhead example uses a 128 KiB reusable buffer and 512 iterations.
A debug run took 1.73 ms for copying 64 MiB and 360.40 ms for copying
and sealing with ring ChaCha20-Poly1305. These are wall times from a
single run on a shared machine. This example isolates in-memory sealing,
not the full cost of QUIC. Do not use these figures to predict release
performance. For release measurements, build with --release, set
CIPHERSHARE to target/release/ciphershare and repeat with multiple MIB
sizes, taking repeated samples on idle hardware.

## Adversarial testing

- age tests cover round trip, a wrong passphrase, truncation and mutation.
- Path tests cover slash and drive escapes, device aliases, alternate
  streams, empty elements, embedded controls and Unix symlinks.
- The process suite runs real CLI processes with distinct identities.
  It exercises pairing failures, files, empty directories, Unicode,
  history, repeat delivery, conflicting data, pause, cancel and recovery.
- A UDP proxy changes one protected packet and duplicates others. Tests
  require a byte-identical file and one history row for that transfer.
  This tests recovery and duplicate handling. It cannot establish general
  cryptographic security. The relay and hole punching are tested locally.
- For coverage-guided fuzzing install nightly and cargo-fuzz, then run
  `cargo +nightly fuzz run paths -- -max_total_time=60`. The fuzz crate
  compiles the same source file as the engine. The CI smoke run is short.
- Test actual LANs, NATs, disk exhaustion, key rotation, device sleep,
  Windows reparse points and mobile storage providers separately before
  release. Platform packaging jobs require their native hosts.

## Dependency review

OSV-Scanner v2.2.3 reported no known issues across the 357 Rust,
44 Dart and 13 optional Python packages scanned in this revision.

The previous scan flagged four unmaintained dependencies. The Linux
credential backend now uses dbus-secret-service-keyring-store in place
of zbus, removing zvariant, zvariant_derive and zbus_names. The local
[i18n-config patch](../vendor/i18n-config/PATCH.md) replaces basic-toml
with toml 1. This patch requires manual upstream monitoring. The scan
does not independently verify vendored code or runtime security.

```sh
osv-scanner scan source -L Cargo.lock -L ui/pubspec.lock
osv-scanner scan source -L requirements.txt:scripts/webrtc-requirements.txt
```

CI separately runs cargo-audit.

## Latest Linux verification

After tightening file permissions, the repeat debug run measured 64 MiB
in 10.373 seconds (6.17 MiB/s), with peak individual child RSS of 18,152
KiB. Copy and copy-plus-seal took 3.47 ms and 186.05 ms respectively.
The variability illustrates why neither run represents a production
performance target.

Local checks included 50,000 coverage-guided libFuzzer path inputs with
LLVM sanitizer coverage counters. There were no crashes in that run.
No memory sanitizer was enabled. The native bridge test paired a
temporary receiver, sent 300,000 bytes, checked the resulting file
and looked up the peer in transfer history. Run it with
`bash scripts/test-native-linux.sh` after building the debug CLI and
library and resolving Flutter packages. The script needs D-Bus and
gnome-keyring-daemon. It creates a disposable home.

## Network and platform coverage

The fallback test replaces the direct address hint with a silent UDP
socket. It checks that the sender retries through the relay and the
receiver writes one matching file and one history entry. The suite
passed on loopback and on a non-loopback IPv4 address of the same
Linux machine. To use another interface, set CIPHERSHARE_TEST_IP to
a local IPv4 address. No real public NAT or carrier network was tested.

The optional WebRTC test used two aiortc processes and two CLI processes
on the same host, exchanged SDP locally, and verified a 1,048,631-byte
file inside a folder. Linux Secret Service testing compared the
fingerprint from the previous CLI with the updated CLI using the same
isolated keyring. Both retrieved the same identity.

Cargo dependency resolution was checked for Android ARM64, Windows x64
MSVC and macOS ARM64. Native builds and device behavior on these targets
remain unverified. The GitHub Actions workflow must run on the respective
hosts before publishing artifacts.
