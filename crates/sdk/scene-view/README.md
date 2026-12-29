# scene-view

The small scenes an empty screen shows over its words, each 190 by 118 with the duck in it:

| Scene | Where it stands |
|---|---|
| `by_a_fire()` | a room nobody has spoken in (`conversations-view`) |
| `in_a_hammock()` | Tasks with no task (`task-view`) |
| `in_a_box()` | an empty folder (`files-view`) |

A view hands one to `design::empty_scene`, which sets it over the title and the line under it.

- **A scene moves once and rests.** Each part plays an entrance (`motion.enter`) as the screen
  appears, the longest done within six seconds, and none repeats: an empty screen is often left open,
  and one that kept moving would be drawn again for as long as it stood. Under the system's Reduce
  Motion the host draws where each part ends.
- **The words say it.** A scene has no text and no role, so someone who hears the screen hears the
  title and the line alone.
- **A drawing is a WebP picture of `art/`**, three pixels to each point it is shown at, a format every
  host draws (an SVG picture takes a newer one). The duck and its things are by one hand. A part that
  moves on its own is a file of its own; what stands still together is one file, a ground's rounded
  corners cut in it. A scene looks the same in the light and the dark theme.
- **The duck is the launch poster's**, headset and all. A pose is a square whose ground lies
  `duck::GROUND` down it, so one stands in another's place without moving. The duck that only looks,
  awake or with its eyes shut, is `notices-view`'s (`assets/`); no second picture of it belongs here.
