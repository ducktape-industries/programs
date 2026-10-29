# Town

Draft of the empty playable base approved in draft-town-view. Nothing is installed by this crate or its tests. The manifest names the view **Town**; the requested catalog/program name is **town**.

## Controls and scene

- One character, grass only: 1920 × 1280 logical pixels.
- Character: 96 × 96 logical pixels, with its foot anchor at 95% of its frame height.
- Arrow keys or WASD on the focused field start walking immediately at the next display frame, at 192 logical pixels per second. Input and display frames share a host monotonic timestamp. At each event, Town integrates the existing direction to that timestamp before changing held keys. Even a press/release between frames travels for its actual duration; OS repeat events do not add speed or change direction priority. Shift works; Control, Alt and Command/platform combinations pass through and cancel held movement. Releasing a modifier does not resume it without a fresh press.
- Perpendicular keys combine into diagonal walking at the same 192px/s total speed. Opposite directions cancel independently per axis; releasing a key immediately uses the remaining vector. Arrow and letter aliases are independent physical keys but count only once per direction. Four-direction art is unchanged: the most recently pressed direction that contributes to the vector chooses the facing. Releasing all keys cancels the pending one-shot display frame. The host synthesizes those releases at the instant focus leaves, the window deactivates or the pane is hidden. Movement is settled only up to that instant; there is no deferred final frame to run after the pane is shown again. No movement frame is requested while idle or blocked at an edge.
- Stale callbacks after cancellation cannot move a newly started walk: the SDK matches display frames to request generations. Mobile switching cancels held input and pending frames. Held keys, input timestamps and frame requests are never saved.
- Desktop only: click the field or Tab to focus it, then use arrows/WASD. On mobile (the host touch-device signal), Town shows only a desktop-only notice, no scene or movement controls. The key handler also rejects touch-device input. Switching back to desktop preserves the saved walking state.
- Bounds: x = 32…1888, y = 96…1280. Every bound is an integer number of steps from the initial position (960, 640).
- A blocked direction changes facing without advancing the four-frame phase. The hero advances one pose per 16 logical pixels actually travelled; partial movement clamps at each boundary. A diagonal slides along an edge with its unblocked component and stops at a blocked corner. Pose distance follows the diagonal-then-edge path even if a long frame reaches an edge mid-frame. High-precision travel remainder is transient; saved Hero coordinates keep their existing shape.
- The camera follows, stops at the world's edges, and centres the world on an axis larger than it. Its origin is a whole logical pixel. The far clamp is rounded inward so a fractional pane width cannot expose a strip beyond the world.
- Position, facing and phase survive the view's save/restore. No program queries or network writes are made. Host capability is used for focus commands and input-scoped display-frame requests.

## Art

`assets/grass.png` and the 16 `assets/hero-{down,left,right,up}-{0,1,2,3}.png` frames come from `/shared/design/town/assets`, prepared by tech from the selected Codex sheet `/shared/images/2026-10-29/bd3225d5bbdc2e7d.png`. Each character frame is 192 × 192. Images are embedded in the view; no files path or blob service is needed at runtime. Frames are pinned offline, not measured at runtime. The ground uses `grass-world.png`, an exact offline repetition of the 256px grass tile into 1920×1280 pixels. A single image avoids dark sampling seams between native image quads without stretching each tile or changing the artwork. `python3 tools/bake-grass.py` reproduces it from `assets/grass.png`; `--check` verifies the committed output. It is 749,565 encoded bytes and 9.375 MiB decoded RGBA. Native lowering sends each image by content hash.

Walking is driven by one-shot desktop display-frame callbacks, requested only during held movement. There are no timers, clock subscriptions, polling, idle animation, buildings, NPCs or compute objects. The existing generated art is unchanged.

## Checks and screens

`cargo test -p town-view --lib` tests the movement/camera model and native focus, keys, mobile blocking, restore and image-selection behavior.

`TOWN_SCREEN_EXPORT=/absolute/output cargo test -p town-view --lib export_town_screens` exports light/dark desktop, phone, stride, edge and world-centred frames. Each capture sends a resync first and asserts that all image hashes have a payload in the exported frame, so a cold renderer can draw it. Exports are serialized native frames for the app renderer, not screenshots by themselves.

## Resume later

This milestone stops at desktop walking. Eddy requested mobile blocking and deployment of the walking-only view. The next request removes held-key delay; it adds only input-scoped display-frame walking. Do not add buildings, NPCs, servers or other gameplay. Movement is isolated in `src/movement.rs`; state is the serialized Hero; rendering and embedded art are in `src/lib.rs`.
