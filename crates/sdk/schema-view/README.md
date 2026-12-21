# schema-view

A `.schema` record drawn as its shapes, the same way in every view that opens one (files-view's
Preview, forge-view's file pane). It links `view` and `protocol`, whose `from_baseline` reads the
record, so the picture reads exactly the text a protocol's version hash and a program's interface
check are taken over. It reads nothing from a network and writes nothing.

- The record: the baseline JSON of a borsh schema, `{declaration, definitions}`, as
  `protocol::baseline` writes it: a protocol version's `(Op, Answer)` under
  `crates/protocols/<name>/versions/NNN.schema`, a program's interface under
  `crates/sdk/founding/interfaces/<program>.schema`. Which file is one is `file_preview`'s
  judgement (`Preview::Schema`, a name ending in `.schema`); bytes that do not read as a record
  are drawn as the text they are.
- The model: `Record::read(bytes)` (none for bytes that are no record) keeps the schema and the
  sha256 of the bytes, which is the version of a protocol record. `parts()` are what the
  declaration holds (a tuple's elements, a struct's fields, else the declaration alone),
  `shape(ty)` a type's `Enum` variants in tag order or `Struct` fields, each `Field` naming the
  enum or struct its type holds through any `Vec` and `Option` around it (`opens`).
- `draw(name, record, open, on_fold, ladder, theme)`: the declaration and the sha256, then each
  part under its name with its variants' fields as name and type rows. A field whose type opens
  is a button; a press hands its key (its place from the part down, `Op/Post/1`) to the caller's
  `OnFold`, and the type it holds draws beneath it while the key is in `open`. One drawing for
  both designs, spaced by the ladder.
- `Folds`: which keys of one file stand open, kept by the calling view as its own state;
  `flip(file, key)` starts afresh when the file changes, `open_in(file)` answers the keys.
