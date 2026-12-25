# hurdle-view

What a pane draws when it holds nothing and its network cannot be reached: a small game over why
nothing is here. A duck runs, a press jumps the reeds, and a count runs up until the duck trips.

`Hurdles::new(chain, cx)` makes it, a child entity the view keeps and draws where its content would
stand. It draws itself whole, the panel and the two sentences under it (`design::away`), as wide as
it is given and as tall as it needs; the view around it decides where in the pane that stands.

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
- A press is a pointer or a finger, Space or Up as it goes down where the panel has the keyboard, or
  Enter as it comes up. The host makes a click of Enter then, and sends a screen reader's own press
  as that same click, so the two are one listener. It makes one of Space too, which presses nothing:
  Space pressed already.
- **By ear** the panel says first that it is a game played by eye, so nobody looks for what they are
  missing: the two sentences under it hold all there is to know. The count is said once, when the
  duck has fallen.
