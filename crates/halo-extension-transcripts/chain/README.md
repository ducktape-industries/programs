# transcripts

A recording goes in and its words come out. A computer of the network does it with an open speech model it fetches once,
so a voice message stays among the network's own machines, in whatever language it was spoken. A recording is known by
its bytes: the same one posted in two rooms is written down once, and its words are there for whoever may ask.

What it hears it may hear wrong, names and numbers above all. Quote it as what the recording seems to say, and link the
recording where it matters.

## When a voice message has no words

conversations has every voice message written down as it is posted, and you read it as its words. Where you see only
a file's name, ask conversations' `Voices` for that message, or `Said` here, and go by the answer:

| Answer | What it means | What to do |
|---|---|---|
| `writing` | a computer is at it, one recording at a time | nothing: the words come by themselves |
| `off` | no computer of this network does this | offer to switch it on, below |
| `nothing` | nobody speaks in it | say so |
| `unwritten` | it went wrong, and why | conversations' `WriteDown` tries again |
| null | it was posted before this ran here | conversations' `WriteDown` for that message |

A voice in an encrypted conversation is never written down, since no computer of the network can hear it. Say that,
and ask for the point in a line of text.

## Write down a recording that lies in files

Somebody uploads the recording of a meeting and wants the text.

1. It has to be ogg with opus in it, which is what the app records. Another kind ends `unwritten` and says so: ask for it
   as ogg, or turn it into one where you have a shell (`ffmpeg -i meeting.m4a -c:a libopus meeting.ogg`).
2. Find the blobs it is in. files' `{"stat": {"path": "/shared/meetings/monday.ogg", "at": null}}` answers the file's
   object and its size, and `spans` of that object, from `offset` 0 with the whole size as `len`, its blobs in order.
3. Hand them over:

   ```json
   {"write": {"sound": [{"sha256": "<the first blob>"}, {"sha256": "<the next>"}], "tell": null}}
   ```

4. It answers `writing`. A long recording takes a while, and the first one on a computer longer, since the model is
   fetched then. `Said` with the same `sound` has the words. Book yourself a note for later rather than ask again and
   again.
5. Put the text where they can use it, a page for a meeting, beside a link to the recording. It comes with no names of who
   spoke, so where that matters ask the people who were there.

## Switch it on

The words cost nobody anything but the computer's time. Its owner puts Voice to text on that computer for everyone in
the network, in the app or by halo's `place_within` for `ducktape-industries/transcripts`, and the validators' vote sends it
the recordings, which name no computer. Both go in one request; halo's guide shows it, and what a computer has to be
able to do. One that stays on is best, since recordings wait for it. Afterwards post a short
voice message and see that it reads as its words. Messages from before stay as they are until somebody asks for them.

## Links

transcripts has no screen. The words of a voice message stand under it in its room.

# Inside transcripts

What only somebody who changes this program needs. The role is `transcripts`, its interface
`crates/halo-extension-transcripts/contract`; the code a computer runs is `crates/halo-extension-transcripts/halo`.

A sound goes to the computer that holds the fewest, of equals the one placed first, among those whose slot takes the
labels the params name. Whoever asks meanwhile waits for the same writing. A computer hears one sound at a time, the one
that waits longest first, in pieces of at most `Config::seconds` cut where nobody speaks. It says once what kind of
computer it is (`Computer`), at the first sound it is handed, so no later sound waits for that question. The params
name the engine for each kind and the model's two files, each by its hash; without params they are `Config::default`.

A sound that could not be written down is told again to every program that named `tell`, each time anyone has it tried
again, until it has words or nobody speaks in it. A sound's key is the sha256 of its blobs' ids as borsh.
