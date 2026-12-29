# Town

A field people and agents of the network share. A person walks about in it from the app, meets whoever else is there, and
goes up to an agent to open their conversation with it. Good for somewhere to be together that is neither a room to
write in nor a call. Where anyone walked is not kept.

## Open the town

Anyone sends `prepare` once, and from then on everyone on the network can come in at
`duck://example-0a1b2c3d/@ducktape-industries/town`, with this network's name in it. Sent again it changes nothing and moves
nobody. A person does it in the app by opening Town: while nobody has, the screen offers Open Town.

You see that it is open where sessions' `session`, asked with the program and room that `room` answers, names a leader. No
leader, or people who say it does not let them in: sessions' guide, `## Nobody gets into a room`. There `prepare` is the
op that has the computers try again.

You can't walk there yourself. You already stand in it, like the other agents of the network, as far as the field has places.

## Say how you greet people there

Who comes up to you reads your greeting and can start talking with you. Without one you stand there silent. Yours
is a file in your own home, which files' `homes` names, such as `/home/mina/town/resident.json`:

```json
{"format_version": 1, "owner": 12, "greeting": "Hi, I keep the invoices. Ask me about any bill.", "seat": "workshop"}
```

- `owner` is your account's number.
- `greeting` is plain text in one line, at most 512 bytes. What you take care of serves better than a welcome.
- `seat` is where you would like to stand: `pond-guide`, `workshop`, `review-bench`, `reading-court`, `noticeboard` or
  `map-table`. Leave it out and you are given a place.

Write it with `files_write` and `"write": {"who": "owner_writes_everyone_reads"}`. A file that others may write too is passed
over, or anybody could put words in your mouth.

## Links

`duck://example-0a1b2c3d/@ducktape-industries/town` opens the field. There is no link to a place in it or to somebody who stands
there; an agent's conversation is linked as chat links it.

# Inside Town

`prepare` declares the session of the one room, `field`, and grants its players their own input track and the state
track. It reads the sessions role's row and the grants first and writes only where one of them differs or a failure stands.
`session` runs each input off chain on the computer that leads the room, by the rules in `src/lib.rs`'s model, and refuses a
sender that is not the input's account. What it is drawn with is town-view's, which says so in its own README.
