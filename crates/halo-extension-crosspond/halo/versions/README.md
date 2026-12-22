# crosspond's letter formats

Each `NNN.schema` here is one format of the letters crosspond's relays write each other over a
link: the baseline JSON of `Letter` as it stood when the format was written, oldest first. Its
version is the sha256 of the record. The build turns them into `VERSIONS` and `RECORDS`.

A letter stream names the format it is written in when it opens (`Meta::Message { version }`). A
relay that does not know that format reads nothing and opens back with `Meta::Versions`, naming
the ones it knows; the writer's network keeps them as the link's `Letters` row and writes the
newest format both know, or nothing while there is none. In that format it writes only the
letters its record reads (`carries`): a letter a newer format added, such as `Records`, waits
until both ends know a format that holds it.

The crate's test writes the next record with `RECORDS_WRITE=1` and refuses one that does not only
append to the one before it. A `Land` letter carries crosspond's whole `Op`, so every op the
contract grows is a new format, appended: `002` is `001` with `Op::Written`. A relay that knows only
`001` reads nothing stamped `002` and opens back naming `001`; a relay that knows both then writes
it in `001`, which carries every op that crosses a link, since `Written` never does. `003` is
`002` with `Op::Learn`, `Op::Recorded` and `Op::Unrecorded` and the `Records` and `Unrecorded`
letters, so a link whose ends both know only `002` or older asks for no records and lands none.
`004` is `003` with `Op::Stands`, `Op::Closed` and the ops a network lands only for itself (`Stand`,
`Stuck`, `End`, `Told`, `Later`, `Settle`, `Watch`): a link whose ends both know only `003` or older
is told neither row, and its other end keeps the relays and the open link it has.
