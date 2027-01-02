# Writing a view

A view is a wasm32 cdylib on `view`. It builds a widget tree the host
lays out and draws, hears meaning-level events back, and asks the host for
data through a fixed table of methods. This page is the whole surface.

Read `crates/sdk/example-view/src/lib.rs` first: one file, the smallest view
that uses every core feature once (a stream followed, a listing read, a
bound field, a write, a refusal shown, a restore), with a comment on every
piece and its tests under it. It is built and tested with the workspace and
ships in no network. This page is what that file leans on.

How a screen is laid out, which of all these parts a first version takes and
what goes wrong is `DESIGN.md` beside this page, and it comes before this one.

## Depending on it

A view crate outside this repository, with this repository checked out
beside it as `programs`, has this `Cargo.toml`:

```toml
[package]
name = "hello-view"
version = "0.1.0"
edition = "2024"

[lib]
crate-type = ["cdylib"]

[dependencies]
view = { path = "../programs/crates/sdk/view" }
serde = { version = "1", features = ["derive"] }
```

No `[patch]` is needed: the SDK's gpui types (`crates/vendor/view-gpui`) and
`rmp-serde` (`crates/vendor/rmp-serde`) come in by path. A view inside the
workspace writes `view.workspace = true`.

The smallest view, `src/lib.rs`:

```rust
use view::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
struct Hello;

impl View for Hello {
    const NAME: &'static str = "hello";
}

impl Render for Hello {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().child("hello")
    }
}

export_view!(Hello);
```

`prelude` is every SDK name a view file writes, in one import: gpui's names
(`Render`, `Window`, `Context`, `IntoElement`, `div`, ...), the view's own
(`View`, `Loadable`, `Task`, `Host`, `Error`, `TextField`, `Theme`,
`export_view!`), the `design` module, and the `methods` module whole
(`HostSession`, `Changes`, `Submit`, `Capability`, `Session`, ...). A
program's types come from its contract crate, never the program's own, and an
explicit import wins over the glob (`use forge_contract::Query;`). `View` asks for `Default`, `Serialize`
and `Deserialize`, which is why `serde` is a dependency. It builds with
`cargo build --target wasm32-unknown-unknown`. `crate-type = ["cdylib"]` is
all a view needs: no crate links a view as a library, and its unit tests
run without `rlib`.

## What a view is made of

What views write most, counted over six of this repository's. Start
with these; the rest of this page is reference.

| A view writes | Views | What it is |
|---|---|---|
| `impl View`: `NAME`, `CAPABILITIES`, `attach` | 6/6 | What the host reads before the view runs, and where what it follows starts ("The `View` trait"). |
| `cx.follow::<D>(request, \|view, item, cx\| ..).detach()` | 6/6 | A host stream: the session, a program's blocks, the clock. One call a stream, in `attach`. |
| `cx.log_refused(what, &refusal)` | 6/6 | A refusal nothing on screen waits for, to the host's log under the view's `NAME`. It asks `host.log`, so the view declares `Capability::Host`. |
| `Loadable<T>`; `cx.load(self, work, \|view\| &mut view.slot)` | 6/6; 5/6 | An answer and its states, and the read that fills it. |
| `Reread<T>`; `cx.reread(self, \|view\| &mut view.slot, \|view, reading\| work, Self::read)` | most | A `Loadable` that keeps itself current: every question `work` asks of `reading.host()` stands, and when an answer moves the work runs again ("What changed"). A value shown stays when its read again is refused (`slot.refused()` holds the refusal until a read lands, or a person asks for one). `cx.reread_then(.., then)` runs `then` each time an answer lands; `cx.reread_showing(.., shows, ..)` draws only what `shows` says moved, and `cx.reread_showing_then` does both. |
| `cx.stand(self, \|view\| &mut view.slot, ask, \|reply\| shown, then)` | most | A `Reread` on one question, called as often as the view likes: the question it holds is not asked again, and another takes its place. |
| `cx.land(work, \|view, answer, cx\| ..)` | 6/6 | The answer to your own closure: a write, or a read that does more than fill a slot. |
| `host.query(ask)`, `host.query_all(\|page\| ask)` | 5/6 | A typed question to a program: one page, or the listing whole. |
| `host.query_where_known(ask)`, `host.query_all_where_known(\|page\| ask)` | some | The same of a question the view does without: `None` where the program that runs is from before it. |
| `host.query_where_offered(ask)`, `host.query_all_where_offered(\|page\| ask)` | some | The same of a question that belongs to a feature of a role: `None` where the program that fills the role leaves it out. |
| `cx.notify()` | 6/6 | The view decides when it renders ("When a view renders"). |
| `cx.listener(\|view, event, window, cx\| ..)` | 6/6 | A method of the view as a handler: a press (`&ClickEvent`), Enter in a field (`&()`), a key. gpui's. |
| `let theme = *cx.global::<Theme>();` | 6/6 | The host's colors, light or dark: gpui's `cx.theme()`. The first line of a render; `design`'s functions take `&theme`. |
| `theme.on_any_ground()` | 1/6 | The same colours for what stands on something other than the page. A line, a raised fill or `accent_soft` is a wash: the same as ever on the page, and as far off a row that lights under the pointer, where the plain ones are lost. `blend` keeps the alpha of the colour under it, so mix on `theme.background.blend(wash)`, never on the wash. |
| `design::space`, `design::size`, `design::text` | 6/6 | The spacing, control and type tokens every screen is laid out in. A gap or an inset names its step (`.gap(design::space::SM)`): `gap_2`, `px_5` and the rest of gpui's steps in rems are not in a view's `Styled`, so there is one scale. |
| `design::empty_state(id, glyph, title, detail, &ladder, &theme)` | 6/6 | What a list says when it has no rows; under a finger the Expo kit's, the Lucide `glyph` over the words. |
| `design::empty_scene(id, scene, title, detail, &ladder, &theme)` | 3/6 | The same words under a small scene of `scene-view`'s, for a screen a person meets empty: a room nobody spoke in, a list of tasks, a folder. A filter that found nothing, a failure and a small pane keep `empty_state`. |
| `design::coming(id, label, &ladder, &theme)`, then what comes, from its top down: `.head(lead)`, `.rows(lead, many)`, `.names(lead, many)`, `.said(many)`, `.facts(many)`, and `.build()` | 6/6 | What stands where a read has not landed: the shapes of what comes, laid out as the kit lays that out, so nothing moves as it lands. For the first read that fills a pane, finish with `.pane()` instead of `.build()`. The progress indicator shows `label` above the shapes until the content arrives. Its words stay still and a screen reader hears them once. For part of a page, `.build()` names the read for a screen reader alone: the sweep refuses a busy group or status that draws words (`BusyWords`). A value not read yet is `None` where the view asks for it, never an empty text, so that what draws it can tell a wait from nothing. `lead` is `placeholder::Lead::{Nothing, Icon, Face}`, a list with its page to itself asks for `placeholder::PAGE` rows and one within a page for `placeholder::ROWS`, and rows fade towards the last, since nobody knows how many come. `.inset()` in a box that has its own room at the sides, as a `design::section`. The shapes pulse while they stand and are unseen for the first 200 ms (`design::shows_if_it_lasts`), so a read over by then shows none. Where the parts of one place are read apart, `design::comes_whole(id, ground)` covers it with its ground for those 200 ms, so what is read by then stands there at once. Draw it only while the place reads: it says that it is busy, as the shapes do, so the host has it wait with them. |
| `design::placeholder::region(id, label, shapes)` of `placeholder::line(role, width, fill)`, `placeholder::face(face, fill)`, `placeholder::bar(fill)` | 3/6 | For a whole pane use `design::placeholder::pane(id, label, shapes, &theme)`, for part of one use `region`. Both take rows that are the view's own: shapes in the raised tone of their ground, each laid out as what replaces it, a line's `width` a length or a share (`relative`) of the room it stands in. `placeholder::faint(at, many)`, `title_at(at)` and `caption_at(at)` give each row its tone and its widths. |
| `design::reading(id, label, &theme)` | 5/6 | A small wait within what already stands, such as a list's next rows or one line of a page: a circle that turns, and no words beside it. A `design::figure` still read draws its own shape: `.waiting()`, or `.note_to_come(label)` where its note alone is. |
| `design::under_way(id, words, &theme)` | 5/6 | Work the person started, as "Uploading" or "Voting": the same circle with the words, which say what is being done for them. |
| `cx.until_read(frame, which, is_read, \|view, window, cx\| page)` | 1/6 | A place that shows one thing after another: a tab's page, a range's figures, the page of a link. What stands there stays until the one `which` names now is read, then gives way in one swap ("Keeping a subtree"). |
| `design::badge(..)` | 6/6 | A small labelled state: "agent", "suspended". |
| `design::Qr::of(text)`, then `.drawn(id, label, within)` | 1/6 | A text as a QR code a phone's camera reads: dark on a white plate in either theme, its modules whole pixels, as large as fits `within`. Make it once, beside the text, and keep it: a render only draws it. Capitals and figures after a link's `#` take a smaller code than small letters do. None where the text is longer than a code holds. |
| `design::refused(name, message, &ladder, &theme, retry)` | 5/6 | A refused read: the reason beside circle-x and Try again, under the ids `<name>-refused` and `<name>-retry`. |
| `design::refused_again(name, message, &ladder, &theme)` | 2/6 | The same while the press on Try again reads: the reason stands and a circle turns in the control's place. For a refusal with other things under it, which would jump up and back with a wait drawn in its place. `slot.unread()` holds the refusal and `slot.is_tried()` says so, until the read lands. |
| `design::composite(..)` | 5/6 | A group one Tab stop holds and the arrows move in: a tab bar, a list of rows. Its items are made with `composite.items()` (`Items::item`, `Items::cell`, or `Items::placed` over an element that already took its click from `Items::click`, as a `design::tab` does): where it presses, a click and Enter or Space reach its one `on_press`; where it only moves (a tab list, a radio group), a click and the arrows reach its one `on_move`. A row that `CarriedRows` keeps, or `cx.memo` without `items.kept(index)` in its key, holds no index and says no place, since the list moves on without it: it is made with `design::item`, takes a click of its own and gives what it stands for to the call `on_press` makes. `first` hears a key before the composite and says whether it took it: a key that means something else while something lasts, or one of the view's own. An option, a tab, a radio or a menu's choice says which of how many it is; a list read a page at a time makes its items with `composite.items().goes_on(paged.goes_on())`, and while it goes on each says its place alone, since a total told early is wrong. |
| `design::rows(id, label, &stand, held, moved)` | 1/6 | A list whose rows hold presses of their own (open it, tick it), as one Tab stop. `held` is each row's name with its clicks, `design::Presses::of(name).press(tick).lead(open)`; the view keeps the `design::Stand` that `moved` hands it at each arrow, click, Enter and Space, so a person stays on their row as rows come and go. The view draws the rows and `design::Rows`, answered beside the list, makes them: `made.press(at, 1, open, Role::Button)` in `made.row(at, name, row)`, lit while `made.is_lit(at)`. The row takes its name, and a cell is called as its press is, since the app calls a row or a cell with no name by every word it draws. `design::options` is the same for rows that are one press each (`made.option(at, row, picked)`). A row kept by `cx.memo` has `made.kept(at)` in its key (`items.kept(index)` for a `composite`'s): all the maker puts on the row, how many there are among it. A list too long to draw whole draws at least to `made.stands_at()`, the row the keys are on. A list read a page at a time is `design::partly(design::options(..), paged.goes_on())`, and says no total while it goes on. A list of rows that are each a Tab stop puts what stands after it a hundred Tabs away. `design::columns` is `options` side by side, walked by left and right. |
| `design::heard(lines)` | 1/6 | The words of a row or a card for a screen reader, made of the lines it draws. What stands under a name is not read by itself, so all the row draws is in its name (`aria_label`) or its description (`aria_description`), and a row that says less (`Open request 12`) leaves a person without the rest. The name opens with what a person who sees the row reads first, and holds what is short: which thing the row is, how it stands, whose it is. What somebody wrote about that thing, as a message, a task's NOW, what a README opens with, a comment on a line of code, an operation or what a call sent, is never in it, cut or whole: a name is heard to its end before the next row, and such words are the description, or its last line, which a person passes over. Build the lines once and draw and say the same ones; an age is drawn by `design::ago` and said by `design::ago_in_words`, in a name and in a description alike, so a row that is drawn from its parts keeps the time and not the age. It never says seconds: words that move with the clock may be heard again as they do by whoever stands on the row, and each row that says them is sent whole each time. |
| `design::table(box, rows, columns)`, `design::table_cell(cell, (row, column), head, words)` | 1/6 | A table drawn as one grid, which has no rows a screen reader could step through: the box says how much it holds, and each cell says its column's name before its words. Without them a table of four columns is heard as one run of words. `design::shared_columns` says both by itself: give each cell with its words. A column no one sized is never drawn at less than words can be read in (`design::least_column`), so a table of more columns than fit slides sideways: `shared_columns` does by itself, and a grid as wide as its words stands at `design::least_table` in a `design::scrolled_table`. |
| `TextField` and `Input::new(id, &self.field, label)` | 5/6 | A text field bound to the view's state ("What is gpui and what is ours"). |
| `.focusable()`, `.role(..)`, `.aria_disabled(..)` | 5/6 | What a pressable `div` owes the keyboard and a screen reader; the test host fails a frame that lacks one. |
| `design::Told`: `told.tells(place, said, cx)` | 1/6 | What a screen reader hears by itself, once: a message that came, a failure ("What is told"). |
| `cx.processor(\|view, item, window, cx\| ..)` | 5/6 | `cx.listener` for a callback that returns a value: a list's row builder. gpui's. |
| `.resource(address)` on what a press opens, `design::button(..).leads_to(address)`, `design::open_button(id, label, link, &ladder, &theme)` | 6 | What the element stands for, by its `duck://` address. The desktop app lets a person drag it to a side of the desk, where it opens beside what is there, and opens it to the right of what they read at a click with ⌘ held (Ctrl off a Mac); the view hears nothing of either, and reads the key for no press that opens something. It stands on the element that has the click: on a row whose press is a cell of it, on that cell. A test presses so with `simulate_click_with(name, modifiers)`, and `opened_by_the_host()` says what the host opened. `design::link` and `design::link_card` say theirs, and a `sidebar_row`, a row of a list or a tab says it by `.resource(..)`: the same address its Copy link copies. Never on what holds words to read, which the same drag chooses. |
| `design::button(id, label, &ladder, &theme, click).enabled(..)` | 3/6 | A button with its role, Tab stop and disabled state done, whose press is its own: a pressable row around it does not hear it. `.icon(name)` stands a glyph before its label. Its ground gives under the press ("What moves, and when it rests"). `.busy(..)` while its write is in flight: the mark stands over the label, which keeps its room, so nothing beside the button moves, or beside the words of one that `.turns(..)`, as every button does whose label says what goes on. An `icon_button` takes it too, the mark over its glyph (`.told_on_hover()` tells its name beside a pointer that rests on it), `.small()` for the Expo kit's small one. `.wraps()` for a label that is a person's own sentence, which takes the lines it needs in place of running past the button's edge. `.flush()` on a quiet button under a paragraph starts the label and each line it wraps to at the paragraph's left edge. `.checked(on)` where the press turns something on and off: the label names what is on and stays the same, since one that says what a press does next leaves nobody knowing whether it is on, and a check stands before it while it is. `.folds(open)` where the press shows and puts away what stands under it, `.drops(open)` where it drops a panel over the page: each draws its chevron after the label and says `aria_expanded`. |
| `design::header_action(id, glyph, label, &ladder, &theme, click)` and `design::open_header_action(id, glyph, label, address, &ladder, &theme)` | 3/6 | Secondary commands beside a pane title. They rest without an outline or fill, show a raised ground under the pointer and while what they opened stands (`.opened(..)`, `.menu(..)`, `.drops(..)`), and keep a visible keyboard focus ring. Icons keep their accessible name and tooltip when the pane is too narrow for words. `.menu(..)` says that a press brings a menu and draws nothing of its own, so that "More…" doesn't say "more" twice; `.drops(..)` says the same and draws the chevron, for words that don't tell by themselves that a choice follows. `.live(..)` keeps its words and uses the success colours; `.keep_label()` keeps the words where an icon alone would mislead, and `.danger(..)` marks a consequential action with danger ink. Use ordinary buttons for forms, rows, confirmations and the primary action. |
| `cx.new(..)`, child entities | 1/6 | State and a render of its own inside a view ("Child entities"). |
| `.figures()` on what shows an amount | 6 | Digits of one width, so amounts that stand under each other line up digit by digit. A column of them stands at the right (`.text_right()`, or `.justify_end()` on its box). |
| `design::menu(id, label, at, &theme)` of `design::menu_item(..)`s, the modal of a `modal_overlay(..).on_dismiss(..)` | 1/6 | A menu over the page. A right press's stands at the pointer (`on_mouse_down(MouseButton::Right, ..)`, its `position`), as the Menu key's or Shift+F10's on a focused row does (`design::asks_for_menu`). One that a button drops stands beside that button and never over it: `at` is then the button's bounds, which a `design::lies(id).on_bounds(..)` put into the `relative` element around it tells, and which is there only until it told them. Where both a button and its row open the same menu, `design::MenuOrigin` keeps which one to measure: `Button` for the drop, `Row` for the row's Menu key, `context(point)` for a right press that needs no measurement. Give `place` the bounds and draw only `Placed(at)`. An item that is one choice of several takes `.picked(on)`: a check leads the one that stands, the others keep its room, and each is heard as picked or not. A view whose popups go on past its own pane, as the app's sidebar has them, says `.goes_past_its_pane(true)`, so the menu grows out of its corner at the pointer. The row it was opened on is drawn through `design::under_its_menu(row, is_open, ground)`, `ground` being what it has under a pointer: the menu takes the pointer from it, and nothing else then says which row Delete is about. |

A phone page is built from the `design` kit: each piece draws as the Expo
app's kit does under a finger and as the desktop always has under a
pointer. Pick the ladder once per render, then hand it to every piece.

| A phone page writes | What it is |
|---|---|
| `let ladder = window.ladder();` | The sizes for this pane: the Expo app's under a finger, the desktop's under a pointer, and `ladder.narrow` where the pane is narrower than the smallest phone ("In large letters"). Every `design` piece takes `&ladder`. |
| `design::page(id, title, nav, &ladder, &theme)` | A screen that fills a phone: its title row over its body. Every such screen draws one (the paragraph below). `nav` is `Nav::back(taps, step)` for a page with a Back, `Nav::back_to(taps, place, step)` for one whose Back says where it goes, in full or, where the title leaves no room for that, by its arrow alone, `Nav::landed(taps, step, list, show_list)` for one a link landed on, which names its list too ("The window's history"), `Nav::arriving(step)` for one a link leads to while how many taps over the root it is is still read, `Nav::Child` for a view's first page and `Nav::root(reader)` for one the reader's face leads; `.caption(..)` and `.trailing(..)` add a line under the title and a button beside it, the line `""` while what it says is read, so that the title stands where it will, `.still_read()` where the title is not known yet, whose words then say what is read: a bar stands in their place and a screen reader alone hears them, `.mark(..)` draws what stands on the title's own line, such as the dot on a page that is live or the room a thread is in, `.opens(says, press)` makes the title a button inside its heading, and `.drops(says, is_open, press)` one that opens the page's menu, with a chevron after its words. The head alone says the title: the body never says it again, so a page has no title row of its own under it. What such a row would hold goes in the head as `.trailing(..)`, and a status leads the first line of facts. |
| `design::title_row(id, TitleRow { back, rises }, &ladder, &theme)` | The title row alone, for a screen whose row holds something else, such as a search field: fill it and set it over the body. `back` says whether what you put in it leads with a Back, and `rises` that the row goes up into the bar over a phone's main view (below). |
| `design::row(id, &ladder, &theme)` with `design::row_words(design::row_title(..)).child(design::row_caption(..))`, `design::lead(..)`, `design::chevron(..)` | A list row and its words; a row with a caption is `.min_h(ladder.row_tall)`. |
| `design::back_to(id, place, &ladder, &theme, back)` | The way out of what is open: a chevron and the name of the place it goes to. A page under a phone's title row goes back by `Nav::back`. |
| `design::field(Input::new(..), &ladder, &theme).label(..).caption(..)` | A text field in its box; `.problem(..)` marks it invalid and says why, `.shut()` greys one that takes nothing as the form stands and keeps its place, `.lead(glyph)` puts a glyph before the text. For a search, call `.with_clear(button)` on the field each time, with `Some(icon_button(..))` when there is a search to clear and `None` otherwise. The box keeps the same width and leaves room inside its right edge for the button. The view decides when to show it and what to do on a press. `design::field_box(Input::new(..), &ladder, &theme)` is the box alone, for a control that shares its row (a search over a list, a draft beside its Send). A view draws no field's box of its own. |
| `design::section(&theme)` and `design::section_bar(title, aside)` | A ruled column and a wrapping bar inside one. For a bar that is the whole section, use `design::title_bar(title, action, &ladder, &theme)`. The view supplies a full-size action or `None` when the enclosing surface handles it. A touch action sets the row height without extra vertical padding; pointer and title-only bars keep their insets. |
| `design::changing_sheet(..)` | Use this when typing or choosing changes a list, or when rows arrive while the sheet is open. Docked, it rests at 85% of the body from the start, even if a search leaves one row. That keeps the field and choices under the finger. |
| `design::sheet(..)` holding `design::sheet_title(..)`, `design::sheet_row(..)`, `design::form_verbs(cancel, verb)` | Fit an action menu or short form to its contents so the person can still see what it refers to. A refusal can add a line and a confirmation can replace the menu at its own height. In either kind the host scrolls what the body has no room for, so a view puts no scroller of its own around it. It pads nothing, so what it holds stands at `space::BLOCK`, the page's edge, under a finger and under a pointer; its head, its actions (`.icon`, `.done`, `.hint` for a value at the right, `.about` for what the label means under it, `.danger`, `.picked(on)` for a choice of a radio group, led by `design::radio(on, &theme)`) and a form's Cancel and verb. |
| `design::show_more(further, (id, of), ..)` under the rows | What reads a list's next rows: outlined on every page, its box at the page's edge. |
| `design::show_new(newer, (id, of), ..)` at the end of a list's head | What brings in the rows that came above a list that stands still: "Show 3 new", one line of small text, so no head grows as it comes. |
| `design::strip(composite, &ladder, &theme)` of `design::tab(..)`s | A bar of tabs under a page head. |
| `design::disc_button(id, glyph, name, side, click, &ladder, &theme)` | A round button in ink around a glyph, as the one that plays a voice; it takes a press as wide as a finger's whatever its side, and with no `click` it stands grey. |
| `design::dense(row)` | A dense list's row (a chat message, a diff line) keeps its own height; the sweep lets it through. |
| `design::sentence(&refusal)`, `design::failure(&answer)`, `design::ended(&ended)` | What a refusal, a write that did not land as the host answers it, and one that ended without landing say, in the same words on every page. No page shows a refusal's own `message`: it is the host's or a program's, and some of them, such as `stale_connection`, mean nothing to a person. A page that names what did not happen itself ("Couldn't delete github: ..") takes `design::failure_as(&answer, \|why\| ..)`, or it says twice that it failed, and says "Couldn't" of a write that may have landed; what hands an ending on to such a page tells the two apart by `design::why_refused(&ended)`. An ask that ends a refusal is written for an agent, so a person reads whose approval, or a vote, it takes instead. Any of them, or what a program or the host said, goes on inside a sentence of the page's own as `design::clause(said)`, so one stop ends it. |
| `design::away(&chain)` | The title and note a page with nothing to show says while no node is reached (`host::unreached(&refusal)`), where the app has not said why (`HostNetworkAway`). |
| `design::network_called(&chain)` | A network as a person calls it: its chain id without the salt. |

A phone puts its own controls in a screen's title row: `···` at its end, and
`←` at its start where the row has no Back of its own. The row says it is one
by the mark `design::page` and `design::title_row` set
(`Interactivity.title_row` on the wire), and the phone draws it in place. A
screen that marks none stands under a row of the phone's own with the
program's name, which has neither the screen's title nor its buttons, so
every screen a view can fill a phone with has one: the list, what a row of it
opens, what a link lands on, what stands while either is read or could not
be, and a game or a web page (the row sits over it). What is done with the whole
of a page opens from its title there (`design::page(..).drops(..)`): an
`ellipsis` of the row's own would be the second one beside the phone's, and a
test that draws one fails (`src/testing/twice.rs`). What is drawn inside
another view, which `cx.follow_framing` tells, is part of that view's page
and has no row of its own. In a link's card (`Given::inline`) it draws only what
the link names: the card's own lines say what that is called and how it stands,
and a press on them opens it, so the way back, the title, tabs, buttons, facts
and a field to write in stay on the screen, and so do a list or a first screen
that would stand there while it is read. It is as tall as what it holds, up to
the height it is given, and draws no inset at its sides, which the card does.
That may be one line, and a card is cut off at its edge, so no menu, toolbar or
field opens over what it holds. A card is read, scrolled and followed, never
written in: a view whose screen is an editor draws its words there without it.
What leads elsewhere opens in the app, since nothing leads back in a card. It
takes no height, and so says no "Reading…", until all it shows is read, and then
all of it at once (`CardOpens`): what stands under the card moves once,
and until then the card's arrow says that it is coming. A card with nothing to
show says that in words, or the arrow would turn for good. Which
part of a screen that is, only its view can say (`card.rs` in forge-view,
pages-view, files-view, task-view, quickchat-view and harness-view). An app before wire level 94 floats its controls at
the top right instead; the row keeps 96px clear there for it, so a view draws
one row for both and never asks which app it is in.

The title of a page that `shrinks` is laid out in the row itself, not in what
the controls leave of it. At rest it stands under the row in the page's margin,
where the rows below start, whatever controls there are and whoever put them
there; once small it stands after all of them, the phone's `←` counted. On its
way it goes to the side first and rises into their line after, so it crosses
none of them wherever the scroll stops.

A scroller is as wide as its page under a finger, whose bar lies over the edge
of what scrolls and is drawn while that moves. Under a pointer the bar stands
there all the time, so every scroller with an id keeps `design::bar_room(ladder.touch)`
of its right edge clear, unless its own padding there is wider. What is to reach
under the bar takes that back with a margin of `-design::bar_room(ladder.touch)`,
and what stands beside a scroller and ends where its rows do keeps as much.

A network's main view on a phone stands under a bar of the app's own. To have a
place open with a large title that goes into that bar as the place scrolls, let
one container with an id scroll the whole place down, and give it a
`title_row` that `rises` as its first child: first in the row what goes
across to the bar, a box holding the Back if there is one and a
`design::heading` in `ladder.large`, then the button at its end. The app
moves it by how far the place is scrolled and the view hears nothing of it. A
press on the title up there is the app's, so what the view wants pressed
stands before the title or at the row's end.
What has to be in reach while the rows go by, such as the tabs over them or a
line that answers a press, says `.stays()` as a child of the same container,
and stands under the bar in turn. In an app before wire level 99 all of it
scrolls together.

Three patterns the views share:

- **Who is reading.** `cx.follow::<HostSession>` hands a `Session` per
  change; `account` is `None` both before the host resolved it and for a key
  that holds none. A view tells them apart by what it shows: its slot stays
  `Idle` until the first session item, and a read for no account answers an
  empty list. What a session change means is each view's (chat reopens,
  settings resets a form), so the view compares and decides. No account is
  nobody else, only an account not told yet: `view::Whose`, kept beside the
  session, says when another account or another network is here, and words
  typed, a write on its way and what it came to go then. A view that keeps
  typed words in its snapshot keeps their `Whose` there too, or the first
  account seated after the app starts again is taken for theirs. A key that
  locks, or moves to another, starts the view again (Keeping things on the
  device), so no running view hears it.
- **A program's type in the state.** The snapshot is serde; a program's
  type may derive borsh only (identity's `Account` holds abi types that do).
  A view keeps a row struct of what the screen shows, folds the program's
  answer into it, and saves a borsh-only field as its bytes with
  `#[serde(with = "view::borsh_bytes")]`. The fold also keeps
  the snapshot to what is drawn.
- **A write.** `host.ask::<Submit<P>>(op)` sends the op; `cx.land` hands the
  answer to a closure that clears the form or keeps the program's reason.
  The view keeps the task (`Option<Task<()>>` under `#[serde(skip)]`) for as
  long as the button reads busy.
  An answer in doubt is not an end. `host.ended(P::NAME, answer)` tells once
  how the op ended, waiting one in doubt out until the block that carried it
  says or none can carry it, and only an op `Refused`, `Unsent` or `Lost` is
  offered again: one that ended `Unknown` may have run.

### Text sizes

Words are set at a role of the ladder, `div().text_type(ladder.body)`, picked by what they are. The steps are
`design::type_scale`'s, which the app's own screens are drawn with too, and the size a person sets for all text
scales every one of them. For HTML drawn in a pane, `design::type_scale::css(ladder.touch)` gives the CSS
`font` values with the line heights included, as in `font: 500 var(--type-body) system-ui`. A page opened in a
browser outside the pane uses `design::type_scale::browser_css()` to pick the set by the primary pointer.

| Role | What it is for | Pointer | Finger |
|---|---|---|---|
| `large` | the name a place opens with; a figure or a code that stands alone | 22 | 34 |
| `heading` | the name of the one thing a page is about | 16 | 22 |
| `title` | a page's title in its title row, the title of a dialog | 16 | 17 |
| `body` | what is read and written, and the head of a section in it | 13 | 15 |
| `label` | a control's words | 12 | 15 |
| `secondary` | what stands beside the body: a caption, a time, a count, a badge, code | 12 | 13 |

Two neighbours differ enough to be seen, so there are no sizes between them. What a size does not say, weight and
colour do: a section's head is the body in medium, a caption is `theme.muted`. What only ever stands under a
pointer takes `design::text`, the pointer's steps by name. Words that must line up with others of another size keep
their own and take the others' line: `ladder.secondary.on_line(ladder.body.line_h())`.

`clippy.toml` refuses `text_size` and `text_xs` to `text_3xl` in every crate here. What is drawn with letters and
is no word of a screen (a letter that fills a face, the headings of a document, the words on a drawing board) has a
size of its own by `design::Type::off_the_scale`, or by `text_size` where it is scaled with a picture, under
`#[expect(clippy::disallowed_methods, reason = "..")]`, which says there why.

## What is gpui and what is ours

The rule: we re-implement only what touches the host or the wire; everything
else is gpui-pre 0.3.10's own data types, taken without its runtime as
`crates/vendor/view-gpui` (its README.ducktape.md says what differs), and
re-exported unchanged. The `pub use gpui::{…}` at the top of `src/lib.rs`
is the gpui list (`px`, `rems`, `Hsla`, `StyleRefinement`, `Styled`,
`ElementId`, `SharedString`, the `*Event` types, `Role`, ...).
`use view::prelude::*` brings in what a gpui view file
imports: elements, styles, events and the traits whose methods they call.
A `Styled` method's style crosses whole as the node's style entry, but for
gpui's debug outlines (a debug build's alone) and a pattern background (the
host refuses it). Text styling cascades to the text inside, as in gpui:
colour, family, features, fallbacks, size, line height, weight, slant,
background, underline, strikethrough, white space, overflow, alignment and
line clamp. A text given a `line_clamp` ends in `…` where it is cut: a style that clamps and names
no overflow of its own crosses with `text_ellipsis()`, since the host cuts one that names none in
the middle of a letter. A view writes the clamp alone, and `text_ellipsis_start()` or
`text_ellipsis_middle()` beside it where the end is what must be read.
Sizes are rems (`design::rem(px)`, the design tokens), resolved by the host
at its window's root as gpui does. That root is `design::ROOT`, 13 px: the
app's gpui-kit theme takes the body of `design::type_scale` as its font size, and
gpui-kit's `Root` makes it each window's rem size, so `design::rem(px)` draws
at its px. Pixel math a view does itself, against the size
`cx.measure(|size| ..)` hands it, converts its rems at that root,
`size.to_pixels(window.rem_size())`, never at a fixed root; `anchored()`'s
`snap_to_window_with_margin` and `offset` take rems as they are and resolve
them as the frame lowers. A `host.float` request is in px: convert its rems
the same way before asking.
Ours, defined in this crate:

