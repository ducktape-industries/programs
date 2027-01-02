# canvas

Drawings of screens, kept as `.grida` files, that people edit in the app's Canvas with Grida's editor. canvas lets an agent use that same editor: it says what to do, and the editor places things, sizes a button by its words, makes room and answers what stands there now. The file is one of Grida's own and no text, so read it with `look` and change it with `draw`, never with a script.

## Change a screen

Somebody says "put a button under this card, 16 apart".

1. **Find the canvas and read it.** network_search finds it by its name, and a link to it holds its path. `look` with no node lists its screens, and with one it tells all inside:

   ```json
   {"look": {"canvas": "/shared/design/till.grida", "node": "till-dark", "deep": null}}
   ```

   ```
   till-dark "Till, dark": box 375x700 at 0,0, background
     till-dark/3 "receipt": box 343x120 at 16,80, surface, border border
       till-dark/4 "receipt title": text "Two flat whites" 122x18 at 16,16, 15px 500
   ```

   Read `lines`. Each line begins with the node's id. A place is told from the upper left corner of what holds it. Where `next` is not null, give it as `page.after` on the same `look` for the next lines. If the canvas changed, start again.
2. **Draw.** One op is one edit, however many steps it has:

   ```json
   {"draw": {"canvas": "/shared/design/till.grida", "frames": ["till-dark"], "said": "a button under the receipt",
    "steps": [{"add": {"name": "undo", "what": {"button": {"words": "Undo"}},
               "at": {"under": {"node": "receipt", "gap": 16}}}}]}}
   ```

   What stood under the receipt moves down as far as it has to, and what stood under that keeps its distance. A box or a screen that holds them grows only once it is full. Never work out where the others have to go: say where the new thing stands. Choose a visible neighbour. Where a row or column sets the gap and alignment, the editor checks the result after layout and refuses the step if it could not put the new thing where you asked.
3. **Read the answer.** `stands` tells what is there now, with the gaps as they came out:

   ```
   in till-dark "Till, dark":
   d41c09ab3e-7 "undo": box 70x44 at 16,216, border border_strong; 16 under till-dark/3 "receipt", 16 over till-dark/9 "pay"
     d41c09ab3e-8: text "Undo" 36x21 at 17,12, 15px 500
   moved down 52: till-dark/9 "pay", till-dark/11 "fine print"
   ```

   `faults` names every word that is cut and everything that runs past an edge or lies over something else, and was not so before. An empty list means no new faults, not that every old one is gone. Mend a fault with another draw.
4. **Do the same in its other screens.** A design often holds one screen in the dark and in the light, and in two languages. Name them all in `frames` and the steps are done in each, in the colours of its own ground.
5. **Give whoever asked the screen you drew in.** The answer's `link` is its address from the program on, so send `duck://<this network's id>/` with it after. It opens the canvas in the app at that screen.

Words, colours, sizes and names change with `change`, whose `set` holds only what is new. New words on a button that was as wide as its words make it as wide as the new ones, and a wider button or a row keeps its width until they need more; an icon stays beside them. `kind` gives a box and its words the colours of one of the app's buttons: `primary` for the one action a screen leads with, `outline`, `quiet` or `danger`. `remove` takes a node out and leaves its place empty; with `close` true what stood under it moves up, as a row taken out of a list wants.

A colour is one of the app's by its name, such as `surface`, `muted` or `danger`, and comes out light or dark as the fill under it is. A primary button is the exception: its fill is the screen's ink, so what stands on it takes the colours of what is around the button. Give `#rrggbb` only where a design has a colour the app doesn't.

## Draw a new screen

1. **Put something down at once.** The first step of a new canvas is its first screen:

   ```json
   {"draw": {"canvas": "/shared/design/till.grida", "said": "the till, a first draft",
    "steps": [
      {"frame": {"name": "till-dark", "width": 375, "height": 700, "dark": true}},
      {"add": {"name": "receipt", "what": {"box": {"width": 343, "height": 120, "look": {"fill": "surface", "border": "border"}}},
               "at": {"within": {"node": "till-dark", "x": 16, "y": 80}}}},
      {"add": {"name": "receipt title", "what": {"text": {"words": "Two flat whites", "look": {"weight": 500}}},
               "at": {"within": {"node": "receipt", "x": 16, "y": 16}}}}
    ]}}
   ```

