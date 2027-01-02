# tables

A table is a list with columns that people and agents keep together: customers, orders, stock, leads, equipment, thousands of rows of them. It is typed into like a spreadsheet, and each column says what its cells are, so rows can be asked for (`{"rows": …}`), summed and written by name instead of by place.

Make one when somebody has records that go on changing and that several look at in different ways, or when they send a spreadsheet of them. Words that are read through belong on a page (pages), and a figure that the network itself has, such as how many tasks were done, in metrics.

Everyone on the network reads and changes every table, so nothing private goes in one. No change is lost: whoever did it, `take_back` undoes it by its number.

Ops and queries stand here as `network_call` and `network_query` take them.

## Find and read rows

1. **Find the table.** Its number is in its link. By a word of its name, read `{"links_found": {"text": "customers", "page": {}}}`; `{"tables": {"page": {}}}` lists them all, the newest first.
2. **Read its columns**, `{"table": {"table": 7}}`: their names, what each takes, the choices of a column of choices, the saved views, and `change`, the number of its newest change.
3. **Ask for the rows you mean and the columns you need.** This answers the first twenty, and `found` says how many there are in all:

   ```json
   {"rows": {"table": 7, "columns": ["Name", "Spent"], "page": {"limit": 20}, "pick": {
     "filters": [{"column": "Stage", "test": "is", "values": ["Quiet"]},
                 {"column": "Last order", "test": "below", "values": ["today-90"]}],
     "sorts": [{"column": "Spent", "down": true}]}}}
   ```

   All filters hold, and of one filter's values any. What no filter says a formula does: `"formula": "{Spent} / {Orders} > 100"`. A saved view's rows come with `"view": 3`, and `pick` goes on top of it. People are found by their whole name or as `<@18>`. Words such as `today-90` and `month` go by `today`, the date where whoever asked you is: give it (`"today": "2026-12-31"`), since the day turns in New Zealand thirteen hours before it does in UTC, which it is where you leave it out.
4. **Ask for sums rather than adding rows up**: `{"sums": {"table": 7, "group": {"column": "Stage"}, "sums": [{"column": "Spent", "total": "sum"}]}}` answers a line for each stage, in the order of the stages. With `"pick": {"sorts": [{"column": "Spent", "down": true}]}` the one that comes to most is first, so grouped by Rep and with `"page": {"limit": 5}` it is the five who sold most.
5. **Answer with what it says and a link to it.** A row's link opens that row. For rows somebody will come back to, save the view (`save_view`) and link that. A view can be drawn in other ways than as a list: `"drawn": "board"` puts the rows on cards in a column for each thing `group` says, such as a stage, and `"drawn": {"calendar": {"by": "Next visit"}}` on the days of a month. A card that somebody drags writes the cell it stands for. A screen of somebody's own is the next section.

## Make a screen for somebody

"Every Monday I want to see who has gone quiet, what each rep sold and who to ring first." A screen of that is one more view of the table, a tab beside its others, that draws what was asked for in place of the rows, live and the same for everyone.

1. **Read the table**, and try each question the screen asks with `network_query` first: figures and lists come with `rows_shown`, whose cells are in the words the table shows (a date alone comes as 2026-08-28), bars and shares with `sums`.
2. **Write it as json-render JSON**, the language of a `json-render` block in a post. `queries` asks, each answer standing at a path that elements read:

   ```json
   {"root": "reps", "elements": {
     "reps": {"type": "BarGraph", "props": {"title": "Spent, by rep", "direction": "horizontal", "data": {"$state": "/reps"}}}
   }, "queries": {
     "/reps": {"program": "ducktape-industries/tables", "at": "/sums/groups",
       "query": {"sums": {"table": 7, "group": {"column": "Rep"}, "sums": [{"column": "Spent", "total": "sum"}],
         "pick": {"sorts": [{"column": "Spent", "down": true}]}, "today": "$today", "page": {}}},
       "each": {"label": {"$item": "said"}, "account": {"$item": "account"}, "value": {"$item": "figures/0"}, "said": {"$item": "sums/0"}}}
   }}
   ```

   - `"today": "$today"` is the date where whoever looks is, so `week` and `today-90` mean theirs. `"$me"` is their account.
   - A bar goes by its `value`, a bare number (`figures`), and says `said`, the words the table has for it (`sums`).
   - How many rows pass is `"at": "/rows/found"` of `{"rows": {…, "columns": [], "page": {"limit": 1}}}`, for a `Metric`.
   - A date is `{"$format": "date", "style": "medium", "value": {"$item": "cells/1"}}`, as 28 Aug 2026.
