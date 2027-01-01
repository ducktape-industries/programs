# hurdle-view

What a pane draws when it holds nothing and its network cannot be reached: a small game over why
nothing is here. A duck runs, a press jumps the cattails, and a count runs up until it trips.

`Hurdles::new(chain, cx)` makes it, a child entity the view keeps and draws where its content would
stand. It draws itself whole, the panel and the two sentences under it, as wide as it is given and as
tall as it needs; the view around it decides where in the pane that stands. The sentences are the
app's own words for why the network is away (`host.network_away`), the last it said, since the rows
come a moment after the node answers. Until it said any, and in an app that says none, they are the
general ones (`design::away`). An app that does not answer `host.network_away` is never asked it, or
the view would call that app old over a network that is only away.

- **The view declares `Capability::Clock` and `Capability::Host`**, which a round's clock, its seed and
  whether the pane is seen come under.
- **When to draw it is the view's to say**: its own read was refused because no node was reached
  (`host::unreached`), and it holds nothing of what it asked for. A pane that still holds something
  keeps showing that. The view takes the game away when the read lands.
- **It rests.** Before the first press and once the duck lies down nothing moves and no clock is
  followed (`ClockTicks` is asked for by a press and let go when the round ends or the pane goes off
  screen), so a pane left open costs nothing. The game never starts itself.
- **A round is one state machine** (`run.rs`): `press` and `step` alone move it, and what is drawn
  (`draw.rs`) is read from it. Nothing is kept: the count is the round's own and goes with it.
- **The duck runs across a moonlit pond** (`draw.rs`). It stands 63 points across, left of a
  distant bank. The moon follows the width of the pane, never the duck. The panel stays black in
  both themes. Fine black type from `art/print.txt` stands still as the white body moves under it.
  The outline, bill and legs lie above the type. The duck falls in front of the cattails.
- **What touches is what the round draws.** The pose and the wind come from `run.rs`. Each plant
  bends about its root with a phase set by where it grows, only as the round runs. `shapes.rs`
  reads the filled spans of each outline once, every half point down. Contact means two spans on
  the same row overlap after the jump and the same lean that the drawing uses.
- **A pose is an outline, not a picture** (`art/*.svg`, read by `shapes.rs`), so it is sharp at
  every density. Each was traced from a photograph, counts in tenths of a point at twice the size
  shown, and has 0,0 where the thing stands on the ground. `lit` holds letters, `thin` does not,
  and `eye` is where the eye is. Another pose is another such file: draw it at the size of the others, over the same 0,0.
- A press is a pointer or a finger, Space or Up as it goes down where the panel has the keyboard, or
  Enter as it comes up. The host makes a click of Enter then, and sends a screen reader's own press
  as that same click, so the two are one listener. It makes one of Space too, which presses nothing:
  Space pressed already.
- **By ear** the panel says first that it is a game played by eye, so nobody looks for what they are
  missing: the two sentences under it hold all there is to know. The count is said once, when the
  duck has fallen.
