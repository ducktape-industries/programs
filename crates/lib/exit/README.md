# exit

The credentials of a VPN exit run on a halo node. A phone and its exit node each derive them from one X25519 exchange: the phone's chat device key (chat `publish_device_key`) against the node's exit key. Neither ever sends them.

## What it does
- **Shares** a 32-byte secret, `shared(secret, public)`, refusing a low-order key.
- **Derives the key a phone's reach is sealed to**, `sealed_to(shared)`, an X25519 public key whose secret, `sealing(shared)` (`exit/seal`), only that phone and its node compute; the node's halo seals an age file to it.
- **Derives a credential** from it, each part by HKDF-SHA256 (seal's `derived`) under its own label: the VLESS UUID (`exit/vless`, shaped as a v4 UUID), the REALITY short id (`exit/sid`, 8 bytes in hex) and the Hysteria2 password (`exit/hy2`, 32 bytes in hex).

- **Names the published file's shape** (`published`): the exit's name, the group it admits, its region, REALITY server name and public key, exit key, Hysteria2 certificate and resolver in clear, and each admitted phone's reach sealed for it.
- **Builds a phone's sing-box profile** (`profile`): a TUN inbound, REALITY and Hysteria2 under one urltest, names resolved through the exit at its owner's resolver.

## What it doesn't do
It draws no randomness and keeps nothing: the caller brings the keys. It seals nothing itself: the exit's halo seals each phone's reach as an age file to `sealed_to` (`halo-extension-exit/halo`).

## API
`public`, `shared`, `credential`, `sealing`, `sealed_to`, `hex`, `unhex`, `CERTIFICATE_NAME`, with seal's `KEY` and `Refused`; `published::{Public, Phone, Reach}`, the file an exit publishes (`Public::phone`, `Public::exit_key`); `profile::profile`, a phone's sing-box profile from it.
