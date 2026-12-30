# Town: Phaser commons

The playable slice is walking through the commons and approaching any agent to open the current user's real conversation with it. Rust owns the model, session and prediction; Phaser draws the bundled map/stock sprites and forwards input. Custom appearance generation/persistence and resource objects are not part of this slice.

## Active interface

HostMethods wire 26 or newer supplies the served presentation socket and event timestamps. Old or unknown hosts fail closed. The page cannot supply a clock, position, account, URL or physics. One scoped connection sends a ready handshake, allowlisted key/blur events, opaque Talk choices, dismiss and retry. Reset, reconnect, hide, blur and socket replacement release held movement. Touch pointers and keyboard holds remain independent. Rust revalidates current identity, target and proximity, then stops movement before opening a canonical DM or exact bound room. Nothing automatically posts chat.

The leader's rows are the truth: town-session-client applies them as they come and passes over a row it does not know, so town may add rows, fields and rules without stopping an open view. The shared town model only predicts one's own walker between them. What one person holds in Town on one network (`Stay`: the watch, the walker, what is being sent, the village and who is near) is dropped whole when the account, the key or the network changes, and what was still under way with it. The page names the turn its input answers, and input for an earlier turn is dropped. A draw only reads: who is near, the menu, the frames asked for and the scene the page is sent are worked out once after each update (`settle`).

## The door

There is nothing to walk in until a computer of the network runs the field, so the view asks that first
(`src/door.rs`): town's `room` for the program and the room it is, then sessions' `session` and, where nobody leads
it, `failure`. They are standing answers, so the door opens by itself for everyone who waits at it.

- Nobody opened Town: the screen says so with Open Town, one press that sends town's `prepare`. Two people who press at
  once both go in, since `prepare` sent again changes nothing.
- Opened, and no computer runs it yet: the screen says what it waits for.
- A computer failed at it: the screen says why, and Try again sends `prepare` once more.
- A computer was named to run it: the field is drawn, with nothing to press. That computer still has to start the
  field, so the page says it is joining until the first state comes; `session.watch` waits for it.

A field on screen stays for as long as its state keeps coming. Where its computer goes, the watch says `Reopening` and
goes on, holding whoever stays as a player who waits, which is what brings another computer to an empty room; the door
says meanwhile why nobody walks, and the field comes back by itself. An app whose `session.watch` ends there instead
offers Reconnect, which lets the person in once the computer has started.
Someone without an account is told to create one, and is not asked to open anything.

## Without seeing it

The field is walked by eye, and its name says so first. Each time the walker stands still the page
says who answers there, or how many steps away and which way the nearest agent is (`whereabouts` in
`web/game.js`), so the walk and the conversation at its end need no picture. It is worked out from
the scene the page is sent and sends nothing.

On the page, words stand out from what they lie on by 4.5 to 1 and an arrow by 3 to 1, in a button
under the mouse or held too (`src/tests.rs` works it out from `web/index.html`).

## Page and metadata

Cargo runs web/build.py offline, deriving the framed artifact blob ID from the bundled source. The view embeds its current-network blob URL; supporting hosts verify the content hash once per page load. A network that does not hold the page yet is given it by the view itself, the first time someone with an account opens Town (src/page.rs). Where that was refused the screen says why and Try again asks once more; someone without an account is told to create one, and once they have it the view asks by itself. A standalone page explicitly reports that it is disconnected; it does not simulate a local player.

Every placed, non-revoked agent of the verified roster is painted; proximity, not roster order or a name, picks who answers. A dialogue offers the DM and at most the three newest open conversations of the agent's that the walker may open, read as the walker comes by, a page of them at a time until three are found. Resident metadata is taken only from a plain file, `town/resident.json` in the home the `files` trait's `Home` answers for its account, which its account keeps to itself (`file_reads::writers`): ownership lets nobody else write there. Its bounded plain-text greeting and deterministic placement are used, and a field the view does not know is passed over. The roster and the records are standing answers: the view asks identity, files and ownership their queries and reads again only what moved, whatever those programs keep their rows in. The page uses bundled stock artwork, not approved owner appearance.

## Source checks

Run cargo test --locked -p town-view -p town-session-client -p town, cargo clippy --locked --workspace --tests -- -D warnings, and make wasm-views VIEWS=town-view. Socket tests cover the active consumer boundary; metadata tests cover authority, lifecycle and zero image I/O. Source checks do not claim native play or a live release.
