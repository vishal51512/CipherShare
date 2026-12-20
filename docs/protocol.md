# CipherShare version 1

A device generates an Ed25519 key once, reconstructs a deterministic self-signed
leaf with ciphershare.local SAN, and exports its DER as hex. The peer pins the
entire DER after a separate SHA-256 fingerprint check. Only the selected
certificate is a TLS trust anchor for a session. After chain and signature
verification, require a single exact leaf match. Both sides check before
opening application streams. There is no online CA or automatic first trust.

The QUIC client sends files. ALPN is ciphershare/1. TLS tickets and 0-RTT
are disabled. X25519 with ChaCha20-Poly1305 preferred, AES-128-GCM also
enabled as required by the QUIC stack. TLS and QUIC handle key derivation,
nonces and replay rejection. No long-lived shared traffic key.
One bidirectional stream carries ordered, big-endian messages.

1. Walk each source without following links. For each entry send a u32
   length and a UTF-8 JSON object with name (slash-relative), size (u64)
   and hash (32 SHA-256 bytes as integers, null for a directory). The
   header limit is 16384 bytes. Empty directories have size zero.
2. For a file, the receiver sends a u64 existing length and SHA-256 of
   that prefix. Sender checks both and streams exactly the remaining bytes.
   Receiver flushes, rereads, compares the full digest, publishes by hard
   link without replacement and acknowledges with byte 1. Matching
   completed files are idempotent. Other conflicts terminate the session.
3. Sender writes u32 zero and FIN. Receiver requires FIN and returns byte
   2 and FIN. Unexpected EOF is an error. A lost final receipt may leave
   verified files at the destination. Retry with the same selection.
4. Each side records its own successful session in SQLite, including
   UTC time, peer fingerprint, direction and logical bytes, excluding paths.

A 128 KiB application buffer bounds file I/O. QUIC flow control provides
backpressure. The price of resumability and checking disk contents is
multiple reads. The transfer is atomic per new file, never per tree.
Trust changes affect new sessions. On discovery only an address and port
are used. Discovery does not prove identity.

## Optional rendezvous

The one-pair forwarder accepts only the configured source IPs. A device
sends CSH1, a role byte (receiver 0, sender 1) and 16 zero bytes.
It echoes CSP1, the role and a 16-byte random challenge to demonstrate
return reachability. Once both endpoints register, a repeated hello
receives CSR1 and the opposite observed socket address as ASCII. This
control plane supplies routing hints only. The same UDP sockets are
handed to Quinn. Direct mode sends four probes toward the reported peer.
The receiver accepts a mutually authenticated connection from either
route. If the initial direct handshake times out, the sender uses the
same bound socket and retries through the registered relay. This happens
before opening a file stream. Certificate errors are terminal and never
trigger fallback. Forwarding mode uses the relay address from the start. The
relay copies opaque datagrams between registered tuples without filtering
on QUIC's greasable fixed bit. The registration timeout is 60 seconds,
and the server exits with a timeout error after 90 seconds of inactivity.

Use a trusted rendezvous operator for direct mode. Routing hints can be
spoofed, cause probes toward unintended addresses, expose public endpoints
or block availability. The challenge does not authenticate users. A
shared public IP can allow a competing client to take a slot. Use firewall
allowlists, rate limits and a fresh process per pair. Never expose an
unrestricted public relay. The QUIC identity checks apply on every route.
