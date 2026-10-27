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

The optional `chain.slow_blocks` method reads the connected node's existing
slow-block observations. Measured blocks have phase-stacked processing bars;
tapping one or using the shared Previous/Next controls selects its timing,
slowest transaction and slowest commit step. Block age at delivery and preceding commands
are outside processing; proposer/history durations are already within recording
and are not stacked again. Inconsistent phase sums are not drawn as valid stacks.

Only slow blocks are remembered, locally and since the node started. The view
shows observation/start metadata and the oldest remembered slow height, none of
which prove complete coverage. Missing records are neither zero processing nor
proof a block was fast. No overall processing percentiles are inferred. An older
host or a refused health range leaves facts-derived history available and shows
processing as unavailable. Both reads belong to one completed range, finish
before catching up to newer heads, and are cancelled together on explicit
range/network changes or Refresh.

All-block processing history still requires new telemetry.

A picker beside Health opens Network and Storage, on phone and desktop alike;
the members and voting stay below it. Network reads `chain.traffic` when it
opens, at each new head while open and on Refresh: lane, peer and service rows
each page on their own cursor, with blob transfer and HTTP outcome counts.
Counts are cumulative since the node started. A peer's connection path is shown
apart from its newest signed height, so signature lag is not read as lost
connectivity. Storage reads `chain.storage`: the filesystem's total, free and
available bytes and the workspace's allocated bytes (physical), the blob store's
live, dead and large-blob bytes, and program state's logical keys and bytes per
namespace, paged. At each new head while open it observes the physical figures
only; namespace counts are read on open, Refresh and paging. Growth is the change
between this session's first and newest observations of the same node, and the
forecast is labelled as that observed rate; one observation shows no growth and
none is invented. A host or node without either method shows it as unreported,
not zero.