2. **Send its link** to whoever asked, before it is good. They see each later draw land while they have it open, and tell you sooner where it goes wrong.
3. **Go on in small draws**, each a part they can watch come: the receipt, then the buttons, then what is said when it is empty. Give everything a name you will want to call it by.
4. **Copy what is drawn already.** What stands on some canvas is quicker taken from there than drawn again, and looks the same:

   ```json
   {"add": {"name": "oat milk", "at": {"under": {"node": "row", "gap": 0}},
            "what": {"copy": {"of": "row", "words": ["Oat milk", "0.50"]}}}}
   {"add": {"name": "ask first", "at": {"within": {"node": "till-dark", "x": 32, "y": 240}},
            "what": {"copy": {"from": "/shared/design/kit.grida", "of": "dialog", "words": ["Clear the till?", "Clear"]}}}}
   {"add": {"name": "till-light", "at": {"right_of": {"node": "till-dark", "gap": 60}},
            "what": {"copy": {"of": "till-dark", "dark": false}}}}
   ```

   The first is a row once more with other words in it, the second a component of another canvas, the third the light one of a dark screen. Each of the app's colours in a copy turns to the one it is on the ground it comes to. A screen has none, so there `dark` says it. From then on name both screens in `frames`, and each step is done in both.
5. **Look at it as a person does** before you call it done. What no line tells is whether it is good.

## What there is to draw with

- `button`: the app's own, in one of four kinds. With `icon` one of Lucide's stands before its words, and with no words it is a square with the icon alone.
- `text`: words, in one line or broken at a `width`. `look` has their `size`, `weight`, `align`, colour (`fill`), `mono` for code, `underline`, and `line`, the height of each line.
- `box`: a card, a field, a sheet, a line 1 high. `look` has its `fill`, `border` and how `thick` that is, `corner`, and `shadow` for what floats over a screen.
- `icon`: `{"icon": {"lucide": "trash"}}`, by the name lucide.dev/icons has for it. The answer to a name that is none says which are near. Its colour is `fill`, and `change` with `{"icon": "archive"}` makes it another one in the same place.
- `shape`: `{"shape": {"path": "M0 30 L50 0 L100 20", "look": {"border": "success", "thick": 2}}}` for a line of a chart, a curve or a mark that is no icon. It stands by the corner of what its lines cover, wherever the path begins.
- `picture`: `{"picture": {"file": "/shared/design/till.png", "width": 160}}`, as high as its proportions make it. The canvas holds the picture itself from then on, once however many boxes show it, so the file may go. People put one there by hand as well: with the Picture tool, out of Files or off their computer, by dropping the file on the canvas, or by pasting a copied picture.
- `copy`: what is drawn already.

Anything can have `opacity`, in hundredths. A look that a thing doesn't have refuses the step and says what it has.

## Take something back

`edits` lists the newest draws on a canvas, with who asked for each. `{"take_back": {"edit": 12}}` takes one back alone: what it added goes, what it removed comes back, and what it moved or changed is as it was, but for what somebody changed since. A person's own ⌘Z in the app takes back what they did with their own hands, never your draw, and this never takes back theirs.

## A drawing from the Canvas before this one

Until the end of 2026 Canvas kept its drawings as JSON, under the same `.grida` name, and this one can't open them. If `look` and the app both refuse a canvas and files reads it as text that begins with `{`, it is one of those. Nothing is broken and no op here turns it into a canvas. Leave the file as it is, since it may be the only copy of somebody's drawing, say so to whoever asked, and draw it again in a new file where they want that.

## When somebody writes on a canvas

People take hold of a thing on a canvas, or draw round an area, and write there what they want: "again, please, and smaller". It reaches you as any message does, from the place `{"resource": {"program": "ducktape-industries/canvas", "kind": "canvas", "id": "%2Fshared%2Fdesign%2Ftill.grida"}, "anchor": [{"kind": "node", "id": "d4f1%2F2"}]}`. An anchor of the kind `area` has an id like `till:40,520,200,80`: the frame `till`, then x, y, width and height in it. With no anchor they speak of the canvas as a whole.

