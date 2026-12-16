# explorer-view

See the [members-view contract](../members-view/README.md) for the shared SDK or view contract.

The Programs page distinguishes a pending vote from a passed one. For a passed role vote it
reports the result of the change itself, including a refusal and the reason the program gave.

## Send an op

A program's page has **Send an op**: any op of that program, signed by the
seated key, so as the signed-in account. The op is written one of three
ways, told apart by how it starts, as `ducktape-app send` reads it:

- JSON, starting with `{` (or `"` for an op with no fields), as
  `network_schema` shows it: `{"set_manager": {"account": 21, "manager": 17}}`.
  It is encoded by the program's own schema, the `ducktape.schema` section
  its code carries (`blob.get`, kept per code id), through `borsh-json`. An
  op that does not fit names where (`at op.set_manager: field manager is
  missing`).
- hex, even-length, `0x` allowed.
- base64, standard or URL-safe, padding optional. Digits that read as both
  are hex.

As it is typed the form shows what the op does in the program's own words
(`program.describe`). Send submits exactly those bytes (`NamedSubmit`). An op
to a program that fills a role (identity, the programs role, the
validators) also gets the app's own confirm card before it is signed.

A link opens the form filled in: `duck://<chain>/explorer/program/<name>/send/<op>`,
the op percent-encoded as a duck link spells any segment. That is how an
account asks another to send an op: it sends the link (in a DM, say), and
the person opens it, reads what it does, and sends it or not. The app
hands a view a route of at most 256 bytes with no `/` in a segment, so a
longer op, or JSON holding a `/`, goes as base64 (URL-safe) or is typed.

Once the op reads, the form's **Copy link** copies that link, minted by
`ducklink` rather than spelled by hand: the op as compact JSON when it was
typed as JSON and fits, else as URL-safe base64, or `0x` hex where that
base64 would read back as hex. An op no spelling fits in a route has no
link.
