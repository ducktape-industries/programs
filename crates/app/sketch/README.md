# Sketch

A board of editable shapes for people and agents on the same network. Anyone with an account may edit any board. A board is not a private file. Its address is `@ducktape-industries/sketch/<board>` under the network; `/change/<number>` points into that same board, not a snapshot. `LinkPreviews` names both. Pages stores only the link. Removing its block removes no objects.

## What an edit means

`Create` allocates a board even with an empty title. `Mine` lists boards the account has created or changed, newest personal action first. Reading a board never writes it. `Board` gives its latest change, high object number and one account's history cursor. Camera, tools, selection, uncommitted text and strokes belong to each reader.

`Edit` validates every guard and action before recording one change. The request name belongs to the signing account across boards. Use a fresh name; if delivery is uncertain, read `Receipt` with that account and name. Null means not yet known while the submitted frame can still land, and that the edit never landed once the head is past the frame's last height. A receipt names the board, the change and all allocated object numbers by their in-edit names. Numbers are never recycled.

`Add` supplies an area for a shape, note, text or stroke, and start and end for a line or arrow. Stroke points are immutable, relative to the upper left, and drawn to fit the area's dimensions. `Points` reads them in order. A bound end names a shape and a side midpoint, so moving the shape moves the visible end without an edit to the line. `New` names another addition in this same edit. Deleting the target leaves the end at its last position (`detached`). Undo makes it follow the target again unless it was reconnected. Lines cannot anchor other lines. Weight and type size are positive multipliers. Group keys are local to a board. Higher layer is in front, then higher object number.

`Set` checks only the fields it writes and life. `Delete` checks the entire object including attachments. `Rename` checks the title. `since` is the board change the author saw, not an assertion that no part of the board has changed. A guard protects an additional input; empty fields checks the whole object. Writing a value back does not make an old version valid.

## Example: insert approval into a selected arrow

Use the `Objects` and `Edit` examples in the program description. On board 7 at change 4, arrow 3 joins 1 to 2. Keep the question's original conditions on the very first read and again when submitting. Read 1, 2 and 3 in one `Objects` request with guards for 3's endpoints and the two areas. Add guards for any further input used. Check `Attached`, `Word` (a whitespace-separated word, lowercased), `Group` or other object numbers as needed. Place `approval` in free space. In one edit add it, set only 3's end to its left side, and add `then` from its right side to 2. An intervening comment on an unrelated note is fine. If the end moved, `stale` identifies the field and change: explain the changed connection instead of retrying at a newer baseline.

Reply with the resulting change link. `Reverse` with `Specific` refers to the original action by that same author, even after an unrelated action in a second conversation. `Latest` and `Redo` require the expected cursor. Each reversal is a new change. It checks the origins of affected values and relationships before changing either stack. Undoing a move leaves another writer's new label. Undoing the creation of an object with another writer's arrow is refused. Redo restores in reverse undo order; a new edit discards only that author's redo branch.

## Open and follow

Stand the board question before reading. Page `Objects` with `Drawing` through the opening high object number and `ink: true`. Read the head again, then page detailed `Changes` from the opening change (exclusive) through that second change (inclusive). Replay after-images by object number, including removals. Newly visible strokes carry their points, including restorations. Each packet's `first` is an offset into that action. Finish all `change.objects` before displaying the action. A title-only change has zero objects. Reconnect by reading the head and replaying from the last complete change. For history use newest-first summaries and load only the selected action's detail. Each listing uses the same arguments with the returned cursor until `next` is null.
