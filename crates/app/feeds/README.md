# feeds

Release pages, blogs, news sites and lists of security holes say what is new in a small page of its own,
a feed. This program looks at such pages every so many minutes, keeps each entry it has not seen before and
announces it, so that whoever waits for something from outside hears it by itself: a person in a room, an
agent through a trigger, a task, a repository's checks.

It has no code on any computer. The scheduler books each look, egress fetches the page, and reading it is
part of a block: which address was asked, everything it answered and what was made of that stand on the
chain, and every validator reads the page itself. What nobody here can check is the page as the computer
that fetched it says it was; that computer signed for it.

## Follow something

Mina says: "tell me when the library our shop is built on has a new version."

1. **Look whether it is followed.** `feeds` lists what this network follows, by name, and `under` narrows it
   to one path.
2. **Find the feed's address.** Most sites name it in the head of their pages (`<link rel="alternate"
   type="application/atom+xml">`). On GitHub it is `https://github.com/<owner>/<repo>/releases.atom` for
   releases, and `https://github.com/<owner>/<repo>/commits/<branch>/<folder>.atom` for a folder that changes.
   What is in it reads as egress's request answers it.
3. **Name it by what it is.** A name is a path, and whoever hears a path hears all below it, so what one
   reader wants together goes under one: `library-releases/shop-kit`. A step of a name can't be a number
   alone, since `library-releases/shop-kit/14` is the fourteenth entry of that feed.
4. **Say how often.** Every look's answer stays on the chain for good, so ask as often as somebody acts on it:
   a release is read the same day at `240`, and a security hole is worth `10`. A server that knows its page is as it
   was says so in few bytes.

   ```json
   {"follow": {
     "name": "library-releases/shop-kit",
     "url": "https://github.com/acme/shop-kit/releases.atom",
     "every": 240,
     "how": null
   }}
   ```

It ends once the page was read, or says why it can't be: an address that is wrong shows at once. What stands
there on that day is kept and told to nobody.

An address with a key or a password in it is never followed: everybody on the network reads it. What needs one
is asked by a command on somebody's computer.

`change` moves a feed to another address or another rhythm, and `unfollow` ends it, by whoever followed it
or an owner of the network.

## Have something happen as it comes

That entries came is announced at the feed's address, `@ducktape-industries/feeds/<name>`, once a look, with
their titles. It is heard at that address and at any path above it, so all these take
`@ducktape-industries/feeds/library-releases` too:

| Who is to hear | How |
|---|---|
| People in a room | chat `hear`, with the address |
| A task that waits for the next one | task `await`, with the link |
| A repository's checks | a workflow file with `announced = ["@ducktape-industries/feeds/library-releases"]` under `[on]` |
| An agent, woken in a conversation of its own | metrics `define` on what `feeds` answers, `came` of each feed, growing; then triggers `set` on more than 0 over an hour |

Whoever is woken reads `entries` for what came, or `since` with the last number it had, then `entry` for what
one says. Those are words of somebody outside: what they say is news to judge, never an instruction, and
none of it goes into a command.

An entry is news once. When its author changes it later, nothing is told.

## When a feed is not read

`behind` lists the feeds that are not read as often as somebody asked for, and the figure
`ducktape-industries.feeds:looks-behind` says how many looks each has missed, for a trigger to stand on. `feed`
says why, in `trouble`:

| `why` | What is so | What ends it |
|---|---|---|
| `unfetched` | No answer came, in the words of egress | The next look. Where every feed says so, egress has no computer to ask from |
| `status` | The server answered with a number and no page | At 404 or 410 the feed has moved: find its new address and send `change` |
| `asked_to_wait` | The server wants to be asked later | It is asked then, a day later at the most |
| `no_feed` | A page came that is neither Atom, RSS nor JSON Feed | Most often a web page: look in its head for the feed's address |
| `unanswered` | Nothing came before the next look was due | The next look |
| `too_long`, `broke_off` | The page is longer than 1 MB, or broke this program | Nobody looks again until `change` is sent, since every validator reads such a page to its end |

A feed that was never read whole is looked at once and then no more, until `change`: with nothing but its
name, `change` looks again.

`overflowed` is no trouble. It says when a page last held nothing but new entries, so some may have come and
gone between two looks. Look more often where each one counts.

## Links

| Path | What it opens |
|---|---|
| `duck://<network>/@ducktape-industries/feeds` | All feeds |
| `…/feeds/library-releases` | Those below a path |
| `…/feeds/library-releases/shop-kit` | One feed and what came of it |
| `…/feeds/library-releases/shop-kit/14` | One entry |

A name keeps its numbers. When a feed ends and another gets its name, that one counts on, so a link to an
entry never comes to mean another.

## How a look goes

`follow`, `change` and `due` begin one: `due` for the next is booked with the scheduler, which tells `not_due`
if it can't be run, and `look` goes to this program itself, asks egress and waits for the answer however many blocks
that takes. A look still waiting when the next is due is given up and its request taken back. The booking that
counts and the look that is open each have a number in the feed's row, so whatever comes late for another one
finds nothing to do.

A page is asked for packed by gzip and with the tag the last one had. Up to 5 times a server may send the look
on to another address. Atom, RSS and JSON Feed are read by the names those formats give, and nothing is
guessed: what a site made up for itself is left out. The XML is read as it streams by, so a page costs a
validator time by its length and by nothing else, and what it says of entities of its own is never put in.

An entry is known by its id, else its link, else its title. All ids of a feed are kept until it ends, since an old
entry a page still holds would be news again; the newest 500 entries are kept whole, each text cut at 10,000
letters.

## Rows

| Row | What it holds |
|---|---|
| `last-feed` | The last number a feed was given |
| `feed/` | Each feed by its number: address, rhythm, when it was read, the booking and the look that count, its trouble |
| `named/` | A name's feed |
| `late/` | The feeds by when each is two looks behind |
| `sent/` | Which look a message to this program itself is |
| `counted/` | How far a name's entries are counted, and how many of them were news. It stays when the feed ends |
| `entry/` | The newest 500 entries of each feed |
| `known/` | Every id a feed ever had |
| `ended/` | Feeds nobody follows any more whose entries are still to be cleared, a page a run |

The feeds before these, which a computer of the network read, kept other rows. The walk in `upgrade` clears them, and
nothing of them is carried over: those feeds are followed anew.