- `App`, `AppContext`, `AsyncApp`, `Context`, `Entity`, `WeakEntity`
  (`src/context.rs`), `Task` (`src/executor.rs`), `Window`
  (`src/window.rs`): the entity graph and the tick loop run inside the
  view, so the host never sees a closure. Its `EventEmitter` and
  `Subscription` are gpui's.
- Code (wire level 44): `Input::language`, `Textarea::language` and
  `StyledText::language` name the language their whole text is in,
  `StyledText::with_marks` carries marks (a `Code` mark draws as inline code),
  and `StyledText::code_line(source, line)` names a row as one line of a
  source the view handed the host with `code.open` (the `code` capability).
  The host colours them; a host below 44 draws them plain.
- `div`, `uniform_list`, `list`, `Input`, `Textarea`, `img`/`Img`, `svg`/`Svg`,
  `canvas`/`Canvas`, `InteractiveText`/`StyledText`, `sensor`,
  `resize_handle`, `modal_overlay`, `web`, `artifact`, `camera`, `microphone`,
  `remote_video`, `remote_audio`, `room_voices`, `video`, `sound` (`src/element.rs`, `src/list.rs`,
  `src/primitives/`, `src/rich_text.rs`, `src/behavior.rs`, `src/web.rs`,
  `src/media.rs`):
  each lowers to a `view_wire::Node`, with handlers kept view-side and
  crossed as routes: a listener's number, kept while its element is lowered
  (`view_wire::Event`). `list` is gpui's but for its first argument:
  styled, with nothing to press or hover (a `div` around it carries those),
  and `list(id, state, ..)` takes an id where gpui's `list(state, ..)` takes
  none, since the host files a list's state and its rows by path (below);
  `canvas` is drawn by calls (`rect`, `circle`, `line`, or any wire
  commands with `draw`), since gpui's paint
  closures cannot cross.
  A `list` lowers the window of rows the host asks for, and scrolls no
  further than the rows the host has measured: what a turn of the wheel has
  over is lost. So the host is always told to lay out 600 px past the screen
  on either side, which a fast wheel or a fling stays within until the rows
  after them are sent, and a view's `overdraw` only widens that. With nothing
  laid out above a row that stands exactly at the top, a list could not be
  scrolled up at all. The host asks only for rows it
  lacks: one on screen, or one it measures past it, named by the numbers the
  rows had when it last drew. So an ask near the window joins it and lets no
  row go; one farther from it than a window at rest is long is a jump, and
  the window goes there. A row a view asks to be shown
  (`scroll_to_reveal_item`) is judged the same way as the list is drawn: near
  the window the list moves no further than it must, and farther off it goes
  to that row, which then stands at the top, and none of the rows between is
  drawn. What stands around the list shows that row too, from the nearest
  scroller out: one that has it out of sight goes to where all the list shows
  is seen, or to the row alone where it has no room for that, and a page goes
  along last for a frame that flows in it. An app older than this moved the
  nearest scroller alone, and none around a list that scrolls itself. A list a
  view sends to its end (`scroll_to_end`, or a follow mode set
  to its tail) brings its last rows in the frame that says so, so the host has
  them as it goes there; one that scrolls itself goes to its end alone, and
  takes nothing around it along. A list as tall as its rows (`ListSizingBehavior::Infer`) has no
  scroll of its own: the host shows a row of it by scrolling the page around
  it, which only a reveal asks for, and needs the rows above it to know where
  it lies. So it is sent the reveal however far the row is, and lets no row
  it holds go. A list whose rows come and go is told so by their
  keys: `state.follow(&held, &now)` splices each run that left or came in, so
  the rows that stay keep their place on screen and are taken for no new ones.
  A list read from its top calls `follow_from_top`, so that who stands at its
  very top sees what comes in above the first row. A list whose rows are a whole
  document (a page) is made with `ListState::lower_every_row`: it opens on a
  screenful round where it lands, the next frame holds every other row, and
  the host measures the ones it has not measured yet a view ahead per frame.
  So a few frames after the list opens its reach is the document's real
  height and the list scrolls exactly to its last row, while no frame lays
  out more than its view and one view ahead. The rest comes in one frame and
  not in many: each frame costs the host something of its own, so how many
  there are never follows how many rows the list holds.
  Such a list says what its rows read with `List::rows_read`
  ([rows that stand](#rows-that-stand)), since lowering all of them in each
  frame would cost what the document holds.

`deferred(element)` draws its child on the view's layer: after everything the
view draws in place, in `with_priority` order, inside the view's pane.
`anchored()` inside it places a popup, and a `modal_overlay`'s modal is drawn
on that layer too. A surface that covers other content of the view goes
there, never beside that content as a later sibling: the host draws the text
field that holds the keyboard over what its tree draws in place (app
`docs/perf/view-draw.md`, Floating fields), so a covering sibling is painted
under that field. A `deferred`, an `anchored`, a `modal_overlay`'s modal or a
sheet anywhere in the tree keeps that field in its place, under them.

What stands under a `modal_overlay` keeps its node and its place whether the modal is open or not, so
a modal that opens or closes costs what the modal holds, however much stands under it. A view that
shows a layer some other way keeps to the same: a node that changes its kind, or moves a level up or
down, is sent again with all it holds, and the app takes every part of it in anew.

A `modal_overlay`'s modal that fills it, such as a photo seen whole, says `.full_bleed(FullBleed {
dark })` when its ground should be the whole of a phone's screen: the phone takes it on under the
clock and the home bar and pads it by what it went over, so what it lays out stands where it did.
`dark` says the clock is to be white over it. The phone's own controls are under it with the rest of
the view, so it draws a Close of its own and the view's root hears `on_back`. In a pane, on the web
and in an app before wire level 97 it fills the view as any modal does, so nothing else depends on it.
Such a modal draws its own ground: the app puts no surface and no shade under it, and what it leaves
bare shows the view, as while it is laid out unseen (`opacity(0.)`) to learn its room. An older app
puts its surface there.

`artifact(id, link)` is a page at a `duck://` link, whose bytes the host reads where the link's program
says they are (the link_contents contract, `store::contents`) and confines. It is a card with the
page's name and its program's, whose press opens the link as any press on a link does, in that
program's view. A phone, and a phone's browser, open the page itself in a full-screen sheet, and an app
that does not know this yet in a window of its own. A card never plays its page.

`.open()` says the page is what the view shows there (a file opened, not a link mentioned): the desktop
draws it in place, with no card to press first, and a phone keeps its card. A page whose height, or
least height, is a share of its room (`h_full`, `min_h_full`) has that room and scrolls by itself, so
what it pins to its edges stays there; any other is as tall as what it holds. A desktop's browser draws
in place only one that has its room, and a card for any other.
Say `min_h_full` in a container that scrolls: an app that does not know the rule draws the page as tall
as it is, and the container scrolls it.

The element takes no listeners: reading, reloading and opening belong to the host. What only some may
read keeps its checks, and the view must declare `Capability::Artifact`.

A node using `on_aux_click` to start a long press can listen for `on_press_cancel` alongside
`on_mouse_move` and `on_mouse_up`. Drop the gesture on cancellation and commit only on release.
When committing a cancelled gesture would be incorrect, offer the long press only on hosts
whose `Hosted.level` reaches `wire::PRESS_CANCEL_LEVEL`; an earlier host reports a release
for both outcomes. A fake host cancels with `simulate_press_cancel`. The app tells a finger's hold
as the aux click of the nearest node that hears one and never as a click, so a test holds with
`simulate_aux_click`.

`preview::words(host, link, lines)` says what a link's program says of it as one run of words: no
marks, no table, each line after the one before. A line that tells of a message in a row takes it.
A link that stands in those words by its address alone reads as what its program calls it to this
reader, in `preview::read` too; one no program names stays as it was written. A text a view has from
elsewhere takes the same from `preview::with_links_named`.

