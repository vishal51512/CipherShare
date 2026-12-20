# Security model

Assume hostile Wi-Fi, DNS, discovery announcements and forwarding infrastructure.
Each endpoint must independently authenticate the other device's certificate SHA-256
fingerprint over an authentic separate channel before importing it. Trusting a
substituted fingerprint grants the attacker access. Pairing authorizes receipt
only during an explicit listener session. Treat even trusted payloads as untrusted
data. Never execute received files automatically.

Quinn delegates packet protection, sequence numbers, key updates and TLS 1.3
to rustls/ring. Restrict key agreement to ephemeral X25519 and suites to
SHA-256 HKDF with AES-128-GCM or ChaCha20-Poly1305 (QUIC initial protection
is standardized separately). Use Ed25519 endpoint certificates. Disable early
data. Application retries require independent file consistency checks.
No bespoke cryptographic primitives. Offline packages use age v1 with scrypt,
ChaCha20-Poly1305 and authenticated chunk ordering. Choose a long random
passphrase and transmit it separately. Packages have no sender authentication
or forward secrecy.

Outside scope are compromised endpoints, malicious local users with access to
the profile or output tree, traffic analysis, resource exhaustion and coercion.
Addresses, timing, sizes and service presence may be visible. SQLite state,
staging files and delivered data need OS access controls and disk encryption.
Deletion does not guarantee erasure. No independent audit has been performed.

## Operational boundaries

Use an empty, private destination and keep it separate from app settings,
startup folders, shell profiles and key material. A sender chooses the
names of new files and directories. It can consume disk space, probe
whether known content exists at a path, or hold the listener open.
Staging and parent directories must be protected from concurrent local
modification. Checks reject ordinary symlink traversal, but platform
aliases, special filesystems and local check/use races require further
review. Rejecting a transfer can leave directories and verified files.
History and pairing data are local SQLite records, without database-level
encryption. A compromised system account can change them.

The QR presents the full certificate fingerprint. It is the user's
responsibility to authenticate its origin. Identity rotation is manual.
The signed certificate template must stay stable for pins to survive an
upgrade. Early-data replay is disabled. An authorized peer can deliberately
send the same content in a new session. The protocol does not attempt to
prevent that. File hashes protect against transfer or storage errors and
cannot prove a trusted sender chose harmless content.

There is no public relay service, automatic abuse prevention, anonymity
or availability guarantee. A rendezvous service is a routing dependency.
See docs/protocol.md for the exact constraints. Report security issues
privately to the repository owner. Do not attach real files, keys, package
passphrases or credential store dumps.
