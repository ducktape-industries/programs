# Town multiplayer draft

Town is a desktop-only shared field, consuming `ducktape-industries/town` room `field`. This crate does not install a program or view. Draft code and fixture evidence are not merge/deployment approval.

## Authority and input

The host owns session transport, signatures, durable per-key input sequence reservation, verification, and the ordered log. Town watches typed `Reset`, `Tick`, `Reopening` and diagnostic `Rejected` items. The mirror validates Town rows and replays each Tick through the same integer reducer as the program before applying its consolidated writes atomically. This local replay is a consumer/schema check, not independent signature or root verification.

Arrow keys/WASD change held intent immediately. Input bodies contain only vector and optional facing, never position. Aliases count once per direction; opposites cancel per axis; the most recent contributing held direction chooses facing. OS repeats do not add speed or reprioritize. Shift works; Control/Alt/platform shortcuts clear movement. The view issues each host ask synchronously inside its key callback, preserving the gesture and order; its task awaits the already-issued request.

A Queued reply is not execution. Only an exact account/raw-key/sequence observation and reducer outcome resolves execution. Accepted same-key watermarks supersede impossible older pending inputs without claiming they executed. Refused/malformed higher input or another key does not supersede. Tick and Queued may arrive in either order. Pending/early receipt stores are bounded; failure is visible rather than silently dropping a stop.

Local prediction uses the shared integer model and physical input timestamps; it is display-only, rebased on authority every Tick, and reapplies only still-pending intent. Other players are sampled from authority. Runtime is entirely skipped by serialization: no private position, held keys, timestamps, tasks, sequence or speculative state survive restore.

## Lifetime and recovery

- Initial Reset requires no send and does not activate input. A genuine changed-key gesture activates that watch.
- Typed Reopening retains the watch and activation, pauses projection and clears speculative requests. Reset replaces the mirror and reasserts current physical intent, including STOP, only after activation and Joined. Old transitions are not resent.
- Host visibility has no timestamp. Synthetic timestamped key-ups before hiding settle local prediction; visibility clears physical keys and publishes an **untimed** zero once. Hidden panes retain the watch/Joined and consume authority without frames. Showing refreshes from the current mirror before deciding whether animation is needed.
- Account/network/signer changes, touch-device mode, error recovery and disposal drop Town's watch. The host then unpublishes the input track and logs Left; clearing local state alone does not pretend to send a stop. Reconnect opens a fresh watch and requires fresh activation.
- Watch/send/frame generations and Task ownership reject stale callbacks. Only moving displayed poses request a one-shot animation frame. No UI timers, clock subscriptions, polling, timeout watchdog or pending-only frames exist.

### Rejected is diagnostic, not host termination

The host keeps its watch open after Rejected: it drops a bad state-track object, or repeats a send failure as a diagnostic. A failed send also returns its own error and no Queued; Rejected is not the sole signal for a stuck input. The mirror retains its last good state.

Town deliberately chooses a conservative **voluntary close of its own watch** and a visible Reconnect action on any Rejected. This costs a reconnect/Reset but makes no claim that the host stream terminated. It never matches reason strings to infer reopening. Host termination is a terminal Err, and typed Reopening preserves the watch.

A verified refusal of Town's own non-stale input also closes control, including an in-flight send after Left; Town does not retry old intent. A covered StaleSequence is benign supersession. A leader silently swallowing a final input is a host bug to report, not something to mask with a UI timeout.

## Scene and art

Grass world: 1920×1280 logical pixels. Player anchor bounds x=32…1888, y=96…1280; new spawn (960,640). Speed 192px/s, 1ms integer ticks. Diagonals use the shared fixed-point component speed; sliding at a wall is not renormalized. Gait phase follows actual clamped travel. Rest retains its facing/frame, and a blocked corner does not animate.

All present players render as 96×96 sprites with a .95 foot anchor, ordered by feet y then account. Only the local player drives the camera, clamped at the world edges; an axis larger than the world centres it. Labels are factual account numbers (You · #98, #24), not invented names. Desktop focus: click or Tab into the field. Touch mode shows only an explicit desktop-only notice. No buildings, agent NPCs or compute objects are added in this milestone.

The original 16 embedded hero images and baked grass are reused unchanged. Source frames are 192×192. `grass-world.png` is the exact offline repetition of the 256px grass tile; `python3 tools/bake-grass.py --check` reproduces it. Runtime fetches no artwork. Native lowering sends images by content hash. The old solo `movement.rs`/`walking.rs` remain historical files but are not linked; the active model is `town` and `town-session-client`.

## Checks and evidence

`cargo test -p town-session-client -p town-view` exercises the pure clock/mirror/receipts/controller plus actual SDK view dispatch/FakeHost. The authority fixture uses the public reducer to construct Tick writes, not a second engine. Tests cover Queued/Tick ordering, authority rebase, refusal isolation, hidden peer updates, stale callbacks, reconnect/restore, camera and sprite selection.

`TOWN_SCREEN_EXPORT=/absolute/output cargo test -p town-view --lib export_town_screens` exports light/dark serialized native frames and a manifest, not screenshots. Whole-frame export includes cold image payloads. Render these with the pinned app snap renderer and disclose any local-only fixture patch.

FakeHost/serialized frames do not establish actual two-desktop networking, cryptographic validation, periodic chain commits or forged-root/input settlement. Those release-candidate checks remain separate with the host owner. No main/live changes without eddy's explicit approval.
