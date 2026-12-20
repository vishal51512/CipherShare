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
