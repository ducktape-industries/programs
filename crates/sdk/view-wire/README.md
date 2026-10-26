# view-wire

the host<->view wire (`view_wire::methods`: every method a view may ask, and in
`methods::refusal` every code the host refuses one with), the runtime a wasm view is
written against, the palette, and how keys, bytes and accounts read to a person
(`short_hex`, `fingerprint`, `unhex`, `preview`, and an account's `badge` and `note`)


`file.preview` (wire level 8) opens an ordered native file/image preview, starting
at `PreviewFiles.selected` (zero-based). Its `files` are existing `SaveFile`
entries: original names and network-held SHA-256 chunks, not local device bytes.
An empty list or an out-of-range selection is malformed. Like `file.save`, it
needs a user press or key. The host batches verified blob retrieval, materializes
temporary files off the UI thread, and hands their paths to its native viewer.
The boolean answer means the viewer was shown and closed, not that a file was
saved. Cancellation before presentation suppresses opening; after presentation,
temporary files remain until native completion. Unsupported or unavailable items
retain their names and positions. A host without a native preview refuses the
method. Desktop views may retain their app-drawn viewer instead.

`chain.slow_blocks` is an optional Chain method, discoverable through
`host.methods`. It reads the connected node's existing `/v1/health` JSON
observations without a node upgrade. `SlowBlocksAsk` supplies an inclusive
`since`, exclusive `before` cursor and explicit `limit`; pages are newest first.
A zero limit returns no blocks or continuation. `next_before` continues below
the last returned height. Each page is a fresh node-local observation, not a
snapshot across requests. Node start time/height and oldest remembered slow
height describe retention, not complete coverage. Absence never means zero
processing or a fast block. Only slow blocks are retained. Pruned/future `since`
heights and transport/JSON failures remain errors. Existing hosts may refuse
this method without preventing facts-derived history.
