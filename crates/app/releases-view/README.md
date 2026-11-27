# releases-view

The Releases view (J-803): what went live on the network a day at a time, and what it took.
It is a view-only roster entry (`ducktape-industries/releases`), drawn to eddy's board
(`/shared/design/releases.html`): desktop under a pointer, stacked pages under a finger.

- **What it counts:** what actually went live. Program changes the programs role took in
  (`programs` `Landed`), app releases forge tagged in the `app` repository
  (`refs/tags/release/<channel>/<sequence>`, the sequence the release commit's time) and
  command line releases (`core`'s `release-ducktape.toml` runs by hand whose `#mirror` check
  passed, at the block it passed).
- **Its words:** each release's #release post (the `release` room): the newest post that
  names its block or its sequence. The post's first sentence is the row's title, the rest its
  words, and the detail links to the post. A release no post names reads as what it was
  (`chat updated`, `App nightly 1793440214`).
- **Tokens:** a release's job is the room the posting conversation is bound to (harness
  `PostFacts`, `ThreadPlaces`); what it took is every conversation bound there and in the
  review rooms of the job's changes (`forge-chat` `Mirrored`), from harness
  `ChannelTallies`: new tokens (in, out, cache writes) apart from cache reads, split by agent.
  Releases of one job share its total, and the detail says so. A day's tokens count each job
  once.
- **Rolled back:** a program change whose code is the code the change before it replaced
  rolls that one back.
- **Figures:** today (against yesterday), the window (a day's average and best), rolled back
  (share of releases), tokens today, tokens per release over the window, and the biggest
  release today.
- **Charts:** releases per day by kind and tokens per day, for 7, 30 or 90 days; pressing a
  day picks it. The day's releases are a table (time, what, kind, live at, tokens with its
  share of the day, state) filtered by kind; the picked release stays open beside it with how
  it went live, what it took and its details.
- **Re-reads:** when programs writes, when the release room gets a post (a block of conversations, then
  the room's newest root), when the range changes, and when the view comes back on screen.