`embed(id, link)` asks the host for a frame bound to a link (`wire::Node::Embed`): the host
runs the view that opens `link` in a seat of its own, as a pane would, and draws it in the
piece's box. Use `.body()` when composing the screen itself, for example its own
conversation, never for a link placed in the content. This lets an unfolded preview show
its body without opening another preview or returning to a program in the same body chain.
A link that the embedding view's own program opens is never framed in its content: the host stands a
closed card there, so `design::link_card` gives such a link `LinkShows::Drawn(None)`, a card with
nothing to unfold.
The hint is independent of `.flows()`, `.fits()` and `.shares_layer()`; hosts before level 83 ignore
it. While the framed view loads, the host says so on a line, where that frame and every frame around
it is a `.body()`. Any other is content, or stands in content, and takes no height until its view
draws or stops, so what stands under it moves once. There the wait is its embedder's to say, where
the reader pressed: `design::link_card` says it on its arrow until the frame has a height or its view
stopped.
The piece's style sets the width and the most height; the inner view's root
decides the rest (a root that fills its body takes that most, one sized to its content takes
its content's height and scrolls past it). `.flows()` says the frame flows in the embedder's
page instead: a host from level 63 lays it out at its content's height whatever height the
piece's style names, draws no scroll box around it, and hands the framed view
the layout `Flow`, so that view sets its content out whole (a list sized by its rows, never a
viewport of its own) and the page alone scrolls it. Only an embedder that knows the view it
frames lays itself out whole says `.flows()`. A host before level 63 reads neither and draws
it as any other frame, by the piece's style; an embedder keeps that style only while a
published app is below level 63. `.fits()` says the frame stands at its content's height up to
the most its style names. It must name a `max_h`. When the frame takes the space left in a
column, use `h_full().min_h_0()` for that space and `fitted` to set `max_h` in pixels from the
pane. The host reads a fraction as a share of the window when it tells the framed view its
maximum. The framed view shrinks what it holds to fit inside the actual box: a host
from level 74 hands the framed view the layout `Fit` and draws the frame by its style and its
view's root as any other. `.flows()` wins where both are said. A host before level 74 hands
`Fill`, and the framed view fills its frame as before. `.shares_layer()` says the frame is
part of the embedder's own screen (a column, a panel), not content it places in a document: a
host from level 80 draws what floats in the frame (its menus, tooltips, sheets and an
overlay's modal) in the embedder's layer, over the embedder's pane, so a dialog opened in a
thread column covers the whole room. A frame that does not say it keeps what floats in it
inside its own box, so content embedded in a document never draws over the document around
it; a host before level 80 keeps every frame so. In a fitted column,
`modal_overlay(..).fit_base(true)` keeps what stands under the modal in that column as a
shrinkable item instead of giving it a height of 100%, and the modal opens over it out of the
column, so nothing under it moves. Pointer and scroll go to the view under the
pointer, keys to the focused one, and a press inside the frame moves focus in. The inner view
runs under its own manifest, so the piece needs no capability. A host before level 46 draws
nothing for it: `Hosted::draws(NodeKind::Embed)` says which. The embedder may hand the framed view bytes
(`.given(bytes)`), which that view reads with `cx.follow_framing` (`Framing`: the bytes,
whether its embedder hears it, and how the embed lays the frame out, `FrameLayout` `Fill`,
`Flow` or `Fit`, an item at once and one per change). The first item comes after the view's first
drawing, so a view that fills a pane and not a card draws an empty root at its content's height
until it has heard it: a root that filled its body meanwhile would take the most and give it back.
The embedder may hear what the framed view
asks (`.on_ask(listener)`): the framed view's `host.frame_ask` reaches the listener as a
`FrameAsked`, which the embedder answers with `host.frame_answer` naming its `ask`, at once or
later. Each ask ends once: answered, or refused `unheard` when nothing hears it as it is asked
(a view in a pane, handed `Framing::default()`, or an embed with no `on_ask`), when its embed
drops `on_ask`, or when the embedder's view goes before answering; a framed view let go ends
its asks with it. A notice that wants no answer is `host.frame_tell`: the host answers it as it
hands it on, the listener hears a `FrameAsked` with no `ask`, and nothing stays open. A host before level 50 draws the frame
without either: `Hosted::frames_hear` says which. When the framed view
stops (it runs out of fuel or memory, or traps, its code does not load, or there is no view to
show), the host says why in the box of every frame, in the words a pane gives, with Try again
where a press helps. Those words stay until a view draws there again, so asking again moves
nothing under the frame. An embedder says none of it: it hears of the stop
(`.on_stopped(listener)`) only to change what stands around the frame or to take the frame
away. The listener gets a `FrameStopped` with why in words, once per seat. Only the host sends
it, apart from `FrameAsked`, so a framed view cannot fake it. A host before level 61 never
tells it.

`text.measure` (capability `text`) asks how big runs of text draw on this host. Each
`TextRun` names its text, which may hold line breaks, a font family as a text node's
`font_family` names it, and a size and a weight in the view's style units; the answer is a
`TextSize` per run, all its lines unwrapped, in the order asked, in the same units before the
host's text scale, so it stays right when the person changes the
text size. A host before level 61 refuses it `unknown_request`.

A view that names labels in `CREATES` makes those things when the app asks it to. The
sidebar's New lists every label the app's views name (`slot.creatables`: `Creatable` rows of
a program and a label, an item at subscribe and one per change) and asks for one with
`slot.create`. The host opens that program's view where a link to it opens and hands it the
ask on `host.create_asks` (`CreateAsk`: a number and the label). The view shows its own way of
making one and answers once with `host.created` (`CreateAnswer`): the item it made, as its
`host.showing` names it, or none when the person let it go. The host answers `slot.create`
`Created::Made(item)` or `Created::Cancelled`, and `Cancelled` too when that pane closes or
the view goes before answering. `slot.create` is refused `unheard` when no view the app runs
names that label. A host before level 57 refuses all four `unknown_request`.

A view offers acts: what a person, or an agent the person let use the app's windows, can run
on what the view shows right now, such as unstarring one Desk row. `view::acts::Acts` holds
them: started from `attach` with a function that runs one, it hands the app the view's whole
current list on `host.acts` (`ActsOffered`, each `ActOffer` under a key of its own) and from
then on only what changed, whenever the view hands it its list again (`Acts::offer`, each
`Act` under an id of the view's own that names one target and one action, never another). The
app lists them in Spotlight and in its gateway under the view's network and account, and drops
them when the view goes or its connection moves, so the view calls `Acts::moved` when
`host.session` names another chain or account, and offers nothing for the new account until it
has read what the act would change. A run reaches only the view that offered the act, on
`host.act_runs` (`ActRun`: a number, the key and a value per input, in order); `Acts` hands
the view the act's id and the values with a `Running`, refuses a key it no longer offers or the
wrong number of values itself, and the view answers once after the act with `Running::done`
(one line of what came of it) or `Running::refused` (why, in the reader's words); a `Running`
dropped unanswered answers that the person let it go. The view re-checks that the id still
names what it acts on before acting. Acts are for how the person's own screen is arranged; a
fact a program keeps for others changes only through that program's ops. A host before level
89 answers none of the three, and `Acts` then offers nothing.

`cx.host().open_link(link)` opens a link in place, `open_link_beside` in a pane in front of the
view, and `visit(Visit)` names the place itself (`link.visit`: `LinkPlace::Here`, `Beside`,
`Window` or `Card`). At a press with ⌘ held (Ctrl off a Mac) each opens it to the right of the view, which
stays and keeps the keys. `Hosted::opens_beside` says
whether the host has room beside. The view in the app's sidebar slot may give a visit `Here` a
number of its own (`Visit::origin`). When the pane it lands in opens the item the link names,
`slot.showing_from` hands that opening's `SlotShowing` back with the number. Every other change
comes with none: the places a view shows on its way to that item, every change after it, and
what other opens make. An open that changes no pane tells nothing.

To let someone make a booking without losing the order they're editing, ask for the calendar
link in a card: `cx.host().visit(Visit::to(link, LinkPlace::Card))`. The app names and frames the
calendar over the order. The calendar reads `cx.in_card()` at draw and shows the form alone when
true. The app offers Close. On a press in the form the calendar can finish with `Navigation::Done`.
It can't see the order, and the order gets no reply with the booking. Any booking they both need to
know about belongs in a program.

Ask `cx.host().is_at_level(view::wire::CARD_LEVEL)` when first offering the button, or use the
`cx.host().hosted()` answer if already asking for it. `Host::visit` asks for `Here` instead until
the app is known to speak level 140. That way the button works on older apps too. The destination
has to work as an ordinary page as well as in a card.

`cx.host().fresh_id("message")` is a new id under that prefix, for what the view is about to
make: the bytes of a `host.random` in hex. Ids say nothing of when they were made, so a list
that is in order keeps the order itself.

Some names on the wire took over several older ones (view-wire's README, "Names that went"). A
view asks by the present name alone. Where the host refuses it `unknown_request` and knew a
former one, the SDK asks again by that, under the same request, and hands the view the answer in
the present shape, so a view runs on an app from before the change with nothing written for it. An
app that refuses the former name too is held old only where it is older than that name.
- `sensor(id, child).on_bounds(listener)` tells a view where layout put
  `child`. gpui hands an element its bounds in its prepaint and paint
  closures, which cannot cross to a view, so the host tells them as an
  event: the listener (`Fn(&Bounds<Pixels>, &mut Window, &mut App)`) hears
  the child's bounds when it comes into view, and whenever its origin or
  its size differs from the last heard while it is in view. They are in the
  view's pixels (the window's over the reader's zoom, the pixels the view
  writes its lengths in), as a mouse event's `position` is, so
  `event.position - bounds.origin` is the pointer inside the child: which
  row, which candle, which price. Before the first event the host has not
  laid the view out, and the view draws without them. The listener is told
  once for every frame in which the child's bounds differ from the last
  told, so a sensor inside something that scrolls, or in a pane being
  dragged, hears once a frame while it moves; a listener that stores the
  bounds and does not notify costs an unchanged tick each time. A sensor is
  as large as its child, so one laid over something that is there anyway
  carries its own size, `sensor(id, div().size_full()).absolute().inset_0()`:
  with that size on a box round it, it is told a height of nothing. A test's
  frame with such a sensor fails (`src/testing/sensed.rs`). One out of
  view tells nothing, nor does one that still stands where it was last told,
  so what a view waits for before it draws is outside anything that scrolls,
  and under an id of its own each time the view starts waiting.
- An id is unique among the ids under its nearest identified ancestor, as
  gpui's are (`view_wire::identity`). A `list`, a `uniform_list` and each of
  their rows are scopes of their own: a list is filed under the id its
  author gives it (`list(id, state, ..)`, `uniform_list(id, ..)`), a row
  under its own id, else its index, and the ids inside it under the row, so
  rows need no index formatted into their ids. The host keeps what it holds
  for a view by that path (a list's scroll, a field's text and selection,
  focus), so a list's id is what brings the state in its rows back when the
  view is instantiated again, and what a widget target is named through
  (`focus_path(["thread", "rows", key, "edit"])`). An id that comes or goes
  around a field makes it another field: whoever was typing in it loses the
  keyboard, the caret and the syllable under way, as someone else's news moves
  the screen. So the ids around a field are the same in every frame that draws
  it, the first frame of new code too, and what comes and goes around it has
  none: a node without an id is no part of a path. The host keeps a list's scroll
  while each frame draws the list under that path, and makes the list anew
  once it moves to another path or comes back after a frame without it. A
  `ListState` knows the row at its top, through each `splice` too, whether or
  not the view hears its scrolls (`set_scroll_handler`), and says it, with
  what it was last asked to show, to a host that makes the list anew, so its
  reader stays there. It says all of that again with each edit until the
  host's first scroll from there.
  Children are not scopes:
  a row of data built with `children(..)` carries its own id from
  `keyed(items, id_of)`, which hands each item the id its key gives and
  leaves out an item whose id an earlier one took, so a row's id and what
  makes it unique are one value. Two rows named by one key, two lists given one id, or any id written
  twice in a scope are refused by the host, naming the id and its scope; a
  view's test fails in the same words, since `TestAppContext` holds every
  frame to the host's sanitizer.
- A row of a `list` or a `uniform_list` is as wide as its list, whether its
  root is a block, a flex or a grid, so it needs no `w_full()`; a root that
  names a width keeps it. The host lays each row out by itself, where a flex
  alone is as wide as its words, and the kit gives it the list's width
  (`src/tests/row_width.rs`). What sets a row in from the list's edge is its
  padding: a margin beside it stands outside that width.
- A style the pointer decides changes how a node looks, never whether it is
  laid out. gpui lays a frame out and prepaints it before it hit-tests the
  pointer, then paints with the pointer it reads there, so a node shown only
  by the pointer would be painted without being prepainted. The host refuses
  a frame whose `hover`, `group_hover` or file drag-over style sets `display`
  (`flex()`, `block()`, `hidden()`), and a view's test fails the same way.
  Show and hide by the pointer with `invisible()` and `visible()`, which only
  painting reads; the node keeps its box either way. In a row, say its size
  too: one that is `absolute()` with a width and a height of its own has what it
  holds built once the pointer shows it, and one without is built with every
  row, whoever points where. What is `invisible()` is
  not there for whoever has no pointer: with all it holds it is neither heard
  nor stopped at by Tab, as CSS's `visibility: hidden` is. So what it holds is
  reached another way too, by the row's menu or by a button that is drawn.
- A text field is bound from birth: `Input::new(id, &self.name, label)` and
  `Textarea::new(id, &self.body, label)` take the `TextField` of the view
  they show. The host owns the editing; what is typed lands in the field
  (read it with `self.name.text()`) and renders the view, with no listener
  written for it. `.on_change(cx.listener(..))` is for a view that does more
  on a change, and runs after the field took it. `.quiet()` is for a view
  that draws nothing of the text but what the host shows (a composer): a
  change lands in the field and renders the view only where `on_change`
  calls `cx.notify()`. A `TextField` is a handle,
  as gpui's `Entity<Editor>` is: a `Clone` of it is the same field (so
  `vec![Form::default(); n]` is one field `n` times), while equality and the
  snapshot are by value. `reset(text)` starts a new document, and
  `TextField::picked_out(text)` makes a field whose words are all selected, so
  that what is typed takes their place.
  A view that builds its own editor on a field has the rest: `tokens()` and
  `reset_with_tokens(text, tokens)` for its atomic spans, `generation()` and
  `apply(&change)` for the host's word, and `Window::dispatch(command)` to
  send what `replace`, `replace_all` and `take_in` ask. Which of them says whose
  edit it is. What the person did, or asked the view to do for them (a paste, a
  menu's pick, a line split), is a `replace`, which their undo takes back. What
  anyone else wrote is a `take_in`, on a host that has it (`Hosted::takes_in`):
  undo and redo then keep to the person's own words, wherever those stand by
  now, and the selection stays where it is in the text. Its `edits` are places
  of the text the field holds, in order and none over another; give each place
  somebody wrote at as its own, since what a place covers is taken out of the
  person's undo with it.
  The host refuses an ask of a field its frame doesn't draw, and nothing answers
  the view: several things can happen before one frame, so a view that keeps an
  ask until it draws, or the place its keyboard goes next, drops it once that
  field has left the page.
- A choice among a fixed few known when the view is written (a state filter, a format) is
  `design::segmented`, which neither wraps nor shrinks. A choice among a list read from data,
  which grows (providers, nodes, accounts), is `design::picker`: a field-like control naming the
  picked one that opens `design::picker_list` over the page at its place (its bounds from a
  `sensor`), a search field above every choice, each word typed narrowing them; ↑ ↓ walk them,
  Enter picks, Escape or a press outside closes. The list opens in its control's place; `out_from(corner,
  wide)` stands it clear of one it may not cover, over or under that. A choice that is an account wears its
  `face`. A choice's `caption` takes what its name leaves of the row and is cut first: the name gives
  way to it only past two thirds of the row. `design::picker_with(control, list)` draws the two,
  so that a list that goes leaves the keys to its control, or to what a press outside gave them to:
  write no focus call for it. Where Escape gives the keys back to something else, like the words the
  choice is made over, that is the list's `on_escape`. Where Tab goes on to what the view says comes next,
  as from a cell of a table to the one beside it, that is its `on_tab`. The view keeps whether it is open, where, the active choice, the
  search field and the list's scroll handle. Where a network finds the choices by the text typed
  (accounts, by `Found`), say so with `sought(is_answered, enter)`: the list then narrows none
  itself, says that nothing matches only once the text is answered, and leaves Enter to the view
  ("A search asked of a network").
- What is said under a field never repeats what is typed in it. The app draws a letter as it is
  typed and the view's words a draw later, so for that draw the two would differ. Say what came of
  the text (`Nothing matches`, `3 matches`): the field over it shows of what. Words name a text only
  where they are about another one than the field holds: a search that a press sent, whose answer
  stands while the next is typed, or a network's answer to an earlier text, as in Spotlight.
- A control is named from birth: `Input::new(id, &field, label)`,
  `Textarea::new(id, &field, label)`, `modal_overlay(id, label, …)`, and
  `design`'s `segmented`, `picker`, `picker_list`, `icon_button`, `divider` and `edge` take the words
  assistive technology reads; the audit catches one given none. One that holds words of its own needs
  none: the app calls it by them, less those drawn `invisible()`. So one that hides its words, as while
  it is busy, says its name by `aria_label`, and a view's test fails on one that does not.
- `design::SidePane` is a pane docked beside the rest of a view: what it wants
  (`wants(px)`, `wants_share(of_the_whole)`), its least, its most, and what it
  keeps for the rest, the line between them included. `pane(element)` and
  `rest(element)` style the two, and the host's flex gives the pane what it
  wants within them at every size, so a view asks only whether it docks:
  `cx.measure(move |size| pane.docks(size.width))`.
- `fitted(element, |size, style| style.max_h(size.height * 0.4))` gives an
  element with an id a style worked out from the size the view is laid out in
  (`src/measured.rs`): a new size moves that style on the host with nothing
  rendered, and one the style stands at costs asking it and no more. The element
  is found by the ids it stands under, so what else the view shows adds nothing.
  It is for a length the layout cannot say, such as a share of the whole pane
  deep inside boxes with no height of their own.
- `design::divider` takes the pane it sizes as a `Held` for a view laid out at a
  size (`|view, size| view.list().held(size)`, a `SidePane`'s own, or
  `Held::before` or `Held::after` the line: the size the pane is drawn at, its
  least and its most), and `design::edge` an optional one: the host draws that
  pane at the drag while the line is held. `drag` hears the width the pane was let
  go at from `divider`, the whole move and the size from `edge`. A new size moves
  a hold on the host with nothing rendered (`ResizeHandle::holds`, the wire's
  `hold`), found the same way: give a long list beside the line an id, and the
  look for the line stops at it.
  A `ResizeHandle` is `Styled`: a view sizes the box its line sits in, where
  the handle's own listeners (the wheel) hear, as it sizes a `Div`. A finger
  takes a handle by that box alone, from where it lands; a pointer also takes a
  thin one from a little beside it. So one that a finger drags is as wide as
  `Ladder::hit`, and a hairline between two panes is a pointer's. Its
  `on_mouse_down` hears where in the window a pointer or a finger took hold of it,
  and `on_drag` each move from there, so a line may go to where it was pressed.
  It says to a reader what it is, and the frame's audit holds it to that:
  `Role::Splitter` between two panes, `Role::Slider` with its value where it sets
  one, `Role::Button` with a press where sliding it to the end is an act
  (`design::slide_to`), and `Role::Group` with a description that says which keys
  where the arrows move a thing both ways. The roles that are the window's
  (`Application`, `Window`, `Pane` and their like) are the host's: a view that
  claims one says no role at all.
- A box that scrolls or hides its overflow cuts, on all four sides whichever way
  it scrolls, what hangs out of it, drawn or pressed. So it keeps as padding the
  room its children reach into: what a mark is put out over their edge by, and
  `design::hit_reach` for a press (`design::hit` reaches that far past the box it
  is told). Where that room must not be seen, a negative margin as wide gives it
  back.
- Of scrollers inside each other the innermost with room that way moves, and at its
  end the wheel goes on in the next one around it. So a box in the flow, as a thread
  open in a list's row is, leaves the wheel to what it stands in:
  `block_mouse_except_scroll` keeps the press, the hover and a file let go there from
  what is behind it, the box it stands in too, and `occlude` the wheel as well, for
  what floats over the rest (a menu, a card). `simulate_file_drop` holds a test to it. A
  test's frame that has an `occlude` in the flow fails (`src/testing/wheel.rs`), with
  nothing in the frame that scrolls too: a view shown in another's page has that
  page's scroller around it, and its own tests cannot see it.
- What stands under or over a scroller and never leaves the screen, as the field under
  a list of messages does, stands beside it in the flow, in a place of its own, and names
  it with `.scrolls(<the scroller's id>)`: the wheel over it moves the scroller. Never
  float it over the scroller for the wheel's sake. The room the scroller keeps clear for it
  would then be a height the host measures and the view draws again, so the rows would move
  a drawing after what grew. An app below wire level 109 leaves that wheel to what stands
  around it.
- What tells of a scroller and stands over it in the flow, as a post over the thread open under it,
  stands in one box with it, and the box says `.leads(<the scroller's id>)`: a wheel or a trackpad
  that goes up over the scroller brings the start of the box into sight first and goes on in the
  scroller, so nobody has to scroll a long one to its start to see what it belongs to. An app below
  wire level 113 scrolls the scroller to its start first.
- `InteractiveElement`, `StatefulInteractiveElement`, `FocusHandle`,
  `ScrollHandle` (`src/interactivity.rs`): listeners and focus become wire
  routes; `track_scroll` lets a handle move its scroller, and a move asked
  before any frame drew it goes with the first frame that does. `Window::focus(id)`
  names an element by its own id, and the SDK sends the host the whole path
  the frame it renders gives it (`focus_path` when two scopes hold the id); an
  ask that names what only the next draw brings goes with that draw, unless the
  keys are asked for again before it. `focus_next`/`focus_prev` move as Tab does.
- `Window::request_animation_frame(callback)` runs `callback` once with an
  `AnimationFrame { at, elapsed }` when the host next draws: `at` when it
  drew, `elapsed` the time since the tick that asked (or since the frame
  before, for a request that frame's callback made): a view that moves
  for as long as a key is held asks again from the callback and stops
  asking on the key's KeyUp. `cancel_animation_frame` takes a request back;
  a frame drawn for an older request runs none made after it. Tests ask with
  `wants_animation_frame()` and draw with `simulate_animation_frame(elapsed)`.
  The desktop host draws them; a host without them leaves the request
  waiting.
- `Window::event_at()`, inside a key or modifier listener or an animation
  frame's callback, is when the host took that input or drew that frame, as a time on
  one monotonic clock for everything the view hears (as a DOM event's
  `timeStamp`). A KeyUp the host made up as the keyboard left the node
  (the window went to the back, focus moved, the pane was let go) carries
  the moment it left. Events reach the view in the order the host took
  them, a tick's batch included, and the times never go back in that order.
  `None` elsewhere. In tests every simulated key, modifier change and
  frame carries `TestAppContext::input_clock()`, which starts at zero and
  moves only by `set_input_clock` and `advance_input_clock`.

## The methods

`view-wire/src/methods.rs` is the one list of what a view may ask for
(`methods::ALL`): each kind a marker type naming its request and reply (borsh both ways;
`host.widget` alone is MessagePack, because it names tree ids). The trait is
sealed, so a view cannot invent a kind. A view speaks to the host in four
ways:

```rust
// a stream: an item per change, for as long as the view runs
cx.follow::<Changes<task_contract::Contract>>((), |view, change, cx| ..).detach();
// one question, one answer
let status = cx.host().ask::<ChainStatus>(()).await?;
// a question to a program, typed by its reply
let agents = cx.host().query(identity_role::ask::Find { which: Which::ManagedBy(by), page }).await?;
// something said, with no answer waited for
cx.host().notify::<HostBadge>(3);
```

`cx.follow` is `host.subscribe::<D>(request)`, the raw stream, driven for
the view; a view that drives a stream itself (`cx.spawn`) asks for the
stream.

A program's query is asked alone, typed by the reply that answers it:
`cx.host().query(task_contract::ask::Task { task })` is `program.query` with the
program's own bytes (`task_contract::Query::Task`), answered with the task
and nothing else. A program's `Query` derives `program::Ask`, which
writes those types into its `ask` module; a reply to another question is
refused as `unexpected_reply`, so a view has no arm for the others.

An act that takes several ops goes out by `bulk::send(&host, steps)`: one `op.bulk`, or
the op as itself where the act is a single one. A network at a protocol before
`abi::version::Version::Bulk` takes the single one and refuses several before any runs.
`bulk::is_not_run_here(&refusal)` tells that refusal from every other, and
`design::sentence` says it in words, so the person reads why nothing was done. A view sends
the ops in turn instead only where each state a refusal could leave between them is one it
already carries on from: approvals-view's op and its record, pages-view's sub-page and its
link. An act that must land whole is never sent apart.

One press over several things that don't depend on each other, such as approving five requests, goes out by
`host.ask::<OpSubmitEach>(acts)`: each act a frame of its own with its own answer, said on one card. Where their
account wants the person checked, a device's own key signs them all after one face or finger, and a passkey asks for each
(`Hosted::checks_its_person` says whether the app takes it). Sent apart, each would have a card and a check of its own.
`cx.follow_guard(|view| &mut view.here)` keeps how this device checks its person (`GuardHere`), and asks an app from
before the check nothing.

A node program is addressed by its contract crate's `Contract`, the type that
implements `program::Interface`, so a view links no program's code:
`Query<P>`, `Submit<P>` and `Changes<P>` are its three methods, and
`P::NAME` is the target they carry. A `Changes<P>` item is the block's
`Change`: its height and the keys it wrote (`None` is a reopened link, or the
app back in front). The keys are the program's own:
no view reads what they mean, and what a view shows it hears by the answers it
asked for ("What changed"). `Changes<P>` is for a view that only needs to know
that a block of `P` passed. The host follows the node for every open view of an app in front, drawn
or not, and for a notifier always; behind another app, as a phone's app may be, a view hears no
blocks, and nothing is asked of the node for its `Changes<P>`, its standing questions or
`ChainHeads`. Every refusal is the program SDK's `Error`
(`code` token, `message`), one type end to end: a program's codes are
`error::code`, the host's own are `methods::refusal`. `Loadable<T>` + `cx.load`
(`src/root.rs`) hold an ask's states and snapshot `Loading`
as `Idle`.

A program the view knows only by name when it runs (a chat widget's source)
is asked with `NamedQuery`, a `Call { target, body }` answered with the
program's reply bytes as they are, and followed with `NamedChanges`, its
name answered as `Changes<P>` is. They are the same two kinds and bytes on
the wire, so the host answers them as it answers `Query<P>` and
`Changes<P>`; the view writes and reads the bytes itself (chat-view does it
by the program's schema, through `borsh-json`). An op to such a program
goes with `NamedSubmit`, the same `Call` `Submit<P>` sends, answered with
its `Submitted`.

### What another program does

A view links the contract of its own program. What it needs of any other it asks by that program's
trait (`crates/traits`, docs/roles.md, "Traits"), the way a program does, and of a role that has a crate
of its own by that (`crates/roles`, as `validators-role`), so the screen goes on working when another
program fills the role:

```rust
let page = cx.host().query(messaging_trait::ask::Messages { .. }).await?;   // a question
let ended = cx.host().act(messaging_trait::act::Post(post)).await;           // an op, and how it ended
let sent = cx.host().send(validators_role::act::Vote(motion)).await?;        // an op of a role's crate
```

`cx.stand` and `cx.keep` take such a question as they take a program's own. The SDK asks
`programs`, under that name, which program fills the role (`Filled`) within the same read, so a standing
question is asked again when the role goes to another. `host.send(act)` answers the op's `Submitted`,
`host.step(act)` makes it a step of a bulk, and `host.addressed(act)` the call of a host method that
sends an op itself. `Submit` goes to a program by its name, so of a trait it does not build. A question
by a trait that no role names (`resource`) goes to the program its address names:
`host.query_of(program, ask)`.

- **Where nobody fills the role** a question ends as `error::code::UNSUPPORTED`. Draw that as an answer:
  the part of the screen that needs it is not there, and nothing else fails.
- **`host.seated(role)`** is the program's id, for a link to its screen or an address of its things;
  `host.seat(role)` refuses where there is none. A view that draws by it keeps a `view::Seat` and follows it
  with `cx.follow_seat`, so its first picture has the link.
- **A link names a program, never a role**, whether it is opened, framed or copied: nothing that opens one
  knows the roles, and whoever a copy is pasted for has no view that would tell it. `seat.mint(chain, tail)`
  writes one at the program that fills the role now, and writes none where nobody does.
- **`cx.follow_publisher`** keeps a `view::Published`, for a link to a guide of ours: `publisher()` is the site this
  network's people get Ducktape from, ours where nobody named another, and none while it is unread, when no link is
  drawn. No view writes our address itself, since another network's people may run another Ducktape.
- **A view's code says which questions it asks and which ops it sends** (`files/query/Stat`), so a network
  that takes updates by itself brings the view once the program there takes them. One the view does without
  where the program is older goes by `query_where_known`, which answers `None` there and holds no update.
  What a role lets a program leave out (a feature of its crate, `Interface::OPTIONAL`) goes by
  `query_where_offered`, `None` where the program leaves it out: draw nothing of it there, neither the control nor a
  word that it is missing.
  An op held as the role's `Op`, not as its type in `act`, may be any of them, and the view then waits for a
  program that has them all.
- **Never compare an id with a program's name** to learn what a thing is. `view::talk` reads what a link names
  that was said somewhere (`named`), what its place is called (`label`) and one message (`message`);
  `view::renamed` says which program an id names now.
- **A contract of another program** is linked only where the screen is no use without that very one
  (docs/roles.md, "Who may know a program by name").

A query of many keys, answered of each in order (`Vec<(K, T)>`, as hierarchy's `Trails` answers its
addresses), is followed with an `Each<K, T>` where the keys change as the view goes: `follow(keys, limit, cx, ask,
of)` asks them `limit` to a question, each question standing by itself. A key that comes or goes asks its own
question and the last one alone, and one that is refused leaves its keys as they were heard. One `cx.stand` over
all the keys would ask every one of them again each time one came.

The labels of the duck:// links a view draws come from `labels::Labels`: `show(chain, links,
limit, cx, of)` asks each linked program's `link_previews` (`store::labels`) by that program's own
schema (`schema::read_for`: the code's schema section, read with `blob.section` once per code for
the whole view however many readers in it ask at once, so the code itself stays on the host), its links asked `limit` to a question and those questions all at once.
Each question stands apart: one whose answer moves is read again and no other, one that is refused leaves
its links as they were heard, and a link that comes or goes asks its own question and the last one alone,
since a full question all of whose links are still shown stays as it is. New code reads them all again.
`label(link)` is what the program calls
the thing, none where it names nothing, has no `link_previews`, or was refused before it named it.
`show` draws the view again as a link reads otherwise; `show_then(.., then)` hands `then` the links that
do in its place, for a view that keeps something of each link: it goes over those and no other.
A program labels its things; the app itself and its screens are its view's to name, so a link to one reads by the
names the sidebar and its search show: the view's `NAME`, and in its `PLACES` the name of the screen the path opens. A view
names there each screen it has a link for. They are read out of the manifest in the program's code (`schema::screens`), or of
the view listed under that name where no program stands behind it, once per code and kept on this device, and said in
the language the view that draws the link speaks. What a program answers of an empty path, which is the app, is not read as
a name. An app whose view was not read, as another network's never is, goes by its program's own name.
`schema::program_title` reads just the title of a running program, not a standalone view or a tool description.
`Accounts` follows this read when a view draws a `Names::program_title`. A missing or blank title is `None`.
A reader that already has the running code id can ask `schema::introduction_in` for the same view name and
description. The name comes as a pair: the English name to compare with a catalog and the spoken one to
show. Where there is no view description it reads the program's `about` from its tools section. Neither
name nor description identifies the program: both come from the code itself.
`place(link)` is where a link leads as a person reads it: the screen by its name, else the app and the path,
`Tasks · 1175`, with the network's name before
it on another and with no part that is only an id something made up (`design::is_made_up`), so a call's
`call/call-9b77…` reads `Huddle · call`. `shown(link)` says it where there is no label.
`under(link)` is the caption of a `design::LinkCard`, the line under the title where nothing says how the thing
stands: the app and the path without what the title says already, so `Now` never stands over `Now · now`, and where that
leaves nothing, what the app is for (its view's `DESCRIPTION`). The caption stands empty, as tall as before, where it
would say the title again, and a card given
none has no such line: what it shows says that itself. Unfolded, a card writes its title out whole and,
where it says how the thing stands too or shows it whole, hands the view it frames `Given::titled`, so that
view says neither again; it sets the view in from its sides and its foot, so a view draws no inset of its own
there. The card's
label is `title(link)`: none while it is on its way, for which both its lines stand empty and their
words come at once, and where the program gives no label the screen's name, else the name of the file the path
ends in, else the app's. Neither a part of a path nor a program's id is a title. No line shows an address
that a person is not there to copy.
`labels::Standings` is the same reader of `link_standings` (`store::standings`): `answer(link)` is how
what a link names stands, none for a program with no such query. `labels::Glances` is the same reader of
`link_glances` (`store::glance`): what stands there now, for whoever reads it, in a few words beside its
name, where the link with no path is the program itself. `labels::Things` is the same reader of
`link_things` (`store::things`): the thing a link belongs to, what a line calls it and whether the line stands,
for a view that keeps lines of programs it knows none of, as the sidebar does. `heard(link)` tells that none from a
link not answered yet: a link of another network, or one that does not read as a link, is asked of nobody
and so has its none at once, as has one whose program only refused so far. `said(link)` is none there
still, for a view to which "it says nothing of this" is an answer, as it is to the sidebar. `moved()` is
another number once any link reads otherwise, for a view that keeps one thing made of them all. `labels::of_link::<Q>(host, link)` asks any of them of one link inside a view's own read, for
a reader that must know before it draws the line at all, and `labels::of_paths::<Q>(host, program, paths)`
of many of one program's, as approvals-view asks what the rooms an op names are called.
It needs `Program`, `Store` and `Blob`. chat-view, pages-view, forge-view and files-view draw
through it; a markdown document's bare links are `markdown::labels`.

`links_found` (`store::found`) is what a program finds of its own by the text a reader typed. The sidebar
asks it of every program that has it (`schema::part_in`, which keeps no more of a code than that one query
needs), so what your program holds is found in the app's search and on the phone once it answers, with
nothing else to register. An agent's `network_search` asks the same, and beside it `links_inside`, for what a
program keeps no index of the words of.

A program a view links no contract of is asked by name: `schema::read(host, program)` reads its
interface and `schema::ask(host, program, &interface, &query)` writes a query of it from JSON, asks it
as the reader and reads the answer back, or says why there is none (`Unanswered`: the program takes no
such query, it was refused, the answer does not read). What it answers is shown whole, its height too, so
it stands to the byte. `schema::ask_listing` asks the same for a reader of a page's items: the page's
height is found by the interface, where the reply names one before anything of no fixed length, and a page
that differs by it alone is no news. `design::unread` words an interface that did
not read. A reader that knows the one query it will ask reads `schema::read_for(host, program, query)`,
as much of the interface as that query needs, which goes with the view's state: the labels,
`view::preview`, harness-view's lines said and conversations-view's offers do. Chat-view's widgets,
conversations-view's program posts and json-render's `queries` read it whole.

`while_drawn(held, child)` holds a value for as long as `child` is drawn: one a frame no longer draws
is dropped once that frame is taken, and a kept row (`cx.memo`) goes on holding its own. What a view
does only while a thing is on its screen hangs on such a value's `Drop`. It adds no node: `child` is
filed as if it stood there alone, a list's row by its own id. An `Element` that lowers to its child's
node says so with `defers`.

When a block comes, in the reader's own time, is `block_clock::BlockClock`'s to say (`at`): an estimate
from the tip a node applied last at its network's block time. When a block came is `came`, the same
estimate back from the tip, for a fact kept with its height and no time. `read` takes the newest block's
own time from `chain.facts`, since the `time` of `chain.status` is when the network was founded; both need
`Chain`. In a test `cx.host().at_tip(status, time)` stands the chain at a tip and tells the two apart.
A network's blocks may come slower than its block time, so a view that says a time hands its clock each
head with the blocks it says one of (`heard`): the tip is taken once that moves a time by a minute, or to
another day, and the answer says to draw. So no time stays on a page after it has passed, and a page does
not draw at every block.

A view's code says whom it asks and for what, and no view lists it: `host.query`, `host.query_all`,
`Submit`, `Query` and `methods::Call::op` and `Call::query`, for a program found by its role or an act of
several ops, each leave a mark in the code that calls them (`program::asks`), and pack writes them into the
code the view is packed as (`ducktape.asks`). A network then brings no view that asks a program for what the
version there does not read before that program's own update, so a new question is asked with `host.query`
and nothing more. Where the view stands without the answer and a network should have it at once all the
same, it is asked with `host.query_where_known`, which leaves no mark. Its `None` says only that the program
is from before the question, never that the answer is nothing, so the view does not read it so. An ask
written by hand (a `Call` with a body encoded in place, an op put inside a vote) leaves no mark either, so
nothing waits for its program.

A cursored listing is read one of two ways. `host.query_all(|page| ask)`
follows it to its end: the closure is handed the page to ask for and puts it
in the question, and the rows come back as one list. That page asks for every
row there is, so a list is one round trip however long it has grown, or as
many as its program cuts it into; no view says how many. Only where a row is
so dear that one question may not pay for them all, and its program does not
end a page by what it spends, does a view say how many an answer holds:
`host.query_all_by(limit, |page| ask)`. Both are for a list that is whole by
nature (a roster, a settings list), which a screen searches, counts or draws
all of, and for an ask answered with a `PageResponse` or `PageRows`;
`host::all_pages` is the same walk over a page-asking closure of your own, for
a listing in another shape. `Paged<T, V>` (`src/paged.rs`) holds it
a page at a time: for a history. It is a slot of the view `V` that shows it,
built from the same page-asking closure and an accessor that finds the slot in
the view (`at`), so its rows are the view's own state, read by reference. It
notifies the view when its rows move and runs the view's `on_moved`, if given.
The `uniform_list` that draws it (through the view's `cx.processor`) hands it
the rows it lowers (`show`), and the next page is asked for when they reach past the rows
held, one read out at a time. The list has `count()` rows: the rows held and,
while the listing goes on, one more that the view draws as loading. The pages
held stand ("What changed"): when one's answer moves, the pages held are walked
again from the first, and only what is new is asked: where rows came or went the
walk goes on to the next row a page held ended on, and from there with the pages
held after it, once the first of them begins with the row that follows. One new
row at the top asks one page, whether two pages are held or twenty. The closure
runs for a page held only once an answer it was given moved, so what it makes rows
of is what it asks through `reading.host()`; where it reads anything else that
changes, the view says so with `reread`, which runs it for every page held. What
the closure asked the host beside a program's query lasts only where the method
says so (`Method::lasts`: content found by its id). A page that heard anything else
is run at every walk until all it heard lasts: a refusal, that no node holds the
content now, a program's interface that could not be read. The list keeps
the rows it was read to, so as the top grows its last pages go, and are read again
when the list reaches them. That holds for a listing whose cursor names the last
row it gave, and a page that shows that row: where the closure leaves out the rows
a page ends on, the walk asks on until a page held ends on a row it shows. Where a
cursor counts rows (a repository's commits), each page then
holds other rows and the node answers each again; where a write outruns a
listing's cursors (forge's repositories by activity), the list asks every page
again. A read refused keeps the rows held and `refused()`
says why: it is asked again after its program's next block, as the list is
scrolled to where it goes on, or by `reread`, a person's Retry, whose press takes
the refusal away until the read lands, so the list says it reads. `failed()` is a
refusal with no rows to keep. A button that asks for the next page calls
`more`, not `show`, which asks nothing twice for one drawing; where that page was refused it
is asked alone, and no row above moves. `read_anew` asks
every page held again, whatever stands, and tells its closure once they are
read: for a view that draws what it sent until the listing says so itself. Dropping or
replacing the slot cancels the read on its way. Both follow one rule for a cursor the
program refuses `stale` (it was handed out before a write): the read starts
over from the first page, and the refusal is never shown. Any other refusal
is the answer.

A log grows at its top, and each row that comes in there takes the row a person is about to press
from under their pointer. So a log is built with `.stays()`: once the node has answered it, its rows
stand, what comes above them is counted (`newer()`), and `design::show_new` at the end of the list's
head says "Show 3 new", whose press (`show_newer`) brings them in with every page read so far. Only
the first page is asked as rows come, never one more. Where more came at once than a page
holds, the count is of those seen and says so ("Show 100+ new"). Rows drawn from what the app
remembers, and a list that had none, take the node's answer whole, as the person only just opened it.
A view calls `start_over` where a person opens the list anew: its newest page, at once. `known()` is
every row read from the newest, shown or not, for what is said of them elsewhere. A list whose rows
change in place, or that a person watches as it moves, does not stay.

Every account's face is drawn by `design::face(wearer, size, theme)`, whoever
it is and whichever view draws it, so one account looks the same everywhere:
a `faces::Wearer` says what the account is (identity's own `Nature`: a person,
an agent with its standing, or a program, a computer and a resource, which are
drawn alike), the name it goes by and what is known
of its picture. That is the picture identity shows the account with (`Who`):
its own, or the one the network lends a person or an agent that set none. An
account's own record does not say the lent one, so a view that read a record
draws `faces().of(number)`. Where the network lends none, a person and an agent
wear a pattern drawn from their name (`design::pattern`); no view brings a face
of its own to put there. A program wears its letter on a square. An agent that
no longer acts, suspended or revoked, wears its face
faded, on every screen. While the picture is on its way, and while the name or
the being is not read, the face is the plain ground: nothing stands in for a
face that is about to come. An account identity cannot say the being of wears
its first letter in grey, neither a person's face nor an agent's. What is no
account at all, such as a group, everyone or a key none holds, wears that letter
too (`Wearer::nobody(words)`), since a plain ground there would say a face is
still coming; words alone are drawn so by `design::initialed`.
Whose something is, where a face is too small to tell, `design::name_tag` says
in words on the colour that account's own pattern is drawn in, and `design::name_edge` puts an edge of
that colour around what they are at.

Whether anybody reads at all is `nobody::Nobody::of(chain_id, account, key)`, from `HostSession` and
`WatchKey`: none while a reader is here or the app has not said, else no account on this network, a
locked key, a key that could not be opened, or no key at all (`Nobody::ReadsOnly`, `KeyState::Absent`:
whoever came by a link that only reads, or a guest whose key does not sign here). No account is to
come there, so a view leaves out each control that needs one, a field to write in, a button that makes
or joins something, and invites nobody to make an account. Elsewhere it says why nobody reads: a list of
what is the reader's then draws `nobody.screen(id, glyph, "your quickchats", ..)`, with the way to
Account, where a key is opened and an account made; a control that is off for it says
`nobody.before("join a channel")`. A page that needs a reader for what is done in it opens with
`nobody.line(id, said, ..)`: that, and the way there, and nothing for whoever only reads. A view that
draws the line itself names the button with `nobody.way(cx)`: none for a reader with no account on an
app before wire level 127, which takes them nowhere.

What a host does from a wire level on, with no method of its own that `host.methods` could list, is
asked with `cx.host().is_at_level(level)` while drawing. The frame that first asks carries the question;
it is no until the host has said its level, and the view is drawn again then.

Who an account is comes from one place, `accounts::Accounts`, which asks identity for the accounts a
view draws and no others. A view keeps one (`#[serde(skip)]`), makes it first in `attach` with
`Accounts::follow(cx, |view| &mut view.accounts)`, and draws from it: `names()` is what each is called
and `faces().of(account)` its `Wearer`. Drawing one not read yet is what asks for it, up to 20 in
one question, and each question stands, so a name or a picture that changes is drawn again by itself.
`faces().stirring(account, stirs)` answers a `Worn`: the same face, what the view says its agent
is at, and the pictures the account shows for that, whose bytes are read only for a face that says it.
The view declares `Capability::Program`; one that declares `Capability::Store` too draws at once, before
identity answers, whomever any view of its program has read on this device. What one reads is added to
that, and a network that is away takes nothing from it.
Until it is read a name is empty and a face the plain ground; only `mention` and `spoken` write a
number then. What a press is called where its words are a name alone is `spoken` (`aria_label`): a
press that says nothing is a fault the tests stop at.
`follow_then` also calls the view back when one of them moves, for what it makes from names.
`names().network(..)` is what identity says a linked network is called here (its accounts' `home`), and its logo, asked the same way, and `names().group(id)`
what ownership calls a group, "kitchen (group)". `Counts` says how many
people, agents and programs there are, and `Found` finds accounts by what a person types, a page at a
time (`look`, `show_more`). No view reads everyone (`Which::Every`): a test in identity
(`crates/system/identity/src/tests/listed.rs`) names the one page that may.

**A search asked of a network** is asked again at each letter, and its answer comes some frames
later. Two things hold until it does:

- What the last text found stays, and so does that it found nothing: a letter neither empties the
  list nor says again that it reads. `Found` keeps those of the last answer whom the text typed finds
  too, by what each is called, in the order identity lists them (`identity_role::name::found`); where
  that is nobody, its `before` is all the last answer listed, for a list to go on showing. A `Paged` listing asked
  in place of another takes the other's place with `.after(last)`; a program whose rule a view does
  not know (a task found by its number, a page by a word in it) shows the last rows as they are.
- What acts by itself on the first result, as Enter does, acts only on an answer to the text typed,
  and waits for it where it is out (`Found::is_of`, `Found::is_out`). A refusal answers nothing: say
  it, with a way to ask again, and let go of what waited. A row the person walked to or pressed is
  theirs, and runs at once. Judge the text and the row as Enter comes, by the view's own state,
  never by what the last draw captured: a letter and an Enter may come before one draw.

`Found::is_of` answers at once where a shorter text already found everyone it finds, so in most
networks nobody waits.

Each picture's blob id is read once, with
`blob.get`: a picture is a blob (identity's card names it, `avatar`), so a view
that draws faces declares `Capability::Blob`. One no node answered for, while
the network is out of reach, keeps its plain ground and is asked again once the
app says it is connected, and at each block after the one that stood: the same
view declares `Capability::Host` and `Capability::Chain`, which those come
under. Left out, the app refuses them and a pattern stands for each picture, so a test of such a view
stops as it draws the first account it knows (`Faces::portraits`). What an account of a linked
network is, its `Known` says once that network has sent a card that does, which may be never.

A picture the network holds as blobs (a file's chunks, in order) is
`blob_img(ids)`, each id `sha256:<hex>`: the view hands the host the ids,
never the bytes, and the host reads them in one request, decodes the
picture and draws it at no more than the window's pixels. Until it lands
the image draws its `with_loading` child, and its `with_fallback` child
where the read or the decode fails. The view's memory holds the ids
alone, whatever the picture's size; its width and height for layout come
from the first blob's header (`picture::picture_size`), a photo's as it stands
upright, since a camera may write one on its side. `picture::fit(natural, room)` is the
size a picture draws at in the room there is, and `picture::in_its_shape(picture, size)`
draws it at that size, or in a narrower column as wide as the column and as tall as its
shape then makes it, so what stands under it stands right under it. It is a block with the
picture in it, since a flex column gives a child that has an `aspect_ratio` the height of
the width it asked for, however narrow its `max_w` then makes it. A picture people zoom
into by hand keeps a `closer::Closer`, and `closer::InRoom` says what a zoom
round a point or a move makes of it, never past the picture's edges, and where
it lies then. What preview each
file gets (a picture, a video, a sound, text, a page, a json-render spec, a `.schema`
record or a plain file row) is
`file_preview`'s one judgement, for every view: `of_type` reads a file's declared
media type (else its name), `of_bytes` its first bytes, `of_name` its name
alone for a listing, and `content_type` names an upload's type. `picture`
tells what picture bytes hold: `picture_format` the raster formats every host
decodes (PNG, JPEG, GIF, WebP and BMP), and `svg_size` an SVG's size as usvg
reads it. An SVG is a picture only where the host draws one:
`file_preview::Shows::of(hosted)` reads that from `host.methods`
(`Hosted::draws_svg_pictures`, wire level 73).

`Session` (`methods.rs`, `cx.follow::<HostSession>`) is what every view is handed:
`connected`, `chain_id` (the network as `<label>#<salt>`), `signer` (the seated
key, hex), `account` (its account number, `None` until the host resolves one),
`endpoint`; an item per change. Read "who am I" from `account`; no view asks
identity for it. A link spells the same network `<label>-<salt>`, so a view never
writes `chain_id` into one: `ducklink::mint(&session.chain_id, program, &tail)`
is the link, or `None` where no network is named.

A view names a program by the id in its contract crate, and a network may run that program under
another. The app leads there what a view asks and sends (`query`, `watch`, `changes`, `describe`,
`submit`, `bulk`, `allow`, `farewell`), to the view's own program first, and opens a link that
names it either way. It reads nothing inside an op or a query, so an id a view writes there, in a
conversation's address or in a link that may leave the app, and one it compares with an id the
network answered, is `session.runs_as(contract::PROGRAM)`. An app from before `runs_as` tells a
view none, and the id stays as it was asked.

`KeyState` (`cx.follow::<WatchKey>`, `host.key`) is this network's device
key as the host holds it: `Closed`, `Opening`, `Open` (its public key, hex),
`Password`, `Locked`, `Failed` (why), or `Absent` when this device holds no
key for the account and none will open here. Read whether the key is locked or
still opening from it, never from an empty `signer`: the key's item of a
move comes before the session's. A host older than it refuses it
`unknown_request`.

## Keeping things on the device

A view keeps small things of its own between runs (a collapsed group, a
sort, a read cursor) in the host's store, under the `store` capability:

```rust
let store = cx.store();
// a future: `Ok(None)` where nothing is kept under the key
let collapsed = store.get::<BTreeSet<String>>("rooms/collapsed");
// nobody waits for these
store.set("rooms/collapsed", &groups);
store.remove("rooms/collapsed");
// the keys under a prefix, in byte order
let keys = store.list("rooms/");
```

A secret (a sign-in's key, anything that acts as the person somewhere
else) never goes in that file. `store.secret_get` and `store.secret_set`
keep it in the OS's own store of secrets on this device instead, under the
network, the seated key and the view's program, so no other view reaches it
and it goes to no other device. What a person wants on each device of theirs
is a secret of the secrets program (crates/app/secrets README). Both calls
answer once the device has it:

```rust
store.secret_set("dc/2", Some(&key)).await?;
let key = store.secret_get::<DcKey>("dc/2").await?;
store.secret_set::<DcKey>("dc/2", None).await?;
```

With no key seated they are refused `session_locked`, with no node
`not_connected`, where the app keeps no key store `no_secret_store`, and
when its key store says no `secret_store_refused`. A host from before them refuses `unknown_request`. A view
that can't keep a secret holds it in memory for this run and says so; it
never falls back to `store.set`.

A view signs something in the person's name, apart from an op, with
`key.sign` under the `key` capability:
`cx.host().ask::<KeySign>(Signing { purpose, message })` answers the seated
key's signature, in the form that key's scheme proves a frame with (64 bytes
or an SSHSIG blob for Ed25519, `personal_sign` for secp256k1, the WebAuthn
assertion envelope for a passkey). The key signs under one namespace,
`program::view_sign::VIEW_SIGN` (`ducktape/view-sign/v1`), over
`program::view_sign::statement(<the view's program id>, purpose, message)`.
The host picks the namespace and the view id, so a view can't make the key
sign a frame, a consent or another view's statement, and a program checks
the signature with `ctx.verify` over the same bytes. Only a person's press
or key in the view asks it (`needs_gesture` otherwise). With no key unlocked
it is refused `session_locked`. No other namespace a person's key signs
under is a prefix of `VIEW_SIGN` or has it as a prefix
(`view_sign::prefix_related` is false for each), so not even a passkey's
plain `namespace ‖ message` concatenation makes one namespace's bytes another's.
A network's id is a field of a frame's body, never a namespace. A host from
before it refuses `unknown_request`: a view reads that as "this app can't
sign yet".

A view of a program that keeps MLS groups asks the device's member of them through the host, under
the same `key` capability: `key.mls` carries one `mls_keys::Call` for a program and answers the
call's answer, and `key.mls_turn` is a turn on that member, exclusive across every view and process
of the device. The host holds one member per program for that program's own view and refuses any other
view, a view it embeds included: an embedded view that needs sealed text asks its embedder
(`host.frame_ask`). `mls_keys::Asked` is the view's side of it (crates/lib/encryption/mls-keys).

A value is the view's own borsh bytes (`view::store` has the same calls
over a `Host`). Ordinary `store.set` writes stay on this device,
apart per program (its panes and its notifier share them, and
`store.changes` tells each instance the keys another one set), per network
and per account: two accounts signed in on one device each keep their own,
a key the account moves to reads what the account kept, a key that holds no
account keeps a set of its own, and with no key seated the device keeps one
set. The first time an account's set opens on a device, the host carries
into it what that device kept under the account's own keys: each key's set
from before it held the account, or from while stores were kept per key (app
change 843). A set the account already has on that device stands as it is.
Until a node has said which account the seated key holds, a `store.*` ask
waits; it is answered once one has, also where it said the key holds none
(an app from before app change 1121 leaves that ask waiting). `Session`
names no account in either case, so a view cannot tell the two apart by it.
Changing the key first refuses the pending call. A view instance never outlives the key
it was seated with: when the seated key moves to another, or the session
locks, the app (since app change 125) starts the view and its notifier again
fresh, with nothing carried in memory. No socket, request or state of the
old key's runs on under the new one, and the new instance's first
`host.session` names the new key and reads its account's store. A first unlock,
from no key to a key, starts nothing again: a view running with no key
reads the device's set until then, and reads what it keeps again when
`Session.signer` changes. They last across restarts:
a file in the app's data folder on a desktop, in the app's own sandbox on a
phone. Nothing caps a value or the number of keys but the device's disk; a
write the disk refuses is refused `host_fault` in the system's words. Each
set rewrites the program's whole file, so what changes often stays small.

`store.list` is newer than the rest: a host older than it refuses it
`unknown_request`, and a view reads that as nothing kept and goes on with
its defaults. The test host keeps a store of its own (see Testing).

### Settings shared across an account's devices

The host keeps no preference of any view. A view that shares chosen settings across its
account's devices declares them with files-sealed's `settings` (`field` names and `children`
prefixes ending in `/`, each a flag, unsigned number, text or list of texts) and keeps them in
its program's personal Files folder itself, sealed, over the generic methods: see the
files-sealed README. Everything else a view keeps stays in `store` on this device.

Where a list stood is kept the same way, through `view::scroll`: an
`Anchor` (the id and seq of the row at the list's top, and how far into
that row in pixels) under `scroll/<route>`, the route being what names the
list's place to the view (chat's timeline uses the room's id).
`scroll::get(host, route)` reads it as the list opens. A `Keeper` writes
it from the list's scroll handler (`ListState::set_scroll_handler`, which
hears each settled move), `None` while the list follows its tail, which
removes the key. One write is out at a time; when it lands, the newest
anchor of each route that moved meanwhile goes next, and
`known(route, anchor)` records what a read found, so an anchor the store
already holds is not written again. The store trails the list by one write
at most, so nothing waits for the app to go to the background or quit,
which a view never hears. The offset is within the anchor's row: rows that
measure differently above it on the next run don't move it.

## Lanes

A view that declares `Capability::Lane` reaches a node on a halo lane under its program's own name:
`lane.call` for one answer, through the connected node, and `lane.follow` for what the node goes on
saying (`cx.follow::<FollowLane>(LaneFollow { lane, node, ask }, ..)`, wire level 121), over a link of the
app's own to that node where one holds and else through the connected one, which nothing tells the view or
the lane's program. `ask` is in words
of the lane's program, whose placement there judges who may hear: the app signs the ask as the seated
account, for this node and lane alone (`program::lane_follow`), and the view signs nothing. What comes is
`LaneHeard`: `Opened` and then `Bytes`, cut anywhere, until `Finished`. Where the way it came by went, the
app's connection or that link, the app opens the stream again and says `Opened` again, so a view that would
not show the same words twice counts the bytes it has.

A lane of another program's is followed where that program's own view names it in `SHARED_LANES`, by what
follows the program's name. The two keep apart what the names say: the program judges which accounts hear what
there, and its view says which of its lanes another view may ask on their behalf, so a lane that takes a sign-in,
say, answers no view but its own. One not named is refused `not_shared`. A view passes on the lane, the node and
the ask as the program that knows them gave them, and reads the bytes by that program's contract. Ask only
where `Hosted::has` lists the method.

## Live tracks

A view that declares `Capability::Live` publishes and subscribes to tracks
in its program's rooms, through the connected node and off consensus: the
four `live.*` methods, and two helpers over them in `src/live.rs`.
`Track::publish(cx, LivePublish { track, mode, priority }, on)` owns a
publication (dropping it unpublishes) and numbers what it sends (`send` and
`next_group` in stream mode, `send_latest` in datagram mode);
`live::subscribe(cx, LiveSubscribe { track, from }, each)` decodes what a
track carries. A track's message may gain fields at its end: a view built
earlier reads the ones it knows. A new kind of message is a new track. Who is in a room is `cx.follow::<LiveTracks>(room, ..)`.
Build them in `attach`, as any subscription.

The node lets an account into a room only as the view's program granted
it, in rows the program writes (`program::live::grant`) and the node reads
from blocks. An ask the rows do not cover yet hears `Waiting` and stays
open; the node answers it on the block that writes the row. A view that
opens a room submits the op writing the row on each `Waiting` (a
reconnect that still waits tells it again):

```rust
let mine = LivePublish { track, mode: LiveMode::Stream, priority: DEFAULT_PRIORITY };
self.mine = Some(Track::publish(cx, mine, |view, item, cx| match item {
    // the view's own: submits its program's op that writes the row
    Ok(Publishing::Waiting) => view.join(cx),
    Ok(Publishing::Subscribers(count)) => view.listening = count,
    // the host's queue to the node was full: a full state in a new group
    Ok(Publishing::Cut { .. }) => view.keyframe(cx),
    Err(refusal) => view.refused = Some(refusal),
}));
```

`not_granted` is this account's grant taken back: the request's last item;
a subscription whose publisher lost its grant ends `publisher_gone`. The codes
each method ends with are in its doc in `methods.rs`.

A call's media never crosses the view wire: the view places pieces and the
host captures, encodes, publishes, subscribes, decodes, draws and plays
(`src/media.rs`). `camera(id).publish(track)` and
`microphone(id).publish(track).muted(muted)` publish what the device
captures while the piece is placed (the host picks the mode and priority by
the kind), and a muted microphone's device is closed: its `MediaState` is `Starting` until it is unmuted and open again
(older apps go on saying `Live`); `remote_video(id, track)` draws a person's picture and
`remote_audio(id, track)` plays their voice (zero-size, out of the layout's
flow), each subscribed while placed. A publishing piece needs
`Capability::Live` beside its device's (`camera`, `microphone`); a remote
piece has no device, and needs `live` alone. A piece's `MediaState::track`
says where its track stands (`Waiting`, `Up { subscribers }`,
`Ended { code }`), and a view answers its `Waiting` as it answers a
`live.publish`'s: with the op that writes the row.

A `remote_audio` is placed in a turn of the view, and a view gets none while a
phone is locked. So a call places `room_voices(id, room)` too: `.hears(["mic/"])`
says how the names of its voices' tracks start, `.except([..])` which of them
never play, such as the reader's own, and the host plays whoever comes up by
itself. The `remote_audio` placed for them later is that same voice.

What a piece's track carries is one format for good, so any host reads any
other's; another format is a track of its own. A picture track is in stream
mode, each object a `PicturePart` (`view-wire/src/track.rs`). A voice track is
in datagram mode: each object is one Opus packet, 20 ms of 48 kHz mono with a
coarse copy of the packet before it, `VOICE_PACKETS_A_GROUP` of them to a
group, and an object's number is its packet's place there.

`video(id, file)` plays a video file the same way: the host fetches the
file's blobs from the network, plays it in the element's box with its sound
while the piece is placed, and holds its picture still while `.paused(true)`.
It needs `Capability::Sound`. Its `MediaState` is `Starting` until a picture
is drawn, `Live` after, `Gone` once it has played to its end, and
`Unsupported` on a host that plays no video (`Failed` says why one did not
play). `at_ms` says where it is, as a sound's does, and `length_ms` how long the
whole is, 0 until that is known and always 0 from an app that cannot take it
elsewhere. `.track(&handle)` with a `PlayHandle` lets the view do that:
`handle.go_to(at_ms)`, held or not, and after its end too.

A picture that moves, as a GIF does, plays by itself and tells the view nothing,
which is right wherever it is one among many. `img(..).plays(Plays::new())` has it
tell the same `MediaState` and take the same `PlayHandle`, by which `hold()` and
`go_on()` have it stand and go on. A picture is at one moment wherever it is
drawn, so the app keeps whether it stands, the last word on it counts in every
place that shows it, and a view keeps no choice of its own but draws what it is
told: `Playback::Idle` for one that stands. Until somebody chose, it does as the
device has pictures do. A picture that never moves tells nothing at all, so a view
need not know which it has.

A view draws none of this by hand: `design::Played` keeps where a video or a
picture is and `design::play_line` draws it ("What moves, and when it rests").

`sound(id, file)` plays a sound file the same way and draws nothing, so a view
places it at its root and draws its own player: `.paused(true)` holds it where
it is, and `MediaState::at_ms` says where that is as it begins, at each second,
as it is held and at its end (`Gone`). It goes away with the element, so one in
a list's row would stop as the row scrolls off.

`spotlight_row(row)` is where the app draws one row of its search window, for a
view a person can pick to lay that window out. Such a view follows
`WatchSpotlightFound`, orders and groups the rows as it likes, and draws
headings and words of its own around them. To lay out asking an agent too, it
asks `Host::hosted` in its `attach`, follows `WatchSpotlightAsk` where that
lists it, and draws that while it holds an item. It declares `Capability::Spotlight` alone and `DOORLESS`, or it does not
build. `crates/app/spotlight/view` is the one the app itself carries.

A voice the view keeps is a take. A `microphone(id).track(&mic)` with
`Capability::Recording` beside `Capability::Microphone` records from
`mic.take()`, called in a press, to `mic.keep()`. `on_level` hears how loud it
is meanwhile and how long it is by then (`Level`): a level may stand for more
than a tenth of a second, so the length is read, never counted.
`MediaState::taken` hands over the file and its length once it is kept. The file
is held as a picked one is (`file.read`, `op.put`, `file.release`). `mic.stop()`,
or a frame without the piece, throws it away. Both ask the host first:
`Hosted::records_takes`, `Hosted::draws(NodeKind::Sound)`.

`Textarea::token(id, div)` and `Input::token` draw `div` in place of every
token of that id in the text, a mention as its person's face and name;
`Hosted::draws_field_tokens` says whether the host does. The `div` takes the
token's id as its own, so ids inside it meet none of another token's.

`InteractiveText::draw_over(range, div)` does the same in a text that is read:
`div` stands on the line in place of the words at `range`, and a press, a
selection, a copy and a screen reader still meet the words
(`Hosted::draws_text_ranges`).

`Textarea::read_only(true)` is a text whose words a person chooses: a finger selects in it with the phone's
own handles and loupe, no keyboard comes up, and `on_change` hears what is selected
(`TextField::selection`, `TextField::selected` for the words). `TextField::select(range)` chooses in the view's
name, so a sheet of words can open with its handles standing. An app from before it lays no handles over one on an iPhone
(`Hosted::selects_where_only_read`).

`InteractiveText::on_aux_click(ranges, listener)` hears which of `ranges` the second button went down
on, a finger was held on, or the Menu key asked about, so a menu can be of the very link under the
hand. The nodes around the text don't hear that press. In an app from before it they hear every one, as
they hear one beside the ranges, so what the menu does without a link stays with them. A link drawn as
a card hears it on its link: `design::link_card_hearing` puts the listener there.

## When a view renders, and who decides

A view renders on the tick after it called `cx.notify()`, once however many
times it called it, and at no other time but its first frame, a host that
lost its tree and a new size that moved what it measured. The view decides:
nothing in the SDK notifies on its behalf for something only the view can judge.

What a frame draws is what read the entity that notified, and nothing around or beside it. The view's
`render` reads the view, so the view's own `cx.notify()` runs all of it but the parts and memos it
keeps, and one from an entity the view holds runs the parts that read that entity: a letter that
changes in a room of a thousand costs that letter if it is a part of its own (`## Child entities`). An
entity nothing drawn read draws nothing. So whoever moves something a render reads notifies the entity
that holds it, or the one that draws it: another entity's notify brings nothing else along.

A draw reads the state and does nothing else. `render`, a list's rows and a tooltip's build may run
at any time and any number of times, so what they show must already be in the state: it goes in where
the input, the answer or the block that moved it is heard. A `cx.notify()` made in a draw is dropped,
as gpui drops it. A debug build, which every test is, fails at one, at a question, a store write or
any other word to the host, a task started, a global set, a widget command, an event sent, and at a
draw that leaves the view's serialized state otherwise than it found it (`src/drawing.rs`).

- What follows from the state as a whole (the words not sent yet, where the view stands, the
  questions an open screen asks) is brought in line in `cx.observe_self(|view, window, cx| ..)`, taken in
  `attach`: it runs once the window the view opens in is known, and after each update that notified,
  once, before the draw. What one input moves belongs in that input's own handler.
- The title and the place the app shows are said with `cx.set_title(..)` and `cx.set_showing(..)`,
  which tell the app only what differs from what it was last told.
- While the host draws the view's pane no more (another pane fills the window, a phone shows another
  page) the view is not drawn, and everything else goes on: it hears its answers, keeps its state,
  runs `cx.observe_self` and says its title and place. The host tells the SDK (`Event::Drawn`), and
  the view has nothing to do for it: a `cx.notify()` made meanwhile is kept, and the view draws once,
  from the state it holds, as the pane is drawn again. That draw plays nothing: what came or moved
  while nobody watched stands. So what must go on in a pane nobody sees never sits in a draw.
  `TestAppContext::simulate_drawn` says it in a test.
- What a view follows for its draw alone, as the chain's heads for the ages in a list that stands behind
  a closed menu all day, it lets go of while nothing draws it: `cx.observe_drawn(|view, is_drawn, cx| ..)`
  tells it. `HostVisible` is another fact, whether a person has the view before them: what counts as read
  goes by it, a game's clock, and what a person coming back must find read anew. It is `false` for a pane
  in plain sight in a window behind another, so what follows by it stands still there before the person's
  eyes. That a pane is hidden is told ahead of whatever the view is told next, never by itself, so
  one hidden and drawn again with nothing between is told neither.
- One thing cannot go on without a draw: a microphone, a camera, a voice or a followed picture opens
  as the tree first holds it. A view that may place one with nobody there (a call it is in, a door it
  waits at) says `cx.set_draws_unseen(true)` in `cx.observe_self` for as long as that lasts, and is
  drawn as if it were seen. Told `false`, it is drawn once more, so what it opened goes with it.
- What only the draw can find missing (a face on screen, a row a list was scrolled to) the draw
  notes: `Wanted::note` (`design::wanted`), and `cx.heed(&wanted, |view, wants, cx| ..)` hears it
  once the draw is done, as gpui's `use_asset` starts a load for the element that lacks it.
  `Faces` and `Paged::show` do this. A read that comes upon something beside its own answer (what
  chat calls the room an agent works in) notes it the same way, so it is heard whichever read it was.

The rule: a block, a stream's item or an answer notifies only when something
the view shows moved by it. An open view nobody touches does no work for a
block that wrote elsewhere, or for a read that lands what is already there.
What a view keeps but does not draw (a room's newest message, the chain's
time under an age that reads the same) it stores without notifying, and it
hands an embedded view the same `given` until what that view draws moves. The
test host holds every view to it for a block: a head the view asks the host
nothing for, that draws a frame which comes out `unchanged`, fails the test,
and `conformance`'s `view_heads` fails a view that follows `ChainHeads`
with no test sending it one.

- The size it is laid out in is measured where the render needs it:
  `cx.measure(|size| ..)` answers for the size now, and the SDK keeps the
  question with its answer (`src/measured.rs`). While a window or a pane is
  dragged the host tells the view each size it passes; the questions are asked
  again of each, and the view renders in the frame an answer moves in, at no
  other. So measure what the layout is decided by, not the size:
  `cx.measure(|size| size.width >= px(640.))` is one question a drag moves once,
  `window.viewport_size()` is a question every pixel moves. What the host's
  layout can say (`flex_1`, `min_w`, `max_h`, `relative(0.4)`) needs no measure.
  Never keep a measured size in the view's state: a listener or a drag measures
  again when it runs, where nothing is kept of it. A `uniform_list` holds rows
  past its pane, so it renders only once a taller pane shows more than those.
- `cx.follow::<D>(request, each)` subscribes to the host stream `D` and runs
  `each` per item, a refused item included, and does not notify: `each` calls
  `cx.notify()` when the item changed what the view shows. An item that only
  starts a read draws nothing; the read draws when it lands. The `Task` it
  returns is the subscription, as gpui's `Subscription` is: `.detach()` it to
  follow for as long as the view runs, or keep it and drop it to stop.
- `ChainHeads` is the view's clock, one item a block. A head notifies only
  when something the view draws from the chain's time reads otherwise at it
  than at the time the view last drew (an age's words, a clock's label, a mark
  that moves a pixel). So the view says the time where it hears it, `cx.time_is(head.time)`, and its
  draw asks it as it asks the size: `cx.timed(|now| design::ago(now, sent))` answers what the closure
  makes of the time, and the memo or part that asked is drawn again once that is another answer, at no
  other block. Where the view already shows an answer before the first head, `cx.by_time` asks the
  closure with `None` then, `Some(now)` once the time is known: a date turns red only when known to be
  late, and the first head that leaves it as it was draws nothing. An age is an element of its own, `design::aged("sent", sent, design::ago)`, so the frame
  is its words. A view keeps no time it drew, compares none, and walks no rows to find what aged.
- `cx.follow_then::<D>(request, each, ended)` follows the same way and, once
  the stream ends (the host's last item, or none), runs `ended` with the
  refusal it ended on if its last item was one. A refused item alone is not
  the end: a host may refuse an item and go on. Keep its `Task` in a field
  and clear the field in `ended`, and the field says whether the view still
  hears the stream.
  `cx.log_refused(what, &refusal)` writes a refusal nothing on screen waits
  for to the host's log, under the view's `NAME`.
- `cx.load(self, work, |view| &mut view.slot)` reads `work` into a `Loadable`
  slot. What the slot shows stays until the answer lands: a value stays on
  screen (`Loadable::Reloading`), a slot with nothing to show (`Idle`,
  `Failed`) shows `Loading`. It notifies when, and only when, it changes what
  the slot shows: a read that lands the value already there draws nothing. A
  read that must blank what is shown first says so in its own line,
  `self.slot = Loadable::Idle;`. The read lives in the slot: replacing or
  dropping the slot cancels it, so a newer read supersedes an older one.
  What a view shows it keeps in a `Reread<T>` instead, which reads itself again ("What
  changed"); `cx.load` is for what is read once, such as the text a form opens with.
- `cx.land(work, |view, answer, cx| ..)` hands the answer, the value or the
  refusal, to the closure and does nothing else; the closure notifies if it
  moved anything. It is for a write, or a read that does more than fill a
  slot: in gpui's words, `cx.spawn(async move |this, cx| { let answer =
  work.await; this.update(cx, |view, cx| ..) })` in one line. `.detach()` the
  task it returns, or keep it beside what it reads: a newer one stored in its
  place cancels the older.
- `cx.hear(work, |view, answer, cx| ..)` is `cx.land` for work that answers no `Result`, which is
  how a sent op ended: `cx.hear(async move { host.ended(P::NAME, sent.await).await }, ..)`.
- `cx.see_out(work, |part, answer, cx| ..)` is `cx.hear` for work that ends though its part was let
  go of meanwhile, such as a commit whose form was closed: the part stands until the answer landed
  and what it emitted was heard. It returns no task, since nothing cancels it.
- `cx.once_all_landed(|view, cx| ..)` runs once every answer the tick brought is in the state. It is for
  what is worked out from several of them: each answer is handed over and drawn from by itself, so a
  hundred that land together would else have it worked out a hundred times. The view keeps whether it
  asked already, as the harness view's `settle_soon` does.
- `cx.once_all_answered(|view, cx| ..)` runs once no answer is to come to anything the view asked, what
  an earlier answer made it ask included. It is for what must be shown whole or not yet. It names none
  of the reads, so one added later is waited for too. A draw that is due goes first, since drawing asks
  as well: a name or a face that is not read is asked for by what draws it. It waits for no stream but a
  question that stands, since any other may have nothing to say. Ask it after the first read is out, or
  nothing is.
- `cx.once_read_anew(|view, cx| ..)` has all that the view keeps read again, each answer from the node
  itself, and runs once those answers, and what they made it read, are in the state and drawn. A press whose
  op landed is let go of there. It names no read, so one added later is waited for too, and it waits for
  nothing but reads: an op whose card is still open holds no other button. A read that is refused, or whose
  slot was let go of, ends the wait as an answer does.
- `CardOpens` is that rule for a view in a link's card, whose every new height moves what stands under it, an
  Approve button among it. The view holds one, builds its card in every draw and hands it to `card.shows(id,
  built)`, which leaves it out until it opens, and calls `card.settle(linked, |view| Some(&mut view.card),
  cx)` last in its `cx.observe_self`, when what follows from what was read is asked for. A card that is built
  only once it opens has no names yet and grows as they come. It can't ask for the names in what the host lays
  out itself, a list's rows or an embed. `linked` is how what the link names stands: `Linked::ToBeRead`,
  `Read`, which opens the card once all that was asked is answered, or `Missing`, refused or gone, which opens
  it at once to say so. A card that opened stays open, so what is read again in it says that it is. A view
  whose state holds what its card shows keeps this beside it, and new code draws the card as open as it was. Only
  drawing asks `is_on_its_way()`, in a view that lays its card out before it shows: what bounds a read, such
  as the list a view lays, stands before the card opens as it does after, or the card waits for every page
  there is.
- The theme, the text size, a touch screen, the reader's offset, the languages they read, the words their
  network puts and a window that moves what a draw measured (`cx.measure`, a list's rows), or that is told
  before there was a draw, notify the view, so what follows from them follows in `cx.observe_self` too. All that a tick
  says of the window is taken in before anything is heard of it, so a view that opens on a phone, or
  comes back on one from its snapshot, is never settled as if it stood on a desk.
- A list the host scrolls renders when it needs rows it does not hold.
- A `Paged` reads its next page after a draw whose list reached past the rows it holds
  (`paged.show(range)` in the list's processor). It notifies its view, and runs its `on_moved`, when a page lands, and
  when an answer it follows lands rows that differ from the ones held or a refusal.

Native tests catch the one-way mistake: a change to the view's serialized
state without `cx.notify()` panics (debug builds). They cannot see a
`#[serde(skip)]` field or a child entity's state: notify for those yourself.
`TestAppContext::renders()` and `ticks()` count what the view did since it
opened, so a test can pin that an event draws nothing.

## What changed

A view shows answers, and an answer is read from rows whose keys and tables are the answering
program's own business: it may keep them otherwise from one version to the next, and say so to
nobody. So a view never looks at a key to learn what moved. It lets its questions stand
(`program.watch`): the node keeps what each answer was read from, whichever programs' rows those
are, answers the question again at a block that writes any of it, and says so only when the answer's
bytes differ. A program declares nothing for this, and moving a table changes nothing for any view.
An answer whose bytes differ only by the block it was read at says what it said before
(`Ask::says_the_same`), so nothing below runs or draws for it.

- `cx.reread(self, |view| &mut view.slot, |view, reading| work, Self::read)` reads `work` into a
  `Reread<T>` slot. Each question `work` asks of `reading.host()` stands, `query`, `query_all`
  and `NamedQuery` alike. When answers move, the work runs once more, `Self::read` that starts it,
  after every answer that came with them is heard and with those that did not move served as they
  are: ten questions moved by one block cost one read. The node works a question's answer out whole
  again whichever part of it moved, so what a view shows of many things that move apart, such as who
  is at work at each link on screen, it asks a question for each thing. While a read is out a second one
  waits for it to land: a read replaced at every
  write would never land on a network that writes every block. A value on screen is never taken away
  by a refused read: it stays `Ready`, and `slot.refused()` holds the refusal until the next answer
  lands. `slot.failed()` is only a read that never landed a value. Both stand while the view reads
  again by itself, and give way where a person's press or key reads again, `failed()` to `Loading`, so
  "Try again" is seen to try and a second refusal comes as new. A view with
  other things under the refusal asks `slot.unread()`, which is `failed()` and holds it until that read
  lands, and draws it with `design::refused_again` while `slot.is_tried()`, so that nothing there jumps.
  A value may hold a refusal of its own, of a part it was read without: its Try again calls
  `slot.try_anew()` before it reads, and `is_tried()` is true until the answer lands, though it says what
  stood there. `cx.reread_then(.., then)` runs `then`
  after each landing, a refused one included. An answer may move while the read is still out, and the
  slot then lands what stood before and is read once more by itself: `slot.is_behind()` is true from a
  read's start until nothing newer comes, in that `then` too. So a view that waits to see what a press
  did ends its wait only once the slot is not behind. A slot about to be read for something else (another
  folder) is emptied by `slot.set_aside()`: the read still out is let go, and what the slot showed, a
  refusal too, is handed back with no read of its own, for a page that still draws it; `*slot =
  Loadable::Idle` lets go of that too. Either way what a person had tried again there is forgotten, for a
  try is the read that is out and no other.
- `cx.reread_showing(self, |view| &mut view.slot, shows, |view, reading| work, Self::read)` is for a
  view that draws only part of an answer. Every answer is kept in the slot, and the view is notified
  only when `shows(&view)` differs across the landing, a refusal's and a first `Loading`'s included.
  The slot is `#[serde(skip)]`: the test host fails a saved field that moves with no `cx.notify()`.
- `cx.stand(self, |view| &mut view.slot, ask, |reply| shown, then)` is the slot of one question. It
  may be called from `cx.observe_self` or from its own `then`: the question the slot holds is not asked
  again, another one takes its place, and what is shown stays until the new answer lands. After
  `slot.ask_anew()` it asks the same question again, and `then` runs though the answer did not move:
  so a view knows it has read what an op of its own wrote. A question the
  program refused is asked again by itself, as below; a person's Retry asks at once, and blanks the
  slot first (`self.slot = Reread::default()`).
- `cx.keep(|view, reading| work, |view, read, cx| ..)` runs `work` the same way and hands each
  result that differs from the last to the closure, which draws nothing by itself: for what lands in
  more than a slot, or shares one with other reads. It lives as long as the `Task` it returns.
  `cx.keep_with_whence(..)` hands `Whence` over with each result: `Memory` while some of it is as the
  view last heard it, and once more, as `Node`, when a node has given all of it, moved or not. A view
  that says a value is the present one asks for it.
- `cx.watch(ask, |view, answer, cx| ..)` is one question for as long as the `Standing` it returns is
  kept, each new answer handed over, drawing nothing by itself. `standing.asks(ask)` says whether it
  is that question.
- `slot.rest()` lets go of what stands and keeps what is shown, for what a view hides itself (a
  closed pane); the next read of it asks again. A read still out when the slot is told lands what it
  read, and nothing is followed after it. A pane the host does not draw needs none of this: what
  stands goes on standing, and only the drawing rests.
- An answer lands in the slot that holds its read and in no other. So a view that keeps what it showed
  for a place a person left may put the slot away whole: where `|view| &mut view.slot` finds the next
  place's slot as the answer comes, nobody is told it, and the slot put away is read again once it is
  back. `slot.set_aside()` is how such a slot is put away with no read out. A `Paged` keeps to the
  same: where nobody was told an answer of its meanwhile, it `is_at_rest()` once it is back, and
  `reread` goes on with it.
- A view that starts from its state asks its questions anew, and each is answered at once as the
  view last heard it, a slot it keeps `#[serde(skip)]` included: with no node in reach it shows what
  it showed. The node's answer moves only what differs, and once a node has answered, a read that
  begins hears nothing remembered, not even one that another read's landing begins. One begun before
  ends as it began, so a list whose rows ask again of what they were answered comes whole from what
  was last heard, and never waits for the node once per ask. A refusal that holds no node's word
  (`host::unheard`) takes none of it away. A read that fails over remembered answers lands no
  failure: it is made again of the node's. What a read asks of the host itself is remembered where it
  lasts and is small: a program's manifest (`BlobManifest`) that this app could read, and what one
  query needs of a program's interface (`schema::read_for`). A manifest it could not read is asked
  anew, since the app after an update may. A content whole (`blob.get`, `blob.section`), the store and
  all that may change are asked anew too, so what is made of them is not in the first picture.
- The names of the accounts a view last showed stand in its first picture, those of a linked
  network included: `Accounts` meets them as it begins, and asks for each one drawn all the same. A
  face's picture is a content, and comes after.
- A view that goes leaves the answers that what it shows was made of, the pages its lists have read on
  to included, so the next one shows the same. A newer answer to one of those questions does not take
  its place: what a read under way has heard, or one that was refused, is not shown yet, and half of it
  would make the next view wait for the rest.
- What a view asks outside these, and no node answered (`host::unanswered`), it asks again when
  `AskAgain::due` says so: at each block past the newest one told so far, and once the app is
  connected again. An answer that did not move is not told twice, so a standing question says nothing
  of a node that is back. `due` answers `false` once the host tells nothing more. Keep one `AskAgain`
  until something is answered, then let it go: it wakes the view at every block, and it needs
  `Capability::Chain`.
- What a view reads of the network at each of the chain's heads it asks on `cx.host().at_heads()`. A
  network that does not know the question, or does not tell this reader, says so a second later too
  (`host::stands`), so such a refusal is given back with no request until the view is drawn again after
  nothing drew it. `Host::ask_refused_anew` says that it may be answered now: a person tries again, another
  reader or another network came, or the heads are back after a silence. Any other refusal is asked again at
  the next head. A read a press makes goes on the plain host, or the press would do nothing. A refusal that
  stands is one quiet line with no Try again.
- A question refused because no node is connected is asked again as the app says it is connected, by
  the slot itself, in a view that declares `Capability::Host`; in another, by its next read.
- A read whose connection gave way to another (`stale_connection`) reached no node, and no view hears
  of it, standing or not: the host asks it again by itself, and where the app still has the view on the
  connection of before, once the app tells the view something or the person does something
  (`src/host/reads.rs`, which lists what counts as a read). A write is told, since its sender decides
  whether it goes again, and `design::sentence` says of it that the app had just reconnected.
- The clock moves no answer: a program that says what is due by now wrote nothing when it came due.
  Ask it for the times and compare them with the head's (`ChainHeads`), or, at the head where a time
  the view holds has passed, `slot.ask_anew()` and read again. Once for each such time: a page made of
  several reads that are begun again at every head never has them all where they take longer than a block.
- Only questions to programs stand. What a read asks of the host itself (`blob.get`, `chain.ask`) is
  asked again when an answer beside it moves, or when the read is made anew. Where it got to no node
  (`host::unreached`), the read is made anew by itself as `AskAgain::due` says so, whether it failed or
  its value says what is missing: so a pane opened before the node is up loads once it answers. That
  too needs `Capability::Chain`; a view without it reads again only as above.
- What is written and then read back is read of `cx.host()`, never of `reading.host()`: a standing
  question asked twice in one run is answered once, so the second would hold what the write replaced.

A read runs whole when one of its answers moves. A page made of many answers that move apart gives
each a slot, or a `cx.keep`, of its own, and puts together what it draws once, after all a wake moved
has landed.

A question that needs no other's answer is sent without waiting for it. Each answer is a round trip,
long on a phone, so a read that asks ten things one after another is late by ten of them, and one that
asks for each row in turn is later with every row. `host.query` sends as it is called and
`host.query_all` once it is first polled, so what is independent is made first and then awaited
together: `futures::try_join!`, or `try_join_all` for a question a row. After a screen opened in a
test, `cx.reports().len()` counts how often it waited, and is the same for one row as for many.

A read that asks much is one large value, tens of kilobytes for a whole page, and each `async` block that
awaits it holds it twice. So what takes a read (`cx.reread`, `cx.load`, `cx.land`, `cx.hear`) boxes it first,
and the task holds a pointer. In a `cx.spawn` of your own, `Box::pin` such a read before the block takes it:
unboxed, its task is twelve times as large, and making one for a whole page takes more stack than a test's
thread has.

A question that stands costs the node a run at each block that writes what it was read from, and the
view a tick when its answer moves, so ask what is drawn and no more: a listing that carries a field
nobody draws moves whenever that field does, and a slot is best filled with what the screen says of a
row, not the row it was said from. A `PageResponse` says the block it was read at, and so does a field
named `height` of a reply that answers by its fields. Two answers that differ by that alone say the
same: no read runs again for the second, no `watch` or `keep` hears it, nothing is drawn. Only
`schema::ask`, which knows no type, takes them for two. The node
judges by bytes, so it still sends the second, whole, each time a row it was read from is written:
a program answers a long listing readers follow with `store::PageRows`, which says no height. What
`then` does after an answer runs at every landing, so it notifies only when it changed something drawn.

A node or a host that stands no question refuses `program.watch`; the same calls then ask again after
each block that writes the program asked, so a view is written once. A question the program refused
stands like one it answered, on what the refusal was read from. A node from before that says it stands
for nothing, and it is asked again after each block that program writes, until it is answered, and once
more as those blocks begin to be followed, for what was written in between. A reader the node refuses
the program's blocks too is not asked for again.

In tests `host.stand::<P>()` makes the fake node stand the questions of `P`, each answered from the
`Query<P>` handler; `.moved()` runs them again and says the answers whose bytes changed, as the node
does at a block, `.could_not_answer()` says the node could not, and `.standing()` counts them. An
answered `op.submit` does the same for every program that stands questions.

## The `View` trait

`View` (`src/root.rs`) is everything the host reads about a view, how it is
built and how it joins the host: `NAME` (the tab and catalog name, in English as each text of a manifest is:
"What the manifest shows", below, has the other languages), `DESCRIPTION` (one
catalog line, `""` by default), `ICON` (its icon where the app shows it
small, named as `svg().path(..)` names one the app bundles, the Lucide set
as `"icons/<lucide name>.svg"`; `""` by default, and then, or for a name the
app lacks, the app shows the name's initial; the test host refuses a view
naming one the app lacks), `TINT` (the colour of its tile
where a list of programs shows it: a `Tint` by name, `Tint::Blue`, whose light
and dark values are `design::tile`'s, which a view reads as `theme.tile(tint)`
and the app reads too; `Tint::None` by default, the neutral
tile), `PACK` (what it says, in every language it brings; `None` by default, for a view written in
English alone, "The language a view speaks"), `CAPABILITIES` (the `methods::Capability`
halves of the kinds it asks through, `&[]` by default: a method whose
capability is not listed is refused `undeclared_capability`; a view lists no
programs: it addresses any one by its `Program`'s `NAME` with `op.submit`,
`program.query`, `program.watch` and `program.changes`, and each program decides what it
answers and admits), `MIN_WINDOW_WIDTH` (the narrowest pointer window, in
rems, at which every essential element is visible and nothing is clipped,
default `Rems(30.)`: on a desk the app never lays it out narrower, never
sizes a window holding it narrower unless the desk or screen itself is, and
a narrower window scrolls it sideways; a frame another view embeds it in
lays it out at the frame's own width whatever this says; a touch screen seats the view at its
own width whatever this says, so it is not lowered for phones),
`WINDOW_WIDTH` and `WINDOW_HEIGHT` (the size, in rems, of the view's own
area in a desk window or a pop-out as it opens, the app's title bar and
border around it: `Some(design::rem(420.))` by `Some(design::rem(780.))`
for a phone-sized view, clipped to the desk or the screen; `None` by
default, the app's share of the desk on that side; a window the person
moved or sized stays as they left it, and a phone ignores both). All three
are a whole number of px at `design::ROOT` (`design::rem(300.)`, not
`Rems(18.7)`), `MIN_WINDOW_WIDTH` and `WINDOW_HEIGHT` are at least 1 px and
`WINDOW_WIDTH` never under `MIN_WINDOW_WIDTH`, or the view does not compile (`Manifested::bytes`, and its tests in
`src/tests.rs`),
`new(window, cx)`, the state on
first mount (`Default::default()` unless the view says otherwise), and
`attach(window, cx)`, which runs on every mount, first or restored from a
snapshot, and starts what the view follows and reads. Subscribe in `attach`,
never in `new`: a restored view is not built again, and only what `attach`
starts follows the host after a redeploy. The snapshot is the view's own serde
as named MessagePack (`src/snapshot.rs`), taken whenever the host asks,
mid-work too: a `Task` does not cross, so `attach` asks again for what the
state says it wants (`Loadable` snapshots a read in flight as one to read
again; a field the snapshot of an older build lacks starts as `Default` has it, and the rest stands; the struct of a child entity it carries says `#[serde(default)]` for the same), and a task or a mark that only spins is `#[serde(skip)]`. What a person typed or drew is the
view's until the chain has it (What a person wrote, below). Derive `Default`/`Serialize`/`Deserialize`
and keep `Task`s out of the state (`Loadable` does). A program's type that
derives only borsh goes in the state as its bytes:
`#[serde(with = "view::borsh_bytes")]` on the field
(`src/borsh_bytes.rs`). What new code is to go on from and no draw of the view reads, such as where a
list stands, which the host moves with no draw, says `#[serde(with = "view::undrawn")]`
(`src/undrawn.rs`): it is in the snapshot and moves without `cx.notify()`. The snapshot crosses a redeploy in a running app, and
the app keeps the one of a pane that leaves on its own disk, as plain bytes, to open the pane
where it was for as long as the app runs, and seals the one of each pane that stands open as the app
goes, to open the next start with it. The time the view last said goes with it, and its ages stand in
the first picture. So do the words it says ("The language a view speaks"), and the answers that what it
shows was made of, which answer its questions in the next instance, in every read begun before a node
does ("What changed"). So nothing sealed or
private goes in it (a decrypted name, a sealed file's text, the words of a draft in a sealed place):
keep it `#[serde(skip)]` and read it again, or keep it sealed in the store (files-sealed
`keep_sealed`). A person's shared settings (files-sealed `Shared`) may go in it: the view's store holds
them in the clear on the same disk. No view is owed it at a launch: an app may keep none (an older one, a device with no
key store), and another network starts the view from `new`. So what must outlive the app's run (a
fold, a way picked, a size set) goes in the store, read in `attach` and written as it changes
(Keeping things on the device).

### The person's shortcuts

A key that does something of the view's own is a `Shortcut`, a const named once and listed in
`View::SHORTCUTS`. The app's page of shortcuts then shows it under the view's name, and the person gives it
another key or none there, with no word of the view in the app:

```rust
const PEN: Shortcut = Shortcut::new("tool/pen", sentences::pen, &["d"]).while_not_typing();
impl View for Board {
    const SHORTCUTS: &'static [Shortcut] = &[Shortcut::BOLD, PEN];
}
```

- `Shortcut::BOLD`, `ITALIC`, `CODE` and `FIND` are what every view does alike: one choice holds in all of
  them, and their words and keys are the wire's.
- Its name is a `Words`: the app says it in its reader's language, of those the view brings, also for a
  view that speaks English alone. Its id is kept for good: the person's choice is filed under it.
- A key that types (a bare letter, or one with Shift alone) needs `while_not_typing()`, or the build fails;
  `while_typing()` is for what acts on the words being written. Two that are never heard together, as one
  in a picture's viewer and one in a list, say so with `in_part(..)`, and may then have one key.
  `on_a_mac(..)` gives it other keys on a Mac.
- A symbol is written as it is typed, with no Shift (`"!"`, `"secondary-("`): that is how each platform hands
  it on.
- `.on_shortcut(PEN, listener)` hears it anywhere in the element, `.on_own_shortcut(..)` while the element
  holds the keyboard itself, and `.capture_shortcut(..)` ahead of all that is inside it, as a find is. Each
  takes the keys in force and stops them there, so never write a key in `consumes_keys` or compare one by
  hand. A field claims `PEN.claims(cx)` and asks `is_claimed`; a listener of your own asks `is_pressed`, and
  what a key held down does ends by `is_let_go`.
- What the view says of a key is read from it too: `PEN.tip("Pen", cx)` is "Pen (D)", or "Pen" while it has
  none, and `PEN.said(cx)` the key alone. `cx.tip("Undo", "secondary-z")` writes a key that stays as it is.
- Moving, opening and leaving (the arrows, Enter, Space, Escape, Tab, Home, End), and copying, pasting and
  undoing, are the same everywhere and are no shortcuts of the view's: hear them by `on_key_down`. Space alone may be
  one by `.on_own_shortcut(..)`, on an element it neither opens nor presses, as a huddle's room, where it is held down
  to talk.
- An app before level 112 lists none of it and tells no keys, and each shortcut is heard by the keys it
  came with. A test gives one another key with `cx.simulate_shortcut(PEN, &["p"])`.

### The app's menus and help

The app names no page of any program. A page a person should reach from one of the app's own menus is a row
the view puts there, and what they should know of the view is a section it adds to the app's help:

```rust
impl View for Settings {
    const MENUS: &'static [MenuRow] = &[MenuRow {
        menu: Menu::Account,
        route: "policies",
        icon: "icons/lock.svg",
        name: sentences::policies.english(),
        about: sentences::who_may_write_what_you.english(),
    }];
    const HELP: &'static [HelpSection] = &[HelpSection {
        title: sentences::inviting_someone.english(),
        says: &[sentences::press_your_name_and_invite.english()],
    }];
}
```

- `Menu::Account` is the menu over the person's name and the account's part of a phone's Settings,
  `Menu::Network` the network's page in the app's Settings, `Menu::Node` the menu of the node the app
  talks to, which a phone has on that network's page, and `Menu::Computer` what the app's Settings say of
  the computer it runs on, which a phone and a web page have not. They stand beside the app's own rows
  (Lock, Add a device…, Copy node address, the switch of this computer's halo).
- For menu rows that open a card, list their routes in `View::MENU_CARDS`, for example
  `const MENU_CARDS: &'static [&'static str] = &["book"];`. This changes only the menu press.
  Earlier apps ignore that part of the row and open the same route as a page.
- Views of the group `Settings` come first, then the others as the app lists them; a view's rows keep its order.
- A press opens the view with the row's `route` as its `host.route`, or at its front where the route is `""`.
- `about` says what the row opens where its name does not, else it is `""`: a phone draws it under the name, a
  screen reader adds it.
- A section of help is a title over paragraphs of one line each. Say what the view shows and what a press
  there does, and nothing of the windows, keys and menus around it: those are the app's to tell. The view in
  the `sidebar` role is told of only while the app draws it, and puts no rows: no window opens it.
- Each text is a sentence the manifest says, under `the_manifest_says` in the pack ("What the manifest shows is a
  sentence too", below), so any network may word it. A row and help lead to a page and do nothing by themselves: what
  a person allows, gives away or may do is said on that page, in a sentence no network words.
- Both stand in the manifest, so they are there before the view has run and while the network is away. What
  depends on what the view has read has no place in them.
- An app before level 126 lists none of it, and shows rows and help of its own.

### What a person wrote

An edit the chain has not answered belongs to what it edits, never to what is on screen. Another
page, a closed sheet, a new account or a new instance of the view changes what is shown; none of
them may drop the words or the reason they were refused.

- Key an unsent edit by the account that wrote it and the thing it edits, and address every answer
  by that key. Leaving puts the edit by under its key; coming back takes it up again.
- A draft goes when its op is `Applied`, not when it is sent. Refused, it stays with the reason
  beside it, and where the thing is not on screen the reason is said on what is.
- An op in doubt ends too. At the first block past its `until` none can carry it any more: read
  whether it landed, and if it did not, say so as a refusal, with the words kept. A read that would
  tell how an op ended and fails is said the same way. The next save reads again, then sends.
- What a person wrote and no block has carried lies in the view's store, never only in its snapshot,
  which ends when the app does. It is written there as it changes and goes once nothing of it is
  unsent. The words of a sealed place, or of one not known open, lie there sealed and are in no
  snapshot. A choice or a one-line name may start afresh; a secret (a key, a sign-in code) is kept
  in neither.
- An op whose answer the last instance never heard is never applied twice. It goes again under the
  same request id, whole and unchanged, where its program answers a request id once. Where the
  program does not, it goes again only once no block can carry the first any more, or by the
  person's own press.
- An edit is sent only while the account that wrote it is seated.
- A save carries only what its writer changed and names the text it was written over, and two people's
  words go into one text (`crates/lib/text/both-edits`) where the chain orders them: in the program that
  keeps the text, as its op lands. No view asks a person to choose between two texts, or says that
  something moved and leaves them to begin again. Only a text no op can read, a file's contents, is put
  together by its view: refused as stale (`Ended::is_stale`), it reads the file again, puts both in and
  sends that over what it read. A field is `disabled` while its words are out, so nothing typed is lost
  to the answer.
- What somebody else writes in a text a person has open goes into the field with `take_in`, never
  with `replace` where the host has the other ("What is gpui and what is ours"). Put in as the
  person's own, their next undo takes the other's words out, and the view sends that on as an edit
  of theirs.

`view::unsent` keeps such records for a view, in one of two ways.

- **`Records`, for what a press sends**: a form, a review, a prompt. The view says what stands
  written (`Writes::written`), a record a thing, and takes up what the store holds
  (`Writes::take_up`), so every pane shows the same words and none sends them by itself. A pane
  typed in since, or whose write is still out, does not give way to what the store says. A thing on
  its way to a block stands as it went (`Writes::is_out`), and what another pane wrote of it meanwhile
  is taken up once the block has answered. Until the
  store has answered a view for its writer, words that show there and were not typed or pressed in
  it are from before the view kept records: they stand where the store has none for the same thing,
  and give way where it has some, which were written since. So `Writes::written` may say more once
  the writer or a room is known, and the old words it then shows are not taken for new ones.
  `Records::follow(cx)` in `attach` keeps them so: it weighs what is written after each update, and
  the store's answer once everything its tick brought is heard, so what is typed in that tick counts.
  A view whose words are of a sealed place seals them as they go into the store (`Writes::keep_words`,
  `Writes::kept_words`, with `files_sealed::keep_sealed` and `kept_sealed`), and has neither them nor
  the records in its snapshot (`Writes::IN_SNAPSHOT`). It calls `Records::settle` at a change it draws
  no frame for, and `Records::starts_anew` where its session is somebody else's.
- **`Slots`, for what the view sends by itself**: a page being edited, a drawing. Two panes that
  both held it would both send it, so a thing lies in the slot of the one pane that sends it, whose
  turn (`store.turn`) that pane holds. Once the pane is gone its turn passes, and the pane that gets
  it goes on with what is there (`Sends::go_on_with`). What is recorded stays out of the snapshot
  (`Sends::recorded`), so no two places hold the same words. A host without turns, as a browser is,
  keeps no slot: there the words live in the snapshot alone. `Slots::follow(cx)` in `attach` records
  what stands after each update.

  `Sends::unsent` is asked after every update, so it says what is unsent and never the whole of a
  long thing. What a long thing stands on, the page as heard or a drawing's objects, it names in
  `Sends::parts`: each `Part` is written by itself, and written again only once the view says
  another in its place, so a letter costs the words unsent and the part it moved however long the
  thing is. Keep a `Part` for as long as its words are the same. Parts are written before the words
  that stand on them and taken off after, so the record is whole wherever the app is cut off, and
  they stay while the thing is open, sent or not, since the next letter stands on them too.
  `Sends::go_on_with_parts` is handed them all.

A view uses one of the two, since both keep their records under `unsent/<account>/`. A record
outlives the code that wrote it, so its shape changes as the snapshot's does, only by what an older
one still reads as. One the view cannot read is left where it lies.

`pages-view` (`crates/app/pages/view/src/records.rs`) and `sketch-view`
(`crates/app/sketch/view/src/records.rs`) keep pages and boards in `Slots`; `forge-view`
(`crates/app/forge/view/src/drafts.rs`), `harness-view` and `chat-view` keep their forms and prompts in `Records`,
`quickchat-view` its older unsent questions there, and `email-view` (`crates/app/email/view/src/letters.rs`)
its letters, sealed; `conversations-view` (`crates/app/conversations/view/src/kept_drafts.rs`) keeps
each draft of a message in a record of its own making, since a post under way goes on in the pane that
sends it while the others show it. A test for it types, sends, types again, leaves,
and only then lets the host answer; another opens the view anew over the same store
(`FakeHost::share_store`, `TestAppContext::close`).

## The language a view speaks

A view says each sentence by its name, and what the sentence says is data. So a language is added with no edit of a view:
its lines stand in a file of each crate's `pack/` and come with the program to every network that runs it. A network that
wants a sentence worded its own way, or a language no program brings, puts lines of its own in its `profile`, and they are
said there alone.

**What a crate says is in its `pack/` folder.** `pack/en.json` holds the English of each sentence by its name, under
whether a network may word it, and a file beside it each other language, today `pack/ko.json`, where a name has two texts:
the English it was translated from and its line. A letter of another script in `en.json` stops the build, since every
language is translated from it. What the view's manifest shows stands in a third part, `the_manifest_says` (below).

For Korean, use the words Korean speakers would use with a colleague so the line reads naturally: a familiar
English word is fine, but a whole sentence left in English is a translation gap.

```json
{
  "a_network_may_word": { "left_the_room": "{who} left {rooms, plural, one {# room} other {# rooms}}" },
  "no_network_may_word": { "approve": "Approve" }
}
```
```json
{ "left_the_room": ["{who} left {rooms, plural, one {# room} other {# rooms}}", "{who, particle, 이/가} 방 {rooms}개에서 나갔습니다"] }
```

A line is ICU MessageFormat: `{name}` for a value, `{count, plural, one {# room} other {# rooms}}` for a count, whose forms
are the language's own by Unicode's CLDR, `{count, number}` for one grouped by thousands, `{name, particle, 이/가}` for
the particle a Korean word takes, and `{name, lower}` for a label an English sentence writes small (`crates/lib/text/language`).
A value takes one of these at a time. A sentence that takes no value stands as it is read, with no sign quoted. None begins
or ends with a space, which a translation loses: a space between two sentences stands in the code.

**Its build script reads the pack.** The crate names `sentences` in `[build-dependencies]`, and its whole `build.rs` is one
call. `lib.rs` opens with the macros and ends with the pack.

```rust
fn main() {
    sentences::build();
}
```
```rust
#[macro_use(as_is, say)]
extern crate view as _;
..
view::sentences!();
```

A program that draws nothing does the same with `sentence` (`design` for a crate such as the founding that uses it).
It answers in its reader's language with `sentences::PACK.speech(&languages).saying(|| say!(..))`.

The build fails, naming every line at once, where a language leaves a sentence out, has one that is no more, translates an
English that has changed, takes a value the English does not give or leaves out one it shows. So whoever changes a sentence
changes it in each language we bring, in the same change.

**A language is added by its files alone**: `pack/<tag>.json` in every crate that has a pack, each whole, since
`tools/check-sentences.py` refuses a language that one pack has and another has not. No code names the languages: the
views, the programs that answer in words and what identity says before a key signs all read them from their packs. A
program speaks it from the next time it is Set, and until then in the languages it brought before.

**Code says a sentence by its name.** `say!(save)` is its text, and `say!(left_the_room, who, rooms = left.len())` one with
values. A name or a value that is wrong does not compile, nor does a count that is no number, and a name nothing says is a
warning. Where a name is held rather than said, as in a constant or a shortcut, it is a `Words`: `crate::sentences::save`.
`Words` goes wherever a label or a child does, reads as a `&str` and says itself in the language spoken then.

- **The view names its pack**: `const PACK: Option<&'static Pack> = Some(&crate::sentences::PACK);`. A crate with a pack
  does not compile without it. The view then speaks the first of its reader's languages, as the host tells them, that its
  pack has or its network has put, and English where there is none (`src/speech.rs`). The language stands for the whole tick,
  and nothing hands it along: a helper ten calls down from a render says its words as the render does. When the language or
  a line moves, the view is drawn again whole, with nothing `cx.memo` or a child kept, and `cx.observe_self` hears it: the
  title a view says there (`cx.set_title(say!(tasks))`) is said again in the new words.
- **The network's lines are asked for by the kit.** A view with a pack reaches `program` and `store` for them without
  declaring either. It asks `profile` once for the lines of the crates it said sentences of, saying at which revision it has
  each, so it is answered only those that moved, and keeps them on the device, so it opens the next time in the words it closed in. A sentence with no line of the network's
  is said as the crate brings it. Where the reader's first language is none the view brings, a view that starts says
  nothing until the network says whether it has it; a refusal and an unreachable node are such an answer. It publishes an
  empty tree meanwhile: the app puts a newer version in an older one's place only if its first tick publishes a whole tree,
  and an empty one is whole. The snapshot carries the words the view says (`$words`), so one that goes on from a state says
  them from its first tick and waits for nothing. The view that lays out the
  person's search window (`Capability::Spotlight`) asks no network and says what its pack brings: it is told what every
  network found, so it may declare nothing that could pass any of it on.
- **A sentence no network may word** (`no_network_may_word`) says what its crate brings, whatever a network puts: what a
  person signs, votes for, allows, installs, deletes, leaves, stops, shows of a secret or gives away, the question before
  it, and what tells them who may. Whoever could word that button could have a person press it for another. Which it is
  stands with the sentence, so it holds on every screen that says it, and the build refuses one that stands under neither.
  Where in doubt, no network may word it. Nor may it hold one a network may, whose words it would then show:
  `tools/check-sentences.py` refuses that, and follows each value to its `let`, to the functions that answer with it,
  in this crate or another, and to whoever calls the function that says it. A field or a name a `match` arm gives is as
  far as it goes, so one kept in state would pass it by, one more reason to keep none there (below). The crates of a
  program that answers with words, which read no network's lines, have all of theirs there.
- **A sentence is whole.** What a count, a name and a verb do to each other differs by language, so a sentence is never
  joined from translated parts. One that differs by a case is a sentence for each case.
- **State keeps what happened, not the sentence about it**: an enum, a count, a `Words`. A sentence kept as a `String` stays
  in the language it was made in. Text a view keeps for speed is kept under `sentence::spoken()`, which is another whenever
  any sentence says something else.
- **What no reader is to read otherwise is `as_is!`**: `as_is!("git push {to}", to = address)`. A command to type, a prompt,
  what is sent to an agent and a language's own name stand the same for every reader, since a translated command does not
  run. An id, a glyph's name, a key and what is compared with data are no sentence either: one that followed the language
  would lose the focus or the link that hangs on it. So an id is a word of its own beside its label, never a sentence,
  and a sentence that stands within another in small letters is one of the pack's own (`people_in_text`).
  A log and a panic are for who builds, in English.
- **What the manifest shows is a sentence too**: the view's name, its description, its group, the labels of what it
  creates and of its places, its rows in the app's menus and its help. They stand under `the_manifest_says` in `pack/en.json`, and the view writes each as
  `const NAME: &'static str = crate::sentences::chat.english();`. The manifest keeps that English, by which the app and the
  views ask for a thing and keep it, and says the other languages on its `says` line (view-wire README, "What a view
  declares"). The app draws them with no view running and asks the network for them alone, so they are a pack of their own,
  `chat-view/manifest`, and any network may word them. A view with a pack that writes one of them otherwise does not
  compile. A screen that shows the view's own name says `say!(chat)`, never `Self::NAME`, which is what a log and a
  notifier call it by for everyone alike.
- **What is not the view's own is not translated**: what people wrote, a refusal a program worded. What is sent
  to be kept, and so read by everyone alike (a post, a commit's message, a policy's name), is said in English:
  `sentence::in_english(|| say!(..))`.
- **A sentence cannot stay out of the pack unseen.** `tools/check-sentences.py` refuses, on every change (`lint`), a string of
  words in a crate that draws, and a sentence whose letters the code changes where it says it
  (`say!(people).to_lowercase()`), by file and line. It does not see an id made from a sentence. It passes over what no
  reader sees: a test, a panic and a log (`log_..`, `.._logged`).
- **No view or program names a language in code**, even one that has no pack yet. A choice of languages is a sentence's
  `in_each()` (speech's Reply in), and so is what a person may type in any of them (the halves of a day in calendar).
  For a constant such as the name of an owned kind, `sentence::in_each!(crate::sentences::chat_channels)` gives a program
  the same pairs as a slice. A currency is data, not a sentence: tables looks it
  up by region or language in `currencies.tsv`. `tools/check-sentences.py` looks for a tag alone in a string, even a
  pattern, for the names in the speech packs in strings and identifiers, and for words in other letters, even under
  `as_is!`. It checks views, app and system programs, the chain side of extensions and every other crate with a pack.
  It skips tests. `PACK_API` names the methods and fields that read the original of a sentence or a manifest
  name. `OTHER_MEANINGS` lists exceptions by file: `"MO"` means Monday in iCalendar, `"id"` a field on the wire, and a
  mail from outside has its code under a word of its own language.
  Under the views three crates know a script or a language, and rightly: the Hangul
  faces of `design` follow the letters drawn, the particles of `crates/lib/text/language` are grammar, and EUC-KR in
  `crates/lib/text/table-files` is how old files are written.
- **A test reads what a reader does.** `cx.simulate_locale(&["ko-KR"])` before the view opens has it speak Korean, and
  `cx.left_in_english(&[..])` is every text and name the frame still says in Latin letters beside those given. A network that
  puts lines is a handler for `Query<profile_trait::Asked>` (`src/tests/speech.rs`); with none, no line is put.

A view with no `pack/` is written in English in its own code and speaks English to everyone. That is what a program made
elsewhere may do; every view in this repository has a pack.

## Child entities

A view composes as a gpui view does, and one of the six does it. A part of a screen that has state
of its own (a composer, a thread, a dialog, a list and its reads) is an entity: `cx.new(|cx|
Sidebar::new(cx))` builds one from any `'static` state, with no `View` of its own. It owns that
state and the reads that fill it, and each fact has the one owner; another part that needs it holds
the owner's `Entity`, reads it, and hears it move. One that implements `Render` is a child element
(`.child(self.sidebar.clone())`) or a tooltip's content.

- `cx.notify()` in a part draws that part again and nothing around or beside it: neither the view's
  `render` nor that of a part it stands in runs, and the frame carries what differs in it. What is
  drawn is kept until the part, or an entity its render read (`entity.read(..)`, `entity.get()`, or
  `entity.update(cx, ..)` in a draw) notifies, so a part never goes stale over what another one holds.
  Data handed to a part is state too: hand it in `part.update(cx, ..)`, where the part notifies if it
  differs, never from a render.
- Many that each show a little of one entity (the marks under each row of a list, where one entity holds
  all of them) ask it for their own: `entity.tells(move |marks| marks.under(seq))` answers what the
  closure makes of its state, and the part or memo that asked is drawn again once that answer is
  another, as `cx.measure` and `cx.timed` do of the size and the time. Read whole, the entity would
  bring every one of them along each time it notifies. What the closure takes beside the entity is
  a clone, and a dep where a memo asks. An answer made of two entities is
  `one.tells_with(&other, |one, other| ..)`, which either brings along once it is another.
- A part gives its element an id of its own. One whose element is another part's, with nothing of its
  own round it, is drawn with that one, since the two are one node.
- State parted into entities needs no element of its own: `cx.part(id, |view, window, cx| ..)` draws
  a part of the screen from any of the view's methods and keeps it until the view, or an entity the
  part read, notifies. It is built again alone then, from the view as it stands, so the closure takes
  what it draws from `view` and clones what it captured. A draft in an entity of its own that only the
  composer's part reads costs the composer alone at each key.
- `entity.update(cx, |sidebar, cx| ..)` runs on a part from a listener, another part or a task.
  `cx.emit(event)` tells what `cx.subscribe(&part, ..)`s, and `cx.observe(&part, ..)` hears that it
  notified, once per update however many times it did, for as long as the `Subscription` is kept.
  An entity's hearers go with its last handle.
- A text field notifies the part that drew it.
- The snapshot is the root's serde. An `Entity<T>` whose `T` is serde goes in it by value and comes
  back a new entity, so what a part must keep across a redeploy is in the part. Keep one that holds
  nothing to keep `#[serde(skip)]` in an `Option`. Subscriptions and tasks are taken in `attach`
  either way, for a part as for the view.
- A part logs with `cx.host().log(..)`. Its root `on_back` is the view's Back while it is drawn: the
  frame carries the deepest drawn one at its root, over its parents', so a part with somewhere to go
  back to takes the phone's Back and one at its own root leaves it to its parent
  (`tests/child_back.rs`).

`tests/gpui_entities.rs` is the whole of it.

## Keeping a subtree

A `render` that runs lowers the whole tree it returns, and most of a frame's
cost is that lowering. A subtree that reads little can be kept instead.
`memo(id, deps, |window, cx| element)` (or `cx.memo(id, deps, |view,
window, cx| ..)`, which builds on the entity) is lowered once and kept while
`deps` compare equal to the ones it was kept with: a row's
`memo(format!("row-{seq}"), (row.clone(), hovered), ..)`. `id` is unique
under the nearest element around it with an id, as every id is, so each row that holds one has an
id of its own; the element it builds has an id (or is a list row), and
`deps` hold everything the build reads. A `Stamped<T>` tells whether a large
value moved without comparing it: `.stamp()` is another number each time it was
reached mutably, so it goes in `deps`, or beside what was derived from the
value, in place of the value. A field in `deps` goes as
`field.detached()`: a `TextField` is a handle, so a clone is the same field
and always equals itself, while a detached copy holds its whole state by
value, revision included. An entity `build` reads needs no dep: the memo is
lowered again once that entity notifies, alone, as a child entity is, and where `build` asked it one
thing (`entity.tells(..)`), once the answer is another. So `build` runs as often as it
is asked to (`Fn`), with the `deps` it was kept with. A row that shows
one thing of the many an entity holds (one file of a room's) names it in `deps`
and says `.by_deps_of(&files)`: that entity moving for another row leaves it, and
any other it reads still lowers it. Everything else
a subtree may read lowers every memo again: a global (the theme), the text size, the device, the reader's
offset, a resync, and a frame sent whole. What a build measures
(`cx.measure`) needs no dep: a new size lowers the memos whose answers it moved
and keeps the rest; an answer measured outside and used in `build` is a dep. A
memo holding a list is kept while the list shows the rows it was lowered with,
and lowered again once it is scrolled past them or its state moves. Picture bytes and routes stay the host's and the kept
subtree's. In a debug build everything a frame kept, the view's own `render` and the parts around
the one that moved with it, is lowered again and held to what
was kept, failing with its id where they differ: a missing dep, or a change nobody notified, is a
failing test, not a stale screen (`TestAppContext::memo_checks(false)` sees
what a release build does, and a test that counts `TickReport::lowered`
turns it off; `memos_lowered_for` names each subtree a frame lowered and why).
What was typed in a `quiet` field is no such difference: the host holds those
words already.
A kept subtree is neither copied nor diffed: the frame holds its node's
shell, and the last tree's node takes its place. `src/scopes.rs` says how long
each one stands and what a frame lowers; `src/tests/memo.rs`, `parts.rs` and `scopes.rs` are
the whole of it.

### What stands until the next is read

`cx.until_read(frame, which, is_read, |view, window, cx| page)` keeps a subtree past its deps:
while the page `which` names is not read, the one drawn before it stays in `frame` as it was. So
a tab, a range or a link changes the page in one swap, and never by way of an empty one. `which`
is also the id of what is drawn, so how far the last one was scrolled is not the next one's.
`is_read` says that the page has all it opens with; a refusal is an answer too, which a slot
tells by `failed()` only where it was set aside (`slot.set_aside()`) as what it is asked for
changed. One read again under the same `which`, and the first to stand there, are drawn as they
are. The page that stands is out of a pointer's reach from the press on: the one to come lies
over it, unseen for the first 600 ms (`design::shows_over_what_stands`), with the signs of its
reading, and takes no press before it is seen. Since it wears the same id there as it stands
with later, a field typed in meanwhile keeps the keys. Nothing that moves draws anything in the
page that stands, for what it shows may be gone, and turned back to, all of it is drawn again. A new
theme, text size or device and a resync let go of what is kept, and the page to come is then drawn as
it is. `src/until_read.rs` is the whole of it.

A home that was never read is nothing to keep. A view opened by a link draws the place the link names
from the route on, with the signs of its reading in it, and says there why it does not open where it does
not. Drawn first, its home would slide in unread, and the place over it, for a person who asked for one
page. So a test opens the view by `host.route` with its reads held, at a phone's size, and finds that
page alone and its depth the same before the reads and after.

### Rows that stand

A memo a row still costs a list its length: each frame builds every row's
deps, compares them and meets its shell in the diff. `list(..).rows_read(reads,
|(was, now), window, cx| ..)` keeps the rows themselves. `reads` is one value
that holds everything the rows are drawn from, cheap to take (`Rc`s, revisions,
the row under the pointer), and the closure compares it with the one the rows
were last drawn from and answers `RowsMoved::Rows` with the numbers, as they are
now, of the rows that draw something else, or `RowsMoved::All`. A frame lowers
those and the rows a `splice` put in, and says nothing of the others: they stand
as they were sent, moved with the rows around them. Rows on the screen are lowered at
once. The rest go with them where they are a screenful or fewer, else all in the
next frame, so a change that moves every row is on the screen at once and over in
two frames, whatever the list holds.

The app still takes in every row such a change sends, so nothing a person does over
and over may move them all. The width of the pane is the one to look for: rows drawn
from it are all sent again as an edge is dragged past it. A row says how it gives
way instead (a basis, a least and a most width, what grows), which the app works out
at every width, and what must go by the width is asked once for the list and names
the rows it is seen on. A page's lines in `pages-view` (`ui/across.rs`) are laid out so.

What the kit hears itself needs no naming: a global, the text size, the device,
the reader's offset, an entity a row read that notifies, and the size where a row
measured. The entity that draws the list is not heard so, since it notifies for
every frame: what a row reads of it is in `reads`. A row's root has an id, because a
row moves and its number with it. In a row that stands no memo is kept: the row
is what is kept. The list is drawn by the view itself, in no memo and no part.
In a debug build every row that stands is lowered again and held to what was
sent, so a row that was not named is a failing test. `src/tests/kept_rows.rs` is
the whole of it.

## What moves, and when it rests

The host plays every motion with its toolkit's own animation (`view-wire`'s README, level 88), and
the view hands it over with the frame and waits on nothing. `design` holds the house motions, so a
view names what happened and no duration of its own. Only a box moves, so `motion` is a `div`'s
(`Movable`): a picture, a drawing or a list moves in one around it. What answers a person plays once and rests; the
only motions that repeat are the marks of work under way (`pulses`, `turns`, `gleams`, `dots`,
`rimmed` and the second picture of `stirring` while an agent is at it, `goes_round`, the light over
what an agent reads in pages-view, and the band over a check that goes on in forge-view's bar).

| What happened | A view writes |
|---|---|
| A press | `design::button`: the plate its words stand on gives, and a ring spreads over it from the press; the button's own bounds and words stay, so a finger at the edge still presses it. Every kit control and `design::row` does the same; what a view draws itself takes `design::ripples(colour, rests)` round its own motion. |
| A mark changes to another | `design::swapped_icon(resting, swapped, is_swapped, side)` crosses them; `design::struck_icon(glyph, struck, side)` draws the stroke of `<glyph>-off` over `<glyph>`; `design::tick(on, &theme)` fills a box, one size wherever a thing is ticked, and draws its check; `design::closing_lock(is_closed, side, &theme)` drops the shackle of `lock` shut, and the lock kicks and darkens as it lands. What shows because the lock closed eases with `design::LATCH`, which waits for the landing. Both ends stay in the tree, so none plays when a screen first shows one. |
| Words say that work goes on | `design::gleams(words, tone, &theme)`, over a node that holds the words itself: they rest at half their tone while a light crosses them. The light stands still thirty times a second rather than moving with the display, and the window sleeps in between, because an agent may work for an hour: a mark that moves on every frame keeps a computer from ever resting. A host that knows no light fades the words to muted and back over the same round instead. |
| A line comes over the others and goes, as why something was refused | `.motion(design::arrives())` where it takes room, `design::appears()` where it lies over the page. What leaves is still drawn where it stood until it has faded, and the others are already in that place: a line that took room would lie over their words. |
| A row changes its place | `.motion(design::reorders())`, or `design::slides()` for a row whose ground follows the pointer and must not lag it. Everything the rows push down slides too: the heads, the lines and the rows, and never a box as well as the rows in it, which would move them twice. |
| A row comes in | `design::appears_in_turn(turn, rests)`, with `turn` from the list's `design::Arrivals`: `self.arrivals.turns(ids, cx)`, asked in every render that draws the list. A list first shown or shown again stands still, and later rows come one after another. A list that draws only its first rows asks `turns_of_first(drawn, ids, cx)` with every row it knows, the drawn ones first, so a row reached by scrolling, or folded away and shown again, stands still. |
| A hand goes over a row of places (the hours of a day, the things an agent is at) | `design::under_hand(id, label, &self.over, &ladder, &theme, on_hand)`, with `.gap(..)` where the places share the row's width evenly, or `.spread(..)` where a place has a width of its own, `.at(picked)` and one `.place(id, name, stands)` for each. A pointer above it, a finger slid along it, a press and the arrows reach the one listener as a `design::Hand`: `Over` a place or none, `Settled` where a finger was lifted or an arrow stepped, `Pressed`. A row that changes under a still hand says the place again, so a view drops an `Over` it has. The `design::HandOver` is the view's own, kept from render to render, and a view that turns to another row calls its `let_go()`. Places with a width of their own never leave the room they are given: `self.over.spread(count, picked, Whole { wide, apart }, room)` is how they share it, whole while they fit, then closer, then as a hand of cards is held, the picked one whole under the hand, the few beside it open and the rest thin edges, and one that was pressed opens where it stood. What stands in a place asks the `design::Spread` how wide it is drawn (`wide(place)`) and leaves out what does not fit; `middle(place)` and `across()` place what goes with the row. `room` is measured with `cx.measure`. What stands in a place is the view's: `design::rises(place, at)` is the share it lifts by, whole under the hand and nothing two places away. |
| A person carries a row to another place | `design::CarriedRows`, over a view that implements `design::Carries`: which rows are carried, on which row and how one lands for the row the pointer is over (that row, or the edge of the last of those it stands with), the place a landing is (`new_place`, none where the row already stands), what a row is called and what a landing does. The view hears no pointer, draws no line of its own and says no haptic: `CarriedRows` ticks at each new place. `rows.row(row, id, shows, cx, draw)` keeps each row as a memo: `id` is the id `draw` gives the row, `shows` all that `draw` reads, the pane's ladder with it, and a row is lowered again only once its own `shows` moved. A kept row outlives the list it was drawn in, so what it does acts on itself and never on a place in that list. The row follows the pointer on a ground of its own, its place stays faint, a line (an edge round a row it would go inside) shows where it lands, and no other row moves until it is let go; then it settles and the rest slide. `design::carried_within(view, scroller, cx)` wraps what scrolls the list, also in a view with one list: without it a row that is let go lands nowhere. Each row says what it stands for (`.resource(..)`), or the drag that carries it chooses its words. With the pointer off the list, or over a part of it scrolled out of sight, the row lands nowhere: no line shows, the row waits at the nearest edge that is seen, and let go there it goes back, which is how a person calls it off. A press lifts a row once the pointer has moved, and a finger by a long press. A view that folds rows or swaps the list calls `carrying.rest()`, so those change at once. Where the chain decides the place, the view keeps the row where it was let go until its op is answered and the places it left and went into are read again (`slot.ask_anew()`); from then on the chain alone says where it is. Keys carry it as well: the list's composite hears them first (`Composite::first`) and gives them to `design::carried_by_keys` with the row its keys are on. Alt+↑ or Alt+↓ takes that row up to the next new place, ↑ and ↓ go on, Enter or Space lets it go, and Escape or any other key leaves it where it was. The view makes the row it would land by (`carrying.carried_onto()`) the list's active one, so the list scrolls to it, and draws `design::carried_said(view, cx)` in every render on its root, which tells a screen reader each place. A reader also moves a row one place by the actions Move up and Move down, which `CarriedRows` gives every row that is carried; a list that carries none by a finger gives them with `design::moves_by_action`, and says its rows in every render with `carrying.stands_in(&rows)`, which `CarriedRows` does itself. Whoever has no drag moves it from the row's menu: a line there for each way that `design::place_beside` has a place, sent by `design::moves_beside`, which goes past a row that holds others and stands shut, never into it, since the row would go out of sight. |
| A link's card comes in with its message | `design::link_card` of a `LinkCard` whose `arriving` is true: a line draws along its top, the folded card opens under it and its words follow in turn. It waits for the row's own entrance (`ARRIVE`) and opens to a height in pixels, because a size with no bound has no in-between. |
| A link's card is unfolded and what it opens is on its way | `design::link_card` says it, and the view keeps nothing for it: the arrow turns down at the press, and a wait that goes on past `design::READ_UNSEEN_MS` turns it to the loading circle in its own place, so nothing under the card moves for it, and the card's foot comes with the frame. That is why a view in a card draws nothing until it can draw all of it (`CardOpens`): its first line, a "Reading…" too, ends the circle. A view that does not know yet how tall it lets the frame be shows `LinkShows::ToBeKnown`, and the press is answered the same. The button is busy to a screen reader and still folds the card. The circle goes as the frame opens or its view stops. A frame wholly past the edge of what scrolls it opens once the reader scrolls there, as any frame does, and its arrow turns until then. |
| A list draws itself as it opens | `design::Opening`: `self.opening.turn(&list, row, cx)`, asked for each row in every render that draws it, answers the row's turn while it has been on screen since the list opened, and none for a row scrolled to. The view times the turns. |
| A number changes while it is watched | `design::rolling(id, value, ladder.title)`, or `.rolls()` on a `design::figure`: each digit turns to the next, the last place first. The view keeps nothing; a figure it reads again is drawn again. |
| A row shows something else than it did | `design::Moves`: `self.moves.of(rows, cx)`, or `.row(id, shown, cx)` for one row of a `list`, asked in every render that draws it, answers what the row showed before (`from`) and how often it has moved (`times`). A row first shown has not moved. |
| A row's value goes up or down | `design::lit(cell, ("turns", times), tone, words, design::LIT)` washes the cell in that tone once; its id names the cell and the move, since cells of one row are siblings. |
| A share of something gets done | `design::done_ring(id, done, of, was, side, &theme)` sweeps from the share `was` and closes with a check at the whole; `design::arc(Arc { from, to }, Ring { side, width }, tone)` is the still part of a ring it is drawn of. |
| A number is told for the first time | `design::rolling_up(id, value, role, delay_ms)`: a `rolling` that comes up from nothing once. A row reached by scrolling is a new node, so a list asks for it only until it is scrolled. |
| Words take the place of others, and may wrap | `design::rolled_line(said, before, delay_ms)`, with `before` from a `design::Moves`: the new words push the old ones up and out. It is as tall as its words, so words that wrap stay whole. `design::rolled_words(room, before, now)` keeps the room of the tallest of `room` instead, so nothing under it moves. |
| An agent is at work, or has just finished | `design::rimmed(id, face, size, rim, &theme)`: a line round its face that breathes while it thinks, goes round while it runs something, stands broken where a person's answer is waited for, closes on a check once the work the reader watched is over, and is whole and still where work stopped on an error in the time that is shown. `Rim::reaches_past_the_face()` is how far outside the face the line and its mark are drawn, for who has to keep that clear. `design::goes_round(ring, tone)` is the going round alone, for a row that tells of one step under way. |
| An agent has no work, is called to some, is at it, waits for a person, has just finished or is stuck | `design::stirring(worn, size, &theme)` in place of `design::face`, `worn` from `faces().stirring(account, stirs)`: the view says what the agent is at (`design::Stirs`) and which picture shows that is decided here alone. An agent shows the picture it has for it (`looks` of its identity `Face`, its own or those lent with its face, whose bytes are read once a face's `stirs` is known), its avatar for a look it has none for, and the avatar until every one of its looks has come. The app decodes a picture as it is first drawn, so until then the face stands as it does without a look, and no change of what an agent is at shows a grey one. `design::still` is the same face with nothing on it that moves, for a list that holds still. One with no picture at all wears the pattern of its name whatever it is at. Asleep nods off first if the reader watched it stop, and finished is glad for a moment and then falls asleep, while `Stirs::Glad` stays glad, for work that is done for good. At work it swells once as it is called, and then goes between its two pictures at work: a repeat fades and cannot flash, so the second picture steps past above the face and lies on it at the last step of each round. In a list `design::nods_off_in_turn(row)` has the first few go down one after another and leaves the rest asleep, since a doze holds many times what a sleeping face does, and `design::snores(after_ms, size, &theme)` over a face lets three z's rise once. Say it only where the view knows whether the agent is at work. |
| The rows of a `Paged` listing, or the people an `accounts::Found` found, that go on, read further by a press | `design::show_more(listing.further(), ("members-more", "members"), &ladder, &theme, press)`: a Show more under the rows, busy while the next page comes, and in its place why the page did not come, with Try again. `None` once the listing ended. A listing kept another way makes its own `design::Further::of(goes_on, is_reading, refused)`. What stands above the rows is then `listing.stale()`, why the rows held were not read again, not `refused()`, which would say the same refusal twice. A search of `Found` that was refused has the same place, and its press asks that search again. `design::show_earlier` is the same over rows that read on upwards, as a conversation does. A button of a view's own there says neither. A place that stays as tall once the listing has ended keeps `design::FURTHER` for it. |
| Rows come at the top of a log a person reads | `Paged::stays`, and `listing.newer().map(\|newer\| design::show_new(newer, ("files-newer", "snapshots"), &ladder, &theme, press))` at the end of the head: the rows stand, "Show 3 new" says how many came, and its press calls `show_newer`. The line goes as it is pressed, so a press by keyboard hands the keys to the list. |
| A value stands on a screen that a person takes somewhere else: a key, an address, an id, a command | `design::value_to_copy(id, "node key", key, &ladder, &theme).shown(design::short_hex(&key)).mono().copies(&self.answers, \|view\| &mut view.answers, cx)`: the value, a copy glyph always beside it, and the whole of it one press that puts all of `key` on the clipboard and is answered over the glyph. Its text takes the size and the tone of the words it stands among, and the view names `Capability::Clipboard`. A key it shows shortened keeps to one line and is cut where its row has no room for it; a value it shows whole goes on to the next line. A value drawn as plain text beside a "Copy" button of its own is the same thing said twice, and one drawn as plain text alone is a dead end where it is all a person came for. A row of a list that opens the thing keeps its key as words: the copy is on what it opens. |
| A press is answered in its own place, as a copy is | `design::copies(text, control, \|view\| &mut view.answers, cx)` writes the clipboard and, once the host has it, answers `control` in the view's `design::Answers`; a press answered some other way calls `answers.give(control, cx)`, or `answers.refuse(control, cx)` where it was refused. What draws the control asks `answers.of(control, cx)` in every render that draws it and hands the answer on: `Button::result(said, answer)`, `SheetRow::done(said, answer)`, `design::done_icon(glyph, said, answer, side, &theme)` in a button that is an icon, or `design::done_line(said, answer, line, &theme)` where the menu it was pressed in has closed and no button is left to answer in, which stands for as long as its words take to read and lets a press through to what it covers. After a refusal that line is none, since its words say it was done: a view whose menu has closed asks `ClipboardWrite` itself and says why with `design::goes_line`. As the control goes the check comes, so its place is never empty; the check stands over it for a second and a half and the control is back by itself. It plays only on a control that was drawn before it, so what stands in for the control while its press is under way keeps the control in the tree under it, as `.busy(..)` does, and `cx.answers()` leaves out a check that came together with its control. A control that acts on a field's words, such as Copy on a code block a person writes in, stands beside the field and never over it: a press on one laid over a field also puts the caret in the field, and on a phone brings up the keyboard. |
| A view says something over its content: what was refused, what is on its way, what is done | One of these, all in `design/over.rs` and `design/answers.rs`, and never a strip in the flow. Each lies over the top of what comes after it and takes no room, because a strip with room of its own pushes the content as it comes and pulls it back as it goes, under the finger of whoever was about to press. `design::goes_line(id, words, said, line, &ladder, &theme, goes)` is for what was refused: it goes by itself once there was time to read it, and at once where its × is pressed, and it keeps presses on it from what it covers. `goes` is the one act that puts it away either way, made with `cx.listener(\|view, _: &(), window, cx\| ..)`. `design::goes_over_content(id, words, &theme, goes, \|put_away\| line)` is the same for a line that draws its own way out, and `design::goes_once_read(words, shown, goes)` for one that stands in the flow already. `design::passes_over_content(id, line, &theme)` is for what goes as it is over, such as a send on its way, and `design::done_line` for what is done: both let a press through, since nothing on them is pressed. One that takes presses is at most a third of the pane tall and scrolls past that. **Before a line may go by itself, find where what it says still stands without it**: words that were not sent stay in their field, a read that failed says so in its own place with Try again. Where it is still so and shown nowhere else on the screen, such as words not saved on a page that is not open, or a link that opened nothing here, it stays until it is no longer so or its × is pressed: `design::stays_line(id, said, line, &ladder, &theme, dismiss)`, or `design::stays_over_content(id, line, &theme)`. For the link that is `design::opens_nothing(route, &ladder, &theme, dismiss)`, whose one sentence every view says, and `Visits::follow_links` keeps it ("The window's history"). The time is 5 s at least and 15 s at most, by how long `words` take to read, and is the SDK's alone to say: a view keeps no time of its own. It runs on the host's `clock.ticks`, so the view declares `Capability::Clock`, and only while the pane is drawn and the app is not in the background, so what came while nobody could look still has its time. The same words said again have a whole time again once a frame was drawn without them. A test lets it pass with `cx.simulate_seconds(15)`. What is so from the moment a page opens, such as that nobody reads it, may have room of its own, on a `design::standing_line(id, &theme)`, since nothing is pushed by it as it comes. **Put it before the page's scroller and after what heads the page**: after the scroller it lies below the screen's end, inside it a scrolled list hides it, and in a column with a `gap` it takes the gap. A press test holds it with `cx.lies_over_content(id)`. A question with its own answers in it, a form's refusal beside its button and a standing state with Try again are no such line and keep their room. |
| Something is handed over | What took it stands in `design::bumps(delay_ms, ..)`: it gives once under the weight. |
| What a link names comes to stand another way | `moved: Some(LinkMoved { .. })` in the `design::LinkStanding` its card is given: the line turns over from the old words to the new and the card is washed once in the new state's tone. The view says when, with `design::Moves` over what the card stands as. |
| A step of a job waits, runs and ends | `design::step(id, label, step, was, &ladder, &theme)`, with `was` from a `design::Moves` of the steps: an empty ring, an arc that goes round it, a ring that closes with a check, or, where somebody ended it with a no, round a bar (`Step::TurnedDown`). The arc keeps its length while the step runs, since nobody knows how far it has come. A step that failed is not one of these: it takes a still mark. |
| Something one line tall gives way to the next, as a pill does | `design::rolls(id, line, was, now)`, a place `line` tall in which `was` rolls up out of sight and `now` comes from under it, with `was` from a `design::Moves` of the lines. The `id` names both, so each change plays, and the place is as wide as the wider of the two, so it stands last in its row. |
| A line is finished | `design::wipes_off(id, cover, design::STRIKE)` over the words as they end up, with `cover` a copy of them as they were on the row's own ground: it is wiped off from the start of the line, and the line and its colour come from under it together. The cover stays in the tree unseen, so the view takes it away before the row is drawn anew. |
| A button says another thing | `Button::turns(words)` with every word its label may be, or `design::said_in_turn(words, busy, size, tone)` on a button the view draws, with the mark of work under way after the second word: words that begin alike keep those letters while the rest gives way, and words that do not change whole. The button is as wide as the word it says, so it grows or shrinks as it turns, and its layout alone moves the words: a `moves` on them would take them after the button wherever it is laid next, over what stands between; `Button::result` turns to its answer the same way, turns back by itself, and keeps the room of the wider of the two. |
| A button may be pressed at last | `design::wakes(woken, tone, held, &theme)` as what the button holds, with `tone` the colour `held` is drawn in now. A button that sends is `Woken::sends(it_would)`: it stands in ink, dim until a press would send, and then the ink comes up whole and the mark hops. One that does something else before it sends, as a phone's microphone does, is `Woken::Asleep` until then: a smaller grey ground that springs out into ink as it wakes, its tone turning over in one step as the ground passes between the two tones. A tone set on the button itself would land before the ground and be lost on it. `design::icon_button(id, design::icon(design::SENDS, ..), "Send", ..).filled(Woken::sends(..))` is a field's Send and does it for you. |
| One of a few is picked | `design::slid_marks(of, placed)` in the picked one draws the mark that slides there from the one before. It is drawn over what comes before it in the tree, so a mark that would cover words it passes stands on a ground of its own before all of them, as in the kit's segments; a tab's line passes under its words. |
| Something is unfolded | `design::fold_mark(is_unfolded, size)`, or `design::drop_mark` at the end of its line, and `design::unfolded(id, held)` in every render, folded too, with `None` for what it holds: it opens to its height and shuts from it. The host stands it in a frame as tall as itself, so where it may take only a part of the room (`max_h(relative(0.4))`), a box around it is capped and scrolls, never the fold; a frame that caps the fold fails its test. Spacing goes inside what is held. Rows of a `list` turn the mark alone. The control that is pressed says `.aria_expanded(is_unfolded)` in every render, and what it holds comes right after it, in the box it stands in or as the rows after its own: by that the app keeps the control where it was pressed, whatever closes above it, and what opens in sight (app docs/ax.md, AX-140), so a view scrolls nothing itself. What comes over the control instead, as the rest of a long text does over its Show more, begins where the control stood, and in the lower half of what scrolls it the app takes the text up to show the rest to its foot; `Button::shows_more(is_open)` is such a button, whose words say which it does. Where a list of the view's own scrolls the text, the reader goes on from the line over the control instead: the button says no `aria_expanded`, and a list that follows its end is told `pause_following_tail()` by the press. |
| Something unfolds in a place that itself unfolds, as one question of a list that was opened | `.motion(design::folds())` on the row itself, with what it unfolds as a child of the row that is there only while it is unfolded: the list opens by its own height, and each row then goes from the height it had. What the row says otherwise once it is folded, such as a title cut again, changes in the same frame as that child goes. An `unfolded` in the row holds what it showed until it has closed, under a title that has gone small already; and an empty one is taken, as it is first drawn, for a height on its way, so that the list stands open at once, over the rows it should have pushed down. |
| What was unfolded is met whole, as a field with its buttons is | `.motion(design::comes_once_open())` on what `design::unfolded` holds: its place opens bare, and it fades in once nearly all of that is open, so nobody sees half a button on the way. Lines read from the top need none, since the edge that goes past them is how they come. |
| A menu opens at a press | `design::grown_ground(Corner::of(at, size, window_size))` behind it, `design::comes_after(corner.turn(index, count))` on each row it holds, so those nearest the press come first whether it opens down or up, `design::comes_after(0)` on what comes whole, and `design::shuts()` on the whole. `design::drawn_out(field, blank, &ladder)` does it for a field that comes out of its magnifier, while the field is blank: one that holds words was opened before, and coming back to it plays nothing. |
| A picture is opened whole | `Motion { moves: Some(Moves { timing, name, above: true, .. }), .. }` on it in its place and on the whole one, under one name: it grows from there and goes back, over everything of its view until it has come and never past the view's pane. |
| A row opens a page | `design::goes_on(name, words)` round the words in the row and `Page::goes_on(name)` on the page, or `goes_on` again round the words that stand there, and `design::face_goes_on(name, face)` round the face in both: it goes from the one to the other in the time of any other change (`CHANGE`), and back, and the pages change over in that time. The name is the row's own, one node on a screen. Under a pointer the row stays on the screen beside the page, and nothing goes. |
| Words over a drawing, which nothing lays out | `design::at_most_wide(words)`, the most they take on one line in the size of their letters: enough to keep them in sight and off each other. What they really take only the app measures. |
| A page's head gives way to its scroll | `Page::shrinks(scroller)` answers the page and the room that scroller must hold first. `Motion { follows: Some(Follows { pose, scroll: Some(Scroll { of, distance, .. }), .. }), .. }` does it for anything else: a picture that gives way, a line that grows as its reader goes down. The finger moves them, and no render follows it. |
| Something is deleted for good | `Exit { timing, dust: true, .. }` turns it to dust as it leaves, from a place that stays: `design::stands_as_tall()` on what holds it, and in the next render the same place with nothing in it and a `height`, so that it closes behind the dust. What a neighbour takes over from it opens as the place closes: anything that comes or goes at once moves the rows the dust lies over. |
| Something is about to be done that nobody can take back, such as a delete for good | `design::slide_to(..)` with a `design::Slid` in the view, and `design::slide_verbs(track, cancel, &ladder)` to set it beside its way out. It is the question, so the view asks no other, and it stands where the app's own card asks nothing: an op whose program ships a warning is asked about by the app. |
| Something goes from one part of the page to another | `.motion(design::carried(name))`, with a `name` one node on the screen carries at a time, as a face that goes from the paragraph its person read to the next one they read. Where a list has one of the two rows out of sight, it goes out or comes in over that edge of the list, for the rows the view sends: `ListState::lower_every_row` makes that every row once the list has filled, and by default one far off is not sent, so it leaves or comes in as itself. It comes in and leaves as `design::appears()` does. |
| A person speaks | `Motion { follows: Some(Follows { pose, voice: Some(track), .. }), .. }` on a node drawn while they do: it goes towards `pose` as far as they are loud, moved by the host, so no level reaches the view. A `pose` is held to what a repeat's may change. |
| A finished row goes to its place | `.motion(design::sinks())` on the rows in the render that moves them and the one after, and `design::stands()` in every other, so a resize never plays the slow slide. The rows wait together only while nothing else moves one of them: in a list that others change meanwhile, one goes at once and stands over one that waits. There every row goes at once (`design::slides()`), and only what is in the finished one waits, in room of its own. |
| Something is drawn larger than its place for a while, as a face that has just finished | `.motion(design::keeps_its_room(room, timing))` on the box that holds it, with `room` the least height and the margin all of it takes, and `timing` that of the motion it goes small by. A scale takes no room, so without this it is drawn over its neighbours. The box has that room from its first frame and lets it go in one step once the motion has played, and the rows under it close up by their own `slides()`. |
| A chart is shown for the first time | `design::Once`: `once.plays(part, cx)`, asked in every render that draws the part, answers true while it has been drawn since it was first shown and never again, so a chart scrolled back to stands. A bar grows with `comes_from(pose, design::grows_in_turn(turn))`; `design::trail` draws a line behind its pen and `design::spark` a row's small one, timed by `design::sparks_in_turn(turn)`; past the tenth none waits for the one before it, so the app is done drawing a list of any length as soon as one of ten; `design::shares(&shares, side, width, timing)` turns each share out from under the one before it. |
| A number belongs to a part that grows | `design::counted(id, said, role, timing)` counts up to the words said, keeping what stands around the figure (`$`, `h`, `%`). |
| A chart's data has not come | `design::chart_to_come(id, title, reads, &ladder, &theme)` stands where the chart will, as tall, and breathes, an empty box that nobody takes for a measurement; it goes at once as the `design::chart` of the same `id` fades in there. A chart with a `.limit(..)` is a line taller by the words that say what its dashed line is, so the one to come is given a limit too. Over the plot stand two lines, the title with the value now and under them what is picked or the highest, and each is cut where it is too long, so no number that comes or changes moves the plot. Only where `ladder.narrow` says that large letters leave a narrow window do they wrap (`design::one_line`), and there a longer number can move it. |
| A chart has a time nothing is known of | `.gaps(..)` shades it, `design::gaps_in(&values, from, step)` for a line that holds one value a step, and `.joins(step)` breaks the line there, since a line across it would say what nobody measured. A value that was measured and is nothing is a point at 0, and no gap. |
| Several things stand on one chart | `.lines(..)` on the `design::chart`, each a `design::Line { name, says, series }`: they are drawn in the kit's inks in their order, and what each is and what it says at the picked moment stands under the title beside its ink. `.joins(step)` draws no line between two points further apart than `step`, so a time in which nothing was read is a gap and not a slope. `.trail(..)` puts what opens the chart's menu at the end of its title's line |
| A person reads a chart point by point | `.on_pick(..)` on the `design::chart`: a pointer picks the point under it, and the chart is one Tab stop whose arrows, Home and End pick the next, the first and the last; Escape lets go, and so does a pointer that leaves. A finger picks by a tap or by sliding along the plot: a sideways drag there is the chart's, so the app's swipe back does not begin over it, while a drag up or down still scrolls the page. A finger leaves with every touch, so its pick stands until it taps outside the plot. The point picked is its value to a screen reader, in the words of `.tip(..)` and `.reading(..)`. |
| A video or a picture that moves plays | `design::play_line(id, piece, &played, does)`, with a `design::Played` the view keeps for it: `played.of_a_video(video, told)` or `played.of_a_picture(id, img, told)` places the piece, `played.told(state)` and `played.does(act)` answer whether to draw again. A video held by the device shows Play and waits for a press. A video listens in one place even as it pauses, so a failure on the way reaches it. When a person plays again the old pause or seek can still answer `Idle`. `Played` waits for the player to start again (`Starting` as it opens, or `Playing` directly) before counting another hold. The first play has no earlier pause to wait out. A piece the view draws twice has one `Played` and an `id` for each line, by which each knows where it lies. It answers no line until the app says how long the piece is, so an older app shows none and a still picture has none. In a place among others it is `.under(wide, ..)`, which hangs just beneath the box it is put in and takes no room, so nothing moves as it comes. Where what comes next has a ground of its own, as a message's row has, the place keeps `design::play_room(wide, ..)` free beneath from the first frame on for whatever may move (`file_preview::may_move`), or the line is drawn over. A picture's box is as tall as the picture is drawn, in a narrow pane too, by its `aspect_ratio` and never by a height of its own, or the line stands away from it; a video's is its screen, whose height is fixed and whose ground is seen wherever the film leaves room; where the piece is what the person opened it is `.in_a_row(..)`, with Play and the times. The app moves the line, so a view hears one that plays only to say the time: `PlayTold::Second` is for a row that says it, `PlayTold::Look` for every place. Every place that plays one for a person to watch has it; a picture among others in a line, an emoji and a face have none. |
| A picture goes up | `design::covered(sent, was, &theme)` over the picture, with `was` from a `design::Moves` of how much of it was up: one ring for the whole way, which fills to nine tenths as the bytes go, stands there and pulses while what is to keep them has yet to say so (`Sent::Gone`), and closes as it is kept, when the cover leaves and a check pops. One that goes up again begins its ring again. A picture that was up when it was first shown has nothing over it. |
| A part has to know whether it stood on screen | `design::Stood`: `stood.until(cx)` says whether the last render drew it too. The first draw of a pane the host drew again says no. |

Each of these that remembers what was drawn (`Answers`, `Arrivals`, `Opening`, `Once`, `Stood`) belongs
to the one part of the screen that asks it. A part kept between two of its draws was on screen in
every render between them, so what it asks has stood (`src/tests/parts.rs`). `Moves` is asked by as many
parts as have rows, each a memo if it likes: a row is seen while the lowering that asked for it last
stands, so a part drawn again forgets none of another's, and a mark that goes from one part to another
moves as it goes.

An answer to a press is played and never kept as what a control shows. A view that holds that something
was copied has to know when to forget it, and what it copied does not change under it, so its check
would stand for good. The kit draws the control as it rests and lays the check over it as an entrance
that starts seen, holds and ends unseen, and the answer's number is the check's `id`: a second press
plays again, and a control that a render left out, a row a list scrolled back in, or a pane the host
draws again plays nothing over.
The control keeps its own name, and a polite status tells the answer once. A row kept with `cx.memo`
holds `answers.under(prefix, cx)` in its `deps`. A browser may refuse the clipboard, and late, so only
its answer says whether a copy happened: `design::copies` then plays a red cross and "Failed" where the
check and its words would have stood, in the room kept for them, and the host logs why. A view with a
place for it says why there instead. Under Reduce Motion the host draws the
end of an entrance at once, so the control stays as it was and the status alone tells of the copy.

Both ends of a length that eases are told in one unit: a share of the box, or pixels, or rems. The host
has nothing between two units, so it draws the first until the curve is past its end and the second
from there, even where one of them is nothing (`px(0.)` for a ground that was `relative(0.13)` in): an
eased length jumps once as the motion ends, and a sprung one jumps to and fro each time the spring
passes its end. Laid out so, a node that was as wide as a small place is for that long as wide as the
large one it stands in now. A test's frame that eases such a length fails (`src/testing/motion.rs`),
also where a `name` took the node to another place.

A ground that only clears is painted once for each shade it passes through (`design::a_step_a_shade`): an
eased curve would paint the pane at the display's rate until the ground is gone, and show nothing more.

A turn stays with its row until more rows come, because a frame without it would cut the entrance
short. A row that keeps itself with `cx.memo` holds its turn in its `deps`. Only a node with an `id`
is followed from frame to frame, and it is followed within its row of a `list`: the rows themselves
do not slide. A page's to-dos do by being set back within their rows first (`crates/app/pages/view/README.md`,
"What a tick does"). A sensor stands around a sliding row and not in it: it is told the row's new
place once instead of every frame on the way. A row scrolled out of view is told nothing more, so of
two rows last told one place, `CarriedRows` takes the one told later to be there.

## What is felt

A phone, and a Mac's trackpad under a resting finger, can answer a moment to the hand
(`view-wire`'s README, `host.haptic`). One kind of act has one feel in every view, so the kit says each
one it can know, and a view says only what no component knows. Every press on what takes one is answered
once, whatever it opens, closes, moves or turns, so a finger always knows that it landed; what is read
or typed in, and what says it is off, are silent.

| What happened | Feel | Said by |
|---|---|---|
| A press: a row that opens, a tab, a menu's row, a link, a button, a thing turned on or off, a mark put on or taken off | `Touch`, each way | The kit, for every `on_click` and for a link in words. Silent are what is read, by the role it says (a message is an `Article`, a page's paper a `Document`, a figure such as a chart a `Figure`), a field, where a press puts the caret, what says `aria_disabled`, and what a finger slides and does not press (`design::slide_to`). The one picked already answers as the rest do: often its press closes what it stands in. Going back and a sheet pulled closed are the app's to say |
| A press held until it opens what it holds | `Catch`, since the finger covers what opens | The kit, for an `on_aux_click` that notified. One that opens nothing is silent |
| A row one could pick from passes under the finger | `Tick`, one a row | The kit: `design::row`, `sidebar_row`, `sheet_row`, `table_row` and any option, menu or tree item. A row built of a bare `div` is finished with `design::pressed_row`, and a line that divides what is read, such as a day's, says `.detent()`. What is read is silent: a message, a transcript's entry, a page's paper, a figure such as a chart. So is a link, as a card (`design::link_card`) or in words, a form's field, box or button, and a game's panel, which has keys of its own beside Enter and Space |
| What a press asked for did not go | `Failed`, once a press however many ops it sent | The kit, from the op's own answer. Nothing where the person declined it themselves, or it may still have gone. Where the op ran and its reply says what it was for did not go, the view says `cx.host().failed()`, as `vote-view` does for a change refused after its vote passed |
| What a person wrote leaves for others | `Tap`, at the press and not at the answer | The view: a post, a comment, a review |
| What they drag passes one step of many | `Tick` for each new place it would land; before one row and after the row above are one place, and where it already stands is none | `design::CarriedRows`, or the view that follows the drag |
| What they drag comes to where letting go does something | `Catch`, each time it comes there | `design::slide_to`, or the view that follows the drag |
| Something of theirs is finished, or what they approved went through | `Done`, once for a batch, and `Failed` in its place if any of the batch did not go | The view: a to-do ticked, an approval, a vote, a change merged. Any other save that landed is silent, so that this stays news |
| An answer is being written | `Murmur` as each part comes | The view. It is off until a person turns it on, so a view that would read only for this follows `host.felt` first (`crates/app/conversations/view/src/working.rs`) |

`cx.haptic(Haptic::..)` says one, named by how it feels and never by what it is for; the host plays it,
or nothing at all, by the device, its settings and whether the view is on screen, so a view sends it
wherever it runs and says nothing in words of it. A view that says a feel in a press's handler says it
in place of the kit's.

A press is seen as it is felt. Under a finger the kit dims a row one could pick from while it is held,
where its press is one the hand feels, unless the row says `.active(..)` or a press motion of its own;
whatever else a view makes pressable takes `design::pressed`.

A pointer turns into a hand over the same presses, and by itself: the kit gives the hand to every
`on_click` that is answered, on any element, as the app does to a link in words. So a view writes no
`.cursor_pointer()`, and says a cursor only where a hand would promise the wrong thing: over words one
selects (`.cursor_text()`), over what is dragged, and over an `on_click` that opens nothing, such as a
message's own cell, which only takes the keys there (`.cursor_default()`). An option whose `Presses`
hold nothing keeps the arrow. What hears its press through `on_mouse_down` says its own.

Each op belongs to the press it came of (`src/host.rs`, `Press`): one asked in the press's handler, in
a task that handler started, or by whoever hears what these emit. What a view does as news reaches it
(`cx.follow`, a standing question) belongs to none, and is not felt. A view asks through
`cx.host().past(..)` where it goes on from some refusal (a page made already, a spent press), and through
`cx.host().unfelt()` for an op a press sent on the side (a read mark, a place held) or one the view
answers for itself: it then asks `Ended::did_not_go`, the kit's own judgement, before it says `failed`.

What is said of an op keeps to the same line. The app asks the person before it signs some ops, and only
it knows whether it asks and what they answered, so nothing says that an op is being done while they
still decide. A view that says so in words ("Suspending Scout") asks the op on the host that
`cx.host().under_way()` gives and says it from the `true` beside it; a button's `busy` says only that it
was pressed, and stands from the press until what it did shows (`cx.once_read_anew`), or until it is known
that nothing came of it: a button that stands again before that asks to be pressed twice. A view that keeps
a change's whole diff or a room's messages lets go as the op lands, since to read all that again costs more
than the moment it would save, and a sheet that may stand over such a view reads its own slots again and lets
go in the `then` of the last (shareable-view's `lands`). And what a person declined on the app's card is no news to
them: `Ended::is_declined` tells it apart, and a view that says how an op ended in a notice of its own
says nothing then and leaves what they were doing as it stood. `design::ended` and `design::failure`
have words for it, for a line that stands by the button and has to say why nothing came
(`crates/app/harness/view/src/sends.rs` does both).

A press lets one op ask the person, and only for a few seconds; after that the host refuses the op with
`needs_gesture`. So a view that reads, checks or puts something before it sends may have no press left,
and that is no failure (`host::needs_press`): it keeps what it has ready and asks for another press in
words of its own (`crates/app/updates/software-view`). A test spends one with `spends_the_press()`.

A haptic is a request of the `host` family: a view that says one, or whose rows `design::CarriedRows`
carries, declares `Capability::Host`, and the kit says its own only where the view does. A haptic goes
with something the screen shows. Nothing a person only watches is felt but the murmur, and nothing that
happens on a clock.

Every frame a test draws for a finger (`cx.simulate_touch(true)`) is walked for a row that would pass
in silence, and the test fails naming it (`src/testing/felt.rs`).

## Without a pointer

What a pointer does by going over a thing, or by pressing it, a key does too, and a reader is told.

- What opens under the pointer by `on_hover` opens and shuts by `.on_focus_within(cx.listener(..))` as
  well: the node hears `true` as the keyboard comes to it or into what it holds, and `false` as it leaves
  both. A move inside it says nothing, and a node that goes with the keyboard in it hears nothing.
- A field whose own ↑ and ↓ walk a list that stands somewhere else (a slash menu, a search's results, the
  people after an `@`) names it: `Input::new(..).walks(list_id)`, `Textarea::new(..).walks(list_id)`, the
  id of the list's `composite`. The row it is on claims `aria_active_descendant`, as
  `design::composite(..).active(at, count)` has it, and is heard while the field keeps the keyboard. The
  view names the list whether it is drawn or not: that it is drawn is that the field is open.
- A box around a field and its buttons is lit while the keyboard is in it by
  `design::field_focus_within(a_box.track_focus(&handle), &theme, ..)`, and is no stop of the Tab key itself:
  a letter typed on it would go nowhere.
- What is shown by the pointer alone, `invisible()` until then, is neither heard nor stopped at (above).
- A list is one stop of the Tab key however long it is. Where the arrows walk it (`design::composite`), the
  links and buttons in a row are stops while the arrows are on that row alone, and what a row held leaves
  the keyboard to the list as it goes. A row is `Role::Row`, `ListBoxOption` or `TreeItem`, and the list
  takes the keyboard itself.
- A place is counted from 1, as ARIA counts it: `aria_position_in_set`, `aria_row_index`,
  `aria_column_index` and `aria_level` alike. The host turns it into what each system counts from.
- How many there are is the list's to say, once (`aria_size_of_set` on it), where rows come as they are
  watched. A row that says it changes with each that comes, and so is drawn again.
- A press of a list that does nothing now is `.idle()` in its `design::Presses`: the arrows still reach it,
  so what it is can be read.

## In large letters

The text size a person picks zooms the whole view, so a view is laid out in fewer pixels and draws what
it always does: at 53, the largest, a phone's screen is 125 px wide and a desk window of 1100 is 353.
Nothing is cut there that is written nowhere else, and no button ends up past the edge.

- `window.ladder()` says so: `ladder.narrow` is true while the pane is under 320 px, narrower than the
  smallest phone. Under a pointer a view made for less, as a sidebar is, has room down to its
  `MIN_WINDOW_WIDTH`. The view is drawn again as that turns, not at each step of a resize.
- `design::one_line(words, &ladder)` cuts words to one line, and lets them go on where it is narrow.
  `design::wraps(row, &ladder)` puts a row's parts under each other there, its words made with
  `design::beside(..)` so they take a line of their own. `design::tall(control, height, &ladder)` is a
  height that grows there. The kit's rows, buttons, menus, segments and heads are made of these.
- On a narrow phone `design::page` gives its title row at most a third of the page. If the title,
  caption and controls wrap past that, scroll within the header to reach the rest. The body keeps
  the other two thirds or more, even when the phone adds its own controls to the row.
- Words made with `design::beside(..)` or `design::room(..)` stand in a row, never in a column: there the
  width they ask for is a height, with a hole under them. A test's frame that has them in one fails
  (`src/testing/beside.rs`). A part drawn both in a row and in a column is made so where the row takes it.
- What explains the line over it, a row's caption or the line under a page's title, goes on to a second
  line on a phone at every text size and is cut at that one's end: a finger has no other way to read it.
  On a desk it is one line until the pane is narrow. `design::row_caption` and the kit's pages do so, and
  words of your own that explain a line are `design::caption_lines(words, &ladder)`. A line that changes
  while it stands, as what an agent is at, stays `one_line`, or the rows under it would move.
- A row of your own with a least height, in a column that scrolls, is `.flex_none()`: a column with more
  rows than room presses each down to that height, and words on a second line are drawn over the next row.
- A row of a `uniform_list` is as tall as the first one, so its words stay cut there, a caption at the end
  of its one line, and are said whole by its label. A test drawn for a finger fails on one that may take a
  second line (`src/testing/alike.rs`). Where what is cut tells two rows apart, that list is a `list` while
  its rows may differ.
- A list and its pane stand beside each other only where both fit. `design::one_page(list, cx)`, with the
  width the list has beside the pane, is true under a finger and wherever they do not fit, and the view then
  shows its top page alone. It asks which page stands, never what device it is: the sizes stay the ladder's.
- Under a pointer a page that opens takes the keys to its Back, and Back gives them to the row it was
  opened from, or to the list where that is one Tab stop: what was pressed is no longer drawn, so nothing
  else could keep them. In such a list an arrow only moves, and Enter opens. A finger's screen reader hears
  the page change by itself, so there the view moves nothing.
- What waits for a read or a write before it moves the keys keeps them in a `design::KeysOwed`: the press
  owes them (`owe`) and draws again (`cx.notify()`), the view pays as the wait is over (`to`,
  `Window::focus`, `end`), and `ends_at_an_act` on the view's root, which hears only once it is drawn while
  the debt stands, lets the debt go at the person's next press, key or Tab. By then he works somewhere else,
  and keys taken from there would send what he types where he does not look. The root hears for it, so it is
  a `Role::Group` with the program's name.
- A screen reader's press is the host's to hear: it sends it as a click, `ClickEvent::Keyboard`, to the
  node's `on_click`, and the same comes as Space or Enter is let go on a node with the keys. A handler of
  your own for `Action::Click`, `Focus`, `Blur`, `SetValue`, `ReplaceSelectedText` or `SetTextSelection` is
  dropped on the wire, and `view_wire::audit` faults it. So that click does the work of Enter, and of Space
  where acting as it is let go will do, and `on_key_down` leaves those keys alone, or one Enter acts twice.
  A key that must act as it goes down stays there, and the click then takes `KeyboardButton::Enter` alone.
  Keep no flag that a key is down: a node that left the tree never hears it come up.
- A side pane that does not dock beside its page covers the page whole: `design::over(id, label, page,
  pane, &theme)` with the pane as `Some(..)`, closed by `.on_dismiss(..)`. It is the dialog `label` names, so
  it takes the keys as it comes and gives them back.
- `design::room(element, wants)` is `design::beside` for what wants another width than words do, as a field
  or a side of a page. A row that holds buttons may say `.flex_wrap()` at every width, since its parts fall
  under each other only where they have no room: a `min_w` would stand wider than the pane instead.
  Words a person wrote, as a `design::heading` with a title, take `.min_w_0()` in any row: a row
  keeps words as wide as they are long unless they say so, and they run past the pane's edge or push the
  buttons after them out.
- A table and a fixed column are the view's to stack: ask `cx.measure`.
  A strip of tools that has no line to break at slides sideways: a scroller of its own, `.max_w_full()`.
- A test lays the view out in such a pane, `cx.simulate_resize(125., 270.)` for a phone in the largest
  letters, and `cx.cut()` is the words it still cuts.

## What is told

A person who does not see the screen hears a row when they come to it. What happens while they are
elsewhere, a message that came or a send that failed, is told to them, once, by a `design::Told` the
view keeps for that one place. `told.tells(place, said, cx)` goes into every render of the place, on its
screen's root, takes no room and draws nothing. `said` is the newest thing there is to tell, read from
the view's own state: `design::Said::polite(words)` waits until the reader has finished what it is saying,
and `design::Said::alert(words)`, for what a person asked for and did not get, cuts in.

- Words are told when they come, and again once they were gone and came back. One of a series, as a
  message in its room, is `.numbered(n)` by its place there: the next one is told though it says the same,
  and an edit of it, or an older one that a deletion leaves as the last, is not.
- What stood when the place was first drawn is not told, nor what stands when its pane is shown again: a
  person reads that by going there. A place that holds another room, or whose first read has landed, is
  another `place`.
- What stands only since a person's own key or press, as the choice picked in a menu their typing opened,
  is told as it opens: `said.as_it_opens(id)` is a node to draw beside it, and another `id` tells again.
- What moves while it stands (an agent's next tool, a count of bytes, a clock) is not told. Say once that
  it began or ended, and leave the part on the screen without `aria_live`.
- A line that stands on the screen and is told by a `Told` is not a status or an alert as well: it would
  be heard twice.
- A line drawn because something was refused is `design::alerted(line)`: it comes with the refusal and
  goes with it, so its coming is the news. A line that holds a count or a result and changes its words in
  place is `design::announced(line)`.
- A press that lands and leaves only a gap (a row that went, a picture that changed, a sheet that closed)
  has no line to announce. The view keeps a `design::Results`, says what was done as it lands
  (`self.results.say("Removed Old laptop")`) and draws `self.results.told(cx)` in its root.
- What is under a dialog is not heard. A dialog whose acts leave it open draws the view's results itself,
  `self.results.told_in(place, cx)` under a name of its own, while the root draws them again once it is
  gone: it is one series, so the last is not repeated and the one it closed on is not lost. A numbered
  series of the view's own does the same with `told.tells_wherever(place, said, cx)`.

### What a thing is called

- The word on a button is its name, and a list that repeats the word says which one each acts on with
  `.named(..)`: the Remove beside Ada is `.named("Remove Ada")`. The name begins with the drawn word, so a
  person who says what they see presses it; in Korean, where the act comes last, it ends with it
  (`노트북 지우기` beside a drawn `지우기`). A sheet's row takes `.named(..)` too.
- A key, a fingerprint or a code that a person compares is drawn as it is and read in letters:
  `design::read_as(line, format!("Fingerprint {}", design::spelled(&shown)))`.

## Exporting

The packer (`pack::embed`) lifts a view's manifests out of its module and puts
them beside `ducktape.view` in its program's code, under the same names. An app reads
the programs role's section index and lists a program from its manifest alone: it
fetches the view's code for a program opened on this device, or whose index names a
`ducktape.notify.manifest`, since its notifier runs from the view's module. One whose index names a
`ducktape.answers.manifest` has it fetched when another program first asks it.

`export_view!(View)` (`src/lib.rs`) writes the five wasm exports and the
manifest section `ducktape.view.manifest` from the trait's consts
(`view-wire/src/manifest.rs`: header, `NAME`, `DESCRIPTION`,
`CAPABILITIES`, each named once, or the build fails (`Manifest` reads a view built before that rule,
which may name one twice, as naming it once), `MIN_WINDOW_WIDTH` in px at `design::ROOT`, in decimal,
`WIRE_LEVEL` in decimal (a view
built before wire levels wrote `WIRE_ID` there), an empty line (older views
listed their targets there; a host reads it past), `ICON`, `TINT`,
`WINDOW_WIDTH` in px at `design::ROOT`, in decimal, or empty for none, an empty
line (views of levels 4 to 91 named the hosts of a socket there), and `13`, the root those two widths were
written at (`manifest::sizes_root`, since level 11): a host scales them by
its own root over it, and reads a manifest without it, a view's before level
11, as fixed px; then `GROUP`, the group the app lists the view in beside
the others of the same name (a desktop's sidebar row that opens to them, a
phone's Home tile that opens a page of them; the app's Settings lists a view of the
group `Settings` among its own sections instead), or empty for none
(`manifest::group`, since level 20; one line, or the build fails); then the
`OPENS` file extensions, each followed by a comma, or empty for none
(`manifest::opens`, since level 24: the app opens a files link to a file
with one of them in this view, handed the file's path as its `host.route`;
lowercase letters and digits, or the build fails); then `WINDOW_HEIGHT` in
px at `design::ROOT`, in decimal, or empty for none (`manifest::height`,
since level 33); then `ORDER`, the view's place among those the app lists
with no group, lowest first, in decimal, or empty for none (`manifest::order`,
since level 34: the views naming none follow in roster order; at least 1, or
the build fails); then an empty line, where views of levels 53 to 91 said whether they
draw stills; then `CREATES`, the
labels of what the view makes, each followed by a comma, or empty for none
(`manifest::creates`, since level 57: the app lists them in the sidebar's New; one line
with no comma each, or the build fails); then `TAKES`, the resource types whose
conversations the view opens, each `program/kind` (`chat/room`) followed by a comma, or empty
for none (`manifest::takes`, since level 59: the app's router opens a conversations link of a
resource of one of those types in this view, handed the route `host.route`'s doc spells and
`manifest::Taken` writes and reads (from level 71 its kind first, `room:<id>`, so it never reads as
a route of the view's own; `Taken::of_taken` also reads an older app's unmarked form), and in conversations' own view where no view takes it;
no comma or space each, or the build fails); then an empty line, where a view from level 76
to 88 named its actions (a view offers acts at run time through `view::acts` instead); then `DOORLESS`, `1` where the view has no
door of its own, or empty for one that has (`manifest::doorless`, since level 90: a view that shows
only what a link names, such as one conversation of any place, which the app then lists in none of
its lists of doors, the sidebar's Resources included, while a link still opens it); then `PLACES`,
the places inside the view the app offers by itself, each its route, its icon (as `ICON` names
one) and its label, space-separated and followed by a comma, or empty for none (`manifest::places`,
since level 96: while the view's program fills the `sidebar` role, the phone's dock draws one cell per place
before its own Notifications and Settings, hands the picked place's route to the view as its
`host.route`, and lights the cell whose route the view's `host.showing` names; a view naming none
leaves the dock the app's own. The sidebar's search finds each, and a link to one reads by its label (`labels`, above). An app from before level 126 opens two places by their routes: the network's
settings at `settings` in the view of the validators' program, and at `this-computer` in the view of the program
that holds the halo role, what may run on the computer the app runs on; route and icon with no space or comma, the label one line with no
comma, or the build fails); then `SHORTCUTS`, one JSON list or empty for none
(`manifest::shortcuts`, since level 112: "The person's shortcuts" above); then `STARTS`, the link path a network's first
window opens while the view's program fills the `sidebar` role, or empty for none
(`manifest::starts`, since level 118; a host before it opens rooms by itself); then `NOTICES`, the view that lists
the person's notices on that network, as `@owner/name`, or empty for none (`manifest::notices`, since level 119, read of the
same view; a host before it draws a list of its own); then
`SHARED_LANES`, the names under its program's own of the halo lanes that other programs' views may follow, each
followed by a comma, or empty for none (`manifest::shared_lanes`, since level 121: "Lanes"; one line with no comma or
`/` each, or the build fails); then what the texts above and below say in each language the view's pack brings, one JSON object or
empty for a view with no pack (`manifest::says`, since level 123: "What the manifest shows is a sentence too" above;
`src/says.rs`); then `MENUS` and `HELP`, each one JSON list or empty for none (`manifest::menus`, `manifest::help`,
since level 126: "The app's menus and help" above); then `OVER_ALL`, the view that stays over every screen of that
network, as `@owner/name`, or empty for none (`manifest::over_all`, since level 128, read of the `sidebar` role's view as
`NOTICES` is; a host before it has nothing stand there); then `SPOTS`, the places beside the
sidebar that this view fills with a page of its own, each as the place's word and the page's route, as `new_tab new-tab`, followed
by a comma, or empty for none (`manifest::spot`, since level 142, read of the same view; a host before it fills them itself);
the line list is `manifest::LINES`, part of `schema.txt`).

What the view says rides in its code too. Each crate that has a pack writes its sentences, by name with their
English, as a line of JSON into the section `ducktape.words`, and what its view's manifest shows as a line of
its own after it. The packer puts the section beside the manifests. Whoever
translates what a network runs reads it there (`Carries` of the programs role), and puts lines with `profile`'s `Say`.

`export_view!(View, dress)` exports a view that several crates draw differently: `dress` is a
`fn(&mut View)` run on the view as it is made and as it is restored, before anything reads or draws,
so a crate of one line names its own look of a view a library keeps (`agents-work-view`,
`agents-activity-view` and `agents-log-view` over `harness-view`). A look is never part of the kept
state, so what one look kept another restores. `TestAppContext::open_dressed` and `restore_dressed`
drive a view so dressed.

**Deploy order.** A view built from this SDK that declares `op` or
`program` writes line 7 empty, and an app host whose `view-wire` still
wants a target there refuses such a manifest. So such a view needs an app host
whose `view-wire` pin (app `Cargo.toml`, the sdk-line rev) reads that line past:
deploy it only once that app release is out.

The ABI gate (`view-abi`, `tools/check-view-abi.py`): exactly one
import, `ducktape_view.panicked`, exactly five function exports,
`alloc`/`init`/`tick`/`snapshot`/`restore`, and only the wasm `view-abi` names. `make wasm-views` builds every
view in `VIEWS`, runs `wasm-opt`, checks the ABI and prints the size;
`make view-wasm-check`
proves no view reaches a crate in `VIEW_FORBIDDEN`. Wire bytes are
held by `view-wire/tests/golden.rs` against those of the commit a landing stands on, main or the squash
tested ahead of it: `gates.toml#tests` runs it there with `WIRE_GOLDEN_OUT` set, which writes the
samples (`frame.bin`, `methods.bin`, `units.json`, `level.bin`), then among the change's tests with
`WIRE_GOLDEN_BASE` naming them, and fails when a method's sampled bytes move or that commit's
frame reads otherwise. No sample's bytes are committed. The shape, `schema.txt`, is committed, since deploy checks
read it at the commit an app pins, and is regenerated with `WIRE_GOLDEN_WRITE=1`.

## The window's history

The app keeps one history per window, across every view in it, and its Back walks that
history. A view keeps none of its own: no trail, no record of where the reader came from. Its
part is `view::Visits`, one field of its state:

- **Name the page.** Each time the reader settles somewhere, call
  `visits.settle(Stands::page(depth, name), cx)`: `name` is bytes only this view reads, `depth` how
  many pages it draws over its first one, which is `Stands::root()`. The name holds everything that
  makes the page that page and no other: the commit, file or folder open on it. It opens the page by
  itself, and two pages of one name are one page to the host, so a link
  from one to the other adds no step. It names a thing that changes by its name, never by the version
  that stood there (a file by its ref and path, not its blob): what the name holds by the return is
  its program's to say. A return enters the page with no press, so what the reader wrote there and has
  not sent is kept under what it is about, never as the page's one form that the way in resets.
  `Visits` sends `host.navigate` a `Visit` when the page moved.
- **On a phone a page is one screen.** What a link led to on a page, such as the lines it marked or
  the message it landed on, is a visit of its own under a pointer, where Back leads to what was read
  before it on the same page. Under a finger the history holds each screen once, where it was seen
  last, so that Back never shows one twice (app ARCHITECTURE.md, "Back"), and it can only do so by
  the page's name. `Stands::visit(depth, page, visit)` names both: `page` is the page alone, `visit`
  the page with what the link led to or with the visit's number, and the SDK takes the one that fits
  the pointer. Under a finger `visit` is then how the page stands, as a tab is. `testing/conformance`
  holds that every view that numbers its visits says so.
- **A tab is no step.** One Back always leads to another page than the one on the screen, from
  whichever of its tabs. So the tab a page is on, the range it is read over, the branch or the folders
  open in it never go into its name: `Stands::page(..).on(place)` (or `Stands::root().on(place)`, whose
  tabs are one page too) says how the page stands, `Visits` keeps that by the page's name, and a return
  to the page is handed `place` in the name's stead. The host never hears of it. It is kept with the
  view's code: a page returned to after new code came opens as its name alone says. What is only the
  keyboard's or a side panel's stays out of both. What a reader opens from a row and leaves by Back is
  a page: Files' history is one under a finger and a tab under a pointer. `cx.simulate_turn(tab)`
  presses a tab in a view's test and fails where the press was named to the host, and `testing/conformance`
  holds that every view with tabs has one.
- **Say where it opens.** `attach` makes the field: `self.visits = Visits::follow(cx, opens_on, ..)`,
  where `opens_on` is the `Stands` of the page the view opens on, from the one function every
  settle takes it from. Where `attach` itself opens again what was kept, follow after that. The
  reader's first press is then a visit over the page they pressed it on. A view opening on its root
  sends nothing by it: the host reads a view that has named no place as on its root, so a link into a
  view just opened has no root under it. A view opening elsewhere (its state restored) says where it
  stands with a `Replace`. What the host never says of a page, how deep a link landed the view, goes
  in the snapshot with it (`$landing`), so the instance that takes over, after new code or after the
  app started its views again, leaves Back there to the window as the last one did.
- **Say how the reader arrived**, before that settle: `routed()` when `host.route` or a link
  followed inside the view brought them (a visit even to the place already shown);
  `returned()` when `host.return` did; `replaces()` when the view popped a page, closed the
  place or only knows it better (the visit is rewritten, none is added). Mark it where the view
  moves, not where the route is delivered: a view that reads before it shows settles in
  between, and a mark set early is spent on the place it is leaving.
- **Follow the links.** `Visits::follow_links(cx, |view| &mut view.visits, place_of, go)` takes the
  routes the app opens the view at: `place_of` reads the place a route names, `None` for a route that
  names nothing the view shows, and `go` shows it, already marked `routed()`. A link that names nothing
  shows the first page and is said over it, by `visits.led_nowhere(..)` or `Page::over_content` with
  it, until the reader goes on: a page that stood open would pass for what the link named, and the
  first page alone looks as if the thing were somewhere in it. The view's own link, an empty route,
  names the first page and says nothing. A view that knows only once it has read that a link names
  nothing calls `visits.leads_nowhere(route, cx)` then, and one that keeps no `Visits` draws
  `design::opens_nothing` from a field of its own. A thing that was there and is gone is not this:
  its page says so itself. Its test is `cx.simulate_link_to_nothing(route)`, and `testing/conformance`
  holds that every view that opens links has one.
- **One press on a link is one visit.** A view that must read to know which page a link leads to
  names the place at once, marked `routed()`, and marks `replaces()` when the read shows a page
  further on (a message that turns out to stand in a thread): the visit is rewritten and that
  page is where the link landed. Named without the mark it is a second visit, and every link
  followed from there adds two. On a phone, where a page is one screen, a page named for the meantime
  would be taken for the one the window holds already. Where that may be, as in chat with a room and its
  threads, the name it has meanwhile is the visit's, which no page has: `Stands::visit` with that visit for
  the page too. What it draws meanwhile has the depth of the page to come, or none
  (`Nav::arriving`) where that is what it reads: the app slides one page over another only where
  both have a depth and the two differ, so what was read is put where its reading stood.
- **Return.** `Visits::follow` hands its last argument, `|view, place, cx| ..`, what the window's
  Back or Forward leads to, as the page stood when the reader left it, or the page's name where
  nothing is kept of that: show it and settle, marked `returned()`.
  A place the view can no longer show settles on what it shows instead, and a place an earlier
  build of the view named still opens: a window's history outlives a view's code. One that settles
  on the page under it instead puts that page into the history twice, and Back shows it again.
- **Scroll.** The app stands each scroller of the page where it stood as the reader left that
  visit, by its path in the tree, as its content arrives; a scroll the reader or the view makes
  first wins. Where the view steps back itself (`replaces()` to a place named earlier), only the
  scrollers it draws anew stand so, and a list that stayed beside the page stays where it is. A
  view that scrolls a list by command (`scroll_to_item`, a list's `scroll_to`) on a return says
  itself where it stands, as conversations and pages do; one that scrolls to what a link named does so
  as the link opens it alone.
- **Back on a page.** The view still draws its pages and their Back (the phone's edge swipe
  draws the parent under the top). `visits.pops(depth)` says whose step it is: true, the page
  was opened over the one under it and the view pops it, marking `replaces()`. Unmarked it is a
  new visit, Back from there leads to the page again, and a person on a phone goes round without
  end, so `cx.simulate_back()` refuses it in a view's tests. False, a link or
  a return landed here and the step is the window's, `visits.back(cx)`, which the host takes
  only from a press or key. On a phone the tab a link was followed on, such as Desk, is before the
  page it led to. Where nothing is before the landed page (`host.before`: the program opened by its
  icon, or by a link from outside the app) the window has nowhere to return to, so `pops` is true
  and the view leaves it for the page under it, down to its root. No page is an exception to
  either: whether a landed page is part of the one under it (a thread of its room) changes
  nothing, since Back leads to where the link was pressed.
- **The way to a landed page's list.** Where Back is the window's, nothing else on the page leads
  to the list the thing is in. `visits.landed_on(depth)` says that it is so, once a visit is known to be
  before (the host says so, and the page a step of the view's own was taken on is before that step at
  once), and the page is then drawn with `Nav::landed`, which puts that list's name in the
  title row: its press marks `visits.steps_under()` and shows the page under this one. Nothing that
  only a landed page has is drawn by `!visits.pops(depth)`, which holds before the host has said: it
  would stand there for a moment and go. Under a pointer the step is a visit of its own, so Back
  from the list returns to the thing. Under a finger it closes the thing, as a step out of it: Back
  from the list leads where Back from the thing did. Either way a page opened from the list is the
  view's to pop. Under a
  finger every landed page has it, since one page fills the screen and Back leads past the list. Under
  a pointer a page with its list beside it needs none, and neither does a view whose things the app
  lists in its sidebar, which stands beside every page (its program answers `links_listed`, the contract
  `store::things`). A title row the view draws itself puts `design::list_button` before its own
  controls.

A step up names the page it lands on with the bytes the view named it by when the reader was
there. The host finds that visit in the view's unbroken run of visits and returns to it past every
visit made since, however many the page left took (a thread opened over it); a page
the view did not name there only rewrites the current visit. That is why a tab never goes by
`replaces()`: where links led from a page to another and back to the first, its next tab would throw
the page between away.

A route that is an act and not a place (joining a call) names nothing.

A button that finishes the job the person opened a view for can send
`cx.host().notify::<HostNavigate>(Navigation::Done)` at the press, where `Hosted::takes_done()` is
true (level 139). There is no need to know how they got here. The host dismisses a pane it made for a
link in a window of its own, puts a floating tab the person opened themselves back behind what they
read now, and on the phone uncovers the screen they followed the link on. Use `host.unfloat` instead
to bring a floating pane back in front at full size to go on working in it. Neither step walks the
pages within the pane as Back does.

On a host from before level 84 (`host.navigate`, `host.return`) nothing is named and `pops` is
true for every page over the root: Back is the view's page stack alone. A host from before level
101 does not say whether a visit is before, so a landed page is always the window's to leave there,
and such a host returns a window's only visit to its view's root.

The host reads equal bytes as one page, so under a pointer a link that lands on something in the page
already shown (a message of the open room or task, a block of the open page) needs the visits told
apart in those bytes: `view::VisitNumber`, a second field of the view's state, handed to
`Stands::visit` in the place that is the visit's. `opens(here, landing)`, called as
a place is opened, begins a visit where that moves the reader and none where it does not (the place
shown opened again, or the link that led here followed again); `returned(visit)` takes the number
back from the place the host returned; `reader_moved_on()` says the reader opened something there
themselves. What stood at a visit is kept under its number and stood at again on a return: a view
that frames a conversation hands it the number (`conversation::frame::Given::visit`), as
chat and tasks do, and draws that frame from one place to the next, also while the page around it is
still read: a frame left out of one draw is let go, and what it kept of each visit with it. Pages keeps the line at the page's top (`crates/app/pages/view/src/visited.rs`).

## Its cards on the lock screen

A phone may keep a card on its lock screen of how far along one of a view's things is, moving it
with the app closed. The program answers `link_progress` (`store::progress`) for the thing's link
path, with the look of its card (`store::progress::look`, or a drawing of its own), and announces at its
address what changes that answer; the view's part is `view::Cards`, one field of its state:

- `Cards::follow(cx, |view| &mut view.cards)` in `attach` keeps which of the view's things have a
  card up on this device. It asks nothing of a device whose `host.methods` lists no `host.cards`, so
  no one is told to update an app for a card it would not have offered.
- `cards.up(path)` is whether that thing's is, or none where the device keeps no cards: a desktop,
  Android, or an app from before level 97. Offer nothing then.
- `cards.press(path, ask, cx, landed)` in the press of a control puts the card up, or takes it off
  while it is up. `ask` is `ProgressAsk::of(Query::LinkProgress, Reply::LinkProgress)` of the view's
  own program; `landed` is handed what the press was refused for, to say where it was made.

Only a press puts one up. The device takes it down once the program says the thing is over.

## A host built at another commit

The app is released apart from the views it runs, so a view meets hosts
built before and after it. The wire only grows: a field at its struct's end,
with `#[serde(default)]`; a variant at its enum's end; a method; a manifest
line. Nothing that crosses is moved or retyped, and the merge line holds every
change to it against the build of the commit it stands on (above). An append sets `WIRE_LEVEL` one past
the level main has as it lands, and no two share one: an app may pin the commit
between them, and says that level without knowing the later append. It names its
level on the line under `WIRE_LEVEL` (`SAVE_BYTES_LEVEL`), where two changes that
take the same one conflict. A method says that level right after its kind in
`methods!` (`methods::since`) as well, and the same test fails for a new one
whose level that commit has already.

Each side reads what the other appended. The reader (`view-wire`
`codec/read.rs`) steps over a struct's fields and a sparse struct's keys it
does not know, and fills a field it was not sent with its default. What a
variant it does not know costs depends on where it stands, and is always the
least that can be left out: a field with a default takes the default, an
element of a list marked `codec::kinds` is left out of the list, a node is
`Node::Unknown` (the host draws nothing for it and logs what it was, and its
siblings stand), an event is `Event::Unknown` (the view drops it). A style's
later fields, and later values of the fields it knew, stand each by itself
after the ones every reader knows (`styles/entry.rs`), so an unknown one is
that field alone. A manifest line past the ones a host knows is read past, and
a capability it does not know is left out and logged.

From level 95 a method's request, reply and stream items are read the same way
(`wire::encode`, `wire::decode`, `wire::decode_item`), so a method grows in
place instead of coming again under a second name. Two things are not grown
so: a request holding a variant the host does not know is refused
`malformed_request` whole, so nothing runs as less than was asked, and a later
field of one is read past, so it may only refine what was asked; and a list
answered in the order it was asked holds a variant only inside an `Option`
with a default, since an element left out would shift the rest. A view built
below level 95 is answered in the shapes of its time (`methods::older`), which
is why a field appended since also carries `#[borsh(skip)]`.
`crates/sdk/view-wire/tests/golden/grown.rs` reads every method's body one field and one variant
longer than it is declared.

What this app can do on this device, `host.methods` lists: the kinds it
answers (`Hosted::has`), the nodes it draws (`Hosted::draws(NodeKind::Video)`),
the commands its web pages carry out (`Hosted::carries_out`) and whether its
microphone keeps a take (`Hosted::records_takes`). Ask before offering a control
that needs one; a level says when a thing entered the wire,
not whether this device has it.

A kind taken off the wire leaves its name in `methods::GONE`: no host answers
it, and the name never means anything else. A view built before still asks for
it on a network that has not updated, so view-wire's README says when a name may
go so ("Names nothing took over").

A few facts are the app's or the view's alone, and are named so:

- A font is a role, `design::fonts::FAMILY_UI` or `FAMILY_MONO`, and the app
  picks the face; any other family name is that family.
- A sheet says the width under which it docks to the bottom edge
  (`design::sheet`, `Node::Sheet`'s `docks_below`), in the view's own pixels.
- A video or a placed sound names how many bytes each blob of its file holds
  (`VideoFile::lengths`; for a file of the `files` program,
  `files_trait::blob_lengths`).
- When a tooltip shows is the app's. `.tooltip(design::tip(said, theme))` is the plain one, for a control drawn as a
  glyph alone.
- The wasm a view may hold is `view-abi`'s (its README).

`WIRE_LEVEL` counts the appends: a view's manifest carries it, and a host
sends a view only the events its level reads (`Event::level`), because a
view built before wire levels reads strictly. What each level added is listed
beside it (`view-wire/src/lib.rs`): level 2, `op.put` takes a blob of any
size; level 3, `file.read`, a read of any file the view holds; level 4,
`Node::Artifact` and the `artifact` capability, `host.random` (bytes from the
system's secure random source, under `host`), and `store.secret_get` and
`store.secret_set` ("Keeping things on the device"); level 5,
`program.watch` and `host.debug` (a subscription to whether the
person turned the app's Debug mode on, the first item at subscribe and one
per change; a view shows its debugging details only while it is true, and
reads a host's `unknown_request` as off); level 7, the `key` capability and `key.sign` ("Keeping things on the device"); level 8, `file.preview`; level 9, the `voice` capability and `voice.open`, `voice.send` and `voice.mute` (view-wire README); level 10, `Event::WebSocket` and the web pane's `SocketAccept`, `SocketSend` and `SocketClose` commands, by which a view serves a socket the page in its web pane opens; level 11, `Event::Viewport`'s `rem`, the view's pixels one rem is in the window that draws the view (`Window::rem_size()`; a host before it sends none, and the view reads 13, the root every app window has laid rems out at), and the manifest's root line (above); level 14, `Frame::animation_frame`, `Event::AnimationFrame`, and the `at_micros` of it, `KeyDown`, `KeyUp` and `ModifiersChanged` (`Window::request_animation_frame` and `Window::event_at`, above); level 15, `Notification`'s `attention` (the notice needs the person: a carrier raises it past Focus where the OS has a level for that, iOS's Time Sensitive); level 25, `Event::Theme`'s `colours` and `strong`: the reader's look (Settings › Appearance: a preset and its accent, greys, contrast and emphasis), every colour by its `design::Palette` name and the weight of strong text, which `Theme::from_host` paints the view's `Theme` global with, over the compiled palette for any name a host leaves out. A view reads its colours and `theme.strong` from that global, never from `design::LIGHT` or `design::DARK`.

A view declares `perf` to ask `perf.views` and `perf.record`. Both arrived within level 13. A host
from before them keeps `perf` among a manifest's unknown names and refuses both methods with
`unknown_request`. A level-13 host from before them shows no update line. Every method kind since
has a level of its own.

Since app change 1714, `perf.views` (`PerfAsk { after, limit }` to `PerfPage`) returns at most the
calling pane's own row, with no app memory and no next page. Earlier apps that knew the method
returned pages of every view's costs and the app's memory. A row gives memory, fuel, tick and render
time, frame and event bytes and each host call's time. The page says whether the counters are on.
`perf.record` keeps them on while the view holds the subscription (one item, `true`, at subscribe).
See [Looking at the app itself](../view-wire/README.md#looking-at-the-app-itself).

What a host answers is
`host.methods` (`methods::Hosted`): `cx.host().hosted()` asks it once, and
`Hosted::has("file.preview")` says whether to offer what needs it. A host
before wire levels refuses `host.methods`, and `hosted()` answers `None`: ask the
kind, and fall back on `unknown_request`.

The first time the host refuses a request `unknown_request`, the SDK asks
`host.methods` once. When the host refuses that too (a host before wire levels),
or was built before the refused kind came (`Hosted::is_older_than`: it does not
list the kind, and its level is below the method's `SINCE`), a newer app would
answer what this one does not, and from then on the SDK draws one line above the
view's root:
"This app is older than this view. Update the app to see everything.", a
status with a close button named "Dismiss". Closed, it stays closed for this
host's level and the view's own (`WIRE_LEVEL`): where the view declares
`store`, the SDK keeps the two in the view's store under
`view-sdk/older-host-closed-for`, so the same app opening the same view again
draws nothing, and a host or a view of another level draws it again; a view
that declares no `store` keeps it closed for its run. A refusal of a kind the
host lists is that request's own (no reader's account
to show), and a host whose level is below the view's says nothing while the
view asks for nothing it lacks. A kind that came at the host's level or before
it, and that the host does not list, is one its device has none of (a phone or a
web page floats no pane, so `host.placement` is neither listed nor answered) or
the place the view stands in (a view in a pane is told no `slot.*`): no line,
however far the app is behind the view, and the view's own `unknown_request`
handling stands. A kind newer than the app draws the line on
every device, for an app from before a kind cannot say which devices will have
it: a view that can do without one asks `Hosted::has` first. A request refused
`malformed_request`, or an answer the view cannot read, is the app's age only on a
host below level 95 (`BODIES_LEVEL`), which has other bodies. From 95 on the host
read the request and could not act on it (`file.shrink` of blobs that hold no
picture), and a newer app could not either: no line. A variant appended to a
request since is refused the same way by a host that does not know it, so a view
sends one only where `Hosted` says the host takes it (`Hosted::takes_in`,
`Hosted::puts_offered`, `Hosted::seals_files`).
A view no host refused asks nothing more.

What still needs a new app: a new ability of the host's own (a method it
answers, a node it draws, a style it applies, an event it makes). The view
runs on an older app all the same, without it.

## A notifier

What becomes a notice, for whom, its words, its tag, its link and when it
is retracted are decided by EACH PROGRAM in its own crate: the SDK fixes
the shape, and the app is a generic carrier. A program does it in its
NOTIFIER (`src/notifier.rs`), not in its pane's view: the app runs one per
program on the network in hand, whatever panes are open, so a notice is
posted once however many panes there are, and with none.

A notifier is a `Notifier` (`NAME`, `CAPABILITIES`, `PACK`, `new`)
built with the view's own `Context`: it follows, lands, asks the host and
keeps a store as a view does, and draws nothing. One with a `PACK` says each sentence in the person's language
(`host.locale`), as a view does ("The language a view speaks"). `export_notifier!(N)`,
called beside `export_view!` in the view's crate, writes its two exports
(`notify_init`/`notify_tick`: borsh answers in, a borsh `Turn` out,
`view-wire/src/notifier.rs`) and its manifest (`ducktape.notify.manifest`)
into the view's own module, which shares its `alloc`: one build, one
module, the program's `ducktape.view`. It may not declare what needs a person in front of it (`op`, `invite`,
`link`, `clipboard`, `web`, `artifact`): the app refuses to start it.

One thing a notifier may have signed, by `key.keep`: what keeps the person's own devices together for its program
(view-wire's README lists the ops). A program whose devices share keys has its notifier hold a
`devices_sealed::Devices`, as email's and chat's do, so that a new device of a person opens what an older one reads
with the program closed on that one.

A program that hands keys out on its network has its own ops signed the same way (`device.sign`, view-wire's README),
once `Hosted::signs_for_program` says the app does.

`store.changes` is its signal from the program's panes: a key one of them
set in the store they share, as a read cursor moved. `testing::TestNotifier` drives one against a `FakeHost`.
A view names its place with `host.showing` whether or not it is on screen:
the host pairs it with `host.visible` itself, and the app keeps it as the
place the pane reopens at, so a view that blanks it off screen reopens at
its root.

## Answering another program

What a program's code knows on a device alone, the code of another program there asks it for (`device.ask`): a text
it decrypted, a key it holds. The program that answers has an `Answers` (`NAME`, `CAPABILITIES`, `PACK`, `new`,
`answer`; `src/answers.rs`) and calls `export_answers!(A)` beside `export_view!`, which writes its two exports
(`answers_init`/`answers_tick`) and its manifest (`ducktape.answers.manifest`) into the view's module. It is a
notifier in all but what starts it: the app runs it from the first ask on, with no view open too.

`answer` hears who asks (`Asked::from`, from the app) and reads the body (`Asked::read`). It gives bytes, or an
`Error` that reaches the asker as it stands. It gives another program nothing of a person's by itself: where no rule
of its own says yes, it asks them (`Asked::confirm`), and the app shows who asks and the words it was given. An ask
that has to wait for something waits in its `answer`, which is dropped where the asker lets go.

The asking side is `cx.host().ask::<AskDevice>(..)`, or `cx.follow::<WaitDevice>(..)` for an answer that may be long in
coming, each dropped to let go; the code `refusal::UNHEARD` says that the program asked has nothing that answers. `testing::TestAnswers` drives an `Answers` against a `FakeHost`: `ask(from, &body)`,
`let_go(ask)`, `answer(ask)`.

## Testing

`testing` is left out of a wasm build, as the stand-ins of roles and traits are (`mock`), so only a view's tests name it.
`testing::TestAppContext` (`src/testing/context.rs`) opens a view over a
`FakeHost` (`src/testing/fake_host.rs`) that answers by a request's shape.
An ask waits for its answer, so a test says what comes back:
`handle::<Method>`, `refuse`, or `never` for one that stays out; an ask
nothing answers fails the test, naming it. `refuse_unlisted(&hosted)` refuses every kind that
`Hosted` leaves out, as the app does where it does not list one. `runs(&[program])` answers which
programs the network runs, for a view that asks `programs` for one by its name, and tells
its followers when it is called again. `carries(section, &[(program, bytes)])` is what the code of each carries in a
section, for a view that asks `Carries`: nothing until a test says so. A question by a trait or a role's crate comes
to the handler of that (`handle::<Query<files_trait::Asked>>`, `handle::<Query<validators_role::Contract>>`). Each
program named without an owner that the test handles fills
the role of its name, and `fills(role, Some(program))`, or `None`, says another; a test of a view that reads
the roles itself says `answers_who_fills()` and handles `programs`' `Filled`. `runs_no_bulk()` makes it a network at a
protocol before `Version::Bulk`, and answers the words a view says of that. `spends_the_press()` has the
host refuse the next op as it does one whose press is spent. `answer_held::<Method>()` answers
the asks `never` held, with the handler given since: a host slow to answer. `cx.opens_in_one_move(is_last_first)`
lets every answer land by itself, the first asked first or the last, and fails where the view was drawn anew
after it first said something, or its root ever took the height of its body, which is all a card may have: the
test of a view in a link's card. `far_away()` holds back what
only a node answers until each `round()`, so a test counts how often in a row the view has to ask one, which is what
a person far from it waits for. A subscription nothing feeds
stays open; `stream::<Method>()` is its feed, and a feed nobody hears
fails the test. What frames the view is the one a host says to every view that asks, so a view hears that it
stands in a pane (`Framing::default()`) unless its test took that feed before it opened, to say something else
or to say it late; `end_refused(code, message)` ends every open subscription
with the host's refusal, as a feed the node refused ends. `requests::<Method>()` is everything the view sent,
notifies too (`HostLog`, `LinkVisit`, `HostWidget`), and `visited(place)` the links it opened there.
A `duck://` link a view hands `link.visit` that the app cannot read fails the test,
and so does a `HostSession` whose `chain_id` is spelled as a link spells it, which the app never
hands. The store is the one ask answered with no handler: a `store.get`, `store.set` or `store.list`
nothing handles reads and writes the host's own store in memory, as the
app's file does (`keep(key, &value)` seeds it, `kept::<T>(key)` reads it),
and a test's own `handle::<StoreGet>` still answers in its place. A
secret nothing handles is kept the same way, in a map apart from the
store's (`keep_secret(key, &value)`, `secret::<T>(key)`). Then
`simulate_click`, `simulate_input`, `simulate_event` and a typed
`simulate_*` per event; `texts`, `heard` (what a screen reader says by itself), `find`, `node(key).style()`/`.text()`/
`.children()`, `interactivity`, `last_frame`, and a `TickReport` per tick
(whether it rendered, the nodes it lowered, the patches and bytes it sent,
and the time it spent rendering, lowering, diffing and encoding).
Keys go where the host sends them: `simulate_focus` (or a click, or the
view's own `Window::focus`) puts the keyboard on a node, and a key goes
down its focus path to the capture listeners and back up it; a key at a
node off that path fails the test. A dialog that opens takes the keyboard to
its first Tab stop; under a finger (`simulate_touch(true)`) it keeps it on
itself, so no soft keyboard comes up, and a field in it has the keyboard
only where the view asks for it. A dialog that closes with the keyboard in
it gives it back to what held it as the dialog opened. Tab passes what is
`invisible()` and what is in a row the arrows are not on ("Without a
pointer"). What held it and is drawn no more (a row its own key removed, a
fold that shut) leaves it to the list it was in a row of, else to the Tab stop
that stood next after it, else to the one before it, in the same dialog, never
to a `design::divider`, and not where the view moved it itself: write no focus
call for a removed row. A
field takes it so only after a key. A control that stays drawn keeps it,
disabled or busy too, and Tab goes on from there. A click goes out from the
node pressed through every node around it with a click, as gpui passes it,
until one consumes it (`consumes_click`, as the kit's button, tab, segment,
switch, checkbox, link card and Try again do), hides what is behind it (`occlude`,
`block_mouse_except_scroll`), or the press leaves a dialog's layer. A hand's
click is told as the mouse comes up, so where it is consumed the up ends too:
`on_mouse_up` hears nothing on that control or around it, however far the
pointer went in between. A view that goes on from a hand's press on such a
control, or whose drag begins and ends on one, hears the up on the control or
around it as `capture_any_mouse_up`, which is told before any click. `simulate_click`
hands a view the click alone, and `simulate_enter` the click of a key: both are `ClickEvent::Keyboard`,
so a view that asks whose press it was is given a hand's by
`simulate_clicks(name, 1)`. `simulate_press(name)` is a hand's whole press as the
host sends it: the down, the up as far as the click lets it go and a hand's
click, each listener's part in a tick of its own, all at the routes of the frame
the press began on. The host tells the nodes around the pressed one before that one, and
a route a frame took away hears nothing more, so a view whose first listener
takes away what is being pressed never hears it clicked: it decides what a
press means once it comes up. A drag is `simulate_mouse_down`, `simulate_mouse_move`
and `simulate_mouse_up`: its up, too, goes as far as the click lets it, and the click
itself is not told. A button drawn only while something is in hand is
tested with `simulate_press`. A bar, a menu or a field drawn over something that is
not around it (a toolbar over a drawing) is pressed with
`simulate_press_over(behind, name)`: gpui gives a press to everything under the
pointer, so what is behind hears it as well unless something around the control
alone blocks the mouse. A field's text is the host's: it takes a
frame's text when the field is new or its generation moved, and tells the
view when what it took differs; `simulate_input` types into that text, and
`simulate_select(name, range)` puts the caret in it or chooses its words, so an
ask for a caret that stands there already moves nothing; `simulate_undo` and `simulate_redo` are ⌘Z
and ⌘⇧Z where the keyboard is: a field takes back the newest step of its own, as the host's engine
does (letters that run on are one step, a `replace` is one, others' words are none, a new generation
has none), and with none left the key goes to the elements around it; a
field drawn from a `TextField` made in `render` is a new generation every
frame, and loses what is typed. A field that has the keyboard and stands at
another path in the next frame, a `restore`'s first too, fails the test: the
host makes it a new one ("What is gpui and what is ours"). The view opens in a pane the size the
app gives a new window (`testing::VIEWPORT`; `simulate_resize` moves it,
before or after the open), measures it with `cx.measure`, and reads its
root as `Window::rem_size()` (13 until `simulate_rem_size(px)`), and a
list's first frame holds the rows that fill it; `simulate_viewport(rows)`
or `simulate_range(key, range)` then show it the rows the host shows. A
view's resize test holds `cx.renders()` still over the widths of one layout and
finds the next one in the frame it starts at (`src/tests/measured.rs`);
`cx.hold(name)` is the hold a resize handle carries at the size now.
A sensor hears nothing until `simulate_bounds(name, origin, size)` lays
its child out, and then as the app tells it: the same bounds again are no
event. A web piece hears its page through `simulate_web_state(name, state)`,
a camera, microphone or remote piece its device or its track through
`simulate_media_state(id, state)` (a `track` left `None` keeps the one a
`Relay` moves).
The reader's offset is UTC until `simulate_offset(minutes)`.
Every frame the view sends is held to `view_wire::audit`: a fault panics with
its kind and key path, so each screen a test reaches is gated.
And every motion in it that repeats or follows a voice, a tooltip's too, is held to what the host
plays without drawing the view again (`testing::assert_repeats_paint`; the
rule is `view-wire`'s README, level 88): opacity, a solid colour the node
itself sets (not fully transparent, and no two of its own that start alike
and end apart), translate, scale, turn, or an inset in fractions of a side
in fractions. A view asks for one and waits on nothing; one the host cannot
play so stands still there and panics here.
Views that talk live are tested together over `testing::Relay`
(`src/testing/relay.rs`): `relay.link(&a).link(&b)`, one
`TestAppContext` each, and it answers their `live.*` requests as one node
would, the n-th view linked acting as account n. Its grants are the rows a
program writes, decided as the node decides them: every room starts with
`*` = `Grant::all()`, and `hold(room)`, `grant(room, who, grant)` and
`revoke(room, who)` are the block that takes every row away (each ask hears
`Waiting`), writes one or removes one, in the node's order: what the rows
no longer cover ends `not_granted`, publications first (their subscribers
hear `publisher_gone`), then subscriptions, then room lists; a room list
they still let watch hears the tracks still up that its row adds and drops;
then what waited and is covered now is answered. The views opened in one
`TestAppContext` are windows of one app: a second publication of a track it
publishes is refused `duplicate_track`, as the app refuses it. `gone(&a)` is an
app that quit, and `reconnects(&a)` one whose connection dropped: its tracks
come up again empty and it hears only their counts. A call's
pieces ask as the app asks for them: a publishing camera or microphone is a
`live.publish` while its view's frames place it, a remote piece a
`live.subscribe`, and each hears its `MediaState::track` through `on_state`
when it changes; no object crosses. A piece its frame drops ends its track
`track_ended` for its subscribers.
`testing::lower(build)` is the one path that is not: it lowers a single
element with no host or audit, for a test of what that element carries
(`testing::assert_accessible(&tree)` audits it when the test wants), and
holds it to the host's sanitizer, so an id written twice in it fails there.
It holds the view to its `View::CAPABILITIES` as the app
does: a method whose capability the manifest leaves out, or a web, camera,
microphone, remote or artifact piece from a view that does not declare `web`,
`camera`, `microphone`, `artifact` or (for a piece on a live track) `live`,
panics with
`methods::refusal::UNDECLARED_CAPABILITY`, the code the app refuses them
with. A node method may name any program, in a test as in the app.
Screen export: `testing::export_states(folder, &["list", "empty"], open)` opens
each state the view names, `open` making it, on a computer and on a phone,
light and dark, and keeps every frame as the app would get it. Where `SHOTS` is
set they land in `$SHOTS/<folder>` with a `manifest.json` that says how large
each is; else they are only opened, so a state that no longer opens fails its
test. A screen of another size, or one a test comes to by pressing, is named as
a `testing::Screen` for `testing::export_screens`, or kept by
`testing::Shots::of(folder)`, which one test asks for once: each begins that
folder's manifest anew. `tools/screens.py VIEW_CRATE` runs the view's tests
with `screens` in their name and draws what they keep with the app's own
renderer, on any computer and with no display (`DESIGN.md`, "Look at it before
anybody else does").
Scenario replay (feature `scenario`): `testing::Replay::new(&cx, &scenario,
seat)` plays one of view-wire's scenarios (`view_wire::scenario`, the files
under `crates/sdk/view-wire/scenarios/`) for one of its seats. The fake host
answers `host.methods` at the scenario's level, each item the host sends that
seat goes to the view's subscription, and each call the seat makes is looked
for, in order, among the requests the view sent. `until(&mut cx, kind)` plays
up to the seat's next call of `kind`, so the test makes the gesture that sends
it; `rest` plays the remainder. The app's host replays the same files, so both
halves of the wire are held to one transcript.
Layout (feature `laid`): `testing::laid::laid(node, styles, width)` lays a drawn
node out in a pane of that width by the engine gpui runs, every letter as wide
as the next, and answers where a named box stands (`place(key)`), where each
picture stands (`pictures()`), which box each text is cut to and how far the text
itself reaches (`said()`), for a test of what fits beside what.
The kit in HTML for the design canvas is `web/`: `kit-tokens.css` is
generated from the theme and design.rs (`KIT_TOKENS=write cargo test -p
view-unit-tests design::web_tests`, and the test fails while it is stale), `kit.css`
mirrors design.rs's components as `kit-*` classes under both ladders, and
`kit.js` draws their icons.
