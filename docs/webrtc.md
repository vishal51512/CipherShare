# Optional WebRTC file transport

This experimental Python adapter starts the Rust CLI as a child and
connects its loopback QUIC endpoint to an unordered WebRTC data channel.
The Rust endpoints still require reciprocal certificate pins. Pair first
using the [CLI instructions](../README.md). Only use this mode with a
trusted signaling partner. No hosted service is included.

## Setup

Use Python 3.12 on both machines. Run from the checkout or extracted
Linux bundle. Put the matching ciphershare CLI on PATH or pass
`--cli ./bin/ciphershare` before the send or receive command.

```sh
python3 -m venv .venv
. .venv/bin/activate
python -m pip install --only-binary=:all: -r scripts/webrtc-requirements.txt
```

## Connect

Use a fresh private directory on each device for every attempt.
The directories must support hard links. Both commands wait up to
five minutes for the other device's signaling file.

1. Start the sender.

   ```sh
   python scripts/webrtc.py --signals ./signals send RECEIVER_FINGERPRINT ./notes
   ```

2. Copy the sender's signals/offer.json to the receiver's signals
   directory using a separate authenticated and confidential channel.
   Start the receiver.

   ```sh
   python scripts/webrtc.py --signals ./signals receive SENDER_FINGERPRINT ./inbox
   ```

3. Copy the receiver's signals/answer.json back to the sender's signals
   directory. Publish the completed file in one rename to avoid reading
   a partial copy. The sender connects automatically.
4. After completion remove both signaling files from both machines.
   Use a new signals directory to resume an interrupted transfer and
   keep the same receive directory.

By default ICE gathers local candidates only. For internet connectivity
supply a trusted server with `--stun stun:HOST:PORT` before the subcommand
on both sides. There is no default STUN service. If ICE fails, restart
with the CLI's UDP relay mode. WebRTC does not automatically switch to
that separate transport. No TURN service is provided.

## Security and testing

Signaling files contain network addresses, ephemeral ICE credentials
and DTLS fingerprints. Do not publish or log them. A malicious signaling
peer could cause connectivity probes to unrelated addresses. STUN can
observe public addresses. The adapter can see traffic timing and sizes.
It forwards encrypted QUIC packets only. Its data channel disables SCTP
retransmissions and drops packets above a 256 KiB buffered threshold so
QUIC can recover under congestion. Like any optional network library,
aiortc increases the input parsing and dependency surface.

Run `python tests/webrtc.py` from the source root after building the debug
CLI. This is a same-machine integration test. The adapter is separate
from the Flutter app.