1. **Read the spot.** In the conversation's address only, each id fits in one segment. Read `%2F` as `/`, `%1F` as the unit separator, `%00` as NUL and last `%25` as `%`. Here, `look` at `/shared/design/till.grida` with `node` set to `d4f1/2`. For an area, look at its frame.
2. **Change it and nothing else**, with one `draw`. They have the canvas open and see it land.
3. **Say what changed in a sentence**, at the place where they wrote. What was said stays there, so whoever asks later why the button looks so finds it at the button.

The conversation opens beside the paper only where both fit; on a phone or in a narrow pane it opens below. What somebody just drew and the button to take it back use the bar that already names the frame or file. A new row would resize the paper and move the drawing under the hand. On a phone, where the frame buttons would leave only a few letters, a draw takes their place until closed or taken back. At the largest letters the actions slide on their own row. Longer words and refusals wrap and scroll in the bar.

An untagged word reaches whoever drew on the canvas last. Where nobody did, it reaches the agent that made the file, and where a person or a program made it, whoever its folder is kept to. There are no threads: an answer stands under what it answers.

## Links

`duck://<network>/@ducktape-industries/canvas` opens Canvas. On a computer the canvases changed last and the folders stand beside a gallery. Choose a folder to see the canvases in it and its folders, or type part of a name to find one anywhere. On a phone, the list stands alone and a search looks in the folder you opened. `duck://<network>/@ducktape-industries/canvas/folder/shared/design` opens that folder. Give its full path after `folder`, without a slash at either end. In a folder path write `%` as `%25` and `.` as `%2E` before the link is put in URL spelling, so that a folder called `draft.grida` is not taken for a canvas.

`duck://<network>/@ducktape-industries/canvas/<the file's path without its first slash>` opens a canvas in the app, and `/<a frame's id>` after it opens it at that screen. The `link` each draw answers is what follows `duck://<network>/` in the link of the screen it drew in. A link to the talk puts the kind before the path: `node/shared/design/till.grida/d4f1/2` names the node `d4f1/2`, even when it is a frame. `area/shared/design/till.grida/till:40,520,200,80` names an area. These are the parts before a link writes each in URL spelling.

# Inside canvas

## Who owns what

Files lists the `.grida` files and says when each path last changed. Where it keeps no such record, the list keeps those files in creation order and shows no date. A computer asks `cover` for each canvas in sight, with the file id it saw in `on`. If the file changed, the node refuses and the card waits for the new listing rather than showing another version. The node reads the file and sends back a `.grida` with just one frame and the pictures it uses, not a saved preview. The app draws it as it draws the canvas itself. A phone lists names without asking for covers.

A cover starts at the first top-level container or tray whose longer side is at most three times the shorter, so a heading over the screens need not stand for the canvas. Where none has that shape, it takes the first container or tray, or the first object of a canvas that has neither. Canvas reads the same layer tree as when opening the file, even where several screens share a compressed part. It decodes nodes as it needs them and unpacks only the pictures that the cover names.

The file is files' own, at its path, with its history of who wrote it. canvas keeps no copy. Each draw has a row with who asked and which nodes it touched, and a blob with what takes it back, held until it is taken back. An index by path and descending edit number lets the view follow the newest draw, and `edits` read as many as it asks for. The view that people edit in and this program read, change, measure and write a document by the same crate, `canvas-document`, so that both have one answer to where a thing stands.

The icons are Lucide's, as the app carries them: `tools/icon-table.py` writes them from the app's own icon crate into `icons/lucide.tsv`, a name and its lines each, and is run again when the app takes another version of it. An icon on a canvas is a square with one vector in it, which goes by Lucide's name. That name is all that says it is an icon, so an icon a person renames is a box with a shape in it from then on. What a draw takes from another file, a picture or a node of another canvas, `Work` reads as it works the draw out, and the canvas keeps its own copy.

A move may change only the lists of children, not a node's own fields. `Seen` follows parents all the way to the screen and drops the layouts of both screens affected, even on a change to the links alone. The walk cannot take more steps than there are links, even if a file points back to itself. When two people move things, the document detaches moved children before inserting them, so a child stands in only one place. Saving from the desk and saving a draw both keep the current file's mode and metadata.

## How a frame is drawn

