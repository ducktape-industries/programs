# node-view

What every view shares is in [Writing a view](../../sdk/view/README.md).

Nodes is laid out as Compute is: on a desktop the list beside the one picked, on a phone the list
as the root page and the one picked as its own page with Back (the phone's own Back too). The page
header names the view, how many validators are in sync, the residents and the block, and holds
Open the door and Close the door for a reader whose key votes.

## The list

The network first (its chain id, Connected or Not live, the block, the block time,
the motions waiting and an epoch meter), then Validators and Residents with their counts. A
member's row says its key, its state (In sync, N behind, Quiet, or Doesn't propose for a
resident), this node, where it is reached, the newest block it signed as `chain.network` has it,
the path to it as `chain.traffic` has it for every member, and who operates it; this node's row carries a Storage meter
of its disk. On a phone the network's height, block time, epoch and validators in sync come first.
Rows are buttons; on a desktop the one shown reads as toggled.

## The network

Height (with the epoch and when the next starts), Block time (the mean of the window shown's
measured intervals), Transactions per second over that window, and Validators in sync. History
reads lightweight `chain.facts` pages for block intervals, transactions per block and per second.
The window starts with the network's epoch length, includes a predecessor when available, and is
navigable with Older, Newer and Latest; Refresh reconnects and rereads. The page-size wire field is
`u32`; a larger epoch is browsed in representable pages, not silently treated as retained history.
The charts are the design charts Compute draws, on a block-height axis: a value now, the peak (or
the value at the block pointed at), a 0/half/top grid, a dashed cadence line, and a pointer that
picks one block on every chart. The block picked and Previous/Next block give its full timestamp
and measurements. Until the first range is read each chart stands as a faint frame in its place.

The heart by the network's name beats once for each block, its height rolls to the next, and a strip
of the newest 26 intervals slides on by one (`ui/pulse.rs`). Nothing moves between blocks, and an
older window has no strip.

An interval requires consecutive heights, matching ancestry and strictly increasing timestamps.
Missing facts or an unknown interval are not zero throughput and are shaded on the charts; a
measured empty block can have zero throughput.

Finalized-head events refresh node status, validator observations, every member's path, storage, the
latest history window, while this node's pane is open its traffic, and while the network lists a
storage what this node let go of. Historical windows stay put.
A live facts read finishes before a newer head is fetched, keeping the last completed range visible
while updating. Explicit range changes and Refresh cancel that read rather than waiting for it.
Stream failure or completion is explicit. There is no clock subscription or inferred silence
threshold.

When the app connects to another network everything the view holds is made anew except what
`network_changed` (`watch.rs`) names: what is picked, the route, the chain and the names of accounts.
A read of the last network then has nowhere to land, a vote that waits for its second press is gone,
and the votes left of a press are not sent.

The optional `chain.slow_blocks` method reads the connected node's existing slow-block
observations, drawn as phase-stacked columns in the Processing chart. The picked block's timing,
slowest transaction and slowest commit step are listed under the charts. Block age at delivery and
preceding commands are outside processing; proposer/history durations are already within recording
and are not stacked again. Inconsistent phase sums are not drawn as valid stacks. Only slow blocks
are remembered, locally and since the node started; missing records are neither zero processing
nor proof a block was fast, and no overall processing percentiles are inferred. An older host or a
refused range leaves facts-derived history available and shows processing as unavailable.

For a reader whose key votes, the motions that wait (each with Vote) and the scheduled changes
(each with Propose cancel) follow History. A vote that would enact asks first; its outcome shows on
the screen it was pressed on. Web access follows them where the network runs egress, beside the
three ways to the web it does not switch (a service someone registered, a computer an agent works on,
and the server tools in an agent's own setup):

- On where a node serves `http` now (egress `ServingPage`), and one button votes its `Servers` to
  `Nobody`;
- Needs a node where `Servers` names someone and halo offers egress `http`, but no node serves it;
- Off otherwise, an old `Assign` list whose nodes no longer run egress among it. The button votes
  what egress's running code states and halo's row lacks (`hosting_view::row`), then `Servers`
  `Anyone` where it names no one, which replaces such a list. That vote alone turns nothing on where
  halo offers egress no `http`, as on a network founded before egress stated it. Where the running
  code does not state `http` either, there is no button: egress is updated first. Nor is there one
  where that code asks halo for a grant this page cannot name: a press votes for nothing it does not
  say, so this page is updated first.

It is read again when egress writes who serves, when halo's rows or slots move and after a vote. A
press that takes several votes asks once, naming each, and sends them in order. A vote whose answer
never came is in doubt until the last block that could carry it has passed, and is then told as that
block leaves it (`Host::ended`). A role vote shows the operation’s own result, including a refusal even when the vote passed.
A role vote someone opened reads in the words the program filling that role gives its operation
(`program.describe` over the code it runs), never in words this view was built with; one that program
cannot word says only which role it is for. A vote the page itself offers keeps the page's words. A
protocol vote names either the first import and earliest requested block or the old and new versions
and exact activation block. Before a vote,
the row and confirmation show the full founding identity, epoch length, historical
activation heights and both responder assignments. Nodes reads valset `Waiting`, and says it can't read
a motion of a kind it does not know, with no Vote on that row alone.

### Storage

Between Height and History, where the network's `blobs` takes storages (an older one refuses
`Storages`, and there is no block): where the contents of its files are. The rows come from
`Storages` and are read again as they change; the amounts come from `Stowage`, which is the
connected node's own word, so it is asked again at each new head while the network lists a storage,
and never recorded as a read. Another node may have let go of more or less, so what one said goes as
the app connects to the next.

