# design

How a view uses it is in [Writing a view](../view/README.md).

## The duck

The duck (`src/duck.rs`, `assets/duck/`) is the duck of the launch poster, and an agent with no
picture of its own wears it. It is drawn in several colours, so its looks are pictures and not
one-colour masks. Each is a WebP of 256 by 256 pixels, the square of the round face it fills: what a
circle cut from it leaves out is not seen, so all that matters lies within that circle.

The duck never floats on the page. `awake.webp`, `shut.webp`, `startled.webp` and `asleep.webp` are
clear around the drawing, which fills the middle 0.88 of the square, and stand on a ground laid
under them at its full size: the poster's cream paper (`PAPER`), and `night.webp` for `asleep.webp`,
a ground of its own because the head goes down before it and the night does not turn with it.
`asking.webp`, `glad.webp` and `stuck.webp` bring their ground with them. A face is seen at 24 pixels,
where a posture alone is hard to tell, so the ground says it first: plain paper while it is up, blue
night, solid pink while it asks, a broad blue check on paper as it finishes, a blue cloud when it is
stuck. No ground has rays: behind a face they are the rising sun flag.

`shut.webp` and `startled.webp` are laid over `awake.webp`, so a new or redrawn one keeps every
pixel outside the eyes and the bill as `awake.webp` has it. `Nod` is how far a head goes down: turned
clockwise about its neck and then sunk. Each scene has its own: `NOD` is that of an agent's face.
`Nod::undone` is the way back as every pose is written, a turn about the picture's own middle and a
shift. `asleep.webp` alone has its head down: it is `shut.webp` nodded by `NOD`, so a change to one of
them is a change to both.

`picture` asked in a constant (`const { picture(look) }`) brings that one look alone into a view's
wasm.
