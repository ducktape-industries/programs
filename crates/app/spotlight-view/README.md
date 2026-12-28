# spotlight-view

How the app's search window (Spotlight, ⌘K) lays out what was found and whom a person can ask, until
they pick another view for it. The app carries this one, built from here, so the window opens with
no network; a network can list it too (`ducktape-industries/spotlight`), and whoever picks it there
takes that network's newer versions without a new app.

The app and the networks' own finders decide what is found (`spotlight.found`, view-wire README,
"The person's search window"). This view decides the order (`src/order.rs`):

- Nothing typed: the ten rows the person ran last, the latest first, under "Recent", and the rest
  under "All" as their finders listed them. Someone who ran none yet sees them all with no heading.
- Something typed: an app of the network in front first, then the better fit (`words::Fit`) of its
  title or of its other name (`SpotlightRow::also`), then what they ran more often, then more lately,
  then as their finders listed them, the networks' rows and the app's own taking turns, a network's
  first. The app's own are few and called by what they do or by what else a person may say, so any
  word of one's name fits as its first and a word of its caption as a word of a name
  (`Fit::of_the_apps_own`): much a network holds buries no setting.
- What was found under a heading, such as Messages, follows under that heading, every network's
  together, in the order they were found.
- Nothing found: that nothing matches is said of a text once every network answered it, and stands
  with that text while the next one is searched for, so it does not come and go with each letter.

In Ask (`spotlight.ask`, `src/ask.rs`) the app names whom the question goes to and keeps what is typed.
This view says under that where the question stands, and while the person picks an agent it lists them
under the name of their network, in the order each network gives, or says why there is none.

Settings › Spotlight shows a view's `DESCRIPTION` under its name, in the reader's language, and it is all a
person has to choose by. So it says what they get by picking this one, and never where it is from or how it
is updated, which the app says.

To make another Spotlight, start from this crate: a view that declares `Capability::Spotlight` and
nothing else, says in its `DESCRIPTION` what a person gets by picking it, follows `WatchSpotlightFound` and, once `Host::hosted` lists it, `WatchSpotlightAsk`, and
places each row with `spotlight_row`. An app from before that kind draws asking itself, and a view that
follows it there without looking tells the person that their app is old. One that leaves asking out
still works: the app then lays asking out with this one.
