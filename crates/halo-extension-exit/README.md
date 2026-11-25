# halo-extension-exit

A VPN exit on a halo node: the node's owner places the exit's code there, and it serves the phones of one ownership group through sing-box, going out from the node's own address. Nothing about who uses it, or when, reaches the chain.

## halo: the placed code
Placed as `exit` (one per node) with the grants `listen`, `process`, `http`, `secrets`, `workdir` and `submit`, (`http` lets sing-box reach the open internet), and the ports it serves: one TCP port (VLESS with REALITY) and one UDP port (Hysteria2), either alone allowed. Its `folder` names the exit (`exit` when none).

Each run first takes the placement's hold, so one run at a time keeps sing-box and the published file, and a head that comes meanwhile is folded into the next run. Then it reads, as of the head it runs at:
- **Settings** at `/home/<owner>/exit/<name>.toml`, the owner being the account that placed it: `group` (the ownership group whose phones it admits), `region` (a label phones show), `handshake` (`host:port`, the site REALITY hands anyone else to) and `dns` (the resolver phones ask through the exit). With no settings file, or one that doesn't read, it retires sing-box and serves nothing.
- **Its keys**, each made once in the placement's secrets: `reality`, `exit` (the X25519 key phones exchange with) and `hy2` (the Hysteria2 certificate's Ed25519 key, the certificate self-signed for the name `exit`).
- **The phones**: each member of `group`, page by page, and each member's person devices in identity that carry a chat entry (identity `devices`, which drops a device once its key is removed or its account revoked). Each phone's credential is derived from that entry's agreement key against the exit key (lib/exit).

Every run asks the halo for its resident sing-box (`SING_BOX`, a blob of the network) with the config as a file of the resident's work folder. The halo keeps it to the newest ask: it starts sing-box where none runs, starts it again when the config changed (a phone admitted or dropped, the settings edited), and leaves it otherwise. So a revoked phone's tunnel closes and its reconnect is refused at the first verified head after the change.

Then, once the node's owner has written the placement secret `address` (the host or IP phones dial, kept on the node only), it publishes `/home/<owner>/exit/<name>.json`: lib/exit's `published::Public`, each phone's reach sealed as an age file to a key only that phone derives. It lands the files commit and keeps the record of what it wrote only once files applied it, so a refused commit fails the run and the next head publishes again. It publishes again when what it would publish changed, or when the file on chain is no longer the one it wrote. The node's account must be on the write list of `/home/<owner>/exit/`. A sing-box that ends by itself ends the placement.
