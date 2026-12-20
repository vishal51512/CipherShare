# CipherShare

Transfer files and directory trees between explicitly paired devices over
QUIC. Works on local Wi-Fi and hotspots that permit peer traffic. A separate
CLI service can forward encrypted packets when a direct connection is
unavailable. No hosted account or cloud file store is needed.

**Experimental software.** No independent security review. Start with
non-sensitive data. Read the [threat model](SECURITY.md) and
[validation notes](docs/validation.md) before deployment.

## Demo

[Watch the Linux desktop demo (MP4)](docs/demo/CipherShare-demo.mp4) · [Send screen](docs/demo/Ready.png)

The Flutter app sends a 96 MiB sample to a paired Rust CLI receiver on the
same Linux machine over loopback. The received file matched the original
byte for byte. The speed shown is specific to this local run.

[![CipherShare showing progress during the encrypted transfer](docs/demo/Active.png)](docs/demo/CipherShare-demo.mp4)

## Install the CLI

Install current stable Rust with rustup and your platform's C/C++ build
tools. SQLite is bundled. Linux needs an unlocked Secret Service provider
such as GNOME Keyring. macOS uses Keychain and Windows uses Credential
Manager. Build from the repository root.

```sh
cargo install --locked --path .
ciphershare --help
```

On a headless test machine, put `--portable /private/profile` before
**every** command for that identity. This explicitly stores an unencrypted
PKCS#8 private key. Restrict the directory to your account. Never send this
directory. The default does not fall back to plaintext key storage.

## Pair once

Run `ciphershare identity --qr` on both devices. Line one is the device's
SHA-256 certificate fingerprint. Line two is its public pairing code. The
QR contains only the fingerprint. Use a separate QR reader or compare the
entire fingerprint in person. Never take both values solely from an
untrusted message. Run the following on **each** device using the other
device's values.

```sh
ciphershare pair PUBLIC_CODE VERIFIED_FINGERPRINT
ciphershare verify VERIFIED_FINGERPRINT
ciphershare trusted
```

Verify checks the local pin. Mutual TLS checks possession of the matching
private keys at connection time. Use `ciphershare forget FINGERPRINT` to
revoke future sessions. If a key is lost, forget the previous identity on
all peers and repeat pairing.

## Transfer

On the receiver, choose a private, dedicated directory on a local disk
with hard link support and enough space for the entire selection.

```sh
ciphershare receive SENDER_FINGERPRINT ./inbox
```

On the sender, substitute the receiver's actual address and fingerprint.

```sh
ciphershare discover
ciphershare send RECEIVER_FINGERPRINT 192.168.1.8:45454 ./photo.jpg ./notes ./archive.zip
ciphershare history
```

- Allow inbound UDP 45454 for receiving and UDP 5353 for mDNS. Discovery
  lists IPv4 addresses for four seconds. Enter an address manually when
  multicast is unavailable. Use `receive --hidden` to suppress advertising
  or `--bind 192.168.1.8:45454` to restrict the listening interface.
- Enter `p`, `r` or `c` followed by Return to pause, resume or cancel.
  Ctrl-C cancels. Progress is per file, with average bytes per second.
  File hashing and buffered network data may delay visible changes.
- Restart receive and repeat send to resume. Do not change source files.
  The receiver keeps incomplete plaintext in `.ciphershare` under the
  destination. If a partial is corrupt, stop all sessions and move the
  staging directory aside before retrying. Existing different files are
  never intentionally replaced. Already verified files remain on failure.
- Only regular files and directories with portable UTF-8 names are
  supported. Symlinks and special files are rejected. Permissions,
  timestamps, extended attributes and sparse layout are not preserved.
- History lists the latest 100 successful sessions. Clearing history in
  Flutter removes all rows but cannot guarantee secure erasure.

## Encrypted packages

```sh
ciphershare pack ./report.pdf ./report.age
ciphershare unpack ./report.age ./restored.pdf
```

The CLI prompts without echo. Share a strong passphrase separately. This
mode protects a single file's contents. Choose a neutral outer filename.
For multiple files, first make an archive with a trusted archiver.

## Internet transfers

Use a server you administer with a reachable UDP port. Start a fresh
process per device pair. Supply the public IPs in receiver, sender order.
The addresses below are documentation examples.

```sh
# Server
ciphershare relay 0.0.0.0:47000 198.51.100.10 203.0.113.20
# Receiver
ciphershare receive SENDER_FINGERPRINT ./inbox --relay 192.0.2.5:47000
# Sender
ciphershare send RECEIVER_FINGERPRINT 192.0.2.5:47000 ./notes --relay
```

Append `--punch` on both clients to try direct UDP first. If the
sender's direct handshake times out after four seconds, it tries the
relay automatically with a fresh QUIC handshake on the same socket.
Authentication failures stop the transfer. A disconnected transfer
needs an explicit resume. Without `--punch`, forwarding starts immediately.

In Flutter choose **Direct with relay fallback** or **Relay only** on
both devices and enter the same relay IPv4 address and port. Receiving
through the relay disables mDNS announcements for that transfer.
There is no hosted rendezvous service or TCP fallback.

The relay sees addresses, sizes and timing and can disrupt delivery. It
never receives private keys or terminates TLS. Both endpoints still
require mutual pairing. See [protocol](docs/protocol.md).

## Optional WebRTC transport

An experimental [WebRTC adapter](docs/webrtc.md) runs alongside the CLI
and carries encrypted QUIC datagrams through a WebRTC data channel. It
requires Python 3.12 and manual offer/answer exchange. Flutter's relay
modes use native UDP and do not require Python.

## Development

[Flutter builds](docs/build.md) · [Architecture and API](docs/api.md) ·
[Testing and benchmarks](docs/validation.md) · [MIT license](LICENSE)
