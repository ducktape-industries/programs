# design

How a view uses it is in [Writing a view](../view/README.md).

## What a look keeps readable

Words stand out from every ground they are drawn on by 4.5 to 1, and an edge, a tick or a mark by 3 to 1,
the least that people with weak sight are promised (WCAG 1.4.3 and 1.4.11). The crisp contrast keeps 7 and
4.5, and the soft one keeps nothing, since a person chose it to be faint. `Look::palette` lifts every
preset, accent and tint to it (`keep_seen` in `src/look.rs`), and a test there walks every look, so a new
one needs no care of its own. A view keeps it by what it paints with: words to be read are `muted` and
never `faint`, the edge of what a person fills in or ticks is `faint` and never `border_strong`, and words
on a strong fill are `Theme::ink_on` it. A view's test fails on words drawn `faint` that are not on what
takes no press (`crates/sdk/view/src/testing/seen.rs`).

Whoever hosts a view works the palette out of the person's look and sends it every colour by name, and the
view paints with those (`Theme::from_host` in `crates/sdk/view/src/theme.rs`). So a colour changed here
reaches the screens with the app that is built on it, in views old and new, and never with a program's Set;
what a Set brings is which colour a view asks for.

`Highlight` colours what is neither pressed nor a state: a tag, a chart, work in progress and what somebody
just did. A person picks it beside the accent, so a view paints these with `highlight` and `highlight_soft`,
and never with a colour of its own or with the accent. It is seen beside `success`, `warning` and `danger`,
so each choice keeps an eighth of the colour wheel away from them, which a test holds. It crosses to a view as
`agent` and `agent_soft`, the names the views already out read it by.

## What it says

Little of what a person reads is said this low: what an account is ("Agent · managed by Ada",
"suspended"), and what stands where a name is missing ("account 12", "group #4"). Each is a sentence
of the crate's `pack/`, as in every crate that says something. How a sentence is said is the crate
`sentence`'s (`crates/sdk/sentence`), handed on here as `design::sentence`: `Speech` is a language
as one view or program speaks it, what a network put over what the crates bring, and `say!` says a
line in the one spoken now. The view SDK sets it before it calls a view (its README, "The language a
view speaks"). A program that sets none says these in English.
`link 3`, for a linked network that gave no name, is kept among the names as part of one, so it is the same to
everyone.

## The duck

The duck (`src/duck.rs`, `assets/duck/`) is the duck of the launch poster, and an agent with no
picture wears it where its network lends none either (identity's `SetStandIns`). It is drawn in
several colours, so its looks are pictures and not one-colour masks. Each is a WebP of 256 by 256 pixels, the square of the round face it fills: what a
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