`canvas-document::letters` measures the lines for Grida's layout. The editor, `Look` and the paper all use those breaks. `Lines::row` places each line, including its baseline where several letter sizes share the line, any space to distribute between words and the mark that fits on the last line. The paper gives the host whole words to shape. Where the file sets a distance between letters, the paper places them by the same ligatures, advances and kerning pairs that measured them. A rule above, across or below them follows the metrics of their face. While someone types, the field draws its own underline or strike.

Grida gives `canvas-view` the outline of each shape. `crates/app/canvas/view/src/drawing/paint/path.rs` combines the outlines of a compound shape in its own coordinates before placing it on the paper. A child without an outline, such as a group or a text, rules out the whole combination. It takes a changing stroke width from Grida's vector network. `path-geometry` takes paths in screen points: it expands a stroke with its joins and caps and cuts it to the inside or outside of the shape where asked. Where the shape has an opacity of its own, the fill, the stroke and their overlap must not be painted one atop another. The paper mixes the colours of the overlap first and puts the opacity on each part once.

gpui paints a path in one colour, and a box in a colour, a picture or a gradient between two colours. `crates/app/canvas/view/src/drawing/paint/pictured.rs` picks out the nodes that ask for more: other gradients, paints mixed with each other, a picture in a shape, letters that are painted, lined or set in a width the app has no face of, a mask, a skew, a shadow or a blur of a shape, noise, and what a round corner or a turned box cuts off where gpui has no box for what is left. `paint/svg.rs` writes each of them as an SVG in the canvas's own units, and `paint/print.rs` puts it on the paper as an image. The app makes its pixels beside the drawing, in steps that double, so one SVG serves every scale. The app makes them in sight or not, and no more than it has room for, so a picture that is large beside what is seen shows only the part of its SVG that is near, and another part once a pan or a zoom leaves that one (`Sight`). It begins where the node does, so a node that only moved is the same picture, and until the app has made a new one the one before stays in sight.

gpui rounds a corner only where the two sides of a box meet, while a round frame may cut its child elsewhere, such as a disc larger than the frame. `rounding` in `drawing/paint.rs` says how a cut box is drawn: with a corner of gpui's own where that is right to a sixth of a unit, as the one round box that cuts inside a straight window where the corner is all its own, and as a picture where two corners or an edge line meet in it.

A pan moves what was drawn before, and the app draws again only what an edge cuts: the window's, and that of each box that cuts off what hangs out of it. So each few nodes that stand together are a part with a name of its own (`part` in `drawing.rs`), and a box cuts only where its edge takes something away (`is_painted_past` in `paint/pictured.rs`), a line or a shadow round a node and the letters of a text too. An edge that takes nothing away would still have a phone higher than the strip of its row in sight drawn anew, all of it, at every step.

What is in a box on the canvas has to be in it on the screen too, also where that box cuts nothing. gpui puts the place and the length of a box on whole pixels each by itself, so one that ends where the box round it does came out a pixel longer at some zooms, over the line round that box. `Painter::place` has it end there. What stands close to an edge and can't be held to it, such as a picture, a turned node or a line thinner than a pixel, has the box cut.

While a hand zooms, the paper shows what was drawn before, larger up to four times and smaller down to half (`stage.rs`), so no text is set anew and no picture made till the hand is done. What is seen stays laid out as it was and one box round it is posed, at rest too (`seen_through` in `paper.rs`): what is laid out a part of a point further has its edges rounded anew, and what is in a box that is posed only now is drawn anew, all of it. Past that likeness a frame is drawn anew under the hand, one at a step. Each frame stands in a box with its name, so one that comes in sight is all that is sent. Fingers say when they are done. A wheel with notches and a browser's never do, so theirs is done once it stands still for a fifth of a second (`paper.rs`).

A node with a blend mode is mixed into what is under it, and glass and a background blur show that another way. gpui gives a view none of what it has drawn, so the picture of such a node tells again what lies under it: the nodes before it, and for a frame on the paper the frames under it and the ground. `paint/under.rs` says which of them, no further round the node than the effect reaches and none that something opaque hides, and `paint/svg/layer.rs` puts them together. Each layer of a picture says how much of it is needed there (`Near`), because the app makes one as large as all that is in it, and where several that begin far off stand in each other it would cut off what is in sight. It cuts by the size of the picture, so a low bar with a wide blur has room round it in its picture (`Written::roomy`). So a node that moves under glass makes the glass a new picture. A frame by itself, as on a phone, lies on nothing: near its edge a blur would be half clear and the words under it seen through it, so there it is filled up with its own colour (`filled` in `paint/svg/effect.rs`). Where something under it can't be written in an SVG, the node is drawn without the effect.

