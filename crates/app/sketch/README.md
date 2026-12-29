# sketch

A board is a sheet that people and agents draw on together: boxes, diamonds, ellipses, notes, words, pen strokes, and lines and arrows that stay joined to what they connect. Each thing on it has a number of its own and is moved, reworded or taken away without touching the rest, and the board remembers who did what.

Draw one when people will go on working at it: how an order runs through the shop, who sits at which table, a plan still being argued over. A diagram they only look at is less work as a ` ```mermaid ` block in the message or on the page (conversations, `## Draw what is compared`).

Everyone on the network sees and edits every board, so nothing private goes on one, and no op deletes one: a board nobody needs can only be emptied and renamed. It holds no pictures, so a photo goes on a page (pages). It has no comments, and nobody is told when it changes: say it where its people talk, with the board's link.

Ops and queries stand here as `network_call` and `network_query` take them.

## Read a board

1. **Find it.** Its number is in its link. By a title, read `{"boards": {}}`, the newest first, until `next` is null; `{"mine": {"account": 3}}` has the ones account 3 made or drew on.
2. **Ask how far it goes.** `{"board": {"board": 7, "account": 21}}`, with your own account, answers `change`, its newest change, and `last`, its highest object number.
3. **Read what is on it**, `through` being that `last`:

   ```json
   {"objects": {"board": 7, "find": {"drawing": {"through": 5}}, "guards": [], "ink": false, "page": {"limit": 100}}}
   ```

   Each object carries its `text`, its `area` or its `start` and `end`, and its colour as `cells`. Follow the arrows and the board turns into sentences: object 3 is an arrow that starts at 1, "Order comes in", and ends at 2, "Bake it".
4. **Say what it says, in words**, and link the objects you speak of, `…/sketch/7/change/4/objects/1/3`: opened, that link chooses them on the board and brings them in sight.

## Draw a diagram

1. **Look whether there is one**, as above, and add to that. Otherwise make it. This answers the new board's number, here 7:

   ```json
   {"create": {"request": "order-flow-1", "title": "How an order goes"}}
   ```
2. **Draw what belongs together in one edit**, so nobody opens half a diagram. An arrow names the boxes that the same edit adds:

   ```json
   {"edit": {"request": "order-flow-2", "edit": {"board": 7, "guards": [], "actions": [
     {"add": {"name": "order", "kind": "rectangle", "points": [], "values": [
       {"area": {"origin": {"x": 0, "y": 0}, "width": 160, "height": 72}}, {"text": "Order comes in"}]}},
     {"add": {"name": "bake", "kind": "rectangle", "points": [], "values": [
       {"area": {"origin": {"x": 260, "y": 0}, "width": 160, "height": 72}}, {"text": "Bake it"}]}},
     {"add": {"name": "then", "kind": "arrow", "points": [], "values": [
       {"start": {"bound": {"target": {"new": "order"}, "side": "right"}}},
       {"end": {"bound": {"target": {"new": "bake"}, "side": "left"}}}]}}]}}}
   ```

   It answers `{"board": 7, "change": 1, "added": [["bake", 2], ["order", 1], ["then", 3]]}`.
3. **Read it back and check the numbers**, for you draw without seeing it: no two areas overlap, every arrow has both ends on a box, and every text fits.
4. **Put it where people look.** File `@ducktape-industries/sketch/7` in a folder (hierarchy, `## File what you make`). A page shows the board itself where its whole link stands alone on a line in angle brackets, `<duck://…/sketch/7>`. In a message, send the link with a sentence that says what the drawing shows.

What makes it easy to read:

- **Room for the words.** Letters are 18 high and about 9 wide, twice that in Chinese, Japanese or Korean. A box of 160 by 72 holds two lines of some 15 letters, and what doesn't fit is cut off, so give a longer text a larger box, and a diamond or an ellipse half as much again. `{"size": 2}`, 3 and 4 are letters 24, 36 and 44 high, for a heading.
- **One direction**, left to right or top to bottom, in rows with the same gaps. A hundred between two boxes leaves an arrow room for a word of its own: "paid", "not paid".
- **A few words in each box**, with a verb: "Pack the box", not "Packing process". What needs a paragraph goes on a page.
- **Colour for one thing only**, such as `{"color": "red"}` on every step that waits for a person, and a small text in a corner that says so.
- **Free space.** On a board somebody else drew, look at the areas there first and put yours beside them.

## Change what somebody chose

On a board, a person chooses a few objects and presses Ask agent. You get what they wrote and a link such as `…/sketch/7/change/4/objects/3`: object 3, as it stood at change 4. "Put an approval in here", for instance, about an arrow from box 1 to box 2.

1. **Read those objects and both ends of each arrow among them**, under guards that say since 4:

   ```json
   {"objects": {"board": 7, "find": {"objects": [1, 2, 3]}, "ink": false, "guards": [
     {"object": 3, "fields": ["start", "end"], "since": 4},
     {"object": 1, "fields": ["area"], "since": 4}, {"object": 2, "fields": ["area"], "since": 4}]}}
   ```
