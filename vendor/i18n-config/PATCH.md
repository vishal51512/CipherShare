# Local dependency patch

The source, normalized manifest, license and README come from crates.io
i18n-config 0.4.8, upstream commit ae88dc79fda061e1bbf96b8d8e8fe8d23f1e52e7.
Original crate SHA-256 is 3e06b90c8a0d252e203c94344b21e35a30f3a3a85dc7db5af8f8df9f3e0c63ef.

CipherShare uses toml 1 with parsing and serde features in place of
unmaintained basic-toml. Two return types spell out the elided Crate
lifetime. No changes to age or its cryptography. Remove the Cargo patch
when upstream ships a maintained parser. Review upstream changes manually
until then, since this code is maintained in-tree.
