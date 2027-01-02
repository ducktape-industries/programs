# setting-view

One setting that a program keeps for the whole network and the validators' vote changes, as a screen of that program's own:
where egress lets agents open web pages (crates/app/egress/view), whose updates release takes (crates/app/release/view),
and where blobs keeps what files hold (crates/system/blobs/storage-view). **About this workspace** (crates/system/valset/network-view) frames the
first two, and knows neither program: it asks `programs` which one fills the role a setting is of, so another program in
that role brings its own screen.

A screen implements `Keeps`: what it holds of itself, and how it reads it. The crate does the rest.

- It reads the votes that are open and whom one started here asks (vote-view `open::read`, `Voters::read`), and all of it
  again for another reader or on another network.
- `asks` has each validator's person asked (the validators' role's `Propose`), since no press here is a vote. `act` sends
  anything else, `sends` an op of a role. Either turns the press alone until the page has read what came of it, so the vote
  it started stands in its place and it can't be pressed twice. What the reader declines on the app's card leaves the page
  as it stood. `run` is for work of several steps (crates/system/blobs/storage-view): the page hears itself what each came to, and
  says so by `came`.
- `ui::screen` draws the sections under the setting's title, or in a frame alone and at their own height, since the screen
  that frames them names the setting already. `ui::page` draws a page the setting opens in its place, with the way back.
  What a screen with links of its own says over the content of either, such as that one opened nothing, is
  `Keeps::over_content`.

A page among a view's others, as the one of Computers on where a device meets the network (crates/system/halo/node-view), hears
itself who reads. It keeps the `Setting::of` them, calls `read_votes` as it opens, and lays the pieces out itself:
`ui::on` for what each is drawn from, `ui::press` with `ui::starts` for a vote to start, `ui::stands` for an open one
and `ui::problems` for what a press came to.

`testing::Votes`, behind the feature `testing`, is a network of votes for the tests of such a screen: who agreed to
what, and what passes.
