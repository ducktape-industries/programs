# How an app's screens are laid out

Read this before you write a view, and again with the pictures of yours in front of you. People judge an app in the first
second, before they press anything, and they see it beside the apps their network was founded with. Nobody will ask you for how
it looks. They ask for "a list of our stock", and know what they wanted when they see it.

The example that `tools/scaffold.py` writes does all that stands here. Keep its layout and change what it holds: that is less
work than a layout of your own and comes out better. `README.md` beside this page says how each part is called.

![The example on a computer and on a phone, light and dark](design/example.png)

`tools/screens.py guide /shared/screens` puts the two pictures of this page into your network's files, where an agent can look
at them.

## Say three things before you draw

Write one sentence for each, about the person who asked and an ordinary day of theirs.

1. **What do they open it to find out?** That is the loudest thing on the screen. In a stock list it is how many are left, in an
   appointment book who comes next, and in neither is it the app's name or a button.
2. **What do they do in it every day?** That act is the one filled button, or a press on the row. It takes two presses at most.
   What they do once a week stands behind the entry it belongs to.
3. **What is one entry?** An order, a guest, a thing on a shelf. It is a row in the list, and it has a page of its own.

## The screens

A first version has these, and each is a file or a function of the example. Leave out what your app has no use for by deleting
it; an app with nothing to type has no form.

| Screen | What stands on it, from the top | Example |
|---|---|---|
| The list | A row for each entry: its name, one quiet line under it, and at the right the one amount or state people compare. A press on the row opens the entry. The row holds no other button, but for the one thing people do on row after row, such as a tick. | `ui/list.rs` |
| One entry | Its name, then the figure or the state they came for, large, then the rest in words, then what can be done with it: one filled button, the others quiet. | `ui/thing.rs` |
| A form | Opened by a button, on a page of its own. A label over each field, an example inside it, and the reason under it when it is refused. The filled button says what it does: "Add", "Save". | `ui/form.rs` |
| Nothing yet | What will stand here in one line, what it is for in a second, and the button that makes the first one. | `list::nothing_yet` |
| Being read | The shapes of the rows that are coming, never a word or three dots. | `design::coming` |
| Refused | What did not happen, why, and the way to try again, where the person pressed. | `design::refused` |
| Gone for good? | The question under the entry, naming it, in place of its buttons. Only what cannot be taken back is asked. | `thing::sure_to_remove` |

**On a computer** the list stands at the left, on the quieter ground, and the open entry beside it, in a column no wider than
a line is read. Something is always open there, so half the window never stands empty. **On a phone,** and in a pane too
narrow for both, one of them fills the screen under a title row, and Back leads to the list. That row cuts a long name short,
so over an entry it says what kind of thing this is, and the page says the name in full. The view asks for its own width
(`cx.measure`, `design::docks`), because the same app is opened in a large window, beside a conversation and on a phone.

Two kinds of app want more than a list. Where every entry has its time, as bookings and shifts do, the list is one day: the
day and the way to the next stand over the rows, today is open at first, each row begins with its time, and a day with nothing in it
keeps the way to add. Where people come for a course of things, as with takings or temperatures, the page begins with the
figure of today and what it was before, and the chart stands under it (`design::chart`).

## The parts

These carry a first version. The kit has some hundred more, for what you will know you need when you need it.

| For | Part |
|---|---|
| a row of a list | `design::row` with `row_words`, `row_title`, `row_caption`, in `design::options` so that the arrow keys walk them |
| the page of a phone, with its title and Back | `design::page` |
| a title on a computer | `design::heading` |
| the amount a page is about; an amount in a row | `design::grouped` in `ladder.large`; the same in the row's own size. Both with `.figures()`, which gives digits one width |
| several amounts beside each other | `design::figure`, each with its name over it |
| a fact with its name before it | `design::fact` |
| a button | `design::button` with `Kind::Primary` once on a screen, `Outline` for other body actions, `Quiet` for leaving, `Danger` for good |
| a secondary command beside a pane title | `design::header_action` with a literal label and an icon; no resting plate, and a named icon when the pane is narrow unless the words carry meaning the icon alone cannot. Keep danger ink on consequential commands, the primary action filled, and the selector a selector. |
| a field; a longer text | `design::field` around `Input` or `Textarea`, with `.label`, `.caption`, `.problem` |
| a choice of two to four; of many; yes or no | `design::segmented`; `design::picker`; `design::switch` |
| a state in one word | `design::status`, or `design::badge` where it is a kind and not a state |
| nothing yet, being read, refused | `design::empty_state`, `design::coming`, `design::refused` |
| a day, a time, how long ago | `design::day`, `design::clock`, `design::ago_in_words`, which write as the reader's language does |
| a gap | `design::space`, never a number of your own |
| a colour | `theme`, never a value of your own: it changes with light and dark, and with each person's choice |

## What the eye should meet

- **One thing is loud.** Half shut your eyes at the picture: what is left has to be the answer to your first sentence. If it
  is a border, a row of buttons or the app's name, make that quieter instead of making the answer louder.
- **One filled button on a screen.** Two of them say that neither matters. A button repeated in every row is the loudest thing
  there is.
- **Nothing is said twice.** A title stands once. A word every row begins with belongs in the heading, or nowhere.
- **Few left edges.** Titles, rows and buttons of a page begin on one line. More than three such lines look untidy, and nobody
  can say why.
- **Amounts stand under each other,** at the right, with digits of one width, and say what they count where the list does not:
  "12 left", never "12" alone.
- **Colour says something.** Red is what is wrong or gone for good, and what runs out or is late can have its colour. All else is
  the theme's text and its quieter text. No gradient, no emoji for an icon, no shadow, no box around a box.
- **Few words.** The usual word, and no sentence that explains the screen: if it needs one, change the screen. Write the words in
  `pack/`, one file for each language spoken on the network.

## What goes wrong

Two apps that an agent made before this page was written, and the example beside them.

![Four mistakes marked in a stock list and an appointment book, beside the example](design/mistakes.png)

1. **Buttons in every row.** Minus, plus, change and remove on six rows are 24 controls, and the count between them is hard to
   find. Rows show; the page of an entry acts.
2. **The form stands open over the list,** so the first thing anybody sees is empty boxes. It opens when somebody adds.
3. **The screen is wider than its pane,** and the button at its end is out of reach. Nothing has a fixed width but the list
   beside a page, and a phone gets a screen drawn for it.
4. **A wide window is half empty,** its rows open nothing and their lines end in mid-air. The entry stands beside the list.

Beside these: an empty screen with no button, "…" while something is read, a title in the bar and again under it, and a field
whose only label is the grey example in it.

## Look at it before anybody else does

You cannot tell from the code how a screen looks. This opens every state the view's `src/tests/screens.rs` names, on a computer
and on a phone, light and dark, draws them as the app does and lays them on a few sheets:

```sh
../programs/tools/screens.py tally-view /shared/screens
```

The folder is one of your network's files, where `image_view` finds the sheets and so does whoever reviews the change. Name every
state in that test that a person can meet, with rows as real as you can write them: the longest name, an amount of six digits, a
hundred rows, one, none. Then look at each sheet, and answer in writing:

1. What is the loudest thing, and is it what they came for?
2. Is anything cut off, on top of something else, or out of line with what stands under it?
3. What would you take away? Take it away.
4. Beside the example's picture, which looks more careful, and what does it do better?
5. On the phone: can a thumb reach what they do every day, and is a target as large as the example's?
6. Does it hold in the dark, and with nothing in it?

Mend what you found, all of it, and draw them again. When the app is up, open it once more as its person will. In your answer to
them say what they can do now, not how it was made.
