# harness-provider-trait's records

Each `NNN.schema` here is one version of the `harness-provider` trait: the baseline JSON of
`(Op, Query, Reply)` as it stood when the version was written, oldest first. The build turns them
into `VERSIONS` and `RECORDS`; the crate's test writes the next one with `RECORDS_WRITE=1` and
refuses one that does not only append to the one before it.