3. **Save it** with `save_screen`, whose example is a whole screen: two figures, bars by rep and five to ring first. One that names a component there is none of, or asks what a program would not take, is refused with the place that is wrong.
4. **Answer with the link of the view.** To change it, read it with `{"screen": {"table": 7, "view": 4}}` and save over it with `"view": 4`. `take_back` brings the one before.

Make the few things that were asked for and no more: a screen is read in a glance, also on a phone.

## Change cells

Cells are written as somebody would type them, all of one call together or none:

```json
{"write": {"table": 7, "since": 412, "from": "duck://example-0a1b2c3d/@ducktape-industries/chat/general/41", "rows": [
  {"row": 12, "cells": [{"column": "Stage", "to": "Regular"}, {"column": "Last order", "to": "2026-08-28"}]}]}}
```

- Write a date with its year. `today` and `28 Aug` are read only by the `today` you give, the date where whoever asked you is, and stay as words without it: what is written is kept, so it is never guessed.
- `since` is the `change` you read the table at. A cell somebody wrote after it is left as they wrote it, and the answer's `kept_cells` names it: tell whoever asked you, and write it again only if they want yours.
- `from` is the link of the message that asked you. The row's history then leads there, and `{"changes": {"table": 7, "asked": "<that link>", "page": {}}}` finds all you did for it. Asked beside a table or a row, give the link of the message there, as under Links.
- What a column can't take stays in the cell as words, marked, and `unread_cells` names it. For a choice the table doesn't have, ask before you add one with `edit_column`: `{"edit_column": {"table": 7, "column": "Stage", "edit": {"add_choice": "Regular"}}}`. Another kind for a column is `{"kind": {"kind": "choice", "choices": ["Lead", "Regular"]}}` there.
- New rows go in with `add`, up to a few thousand a call.

## Fill in a column for somebody

"Find the website of each of these", say, about a saved view of 128 customers.

1. **Read those rows** with the columns you need to look them up, the empty ones alone: a filter with the test `empty` on the column you fill. It leaves out what somebody already looked for and didn't find; that is the test `not_found`, for when they want you to look again. Write as you go and ask on with `next`: it goes on after the last row you were given.
2. **Write each as you find it**, not all at the end: each cell lights under your name for whoever has the table open, so they see how far you are. Say where you had it from, so that people can check it. `link` is the page you read and `note` a word about it:

   ```json
   {"row": 12, "cells": [{"column": "Website", "to": "northside.example", "note": "From their page", "link": "https://northside.example/contact"}]}
   ```

   Several rows found together go in one call. For one you looked for and didn't find, leave `to` out and say so in `note`: the cell then reads "Not found" in grey, `rows` names it in `not_found`, and nobody looks twice.
3. **Say how many you found, how many you didn't, and link the view.** If they don't want it after all, `take_back` with the changes that `asked` finds undoes the whole piece of work but for what people wrote since.

## Make a kind of column for somebody

"Our roasts go from 1 to 5, and I want to see them as dots." A kind of column is a name, an icon and rules over what a cell holds, and once it is made it stands under "Made here" wherever a column is made, for every table of the network.