- With no storage it says what one is. A reader whose key votes gets Add storage; another reads that
  the validators' vote adds one. While blocks of a program still read what a storage would take
  (`Readers`), Add storage waits and the program to update first is named.
- With storages: In storage (what this node let go of) and Not moved yet (what it still has), then a
  row for each: Taking files, Has every file, Stopped with its reason, or Giving files back after the
  rule went back to Never. A storage has every file once this node was told so of each one and the
  pass over the files from before the first storage ended (`Stowing::Done`). One storage alone says
  that losing it loses the files. A `List` other validators still vote on shows as a gathering row.
- The rule, Validators delete a file once…, is Never or a number of storages, up to those listed.
  Never asks first, with what this node fetches and the room it has.

Add storage asks any program that offers itself to `blobs` (`Offers`) for its form
(`storage_words`), so a kind someone publishes later shows here with no change to this view. One
press runs the program on the picked node of the reader's, where it does not run yet, sets its
place, waits until the node wrote, read and deleted a file there, and only then votes `List`, and
`Copies` where the rule changes. A place that fails, or a `List` that is refused, says why in the
form; leaving the form then drops every place it had set and stops what it had started. Once `List`
is cast the form is over: the place stays while the votes gather or where no answer tells what became
of it, places tried on another node or kind before it are taken back, and a `Copies` that fails shows
as what the vote did. A place the chain keeps, as the network lists it, is never stopped. A secret
field is sealed to that node's key and never read back: left empty, it stays as it was. A node has
one place of each kind.

A row opens its storage: what it has and lacks, its settings, Change settings and Try again for the
account that set it, and Take out for a voter. Taking one out says how much only it may have (what
this node let go of and no other listed storage was said to have), and lowers the rule where fewer
storages are left, after `Unlist`, so no file is deleted on the word of the one that leaves.

## This node

A `host.route` of `here` opens this pane, as soon as the node's status has landed; any other route
leaves the pick as it is. The app's Settings opens Nodes so, as its This node section.

Disk, Blob store, Program state and Growth, then Storage and Network. Storage reads
`chain.storage`: the filesystem's total, free and available bytes and the workspace's allocated
bytes (physical), the blob store's live, dead and large-blob bytes, and program state's logical keys
and bytes per namespace, paged. The view counts namespaces as it opens, on Refresh and on paging,
and again at the next head where a count was refused or its node changed; every other head observes
the physical figures alone. Growth is the change between this session's
first and newest observations of the same node, and the forecast is labelled as that observed rate;
one observation shows no growth and none is invented. Network reads `chain.traffic` as the view
opens, on Refresh, and at each new head while this pane is open: Peers and Lanes each page on their
own cursor, with the node's blob transfer and HTTP outcome counts under Lanes. Out and In beside a
peer are its payload across every lane, as its own page has them. It asks for no service rows: halos send
egress, so a node has none to count. Counts are cumulative since the node started. A peer's
connection path is shown apart from its newest signed height, so signature lag is not read as lost
connectivity. A host or node without either method shows it as unreported, not zero.

## Another member

What the connected node hears of it: the newest block it signed and how far under the tip, the
path to it, and the payload out and in across its lanes, with a note that a node reports its disk and
history only to a client connected to it. A voter's Promote, Demote and Remove for that member are
here.

`chain.traffic` cannot be asked for one peer, so `peers.rs` reads its peers to the last page at every
head, for the paths the list shows, and its lanes to the last page as the view opens and while any
member's pane is open, for the sums. Neither depends on the page the table shows.

## What draws again

Each thing read of the node is an entity that asks for itself and is heard by the parts that read it,
so an answer draws those parts and one that moves nothing they show draws none:

| Read | Entity | Drawn by |
| --- | --- | --- |
| Status and the members' votes, each head | `Tip` | the list, the network's figures, a member's pane |
| The blocks of the window, each head it follows the tip | `History` | the figures, the strip, the charts |
| Every member's path and payload, each head | `Peers` | the list, a member's pane, the table's Out and In |
| The table's page, each head while its pane is open | `Traffic` | the table |
| Disk and state, each head | `Storage` | this node's pane, a storage's page by the room left, and this node's row by the whole percent |
| What this node let go of, each head while the network lists a storage | `Stowed` | the Storage block and its pages |
| Members, names, motions, the storages, the roster and web access, when their programs write | the root | every part |

In the list a row is drawn again only when its own words move. An older window of blocks reads nothing
at a head and rests, and so does the vote while no change is scheduled. The page's header, which says
the block, is drawn with every frame.