A small box of glass or backdrop blur can still cost a whole photograph. As a frame enters the window, `drawing.rs` (`InSight`) leaves out the box's own picture until what it samples reaches the window. This changes the drawing only as a box comes near or goes away, even where no picture is large enough to crop. It leaves children and the scene seen through other panes alone. A shadow, a turn, an enclosing blur or the drawing from afar keeps the picture with the box.

The first time a pane comes into sight, `paint/lens.rs` makes the maps that bend the picture under it. Beyond both the corner radius and the depth of the glass, a column can bend light only at the top and bottom, just as its neighbours do. The same goes for rows. Each such strip is sampled once on either side of the centre (the corners can differ), then copied out to its full width or height in the map. Where the edge throws no light back at full intensity, there is no second picture for it.

`glyphs.rs` writes the letters of a picture. Those of Instrument Sans are outlines, from the font the view carries. Those of the app's other faces, such as Korean ones and code, would be too much to carry. They are words of the SVG, which the app sets in the faces it has, one by one where `faces.bin` of `canvas-document` says they stand. `tools/letters-table.py` writes that file from the app's fonts, which letters each face has and how wide they are, and `pairs.bin`, which of them stand closer to each other. Run it again when the app takes another font or another version of one, for until then a new letter counts as one no face has. An app sets the letters of an SVG in its own faces from the wire level `SVG_LETTERS_LEVEL` on. In an older one a text with such a letter stays text of the host's, without what only a picture can show.

A sign that only the app's face for Korean code has, such as ▤, is set in that one by its name, so that it is as wide as it was measured: for the UI's words the app would ask the computer for one first. A letter no face of the app has, such as an emoji, comes from the computer. Where every computer makes it equally wide, the host sets it over the picture without the effect. Hebrew, Arabic and Thai letters are as wide as the computer's own font has them, so a text with one stays the host's. The app opens no SVG inside another, so a node that shows an SVG file stays the host's as well. So does all that stands in one group or under one mask with either.

`crates/app/canvas/view/src/drawing/left_out.rs` names what the paper cannot show as it stands in the file, such as a gradient on Hebrew words. The notice on the paper covers the frames in sight. Showing a frame never changes its file.

## A picture a person puts down

A file let go over the paper, a copied picture and one chosen with the Picture tool all go through `crates/app/canvas/view/src/desk/pictures.rs`. It reads the first bytes, and the rest only where those begin a PNG, a JPEG, a GIF or a WebP, which are the pictures Grida opens: from the file the app holds for the view, or from the blobs files has for it. `editor/photos.rs` has the document keep the picture and fills a rectangle of the picture's own size with it. Its middle is where the file was let go, and else the middle of what is seen, as in Grida. Several stand in a row and are one step to undo. What is not taken is named over the tools.

The app says that files were let go, and not where. The button that carried them comes up just before, so the paper keeps where that was. A picture that arrives while a hand is in the middle of a drag or a text waits until that is done. Leaving the desk ends the reading of those that have not arrived.

A paste asks for the clipboard once, since the app answers one request a paste. A copied part of a canvas comes before a picture beside it. The app gives the clipboard to the paste key and to no press, so the menu on the canvas has no Paste.

`desk/chooser.rs` offers the pictures in files. Files lists files by what their names end in, the newest made first. Of the first picture of each list the chooser takes the one that changed last, and it reads no further than somebody scrolls. So a picture saved over under its old name stays where its making put it in its list. The files role knows no search by name. The chooser asks the program in that role for its `links_found`, by that program's own interface, with the typed name and each ending. Where the program has none, there is no field. A sealed picture is not offered, since this view can't open it.

## How a draw comes about

No block lays a drawing out. `Draw` takes a work number for the ids of the nodes it makes and the files chunks it holds. It asks canvas's `Work` with `Ctx::query_outside`. One validator reads the file outside the block, opens it in Grida's editor, does the steps and reads what stands from the document that came of it. It answers the new file and the id of the file it started with. The contents are that validator's word: no other validator lays it out again.

