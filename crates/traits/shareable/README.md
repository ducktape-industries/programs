# shareable

The `shareable` trait: a program that implements it lets one of the things it keeps, a page, a file, a poll, be shown by
a link to somebody with no account. Nothing else has to change for a new kind of thing to open that way: not identity,
not the site that opens links, not the app.

A link holds the secret of an ephemeral key. Identity keeps that key with the one thing it is for and the moment it ends
(identity's README, "Ephemeral keys"). Whoever holds the link signs queries with the secret, and the program that keeps
the thing answers them.

## Implement it

Link this crate, `identity-role` and `access-role`, name `shareable_trait` in `Program::IMPLEMENTS`, and write
`Shareable`:

- `may_open`: whether there is such a thing that people with no account may be shown, and whether this account may show it
  to them, or, for none, the validators' vote. Say no to what somebody keeps for themselves. Read `kind` and `id` as your
  own addresses write them: a page `07` is not page `7`.
- `shown`: the thing as it is now, in Markdown. Name people by their names, and leave out account numbers, addresses of
  this network and folder paths, since whoever reads this has none of the network but this. Put each file it shows in
  `files` under an id that says nothing, and a picture in the text as `![words](id)`. Where it shows what another program
  keeps, as a page does a picture from files, ask `is_kept_from` with that program first, here and in `file`, and leave it
  out if so: a read list keeps the holder of a link from a program, and never your program that asks for them.
- `file`: the bytes of one of those files. A program that shows none leaves it out.

The crate itself finds the thing by the key a query is signed with and hands you its `kind` and `id`, so no `shown` can be
asked for another thing by whoever holds the link. It answers none where a read list keeps strangers from the program, and
it tells identity of your refusal as a key is added. The queries of this trait reach you on a network that answers its own
alone too (`within!`'s `for_anyone`), and no other query of yours does by it.

Then say in your guide which things of yours open and what is seen of one, under `## Show a <thing> to somebody with no
account`: whoever is asked to open one reads that first.

## Open a link, from any client

Anybody may write a client of these links, with nothing to register: ours asks nothing that another can't. All that it
reads may gain fields at its end, so read what you know and leave the rest.

1. **The link** is `https://<a page>/#<network>/<program>/<the rest>?access=<secret>`. The page is the one the network
   names in its profile (`links`), and any other opens the same link after its own `#`. A browser sends nobody what
   stands after a `#`, so the site that serves the page never has the secret; keep it so, and send it to no server.
   `<network>` is the network's id, such as `example-0a1b2c3d`. `<secret>` is 32 bytes in base64url with no padding, the
   seed of an Ed25519 key. What stands between the two is for people to see where a link leads, and opens nothing.
2. **Ask** the network at a web address you know to be its own, or else at the computer it runs on, which its link
   finds where the network chose so: a browser gets there over WebRTC, through any node with a web address (core's
   `docs/reference.md`, "A page of a network at home, in a browser"). One whose network is registered at a web address
   answers no browser there. Either way it is `POST /v1/query`. Every query is signed with that key under the namespace
   `ducktape:query`, over the newest block `GET /v1/status` names (the same file, "Use a network"). Bytes are borsh.
3. **Which program**: ask `identity` the query `Opens { key }`, `key` being the public key: tag 79, then the key's length
   (four bytes, little-endian) and the key. The answer is tag 60 and an option of an `Open` of
   `Opens { program, rights, until }`. None means that the link opens nothing, and nobody is told why.
4. **The thing**: ask that program this trait. A query of it is `0xfe`, the ASCII words `for anyone`, and the borsh of
   `{ of: "shareable", asked }`, `asked` being the bytes of `Query` as `src/lib.rs` has it. `Shown { after: None }`
   answers the thing, or none. Where `next` is there, ask again with it as `after`, and put an empty line between two
   parts.
5. **Its files**: `File { file, offset }` answers a part of one by its id in `files`, until `ends`. Where `of` is another
   than in the part before, the file changed meanwhile: begin again. A file that the text shows nowhere is the thing
   itself, so show it or let the reader keep it by its `name`.

The Markdown is GitHub's, a line break in it being one, but for this: only `~~` strikes words out, and a single `~`
stays as it is, as in 9~11.

Somebody you don't know wrote what you are about to show. Draw the Markdown yourself: run no HTML in it, load nothing by
an address it holds, and let a file of a kind you don't draw be saved and never opened as a page.
