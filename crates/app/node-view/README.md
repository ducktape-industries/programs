# node-view

See the [members-view contract](../members-view/README.md) for the shared SDK or view contract.

## Health history

Nodes reads lightweight `chain.facts` pages for block intervals, transaction
counts and per-block transaction rates. The selected window starts with the
network's epoch length, includes a predecessor when available, and is navigable
with Older, Newer and Latest. The page-size wire field is `u32`; a larger epoch
is browsed in representable pages, not silently treated as retained history.
Charts are indexed by block height; the shared inspector gives the selected
block's full timestamp and measurements on both desktop and phone.

An interval requires consecutive heights, matching ancestry and strictly
increasing timestamps. Missing facts or an unknown interval are not zero
throughput. A measured empty block can have zero throughput. Shaded chart
columns represent unavailable measurements.

Finalized-head events refresh node status, validator observations and the
latest history window. Historical windows stay put. A live facts read finishes before a newer head
is fetched, keeping the last completed range visible while updating. Explicit
range changes and Refresh cancel that read rather than waiting for it. Reads from a previous
network or superseded range cannot replace the current selection. Stream
failure or completion is explicit; Refresh reconnects and retries reads.
There is no clock subscription or inferred silence threshold.

The current view host interface does not expose processing phases, transport
traffic or storage history. These remain explicitly unavailable rather than
estimated from block intervals or validator signatures. Validator signature
lag remains a separate member-table observation, not transport health.