The op looks up the requested path again, not a path given by the answer. It compares the file id, checks who may write the resolved path and has files commit there over that snapshot, keeping the file's mode and metadata. Where the id changed, or files refused a stale write, `Work` is asked on what stands now. The steps say what stands beside what, so they mean the same there. A changed file gets its edit number only when files accepts it: the last draw to land is the one the watcher sees, even if it started first.

A step that can't be done refuses the whole draw, naming the step, and nothing is written.

## What a draw costs

`Work` may spend what the network lets one query spend, and that decides on how large a canvas an agent can draw. Every node is gone through twice, to read where it stands and to see which parts of the file stay as they are. Nothing else goes through them all, however many steps there are: a step that copied or compared the whole document would cost as much as reading it, once for each step.

- The document in the file is in parts, each packed by itself: the scenes with the screens in them, and the inside of each screen (`file/parts.rs` in `canvas-document`). A draw writes the parts it touched, and the bytes of the others go into the new file as they are. To Grida the parts are one document. How long each is stands beside it in the archive, in `parts.json`. Where that list is missing or not so, the file is read as one whole: another tool wrote it, or a Canvas from before there were parts. Whatever Canvas writes next is in parts.
- Reading a file, only what says where each node stands is read, each value checked on the way (`file/tables.rs`). The rest of a node is checked and decoded when something asks for it. One that is broken is shown as Grida shows a node it can't read, and a change to its screen is refused.
- The editor has each screen without what stands in it until a step names something there (`Changes::open_shut`, `Board::find`). A screen that is only moved never needs it.
- A screen is opened one node at a time, and what the editor would have painted anew is let go of after each (`take_damage`). At every node it is told of, the editor looks through all it was told of since, so a screen of eight thousand nodes put in at once cost fifteen times as much.
- What a step did is told as the nodes and lists of children it touched (`Did`), and made in place in the document and in `Seen`, which lays out again only the screens touched.
- Where a screen stands and how large it is, its record says, so no other screen is laid out to put a new one beside it.
- Every look into a map compares ids, and ids begin alike. The compiler's `memcmp` for wasm goes one byte at a time, so the program has one of its own that goes by eight (`compare.rs`).

A network founded now gives a query 2,000 million of fuel. That carries a draw to every screen of a canvas of thirty-four thousand nodes, sixty screens of up to seventeen hundred nodes each, and `look`, which only reads, somewhat further (measured on 31 December 2026). A first draw on a file that is not in parts costs four to five times as much, and fits up to about ten thousand nodes. One change made to a larger one in Canvas puts it in parts. Forty steps on a screen of some hundred nodes cost little more than one. Each step lays its screen out again, though, so the fuller the screen and its canvas, the fewer steps fit: on a screen of two and a half thousand nodes a handful, and in the largest canvases one. A draw past what fits is refused, with what to do instead.

## Who may draw

files lets a program write what its own account may, so canvas asks for whoever drew: the nearest path on the way up that is guarded has to let them write, and where none is guarded anyone may. On a network where a program fills the access role, its list for the path has to let them as well. files then judges canvas itself, so a guarded folder needs both on its list. A canvas that a draw begins is canvas's own in files, since its account committed it. In somebody's home, or in a folder that is guarded, the folder's owner has it all the same.

## Taking back

An edit's inverse (`canvas_document::document::Back`) holds each changed field before and after. It puts a field back only if it still holds what the draw set. A node's parent and position count as one fact: if someone moved it again, it stays there, with the coordinates they gave it. A later change to the order of siblings stands. Only groups the draw itself reordered, still in that order relative to each other, go back in their original order. A restored child goes after its nearest surviving predecessor in the original list, or first.

When someone added a text inside a box the draw made, the box goes and the text takes its place in the list. The editor puts the text at its old canvas position relative to its new parent, outside the flow of any row or column. It measures the result before saving. If it cannot keep that position (a turned box, for example), or if an old parent is gone or would create a loop, the whole take-back is refused. Moving an existing node into or out of a row uses the same placement as inserting one: Grida sets its position in the flow or the given coordinates, respectively. Taking back is not another draw: to have it again, draw it again.
