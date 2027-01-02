# json-render

[json-render](https://json-render.dev) 0.24.0 drawn natively in GPUI, for any view: a model
writes a spec, and the view draws it with the design kit on the desktop and the phone, light
and dark, filling it in as the spec streams.

## The spec

A spec is json-render's flat tree: `root` names an element, `elements` holds each by key
(`type`, `props`, `children`, `visible`, `on`, `repeat`, `watch`), and `state` seeds the state
model. `Hydrator::feed` reads it from:

- SpecStream: JSONL RFC 6902 patches (`{"op":"add","path":"/elements/a","value":{..}}`), one per
  line. Each time the source grows, only the lines not yet applied are applied; a last line cut
  off mid-stream waits for its newline, unless it already reads whole.
- A whole JSON spec, read as far as it has come while it streams: an open string is closed where
  it stops, anything after the last whole value waits.
- The nested tree a model may write (`children` holding elements), made flat as json-render's
  `nestedToFlat` does.

A message, a document or a page carries a spec in a fenced block whose language is `json-render`
(`FENCE`), the one name a tool, a description or a refusal gives it. `is_fence` also reads the
earlier name `spec`, json-render's own inline fence, so a post or a page written under it still
draws. The words that say why one does not read call it the JSON, since to a person a spec is a
document. A file whose name ends in `.spec.json` is one spec (or its SpecStream), which Files draws
as its screen (`Preview::Spec` in the view SDK's `file_preview`).

The spec, its reading and the catalog are `crates/lib/screens/json-render-spec`, which draws nothing and
needs no GPUI, so a program judges a spec by the reading a view draws it with; this crate
re-exports them. `read_whole` reads a spec text that is done arriving: a whole JSON spec, or
SpecStream patches every line of which applies, and otherwise says why it does not read. `check`
gives each `Issue` the catalog finds in a whole spec, or the one saying why it does not read. `judge`
gives these and, by the interface of each program a spec asks, what is wrong with its questions: it is
what a program that takes a spec from an author calls (harness for a post, tables for a screen).

## What it asks

`queries`, a member of ours beside `state`, makes a spec show present values. Each names, by the
state path its answer stands at, a program and one of its queries:

```json
{"queries": {"/rows": {
  "program": "ducktape-industries/task",
  "query": {"newest_in_status": {"status": "active", "page": {"limit": 20}}},
  "at": "/tasks/items",
  "each": [{"$item": "title"}, {"$item": "now"}]
}}}
```

- `query` is written as harness's `network_query` takes it. `"$me"` in it is the reader's own account
  number, and `"$today"` the date where they are, like 2026-12-31: a program knows only UTC's. A screen
  that says it hears the chain's time and asks again as the day turns; no other does. The question is asked as the reader, by the program's own schema
  (`view::schema::ask`), so each reader sees what they may read. Drawing a spec only reads.
- `at` is a JSON Pointer to the part of the reply taken, the whole reply unless given; `each`, for a
  list, is what each item becomes, from `$item`, `$index` and any directive over them. It reads no
  state.
- Elements read the answer as they read any state: `{"$state": "/rows"}`, a `repeat`, a template.

`misfit` judges a question by its program's schema: its query, its `at`, the fields its `each` takes
and every part of the answer an element or a repeated row reads. The post tool refuses a misfit where
it is written, and a view that draws one says it under the screen.

What `state` holds at a question's path is what its author wrote there, drawn until the answer comes
and by a view older than `queries`: a list of what `each` makes, where there is one. It is as public
as the text around it, so it is optional, and a question that says `$me` has none, since it would be
one account's own.

A place with nothing written waits (`…`), or stands as `–` once it is known not to be answered. What
names an element (`PropKind::Name`: a title, a control's label) says so in words instead, `Not read
yet` or `Not read`, since a screen reader hears nothing in a mark. A control has nothing picked or
typed until then (`PropKind::Held`), and an icon, whose name is no word to read, is left out.

A question stands on the reader's node (`Context::keep`) for as long as some place draws the screen
(`view::while_drawn`), so a value moves as the program's rows do, with no button and no clock. A
screen drawn nowhere asks nothing. Another reader's session starts every screen over.

One line under the screen says how it stands: `Live` once a node has given every answer, `As last
read` where an answer is only remembered (the view has started again, or the node was away) and no
node has given it since, `As written` with the date where the place it stands in knows it
(`Setting::written`), `Not visible to you`, `Not read yet` or `Not read`; where its questions stand
differently, `Live in part` and what is not live, by title, with the reason. A reader who may not
read a question sees `Not visible to you` in its place, never the number its author wrote.

### What leaves a screen that asks

Nothing an answer says may leave by the screen, or its author could read what only its reader may:
an address, an op, even whether a link is there. So it is settled by the spec alone
(`json-render-spec`'s `flow`), never by an answer. The paths `queries` names are sealed. An element
that reads a sealed path, in what it draws or in an op it would send, and all under it, opens no link
and sends no op (`Spec::withheld`). What an action writes is sealed where the action reads a sealed
path, is set off by a `watch` on one, stands in such an element or validates a form with such a
field, and so on until nothing more is sealed. An action may name a field of its row as the place it
writes (`{"$item": "field"}`, `pointer::row_field`); any other place that is worked out may be
anywhere, so writing it seals the whole state. `check` refuses a link or an op that would never go
out, so it is said where it is written. A link beside what reads an answer opens as ever.

- What a reader wrote and heard on a screen stands on through an edit of its text only where the new
  text keeps in all that the old one did (`Withheld::covers`). Otherwise the screen starts over.
- Whether the screen has room to draw is judged over what no answer may have reached
  (`Withheld::open`). Where the answers are what goes past it, only the elements that read them give
  way to the reason.
- What an answer may have set off waits for approval on a card of its own (`Surface::pending`), so
  it never takes the place of an op that no answer can reach.

## What it does

- Props resolve `$state`, `$bindState`, `$bindItem`, `$item`, `$index`, `$cond`/`$then`/`$else`,
  `$template`, and the directives `@json-render/directives` ships. Each directive resolves its
  inputs first, so directives nest inside-out over `$state` and over each other:
  - `$format`: `currency` (`currency`, USD unless named), `number` (`notation: "compact"` writes
    1.2M), `percent` and `date` (M/D/YYYY from an ISO date, an ISO date-time with its offset or
    epoch milliseconds, in UTC; a day that does not exist writes the value as given), as Intl
    writes them in en-US. `style: "medium"` writes a day the reader's way, "28 Aug 2026". `style: "relative"` writes "3h ago", "1d from now" or "just now"
    against the spec's `now` (epoch milliseconds); a view reads no clock, so without `now` it
    writes the date. `locale` and `options` are Intl's and are not read.
  - `$math`: `add`, `subtract`, `multiply`, `divide`, `mod`, `min`, `max`, `round`, `floor`,
    `ceil`, `abs` over `a` and `b` (a unary one reads `a`); values read as JavaScript's
    `Number` does (`true` is 1, a non-number 0), dividing by 0 gives 0, and an unknown operation
    gives `a`.
  - `$concat` (a list, each resolved and joined), `$count` (an array's length, or a string's in
    UTF-16 units as JavaScript counts it, else 0), `$truncate` (`length`, 100 unless given,
    counted in code points with `suffix` inside it, `...` unless given; a length of 0 or less
    gives ""), `$pluralize` (`one`, `other`, and `zero` when given: "3 items", "1 item",
    "no items") and `$join` (`separator`, `, ` unless given; a value that is not a list is
    written as it is).
  - `$t`: no host gives a message table, so the key is the text, its `{{param}}`s filled
    literally from `params`.

  `$computed` calls a function its host registers; no host registers one, so it resolves to
  null.
- `visible` takes the documented forms: `$state`/`$item`/`$index`, or `$value` (any dynamic
  value, directives included), with `eq`, `neq`, `gt`, `gte`, `lt`, `lte`, `not`, whose operands
  are any dynamic value; an array (all), `$and`, `$or`, `true`/`false`.
- `repeat` draws the children once per item of a state array.
- A spec draws at most as many elements, each repeated row counted, as its text has bytes and its
  state has values, nested at most 128 deep: one that asks for more, through children several
  elements share or repeats inside repeats, draws as that problem instead (`overrun`), and
  `check` says so before it is posted. A stream's patches build no more than its text has room for.
- Actions: `setState`, `pushState` (`$id`, `clearStatePath`), `removeState`, `validateForm`, and
  `op`, which sends a program op (`{"program": "chat", "op": {..}}`). An `op`, and any action
  with `confirm`, waits on an approval card in the drawn spec until the reader approves it; the
  host view sends an approved op through `Hooks::submit`. The actions listed after one that waits
  run once it is approved. Each `watch` that fires runs its own list, so one that waits holds back
  no other. The card says what the op does in the words of the program it goes to (the
  `confirming` trait). Where those say all of it, they stand alone, since a reader knows no program by
  its name here; else the card names the program and adds what the op holds (`program.describe`), and
  where nothing puts it into words the op stands there as written. Behind What is sent are the program
  and the op as written. A title and a message are the spec writer's, so they never
  stand for either. `onSuccess` and `onError` take a step or an ordered list of steps, each a `set` (state
  writes) or an action: a built-in action's `onSuccess` runs right after it, and an `op`'s
  `onSuccess` or `onError` once it is known how it ended (`Surface::ended`).
  An `op` settles by what it sends (its program and resolved op), not by where its button sits:
  a button whose press would send it shows Sending… from its approval until it is known how it
  ended, the loading circle turning, then Approved if it ran, and Cancelled once cancelled or
  rejected, instead of offering it again. Only an op known not to have run (refused, never sent, or
  sent and taken by no block) is offered again. One of which nobody can say whether it ran shows Not
  confirmed, runs neither follow-up and is not offered again, since a second press might run it
  twice. Where the place it stands in asks its reader (`Setting::asks_its_reader`), as a message does,
  such a button sits at the right with a Reject beside it, which settles the op Cancelled without
  asking (`Surface::reject`). A page and a file ask nobody: there it stands alone, and a cancelled
  card and an op that ran offer it again, so that a button that turns something on can be pressed
  again once it was turned off. Sent stands beside the one that ran last, until another op is sent or
  the page is opened anew. What the op changed is for the page to show, by a query beside the button.
- `watch` runs its actions when a watched state path changes.
- Form checks: json-render's built-in check functions, shown under a field once it is touched
  (on change, or for `blur` fields on Enter or `validateForm`); `email` and `url` ignore the
  whitespace around a value.
- `validate` checks a spec against the catalog: questions that do not read, unknown components,
  missing or mistyped props,
  unknown actions (those an `onSuccess` or `onError` step runs too), a missing root, and
  children that are not elements. A complete spec draws an element with problems as its
  problems.

## Sending ops

`Surfaces::draw` draws a spec whose approved ops are sent as the reader: `send.rs` reads the
program's interface from its live code's schema (`view::schema`) and writes the op by it, first to
ask what it does for the card (`view::described`, `Hooks::describe`), and once it is approved to send
it with `NamedSubmit`, wait one in doubt out (`Host::ended`) and have the screen say how it ended.
`Surfaces::keep_at(key, cx)` keeps what became of a reader's ops in the view's store on this device,
under a key of that reader's own, from the moment each is approved, and reads back what is there, so
a settled op stays so and one whose view closed before its answer came back is Not confirmed; another
key starts over. The store is plain
bytes and a view's key for a screen may name a private place (a sealed file's path), so what is kept
of an op is its mark (`settled.rs`): one digest of the screen's key and the op it would send, which
knows the op again and holds no word of either. Someone who holds the disk can still check a guess of
both against it. A view that draws with `render` and `Hooks::default()` sends nothing, and its card
says so.

What the reader approves on the screen the app may still ask them about on a card of its own. Of one
they decline there the screen says nothing, and offers it again.

## Standing in a view

A `Stance` says how a screen stands in what draws it. `Boxed`, the one `Surfaces::draw` takes, puts
each card in a box of its own. `Ruled` stands the whole screen between two rules (`design::ruled`) as
wide as the words round it and on no ground, for a message that takes the whole width of its pane. A
`Card` there has no box, wherever it stands, and its title and description share a line where both fit; a
`Table`'s columns share its width by their longest words; what else has a box keeps its line alone. A
`BarGraph`'s bars are all of one tone, quieter than the words, and a lying one's thin; a `Metric`'s
label is a caption. A `gap` counts twice, since space alone holds apart what boxes did.
`Surfaces::draw_as` takes a `Setting`: the stance, when the spec's text was written, in
milliseconds, where the place it stands in knows, and whether that place asks its reader.

## The catalog

`CATALOG` is `@json-render/shadcn/catalog` at 0.24.0, all 36 components with their props and
events, plus the json-render.dev playground's `Metric`, `Icon`, `Rating`, `BarGraph` and
`LineGraph` (apps/web/lib/render), and `DonutGraph` and `HeatMap` of our own. `EXTENDED` names the
components whose props are more than upstream's: `BarGraph` takes `direction`, and in a record `said`,
the words its value is written in ("$912,300" of 912300), `LineGraph` takes
`series`, and `Table` takes `bars` and `accounts`. Whatever teaches a model the catalog says their
props in full (`Component::signature`), since json-render's own documents don't. Each draws through `view::design` with the defaults and value
shapes upstream's components use: a multiple `ToggleGroup` holds `"a,b"`, an unbound `Radio`
starts on its first option, a `Link` opens only an address core's `sanitizeUrl` admits (`url.rs`,
with `duck` beside http, https, mailto and tel; an email address leads to `mailto:` and itself, without the
subject and words it brings, since the app opens only an empty letter) and looks as a link in the text around the
screen does. `Metric` keeps its own `statePath`, `format` and
`detail` beside upstream's `prefix`, `suffix`, `change` and `changeType`. `Icon` takes Lucide's
PascalCase name and draws the app's Lucide file of that name. A `Rating` draws at most 10 stars
whatever its `max`, so a number in a spec never sets how many elements a reader's view builds.
A `Spinner` turns and a `Skeleton` pulses with the design kit's own marks
(`design::spinner_sized`, `design::pulses`), so a wait a spec draws looks like any other.

A chart (`draw/charts.rs`) draws itself once, the first time its screen shows it: bars grow in
turn, shares go round, lines are drawn from the left, cells fill in along the diagonal. Shown again
after it left the screen, it stands (`Surface::plays`). When its data changes it goes from the value
it shows to the new one. While its data has not come it holds its place as a faint frame, and the
data fades in there, so nothing under it moves. The frame breathes only while the spec is still
being written: a whole spec whose chart is bound to state that is never filled would otherwise move
for good. Every bar has square corners, whichever way it grows.

A chart says its numbers. A bar has its own beside it and a share its percent. A `HeatMap` shows one in
each cell where it has at most 12 columns and the cells have the room: either all of them show or none
does, and since a view does not know its width, the layout alone decides (`draw/charts.rs`, `heat`). The
shades under numbers go only as deep as the foreground still reads on. A value that is no number leaves
its cell empty and its point off the line. Nothing is marked while nobody's hand is on a chart, since a
mark that stands reads as a cursor that got stuck. A heat map and a `LineGraph` are read a point at a
time instead, as the kit's own charts are (`Draw::under_a_hand`): one line over the plot says the value
and the place of the point under a pointer, the keys or a finger, and at rest the highest and where it
stands, or in how many places where several are as high. That line always has its room, so nothing moves,
and the point has its frame or its rule only while the hand is there. Which point that is stands on the
surface, one for a whole screen (`Surface::pointed`). It is let go as the pointer or the keys leave, and
when the chart comes back after it was off the screen.

A `Table`'s `bars` gives the numbers behind a column, one a row under its label
(`{"Hours": [61, 48.5]}`), and that column's cells stand on bars. The cells stay the words the spec
writes (`61h`, `1.2M`): no number is read back out of them, so a shortened or mixed unit neither
draws nor orders wrong. Pressing a head orders the rows by it, numbers from the most, words from the
first, and the other way round when pressed again; a row with no number comes last either way. The
order is the reader's own and stays on the surface. A table without `bars` keeps the order the spec
gives and its heads are words, and with more columns than its room gives a readable width
(`design::least_column`) it slides sideways, in either stance.

A record of a lying `BarGraph` may name an `account`, and a `Table` an account for each of its rows
(`accounts`): that account's face leads the bar or the row. The words of a label name nobody, so no
face is guessed from them. The surface asks the view's own accounts for each one named the first
time a chart draws it, and draws its screens again as the name and the picture come: a
view that keeps `Surfaces` hands it `accounts.faces()` with `wear` each time its accounts move, from
`Accounts::follow_then`, and declares what faces are read with (`crates/sdk/view`'s README, `faces`).

A component the catalog does not know draws as what it holds in words (its title and its data's
labels and values) and says it needs a newer version of the screen, because the spec may have been
written for one. A program that takes a spec from an author checks it with `judge`, which refuses the
same component by name, so a misspelt one is still caught where it is written.

An `Avatar` draws the first letter of its `name`: words a spec writes name no account, so nobody's
face is drawn for them (`design::initialed`).

What a view cannot do is left out rather than faked: `Image` and `Avatar` draw no picture from a
`src` URL (a view draws held bytes or network blobs only), a `Carousel` scrolls instead of showing
arrows, and a `Link`'s `target` opens the same way as any link.

A `Grid` has as many columns as its `columns` asks for where the pane has room for them, and fewer
where it has not: each is at least 140 px wide, and 280 px where the grid holds a chart, a table or a
carousel, however deep. It goes by the pane the screen is drawn in, not by the box the grid stands in.
A column of a `Table` whose every cell is an amount (`$912,300`, `12%`) stands at the right, so that
its digits are over each other.

## By ear and by keys

A screen says the same to someone who hears it or has only the keys as to someone who sees it.

- **What the eye reads off a shape is in words.** The name of a chart reads its title
  and every value (`read_out`), that of a heat map the highest and where each row has its own. A heat map
  and a line graph are one Tab stop whose arrows, Home and End go over the points, each of which says its
  place and its value, and Escape lets go. The other charts are one picture each. A cell of a
  `Table` says its column's name before its words (`under_its_head`), since the head above it is only
  seen. An `Alert` says its kind, a `Metric`'s change whether it went up or down, a `Rating` how many
  of how many.
- **Nothing on a screen is live where it stands.** A screen stands in a message from long ago and
  comes back each time that message is scrolled to, and a live line would be spoken again each time.
  What came of a press (`Effect::Say`, `Surface::tell`) and an alert that came while the screen stood
  are told once from one place at its root (`Surface::told`).
- **What a press opens away from it takes the keys**: an approval card, a dialog
  (`Surface::waits_for_its_reader`). A button that asks for approval says `aria_expanded` while its
  own question stands under the screen. The app follows that opening into sight as the program's
  words arrive, without treating a longer screen alone as a press. An option taken gives the keys
  back to the trigger it hangs from.
  One screen may stand in several places at once, and a name two elements share takes no keys: a view
  that draws it so names each place (`Setting::place`), and what takes the keys is named by it.
- A `Slider` turns by a screen reader's own keys as well as by its two buttons.

## Layout

A component that holds others or takes input spans the column it sits in: `Card`, `Stack`,
`Grid`, `Tabs`, `Accordion`, `Collapsible`, `Dialog`, `Drawer`, `Carousel`, `Table`, `Alert`,
`Progress`, a horizontal `Separator`, a `Skeleton` with no width, `Input`, `Textarea`, `Select`,
`Radio`, `Slider`, `BarGraph`, `DonutGraph`, `LineGraph` and `HeatMap`. Anything else (a button, a
badge, a checkbox, a switch, text) is as wide as it reads. A horizontal `Stack` spans its column too and wraps what no longer fits. Inside it,
the components that span a column share the room its other children leave
(`Draw::fills_its_parent` names them), so a field beside a button takes the rest of the row, and
a checkbox, a badge and a button spread as `justify` says. Nothing takes a share of a row's
width, because the row's width is still being measured. A checkbox draws its label inside its
press target (`design::checkbox`); a switch draws its pill with the label beside it.

Words never run past the row they sit in. The layout engine takes the narrowest a run of words
can be as its whole unwrapped line, so every row cell that holds words may narrow below that line.
Inside a component, the words beside something take the room it leaves: an alert's title and
message beside its icon, a collapsible's or an accordion's title beside its chevron, a dialog's
heading beside its close button, a switch's label, a radio option and a spinner's label. In a
horizontal `Stack`, a `Text`, `Heading`, `Metric`, `Spinner`, `Tooltip`, `Checkbox` or `Switch`
(`NARROWS_TO_ITS_ROW` names them) keeps its own width while it fits, and once it doesn't it wraps,
or a checkbox's label cuts short; a graph's labels cut short too. `cell_that_wraps` and
`cell_taking_the_room_left` are the two cells every row of the renderer uses for this.

## Drawing one

A view keeps a `Surfaces` (a handle; `#[serde(skip)]` in its snapshot) and draws a spec with

```rust
self.surfaces.draw(&key, &source, &ladder, &theme, cx)
```

where `source` is the spec text so far. A view makes them with `Surfaces::new(cx)` first in its
`attach`, and lists `Capability::Program`, `Host`, `Chain` and `Blob`, by which its screens ask, and
`Store`, which keeps what a press already sent: a view without it offers that again once it is opened
anew. The `Default` ones ask nothing. A view that draws a spec at all lists `Capability::Host`: a card or a
dialog that comes of a press takes the keys, and the host moves them. A `Surface` is an entity, one
per key: it keeps the state model, what is open and typed and the actions waiting for approval, and
notifies when one of them moves, so whatever drew it draws again, a row a view keeps too. A screen
left behind keeps what its reader filled in. Drawing one only reads: the source is read, and laid
under what the reader wrote, once for as far as it goes. `Surfaces::unread` says why a source draws
no screen (it names no root, say, or does not read whole), and a view that draws such a source
without asking shows the same words in the screen's place. A view that draws fenced blocks takes
both through [`fence-view`](../fence-view/README.md), which stands a spec that does not read as its
code. Only the host knows whether more of the text is coming, so it is the host that marks that
wait: a drawn spec never says it is still drawing.
