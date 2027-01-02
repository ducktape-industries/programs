# scene-view

The small scenes an empty screen shows over its words, each 190 by 118 with the duck in it:

| Scene | Where it stands |
|---|---|
| `by_a_fire()` | a room or direct conversation before the first message (`conversations-view`), or a quiet Now (`subscriptions-view`) |
| `in_a_hammock()` | Tasks with no task (`task-view`) |
| `in_a_box()` | an empty folder (`files-view`) |

A view hands one to `design::empty_scene`, which sets it over the title and the line under it.

- **A scene moves once and rests.** Each part plays an entrance (`motion.enter`) as the screen
  appears, the longest done within six seconds, and none repeats: an empty screen is often left open,
  and one that kept moving would be drawn again for as long as it stood. Under the system's Reduce
  Motion the host draws where each part ends.
- **The words say it.** A scene has no text and no role, so someone who hears the screen hears the
  title and the line alone.
- **The duck is printed in black and white** like the one in the guides. Each WebP in `art/` has
  four pixels to the point. The fine dark edge keeps the white type visible on a light screen.
  The rest is clear, so the screen itself is the background in either theme.
- The dots hop above the duck by the fire. The hammock settles. The duck in the box rises behind
  its front rim. The portrait that nods when the last notification goes belongs to `notices-view`.
