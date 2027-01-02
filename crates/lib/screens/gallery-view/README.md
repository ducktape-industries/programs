# gallery-view

A picture seen whole: it grows out of the place it was pressed in, fills the view on a ground of its own
colours, and goes back there as it is closed. Chat opens a message's and a draft's pictures in it, and
Tasks those a question came with, so a person learns one viewer and a mend of it reaches both. It depends on
no program.

## Open pictures from a view

A view whose pictures are files in the network's store and nothing more takes `Pictures`:

- It makes a `Still` of each (its name, the chunks its bytes are in, its size) and opens them, on a press, with
  `Pictures::open((from, which), stills, selected, reads_colours, cx)`. `from` names what they stand in, one name for
  one message or question, and `which` says which of them each is.
- It draws its whole screen as `pictures_over(id, screen, pictures)`, with pictures open or none, so that opening
  them sends the picture and no screen again.
- It lets go of them when `Pictures` emits `Closed`, and when the view goes elsewhere: a route, another
  account. They hold their own copy of what was opened, so a row that is read again under them takes
  nothing from whoever looks. Why one could not be saved is said in them, so only while they are open.
- It draws each picture's place by what `PicturePlace::holds` answers, with `Pictures::up` asked for the
  one seen: under the name it opens by (`opens_in_place`), with no name beside the one that is open, or
  empty while it is whole.
- It lists `ZOOM_IN`, `ZOOM_OUT` and `FIT` among its `SHORTCUTS`, and `Capability::File` and `Blob`.

`reads_colours` is whether the app answers `file.shrink` (`Hosted::has`). It is fixed as the pictures open.

A view that shows more than pictures, as Chat its videos and files, keeps a `Gallery<P>` of its own and
implements `Pages` for what the pages show and `Viewing` for what a press does and what stands on a page
with no picture (`instead`), and what plays there says how far it is by its own line (`line_instead`). It draws
`whole` in `over`.

## What a person can do in it

On a desktop, pinch over a detail, or + and -, enlarge about the centre, and Fit or 0 shows the whole picture
again. While it is enlarged, a drag, a scroll or the arrow keys move it. At fit, the left and right arrows and a
finished swipe go to the picture beside it; Previous and Next do at either scale. A picture turned to starts
fitted. The viewer measures the space between its controls, clips the original there and never changes
the bytes Download saves.

A phone lays the same modal out for a finger: the name, `1 of 3`, Download and Close over the picture, dots
under it. A finger carries the picture and the one beside it, and lets go to turn to it; one that turns
back before it lets go stays, and past the first or the last nothing follows. Fingers that part enlarge
it. The whole screen is the modal's, the clock's strip and the home bar's too
(`Interactivity.full_bleed`). A phone's Back, Escape and Close close it.

A picture that moves says how far it is at the foot, between the zoom and Download, and on a phone where the dots
are: a line to drag, Play or Pause, and the times. It comes there as its length is told and nothing else moves
for it, since a row of its own would take room from the picture while it still grows out of its place. While the
line holds the keyboard the arrows take the picture back and on; anywhere else they turn to the one beside.

## Out of its place and back

The place and the modal draw the picture under one name, and the place stands empty meanwhile. The pictures
beside it have no name then, so one turned to does not fly. The modal is laid out unseen first, over the
view as it is, until the host tells the room its picture has (`Gallery::has_its_room`): the picture, its
ground and the controls come in one frame, and there is none with neither the view nor the picture. An
older app draws its own sheet under the modal, so there that sheet is seen while the room is told.

## The ground

The ground is the picture's own. `file.shrink` answers the picture as one column of two cells, the mean
colours of its upper and lower half, and `ground.rs` makes them deep enough for white words whatever the
picture: the hue stays, the lightness is fixed, and a picture with hardly any colour gives hardly any tint.
They are asked for when the gallery opens, for the page shown and then the ones beside it, and nothing is
kept. Each near page's ground is a layer over the one before it, as far drawn in as the pages have moved
toward it, so under a finger the two colours mix by how far the finger went. Until a ground is known its
place shows the one under it, and a page with no colours to read (a video, a picture that does not decode)
stands on near black. Where the app does not answer `file.shrink` the ground is the theme's, inside a dim
edge of the view.