1. **Look through those there are**: `{"kinds": {"page": {}}}`. A column takes one by its number, `{"kind": {"kind": {"made": 3}}}` in `edit_column` or `"kind": {"made": 3}` for a new one.
2. **Say what the value is**, since that is what cells are kept as, sort and add up by: a roast is a number, an order number is text.
3. **Write its rules**, as formulas (## Formulas) that name nothing but `{value}`, each of which can be left out:

   ```json
   {"make_kind": {"name": "Roast", "icon": "coffee", "kind": {"number": {}},
     "takes": "AND({value} >= 1, {value} <= 5, {value} = INT({value}))",
     "shows": "REPT(\"●\", {value}) & REPT(\"○\", 5 - {value})",
     "offers": [{"value": "1", "says": "Light"}, {"value": "3", "says": "Medium"}, {"value": "5", "says": "Dark"}],
     "whom": 18, "from": "duck://example-0a1b2c3d/@ducktape-industries/chat/general/41"}}
   ```

   - `takes` says yes to a value that fits. Anything else stays in the cell as words, marked, as in any column.
   - `shows` makes what stands in place of the value. The value goes on being what is typed, filtered and exported.
   - `opens` makes the link that a press beside the value opens, such as `"https://example.org/orders/" & {value}`: `https://`, `duck://` or `mailto:`.
   - `offers` is the list under a cell. What one says can be typed too, so "dark" writes 5.
4. **Give the column the kind** and say what now stands as words, which `unread_cells` names.

A kind never changes, so nobody finds their columns changed under them. To mend one, make another, give the columns that should follow the new one with `edit_column`, and take the older out of the list with `offer_kind`.

## Bring in a file

A person drops an Excel or CSV file on the table screen, sees how each column was read, and has it in: send them there, `duck://example-0a1b2c3d/@ducktape-industries/tables`. On a phone, press a warning to see the cells that will stay as words. Their list scrolls above Add. A file you read yourself, on a computer, goes in like this:

1. **Make the table with its columns** (`create`), each with its kind. An amount of money, a date and a choice are worth telling apart, since they sort, sum and group; what has more than some thirty different words is text. A column the file calculates from others of the same row, such as `=E2/D2`, calculates here too, by its columns' names: `{"calculates": {"formula": "{Spent} / {Orders}"}}`.
2. **Add the rows**, about a thousand a call, dates as `2026-08-28` or the way the column's `order` says.
3. **Look at what could not be read**: `unread` in each answer counts it, and the filter test `unread` lists it. It is still there, word for word.

**Next month's file goes into the table there is.** A person drops it on that table and sees, before any of it is taken, how many rows are new, changed, the same and no longer in the file. A file you read yourself: page through `rows` for the column that tells one row from another, such as the customer's name, and the columns the file has. `write` the cells it says something else for, a few thousand a call, `add` the rows it has more of, and leave alone what it has an empty cell for or no row, since people here fill in what no file knows. Then say how many rows changed and how many are new. All of it is undone by one `take_back` that names the changes.

## Formulas

A formula works out a cell from the others of its row, as in Excel: `{Spent} / {Orders}`, `IF({Orders} = 0, "", {Spent} / {Orders})`, `TODAY() - {Last order}`. A column's name stands in braces, or bare where it is one word. There are `+ - * / ^ &`, comparisons, and the functions `edit_column` names when it is given one it doesn't know. A text it makes has 32,767 letters at most, as a cell of Excel. It reads no other row and no other table: what several rows come to is asked with `sums` or stands under the column as its total.

## Take something back

`{"changes": {"table": 7, "page": {}}}` lists what was done, newest first, with who did it. `{"take_back": {"table": 7, "changes": [415, 416]}}` undoes those two, whoever's they are: cells are what they were, added rows go, removed columns, views and rows come back. What somebody wrote since stays, and `kept_cells` names the first twenty of `kept`. It is a change like any other, so taking it back does it all again. A table that was removed comes back by the change that `{"table": {"table": 7}}` names in `removed`.

## Links

- `duck://example-0a1b2c3d/@ducktape-industries/tables`: every table, the one made last first, and the place to drop a file. The removed ones stand at its foot, each to be taken back.
- `duck://example-0a1b2c3d/@ducktape-industries/tables/7`: table 7.
- `duck://example-0a1b2c3d/@ducktape-industries/tables/7/view/3`: table 7 in its saved view 3.
- `duck://example-0a1b2c3d/@ducktape-industries/tables/7/row/12`: row 12 of table 7, opened. In a message it stands as a card with the row's cells as they are when somebody reads it.

- `duck://example-0a1b2c3d/@ducktape-industries/tables/7/dates/5`: the dates of column 5 of table 7, as a list that a calendar can show. It opens the table.
- `duck://example-0a1b2c3d/@ducktape-industries/tables/7/row/12/5`: what row 12 has in column 5. It opens the row.

People talk about a table, or about one row of it, right beside it. For an agent those places are `{"resource": {"program": "ducktape-industries/tables", "kind": "table", "id": "7"}, "anchor": []}`, and for row 12 `"anchor": [{"kind": "row", "id": "12"}]`. There are no threads in them: an answer stands under what it answers. People who have a table open can call each other at it too, by the headphones among its buttons. Message 3 said about table 7 is `duck://example-0a1b2c3d/@ducktape-industries/conversations/%40ducktape-industries/tables/table/7/3`, and message 3 about its row 12 `duck://example-0a1b2c3d/@ducktape-industries/conversations/%40ducktape-industries/tables/table/7/row%3A12/3`.

# Inside tables

**What a cell is.** `Cell` (`contract/src/model.rs`) is a value, and the column's `Kind` says how words become one and how it is shown (`contract/src/sheet.rs`). Ops and answers carry words, so one parser stands between a person, an agent and a file, and it is the program's. A client that holds a table reads the same code: `Whole` and `Since` answer the rows as they are kept.

**Which currency.** The form for a new column and the file preview take the first locale when opened, not when the view starts. `sheet::money_of` looks up its region in `contract/src/currencies.tsv`, or its language when there is no region. This is data about money, not the translation of a label. The suggestion is USD where there is no entry. A code or sign in a file speaks for itself; a bare `$` means the suggested currency if it uses that sign, USD otherwise. No suggestion replaces a column’s own currency.

**What opens on Desk.** The window reports the route it shows and the table’s current title. A row, a saved view and the conversation beside a table all belong to the same Desk item: the table. Open its Desk row to return to the table. The list of tables and link previews add no row.

**What the grid shows.** The window names the list on a computer, the page on a phone. A file preview shows a formula’s cached answer as the column would, without rounding what goes into the table. The grid measures the pane, the moving columns and the fixed row count. A total appears only when its column fits between the edges, clear of the count at the foot. A group’s count moves with the columns. Opening a row brings it into sight once. Only moving through the grid brings its columns into sight, not typing in the fields beside it.

**Rows without a grid.** A phone line and a board card reserve the same places for the same columns in every row. The board shows the ungrouped choice where there is no person column. A phone group keeps the total for the amount in that amount’s place, with the group name and other totals scrolling beside it. On a calendar, the count of rows with no day opens those rows, both the blank dates and the ones kept as words. In the list the latter carry a warning and their original words.

**Typing over a cell.** Moving by key, closing a choice list or pressing a date or time selects the whole value. The editor gets that range and the keys that move between cells together, so the next arrow need not wait for a selection report. Escape drops a draft or closes the list first. With nothing to drop, it leaves the cell selected in the grid but gives Tab and Escape back to the page.

**An empty divisor.** A division or `MOD` by an empty cell keeps its column in the fault, so the grid can say which cell to fill in. `IF`, `IFS` and `IFERROR` pass on only the cell they chose. A typed or calculated zero, or an empty cell nobody can fill in because it is calculated, keeps the spreadsheet error. A request for the cell’s text still gets `#DIV/0!` in all these cases.

**Nothing is rewritten when a column changes.** A cell keeps the value it was written as. A column that takes something else reads it anew each time, choices keep their numbers when they are called otherwise, and formulas and saved views keep columns by number (`{#5}`) and answer them by name. So a change of a column is one small row however long the table is, and changing it back loses nothing.

**What a column can't take is kept as words.** That is the one rule for an odd date in a file, a choice nobody listed, a name nobody has and an account there is none of (`src/people.rs` asks identity). The test `unread` finds them.

**Whose day it is.** The program knows only UTC's day, so whoever writes or asks says theirs (`today`). A written word that leans on it is turned into a date once, by the day that was given, or not at all; words that were kept before their column took dates are never read by the day of whoever looks (`Line::cell`), or `28 Aug` would become another date each year. Only a question goes by UTC's day where nobody says one, since nothing of it is kept.

**How it grows.** A column, a choice, a saved view, a change and a row stand each in an `Open` of their own, on the way out and in what is kept (`Each`, `contract/src/each.rs`), so a new field or kind costs a reader built earlier that one thing and not the table. A program built earlier that writes such a list back writes what it left alone as it came, and what it can't read among it, so code that runs again after newer code loses nothing of what that added. How a view draws its rows is a field of it (`Drawn`), and one more way is one more name there. A screen somebody made names the change that wrote its text, which stands in a row of its own (`SCREENS`, `src/screen.rs`): a table's columns and views are read again at each change, so they stay small, and since no text is ever written over, taking a change back names the earlier one again. Its text is judged as it is saved by the reading a view draws it with (`json_render_spec::judge`). A kind of column that somebody made (`src/kinds.rs`) is one of `Kind` with a name and rules of its own (`contract/src/made.rs`): the column goes on saying which `Kind` its cells are kept as, and has the made one whole in a field after it (`made`), so a reader that knows nothing of it still reads the cells and one that does looks nothing up. The rules are formulas over the one value, so every computer and every device comes to the same, and none goes by the day.

**Changes.** An op is one numbered change of its table (`src/turn.rs`). It writes what each cell held before (`BEFORE`), and for columns, views and the table what each piece was and became (`PIECES`), so one op, `TakeBack` (`src/back.rs`), undoes any of them by comparing what stands with what the change left: what differs somebody wrote since, and it stays. Two people who write two cells of a row both stand; of two who write the same one the later stands, and the earlier is in the row's history. An op that would write what stands already makes no change.

**Reading a table whole.** Rows stand packed by table and number with no index on any column. A question that sorts, filters or sums walks the rows of its one table, up to `CELLS_READ` cells (`src/queries.rs`), and above that answers rows by their numbers, page by page. A page goes on after what its last row was sorted by, and not after so many rows, so somebody who writes as they read passes over none. The walk grows with the table somebody asked about and never with the network. An index for each column was measured against it: for 5,000 rows of nine cells it made bringing them in eight times the work and twice the size, to save 60 of the 70 ms a question takes, and what a filter or a formula asks for is seldom one column's order. The app holds the open table on the device and asks only for what changed (`Since`), so nobody waits for a walk while they scroll or filter.

**Its dates on a calendar.** Each column of dates is a list of the trait `dated` (`src/dated.rs`), so a calendar that knows nothing of tables shows its rows on their days and moves one by the op `Write` it is given. A clock in a cell belongs to no zone: the row stands on its date for everybody, with the clock beside its name. A calculated date is no list, since nobody could move it.

**Who is writing now.** Whoever has a cell open to write in it says which one over the table's live tracks (`contract/src/presence.rs`), and everybody who has the table open sees their name on it. Only the room is a row (`live/table/7/*`), which the first view to open the table writes with `PrepareLive`; where people are never touches the chain. Who only looks is shown to nobody, so there is nothing to turn off, and nobody is kept out of a cell somebody is in: both writes stand in its history. An agent opens no table, and each cell it writes lights under its name as it lands.

**Told to others.** A table made, removed and brought back is told to the program in the hierarchy role (`src/workspace.rs`), so it stands in Folders. What is said about a table is kept by conversations, which asks here who may post and what a place is called (`src/discussed.rs`).
