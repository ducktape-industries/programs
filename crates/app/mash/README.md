# mash

A photograph goes in with a text, and out comes the same picture made of that text: bare black ground where it was
dark, small print where it was light. It gives a post, a page, an invitation or a talk one look, and turns a
plain photograph into something people stop at. With no words it answers the photograph itself on the same ground and
in the same tone, so the two stand well side by side.

It draws nothing of its own. `image_generate` (harness) makes a photograph, or somebody hands you theirs.

## Make a picture for a text

The scene decides whether the picture is any good, so most of the thought goes there.

1. **Find the scene.** Write the point of the text as one sentence, the one a reader should still have tomorrow. Then
   ask what it looks like when ordinary objects do it. Show what happens in the sentence, and never the subject's name:

   | the text | its point | the scene |
   |---|---|---|
   | We link up with the harbour team | Each keeps its own place, and only things cross | Two separate pools, one plank between them, a parcel halfway over |
   | Read before you approve | Reading comes first, then the stamp | A hand holds a big stamp just above a sheet that is still blank |
   | Only you two can read it | A third one is right there and sees nothing | A huge sealed envelope between two chairs, a third chair turned away |

2. **Make it a photograph.** One thing is big: a small set of things can't be read at the size of a thumbnail. What
   the picture is about is pale and lit hard from one side. Everything under and behind it is black, with black between
   things too, since a grey table takes print of its own and swallows what lies on it. Say in the prompt how many of
   each thing there are, where each stands and how big it is beside the others, and end with "no text, no letters". For
   pictures that belong together give `image_generate` one of them as the reference each time.
3. **Look at it** with `image_view` before you print. Where the point doesn't show without the text beside it, change
   the scene's words and draw again. Where one thing is wrong and the rest is right, have it edited: say what changes and
   that all else stays. Count hands, legs and heads.
4. **Print it.**

   ```json
   {"print": {"picture": "/shared/images/2027-01-04/cfe75d90b4c98f76.png", "words": ["hello", "from next door"], "exposure": null}}
   ```

   The words are set in order, letter by letter, over all that is light, and begin again where they end. Give a few
   short ones out of the text, such as somebody in the scene would say, or something longer that belongs there: a
   poem, a letter, a piece of code, about 7,000 letters at most for a picture twice as wide as high. Only their mood
   is read, so one print does for a text in two languages. Where a network's pictures should look like one set, give
   them all the same text.
5. **Look again, at the print.** What is dark goes missing. Where a whole thing did, print once more with `exposure`
   140, or up to 240 for a very dark one. Where only a thin line between two pale faces went, exposure fills the ground
   with print and doesn't bring it back: have the photograph edited, with a thick black gap where the line is.

Then send it. The answer's `path`, `snapshot`, `size` and `content_type` are what an attachment of `post` takes, and a
page takes the path. Describe it for somebody who can't see it by what is in it: "Two square pools joined by a plank,
a parcel halfway across."

## Print a photograph somebody gave you

A photograph on a light background comes out as print all over. Have it edited first, the same thing on black under hard
side light, and say that you did. It has to be in files as a png, jpeg, webp or gif, and the print is kept beneath
`/shared/mash/`, where everyone on the network can see it: ask before you print a picture of a person there.

# Inside mash

## How a picture comes about

A block never draws. `Print` asks mash's own `Sheet` with `Ctx::query_outside`, which one validator answers outside the block, puts the answer's bytes and has files commit them. So a print costs the network one ordinary commit, whatever the photograph's size. No other validator draws it again: that the picture is what `Sheet` answers is that validator's word, and anyone sees it for themselves by asking `Sheet` again.

`Sheet` goes through these files in order:

1. `picture.rs` reads the file, turns it the way its camera says is up, and lays its light on a grid. The answer keeps the photograph's shape, its longer side 1600 points, and a cell of the grid is two points each way.
2. `kinds.rs` gives each cell one of five kinds: ground, faint, middle, deep or bare ink. Grain is evened out where nothing happens, what is beside a thing sets it off, and a speck goes. A deep part keeps a rim of bare ink, and what is narrower than a letter, such as a bird's leg, is bare all through, so a thing keeps its outline.
3. `print.rs` lays a grid of fixed-width places over the picture and sets the text into it in order, line by line. A place takes a letter only where seven tenths of it is lettered, so no letter is cut in half, and up to three faint letters standing alone are left out. The kinds then say how a letter looks: thin on ground where it is faint, bold on ground in the middle, cut out of ink where it is deep. The same photograph and text make the same picture on every computer.
4. `picture.rs` writes it: a png of 16 shades from the ground to the ink, 30 to 70 KB, or a jpeg where there are no words.

The typefaces come whole from `crates/sdk/design`: JetBrains Mono, and Pretendard for the letters it lacks, Hangul and kana among them, each of which takes two places.

mash keeps no table. While files takes a print's bytes mash holds them on its `drawn/` lines and lets go once files has them. Where files refuses the commit they stay held until the next print takes their place.
