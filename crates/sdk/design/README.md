# design

See the [view-wire contract](../view-wire/README.md) for the shared SDK or view contract.

## The duck

The duck (`src/duck.rs`, `assets/duck/`) is the duck of the launch poster. It is drawn in several
colours, so its looks are pictures and not one-colour masks. Each is a WebP of 256 by 256 pixels,
clear around the drawing: the square of the round ground it stands on, laid over that ground at its
full size.

One look is laid over another to shut the eyes, so a new or redrawn one keeps every pixel outside the
eyes and the bill as `awake.webp` has it. `Nod` is how far a head goes down: turned clockwise about its
neck and then sunk. Each scene has its own. `picture` asked in a constant (`const { picture(look) }`)
brings that one look alone into a view's wasm.
