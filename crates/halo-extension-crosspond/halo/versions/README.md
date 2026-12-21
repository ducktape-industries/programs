# crosspond's letter formats

Each `NNN.schema` here is one format of the letters crosspond's relays write each other over a
link: the baseline JSON of `Letter` as it stood when the format was written, oldest first. Its
version is the sha256 of the record. The build turns them into `VERSIONS` and `RECORDS`.

A letter stream names the format it is written in when it opens (`Meta::Message { version }`). A
relay that does not know that format reads nothing and opens back with `Meta::Versions`, naming
the ones it knows; the writer's network keeps them as the link's `Letters` row and writes the
newest format both know, or nothing while there is none.

The crate's test writes the next record with `RECORDS_WRITE=1` and refuses one that does not only
append to the one before it.
