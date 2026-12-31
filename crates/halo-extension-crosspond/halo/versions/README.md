# crosspond's letter formats

Each `NNN.schema` here is one format of the letters crosspond's relays write each other over a
link: the baseline JSON of `Letter` as it stood when the format was written, oldest first. Its
version is the sha256 of the record. The build turns them into `VERSIONS` and `RECORDS`.

A letter stream names the format it is written in when it opens (`Meta::Letters { version }` to an
end known to read `005`, else `Meta::Message { version }`, which every end answers). A relay that
does not know that format reads nothing and opens back with `Meta::Versions`, naming the ones it
knows; the writer's network keeps them as the link's `Letters` row and writes the newest format
both know, or nothing while there is none. The row grows by what the other end names or writes in
and shrinks only by what it names, never because a letter came in an older format. In that format it
writes only the letters its record reads (`carries`): a letter a newer format added, such as
`Records`, waits until both ends know a format that holds it. An end that reads its answer on the
stream it wrote (`collects`) is told the formats by the letter `Knows`, last in that answer, once it
has named one that carries that letter.

The crate's test writes the next record with `RECORDS_WRITE=1` and refuses one that does not only
append to the one before it. A `Land` letter carries crosspond's whole `Op`, so every op the
contract grows is a new format, appended: `002` is `001` with `Op::Written`. A relay that knows only
`001` reads nothing stamped `002` and opens back naming `001`; a relay that knows both then writes
it in `001`, which carries every op that crosses a link, since `Written` never does. `003` is
`002` with `Op::Learn`, `Op::Recorded` and `Op::Unrecorded` and the `Records` and `Unrecorded`
letters, so a link whose ends both know only `002` or older asks for no records and lands none.
`004` is `003` with `Op::Stands`, `Op::Closed` and the ops a network lands only for itself (`Stand`,
`Stuck`, `End`, `Told`, `Later`, `Settle`, `Watch`): a link whose ends both know only `003` or older
is told neither row, and its other end keeps the relays and the open link it has. `005` is `004`
with `Op::Wrote`, which no letter carries: an end that reads it writes no letter twice in an epoch,
and one that reads only `004` or older says its standing again until it is answered, so its other end
answers each time it does. An end that reads `005` also reads `Meta::Letters`, which carries the
letter's first frames in the stream's opening.
`006` is `005` with `Op::Rows` and `Op::ServeRows` and the `Carries` and `Knows` letters: every
proven row goes in `Op::Rows`, as the bytes it stands in and under its own key, so a row that gains a
field and a new kind of row need no new format. To a relay that knows only `005` or older the same
rows go in the ops that carried them before (`crosspond_contract::older`). What neither form carries
is left out of the letter, and the run that owed it ends naming it.
`007` is `006` with `Op::BringCard` and `Op::BringCards`, which a network runs only for itself and no
letter carries: a link whose ends both know only `006` loses nothing by it.
`008` is `007` with `Op::CarryOn`, which a network runs only for itself too.
`009` is `008` with `Op::Run` and `Op::Ended`, which a network's crosspond sends only itself.
`010` is `009` with `Op::JoinFounded`, which a relay sends on the stream that asks a network to join
and no letter carries: a link whose ends both know only `009` loses nothing by it.
`011` is `010` with `Op::Reach` and `Op::Seek`, which a network runs only for itself: a link whose ends
both know only `010` loses nothing by it.
`012` is `011` with `Op::CloseAll`, which a network runs only for itself: a link whose ends both know
only `011` loses nothing by it.
`013` is `012` with `Way::Away` in `Op::Stuck`, which a network runs only for itself: a link whose
ends both know only `012` loses nothing by it.
`014` is `013` with `Op::Decide`, which a network runs only for itself: a link whose ends both know
only `013` loses nothing by it.
`015` is `014` with `Op::OpenDoor`, which a network runs only for itself: a link whose ends both know
only `014` loses nothing by it.
`016` is `015` with `Op::OpenLike`, which a network runs only for itself: a link whose ends both know
only `015` loses nothing by it.
`017` is `016` with `Op::Unpaired`, which a network runs only for itself: a link whose ends both know
only `016` loses nothing by it.
`018` is `017` with the ops by which a network says who may connect and what each may use, `Op::SetDoor`
to `Op::Voted`, which it runs only for itself but for one: `Op::AskToJoin`, which a relay sends on the
stream that asks a network to join and no letter carries. A link whose ends both know only `017` loses
nothing by them.
