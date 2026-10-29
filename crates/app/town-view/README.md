# Town

Draft of the empty playable base approved in draft-town-view. Nothing is installed by this crate or its tests. The manifest names the view **Town**; the requested catalog/program name is **town**.

## Controls and scene

- One character, grass only: 1920 × 1280 logical pixels.
- Character: 96 × 96 logical pixels, with its foot anchor at 95% of its frame height.
- Arrow keys or WASD on the focused field move 16 pixels per input event. OS repeats are individual input events, not an internal clock. Shift works; Control, Alt and Command/platform combinations pass through.
- Desktop only: click the field or Tab to focus it, then use arrows/WASD. On mobile (the host touch-device signal), Town shows only a desktop-only notice, no scene or movement controls. The key handler also rejects touch-device input. Switching back to desktop preserves the saved walking state.
- Bounds: x = 32…1888, y = 96…1280. Every bound is an integer number of steps from the initial position (960, 640).
- A blocked step changes facing without advancing the four-frame phase. An off-grid partial step clamps to the boundary and advances once if the position changed.
- The camera follows, stops at the world's edges, and centres the world on an axis larger than it. Its origin is a whole logical pixel. The far clamp is rounded inward so a fractional pane width cannot expose a strip beyond the world.
- Position, facing and phase survive the view's save/restore. No program queries or network writes are made. Host capability is used only for focus commands.

## Art

`assets/grass.png` and the 16 `assets/hero-{down,left,right,up}-{0,1,2,3}.png` frames come from `/shared/design/town/assets`, prepared by tech from the selected Codex sheet `/shared/images/2026-10-29/bd3225d5bbdc2e7d.png`. Each character frame is 192 × 192. Images are embedded in the view; no files path or blob service is needed at runtime. Frames are pinned offline, not measured at runtime. The ground uses `grass-world.png`, an exact offline repetition of the 256px grass tile into 1920×1280 pixels. A single image avoids dark sampling seams between native image quads without stretching each tile or changing the artwork. `python3 tools/bake-grass.py` reproduces it from `assets/grass.png`; `--check` verifies the committed output. It is 749,565 encoded bytes and 9.375 MiB decoded RGBA. Native lowering sends each image by content hash.

This is stepped movement. It is not a smooth glide, and the draft does not claim planted-foot/ground-speed perfection from generated poses. Gait quality is reviewed on the movement board before approval. No timers, interpolation loop, idle motion, buildings, NPCs or compute objects are added.

## Checks and screens

`cargo test -p town-view --lib` tests the movement/camera model and native focus, keys, mobile blocking, restore and image-selection behavior.

`TOWN_SCREEN_EXPORT=/absolute/output cargo test -p town-view --lib export_town_screens` exports light/dark desktop, phone, stride, edge and world-centred frames. Each capture sends a resync first and asserts that all image hashes have a payload in the exported frame, so a cold renderer can draw it. Exports are serialized native frames for the app renderer, not screenshots by themselves.

## Resume later

This milestone stops at desktop walking. Eddy requested mobile blocking and deployment of the walking-only view. Do not add buildings, NPCs, servers, animation loops or other gameplay until the next request. Movement is isolated in `src/movement.rs`; state is the serialized Hero; rendering and embedded art are in `src/lib.rs`.
