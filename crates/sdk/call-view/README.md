# call-view

People who look at a thing together, a document, an order, a booking, talk about it right there: a button at
the thing starts a call, a line over it says who is in one, and a press joins them. This crate is that part of
a view, the same over every program's things. The program that keeps the calls is asked by the trait `calls`
(`crates/traits/calls`), so neither the view nor the thing's own program knows of it, and on a network where
none keeps calls nothing of this shows.

A call is held at an address (`resource_trait::Address`), the same one the thing's conversation stands at. A
program needs no code for calls: it answers the trait `resource` for its things, as every program does whose
things are talked about, and the program that keeps the calls asks there who may read and post. Whoever may
post at a thing may start a call there and come into one. Starting one at a thing rings nobody: whoever opens
the thing sees the line and joins, and whoever starts it rings the people she picks on the call's own screen.
Where nobody may post any more, no call starts, and one that is on goes on and still takes in who reads the
thing.

A view keeps one `Calls` and says through `Shows` where, who reads and on which network. It calls `settle`
with the addresses on its screen as it settles, and draws `ui::button` in the head of the thing and `ui::line`
over it, with the `Accounts` it follows for faces and names. A view with no room for the button on a phone
draws a row of its own menu with `ui::called` and `ui::GLYPH` and presses `open`. Nothing is drawn for a reader
with no account, who can be in no call. A press opens the screen of the program that keeps the calls in a
window of its own, over the thing on a phone; that screen says first who will know, and asks for the microphone.

```rust
impl call_view::Shows for Orders {
    fn calls(&mut self) -> &mut Calls { &mut self.calls }
    fn reader(&self) -> Option<u64> { self.account }
    fn chain(&self) -> &str { &self.chain }
}

// as the view settles
let shown = self.order.map(address);
call_view::settle(self, shown.into_iter().collect::<Vec<_>>(), cx);

// in the head of the order, and over it
.children(call_view::ui::button(&self.calls, &at, ladder, theme, cx))
.children(call_view::ui::line(&self.calls, &at, shown, cx))
```

Its capabilities are `Host` and `Program` for the questions, `Link` for the window, and `Blob` and `Chain` for the
faces in the line. No link can name a thing whose id holds a `/`, so no call is held there and none is offered.

A view that shows calls at many places at once, as Chat does with its rooms and threads, settles them all and
reads each with `Calls::on`, in its own words and look. `open_after` is for a place that has to be made first.
