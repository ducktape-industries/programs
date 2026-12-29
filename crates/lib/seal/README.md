# seal

The crypto behind sealed rooms in chat. chat itself never links it: chat stores opaque bytes and checks bookkeeping, and the reader's device does the crypto (chat-view, and later the CLI and bridges).

## What it does
- **Wraps** a room's 32-byte epoch key to one device's X25519 public key with HPKE base mode, RFC 9180, suite DHKEM(X25519, HKDF-SHA256) / HKDF-SHA256 / ChaCha20-Poly1305, single shot. A wrap is `enc ‖ ct`, `WRAPPED` = 80 bytes. Its HPKE `info` is `WrapContext::info()`, the borsh of `("ducktape-seal/wrap/v1", channel_id, epoch)`. The device is bound by HPKE itself, since the recipient's key is in the KEM context.
- **Seals a body** under the room key with XChaCha20-Poly1305 and a 24-byte nonce. The AAD is `BodyContext::aad()`, the borsh of `("ducktape-seal/body/v1", channel_id, message_id, epoch, author)`, where `author` is the account number. A body copied to another room, message, epoch or author doesn't open.
- **Seals to a recovery key** (`recovery`), whose secret is an account's recovery words on paper: HPKE base mode with the X-Wing KEM (0x647a: X25519 and ML-KEM-768 together), HKDF-SHA256 and ChaCha20-Poly1305, single shot, named `hpke-x-wing-06`. X-Wing, because what is sealed stands on a public chain and must stay closed to whoever breaks only one of the two. The X-Wing key is derived from the words' 32 bytes under its own HKDF label, so it is no other key those words make. The HPKE `info` is `At::info()`: the network, the program, the account, and the archive key's generation and epoch.
- **Seals to an X-Wing key** (`hybrid`), which `recovery`, a mailbox (`crates/lib/mail`) and a secret's copies (`crates/lib/secret-copy`) build on: the same suite, over bytes of any length, bound to the `info` its caller writes. `seal` adds `ADDED` bytes, `Opening::open` answers a 32-byte key and `Opening::open_bytes` whatever was sealed.
- **Seals a file** (`segments`) under a key of its own, in pieces that each fill a 1 MiB chunk of files once sealed: XChaCha20-Poly1305, the piece's number its nonce, that number and whether it is the last its AAD. A piece moved, left out or added doesn't open. A key seals one file and no other, since its nonces are counted. Both a file of a sealed folder (files-sealed) and one a sealed message attaches (conversations' `SealedFile`) are these bytes, and the app opens them for a view that names the key (view's `blob.unseal`). A new use of it needs no new form.
- What chat-view seals is the borsh of the message's `Vec<chat::Block>`. seal only sees bytes.

## What it doesn't do
- It draws no randomness. The caller passes the ephemeral seed for each wrap (the ephemeral key is `DeriveKeyPair(seed)`, RFC 9180 §7.1.3), each body's nonce, and the device and room keys; `recovery::seal` takes its KEM's randomness the same way. A view takes them from `host.random`.
- It keeps nothing. The device secret lives in the view's secret store, and a recovery key's secret nowhere but on paper.

## API
`device_public`, `wrap`, `unwrap`, `seal_body`, `open_body`, with `Refused::{LowOrderKey, Unopenable, TooLong}`. `segments::{seal, open, count, length, sealed_size, plain_size}`, over the piece's number and the file's size. `recovery::{Opening, seal, At, SCHEME, RANDOM}`, where a sealing key that is no X-Wing key is `Refused::NoSealingKey`.

## Proof
`src/tests.rs` runs RFC 9180 A.2.1 (DeriveKeyPair for both keys, enc, shared_secret, key, base_nonce, the first encryption) and the XChaCha20-Poly1305 draft's A.3.1 vector, plus what each context binds. The recovery seal is held to a digest of the sealing key fixed words make, since words written down must make the same key for good.
