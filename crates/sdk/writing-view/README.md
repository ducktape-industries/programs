# writing-view

The field words are written in with their formatting: bold, italic, code, links, quotes and lists. Chat's composer and
Email's letters are both written in it, so a person learns one editor, and a mend of it reaches both.

The words are markdown as a message has it, and
[`conversations-contract`](../../app/conversations/contract/src/message.rs) says where its markup lies. The host's own
text field draws and edits them: `preview.rs` tells it which runs to draw bold and which signs to hide while the caret is
elsewhere, and nothing here lays out a line.

A view keeps a `Writing` for each field it draws:

- **It draws the field with `area(id, &writing, label)`** and hands what `on_change` hears to `Writing::changed`. Where
  that answers an edit (`Heard::finishes`), the writer's own hand broke the edge of some code, and the view sends the
  host that edit with `Writing::asks`.
- **It draws a frame when `Writing::drawn()` moved** since the last one. The host shows what is typed by itself.
- **A format is a press**: `Writing::press(editor, Format::Bold)` answers the edits that put it round the selection, or
  take it away where the selection stands in it. At the edge of a format's words the press moves the caret past their
  signs instead (`signs.rs`), so the press that began bold ends it. `FormatButton` is its control, pressed in while what
  is typed takes the format. The view names the formats it offers among its `SHORTCUTS` (`Format::shortcut`), claims
  their keys with `claims` and finds the one pressed with `pressed`.
- **Enter is the view's**, since in one field it sends and in another it does not. `Writing::enters_code` answers what
  it does in code, and `Writing::next_item` what it goes on with in a list.
- **What stands between words is the view's**, since a field holds words alone: `Writing::parts_at` says where they part
  for a picture put there, and `Writing::puts_caret` brings the caret on into the field after it.
- **A paste is the view's too** (`paste_claim`), since the clipboard may hold files. Its text goes in with
  `Writing::paste`, where a sheet's cells become a table.

What stands in place of a word (a mention's name) is a token of the field, as
[`crates/sdk/view/README.md`](../view/README.md) has it: `Writing::holds` takes them, and a press or a paste leaves them
whole. A writing is kept as its field is, so a draft kept before this crate was there opens in it.