2. **Change them where they stand, in one edit with the same guards.** The example that comes with `edit` in the schema is this very case: it adds the box, sets the end of arrow 3 to it, and adds the arrow from it to box 2. They asked for a change to their drawing, so they shouldn't get a second one beside it.
3. **Answer with the change's link**, `…/sketch/7/change/5`, which opens the board with what you did chosen.

A read or an edit that is refused with "Grace changed the end of object 3 at change 5" means that the arrow they asked about is no longer the one they saw. Tell them what Grace changed and ask what they want now. Sending it again with a newer `since` would go over her work unseen. What others do elsewhere on the board refuses nothing of yours.

## Take an edit back

`{"reverse": {"request": "order-flow-3", "board": 7, "action": {"specific": 5}}}` takes back your change 5, however much was drawn since in other places, and answers a new change. `{"redo": 5}` brings it back.

- **It was somebody else's edit.** Only they can take it back, with the undo on the board. You can set the old values with an edit of your own: `{"changes": {"board": 7, "since": 0, "through": 5, "newest": true, "details": true}}` tells what each object was after every change, and an object that was deleted can still be read by its number.
- **It is refused**, because the same object was changed since, or a line was joined to it. Say so, and draw what they want now with an edit.

## Links

- `duck://example-0a1b2c3d/@ducktape-industries/sketch`: My boards, the ones the reader made or changed.
- `duck://example-0a1b2c3d/@ducktape-industries/sketch/7`: board 7.
- `duck://example-0a1b2c3d/@ducktape-industries/sketch/7/change/5`: board 7 as it is now, with what change 5 touched chosen. Send it when you drew something.
- `duck://example-0a1b2c3d/@ducktape-industries/sketch/7/change/4/objects/1/3`: board 7 as it is now, with objects 1 and 3 chosen, and how many of them were deleted since change 4. Send it when you speak of something on the board.

There is no link to a board as it once was. One to a board or a change that doesn't exist says so when it is opened.

# Inside sketch

`Address` (`contract/src/address.rs`) is the one place where links are spelled and read. A page keeps only the link of a board it shows, so removing that block removes no object. How the screen draws, follows and saves is in `crates/app/sketch-view/README.md`.

A board made is told, for everyone and with who makes it, to the program filling the hierarchy role (`src/workspace.rs`), so it goes last at Workspace's top level at once and anyone moves it from there (`crates/app/hierarchy/README.md`). The boards made before sketch told it are left as they are: filed where somebody put them, else found in sketch's own list. On a network filling no hierarchy role nobody is told.

## What an edit writes

`Edit` checks every guard and every action before it records one change. Object numbers are never given twice. Each value is a cell of its object, with the change that wrote it (`version`) and the edit it comes from (`origin`), which a reversal gives back. An edit that writes nothing does not move the board up in `Mine`.

An action asks for `since` only where its author may be covering what they never saw. `Set` joins a text with what others wrote in it since, in the order the board took them (`both-edits`, `docs/development.md` "When two change one thing at once"), and `Put` refuses a text because it names no change to join from. `Delete` checks the count of lines joined to the object too, so nobody deletes an arrow they never saw. A guard on an object that the same edit deletes holds once that object is gone. Nothing written to a deleted object, or joined to one, brings it back.

Stroke points never change. A bound end is the midpoint of a side, turned with the shape (`Area::turned_site`), so moving the shape moves the line with no edit to it; when its shape is deleted, the end stays at its last place, and undo makes it follow again unless it was joined elsewhere. `Rotation` turns a shape about the centre of its area, in millidegrees; the area itself stays unrotated, and connectors take none. Weight and type size are positive multipliers, and a reader drawing tldraw's size writes both. `Rough` is the older name of `Dash`: an edit that sets it is written as `Dash` (true as draw, false as solid), and a shape written before `Dash` reads `Rough(false)` as solid and anything else as draw (`Object::dash`). Which values a kind takes is `Kind::takes`. Group names are a board's own. A higher layer is in front, then a higher object number.

## What a reversal checks

Each account has its own stack of edits on a board, and `Latest` and `Redo` name the one expected on top, so the same undo pressed on two devices takes back one action. `Specific` reaches further down. A reversal checks the origins of the values and relationships it affects before it changes either stack: undoing a move leaves another writer's new label, and undoing the creation of an object that another writer's arrow ends on is refused. Redo goes in reverse undo order, and a new edit drops only its author's redo branch.

## Open and follow

Stand the board question before reading. Page `Objects` with `Drawing` through the opening high object number and `ink: true`. Read the head again, then page detailed `Changes` from the opening change (exclusive) through that second change (inclusive). Replay after-images by object number, including removals. Newly visible strokes carry their points, including restorations. Each packet's `first` is an offset into that action: finish all `change.objects` before displaying it. A title-only change has zero objects. Reconnect by reading the head and replaying from the last complete change. For history use newest-first summaries and load only the chosen action's detail. Each listing takes the same arguments with the returned cursor until `next` is null.

A null `Receipt` means not yet known while the submitted frame can still land, and that the edit never landed once the head is past the frame's last height.
