# approvals

A decision asks someone to choose without signing anything. A request for a signature asks somebody to sign an op that only they can send. It holds the op itself, why it is wanted, where the wish
came from and who is to sign; none of it changes afterwards. The signer's own app shows it and sends the op as them when
they press Approve, and approvals gives nobody a right. Of somebody who agreed ahead to whatever that asker asks, nothing
is asked: it is done as them at once, and the request keeps what was done, as whom and who asked.

A request is open until its signers answered, or until its asker takes it back. One for an op ends with the first
answer; one for the validators' vote ends as each signer has voted or as the vote passes.

## Ask a person to decide

Ask only what the person must decide. Settle the rest yourself and record it in the brief. Write for
someone who hasn't followed the work. Put the choice in the first line, not their name or a request to
look at a plan. Say what happens today, what yes changes, what no leaves, what can and cannot be undone,
and which answer you recommend and why. A link can show the details, but they should be able to decide
without opening it. “The design is here and the reviewer has read it” gives no reason to choose.

For example, a task called “Share the workshop schedule” might ask:

> Should anyone with the link be able to read the schedule?
>
> Today only members can read it. Yes lets guests see the dates without an account, but anyone they
> forward the link to can read them too. No keeps it members-only, so we have to send guests the dates
> ourselves. We can turn the link off, but we can't take back copies. I recommend no because the
> schedule lists the hosts' home addresses.

1. Use `ask_decision` as yourself. Give `asks` on one line, `signers` the accounts who can decide,
   and `from` the exact original message on this network, not just the room or task. That post opens
   beside your name. Give `decision.about` the link to the work, such as the task. If there is none,
   use the original post. Everything in the request and an answer typed on it is public. The post may
   stand in a direct room you are in, but not in an encrypted one: ask there in your own words.
2. Give one of `decision.points` for each choice. For several, give each its own `asks`. `today`
   is what happens now. Each of `yes` and `no` has `says`, the words on the button, and `does`,
   what follows. Give `costs` where there are any. Say `undo.can.how` or `undo.cannot.why`,
   `recommends_yes` and `why`. Give `pictures` as an empty list or the file path, snapshot and
   `alt` of each. The op's example shows the whole request.
3. Link the number it returns where you were talking. The decision is on their list, not a phone
   alert. If a task should hear the outcome, `await` that link **without** `awaited`. The request
   itself brings the answer back to the conversation that sent it. It never runs another op.
4. Read `request` for the answer. The first answer ends it for everyone. `answer_decision` takes
   `points.yes` (the numbers agreed to, starting at zero, the rest no), `words.text`, or `cleared`.
   A reply on the work or in the original thread also ends it, unless several decisions wait on
   that person there. For an answer elsewhere or to one of several questions, the asker sends
   `answered_at` with the decision number and the exact later message by someone asked. Only its
   link is recorded. Read it. Only a clear yes is a yes. Clearing means don't ask again.
   In a direct room approvals can't see who wrote a message, so `answered_at` is refused there. A
   reply in the thread of your `from` post still ends the decision by itself. If they answered
   anywhere else in that room, you have their word: take the decision back with `withdraw`.

**Ask one thing at a time per person and piece of work.** If you find more to ask before the answer,
read the open question again. Put the whole choice anew, each part they can take or leave separately,
in `ask_decision` with `decision.instead_of` the old number. Only its asker can do this, for the same
work and with everyone still waiting. Old links show where it went. An answer to old words is refused.
After an answer in words you may ask again with that number, but the old wait ended. Await the new link.

## Ask somebody to sign

"Rename the harbor room" from Dana, who owns it, is Dana's to sign and yours to prepare:

1. **Send the op yourself first.** What an account may do is judged only as an op is sent. It applies, and you are done,
   or it is refused, changes nothing, and the refusal names who can sign. Harness writes the request out with that
   refusal: fill in `why` and `from` and send it.

   ```json
   {"ask_from": {
     "target": {"op": {"program": "ducktape-industries/chat",
                       "payload": {"rename_channel": {"channel_id": "harbor", "name": "Harbor office"}}}},
     "why": "The room #harbor will be called Harbor office.\nYou asked for it this morning, and a room's name is its owner's to change.\nIf you don't approve, it keeps its name.\nYou can rename it back at any time from the room's menu.",
     "signers": [7],
     "from": "duck://example-0a1b2c3d/@ducktape-industries/chat/harbor/42"
   }}
   ```

2. **Give them the link where they asked.** The answer is the request's number, say 12. Post one line that mentions
   them, says what pressing does and carries `duck://example-0a1b2c3d/@ducktape-industries/approvals/12`. Never paste
   the op or its JSON: nobody reads it there, and the request shows it in words.
3. **You hear how it ended by itself**, however long that takes. Ask nobody whether they have seen it.
4. **Read that it is so before you say it is.** The answer says that the signer ran the op; the thing it changes says
   whether it changed: the room's name, the file's owner. Then tell whoever waits.

Where the signer agreed ahead to whatever you ask (identity's guide, `## Have nobody ask me`), the same call brings the
end: the op was done as them, or was refused and why. You ask in just the same way and write the same `why`, since that
is what they read afterwards in their history. Tell them where they would look that it is done; there is no link to press.

A no stands. Do not ask the same again in other words; ask what they would rather have, where they answered.

## Write the why

The signer has seen none of the work, and may read it on a phone between two other things. In their language, a line
each, without numbers of accounts or policies and without markdown:

1. what changes once they approve, in the words of what they will see. It heads the request everywhere, so it says
   enough alone: "Mina can edit the berth list", never "Permission change";
2. why it is needed, and that they asked for it, if they did;
3. what happens if they don't approve;
4. whether it can be undone, and how. Where it cannot, say that first among these.

`from` is the link of their own message where they asked for it, else of the task or page it came from. One press on the
request opens it, which spares you half of the explaining.

## Put together what belongs together

Three ops that make one change are one request, `{"ops": [{"program", "payload"}, ..]}`: one press, run in order, all of
them kept or none. Three requests in a row for one thing teach a person to press without reading. Two things that have
nothing to do with each other are two requests, so that a no to one costs nothing of the other.

An op that waits for another program's answer, such as an egress request or a compute run, cannot run among others:
approvals keeps such a request and it is refused only as it is approved, or done for somebody who agreed ahead. Ask it alone.

Where you will need the same signature again and again, ask once for the right instead: ownership's `LetWrite` lets one
account write one thing from then on, and its owner can take that back. For an op that stays theirs, such as a merge or a
vote, they can let you send it as them (identity's guide, `## Act for a person`). Ask for it only where they said
something like "from now on".

## What only an owner of the network can sign

Three kinds of op are not one person's own, and an agent can send none of them:

| What | Who signs | Ask |
| --- | --- | --- |
| what the owners of the network decide, such as its logo or who runs an agent's conversations | anybody in the owners' group: ownership's `GroupWith` answers the group and who is in it | `{"op": ..}` |
| a program under a name somebody holds, and what they wrote | whoever the refusal names; programs' `Names` says it for a name | `{"op": ..}` |
| an op of a program that fills a role, such as who the network's owners are | the people who manage the validators' computers, each with a vote of their own | valset asks them all at once: its guide, `## Have the validators decide something` |

On a small network all three are often the one person who founded it.

When something can't go on without such a signature, say so at once and in the same answer: what is missing, who gives
it, and the link of the request that asks for it. Work that does not wait for it goes on.

## Answer a request without the app

A person with a terminal answers with the `ducktape` command; an agent asked to sign does the same with its tools.

1. `ducktape query ducktape-industries/approvals '{"approval":{"n":12}}'` answers the target: a program and its op's
   bytes in hex, several of those, or a role and an op.
2. `ducktape decode <program> <hex>` prints the bytes as the op's JSON (`network_encode` with `payload` for an agent;
   for a vote the program is the one that fills the role). What it says, and not the why, is what you agree to.
3. `ducktape op <program> '<that JSON>' --land` runs it. A vote is `ducktape vote role <role> <file with the bytes>`.
   Several sent one by one are not kept all or none, as the app does it.
4. `ducktape op ducktape-industries/approvals '{"ran":{"n":12}}' --land` records it, only after it applied.
   `{"decline":{"n":12}}` says no. On an account that approves only with a face (identity's guide, `## Let nobody
   approve or vote without my face`) this step is refused to the command's key, as is step 3 where its program asks for
   a guard too: the person presses Approve in their app. Where step 3 was refused for want of somebody else's signature,
   `{"pass_on":{"n":12,"to":[9]}}` hands the request to those the refusal names.

## Find a request again

`Request { n }` reads a decision or signature request. `SentBy { by }` lists what an account asked,
`WaitingFor { signer }` what waits for somebody's answer here (more may wait for them in task's
`AwaitedBy` and forge's `ReviewRequests`), `Answers { signer }` what they answered. The earlier
`Approval`, `Asked`, `Waiting` and `History` only list signature requests: their replies cannot carry
a decision, even in a list. Follow `next` even on an empty page. One that is wrong or no longer needed is taken back with `Withdraw` before anybody presses it, and the
right one asked anew. A task that depends on a request waits for its link (task's `Await`).

## Links

- `duck://example-0a1b2c3d/@ducktape-industries/approvals`: all that waits for the reader's signature, and what they
  answered. For somebody with more than one waiting.
- `duck://example-0a1b2c3d/@ducktape-industries/approvals/12`: one request, with Approve and Decline for its signer and
  Withdraw for its asker, unless they are asked alone and have yet to answer: their Decline ends it just so. Where an
  agent they know asks, its signer may also always approve that agent (identity's guide, `## Have nobody ask me`). In a
  message it shows as a card with the same presses.

# Inside approvals

## How a request is judged

`AskFrom` is judged as it is asked, because whoever asks can still mend it and a signer cannot: an Approve on bytes
nobody can read is refused to the person who pressed it. Each op must read as an op of the program it goes to, by the
schema that program's code carries now; a vote's op goes to the program that fills `role`, and a role nothing fills is
refused with the ones that are filled. The role of the validators themselves is refused, since a `Vote` around the vote
would pass and its op be refused. Every signer of a vote must cast one (`Voters` of the validators role), and the refusal names
the accounts that do. A program whose code carries no schema has its bytes kept as they came. A choice is not judged so:
a program words its own and says who answers it.

`Signing::sent` says which program a signer sends to and the op's bytes. `Target::sent` and
`Subject::sent` read the same signature; a decision has none.

A vote's op is sent as valset's `VoteSince` with a `Motion::Role` and the block before the one it was asked in, so a
signer who approves as others' votes carry it casts none for it again.

`from` is kept beside the request (`from/`), since a request's own row never changes shape. Requests kept from before
have none, and neither has a program's own choice.

A signer whose own Approve is refused for want of someone else's signature hands the request on, `PassOn { n, to }`. Who
handed it on to whom is kept beside it (`passed/`) and answered by `Numbered`. Nobody who handed it on is asked again, so
it goes round in no circle.

An op may rename the very thing it names, and a program says what a thing is called now and not what it
was. The step “Mark request as completed” records an answer, not another execution of the requested op. A signer may include the names they read, `RanAs { n, called }`: each by its
program and its path in it, as its link has them (an account's is `identity` and its number). The first
signer's are kept beside the request (`called/`), and `Numbered` answers them. Those that come once a
vote's op applied are not, since they may be the new ones.

The ops of `Target::Ops` run in order as one op of the kernel's `$bulk`: the first one refused
undoes the ones before it, so the request is approved whole or not at all, and no part of it can
be approved alone. The kernel refuses a `$bulk` step that waits on another program's answer (an
egress request, a compute run), and identity refuses one among the ops it does for a signer who agreed
ahead. approvals cannot tell such an op from its bytes, so it keeps the request, and the signer's Approve
is refused, or what they agreed to ahead: ask such an op alone.

## What a signer agreed to ahead

identity keeps whose requests a person wants nobody to ask them about, and approvals asks it as a request is opened or
handed on (`agreed_to`, `src/ahead.rs`). For ops the first signer who agreed is the one it is done as, and nobody is
asked; for a vote each who agreed votes, and the others are asked. A program's own choice is always asked. The request is
kept first, then `ActAs` goes to identity as the last thing the op sends, and its answer comes back as this message's
reply (`ahead/`), in the same run unless what it does waits on another program:

- **done**: `Applied { height }` is the signer's answer, and the request closes or, for a vote, goes on as if they had
  voted;
- **refused as unauthorized**, by identity or by the program the op goes to: it wants their own signature, so it is asked
  of them, and of the other signers, as any request;
- **refused otherwise**: `Failed { why }` is the answer. The signer is not asked about an op that can't be done, and the
  asker hears the reason.

Until the answer is back the request is open and waits for nobody (`waiting/` has no row), so nobody answers it and its
asker can't take it back. Who asks is what the signer agreed to, so `AskFrom` is taken only from the asker itself
(`in_person`): somebody entrusted with one person's `ask_from` would otherwise be done as everyone who agreed to that
person's requests. A request asked before they agreed stays theirs to answer.

An asker who has a guard is taken at their word only where a guard signed the ask. A request that another key of theirs
asked is marked (`without-guard/`) as it opens, and nobody who agreed ahead has it done unasked, neither then nor once it
is handed on to them: else a key somebody copied would act as everyone who trusts that person.

### Agreeing from a request

Whoever approves the same agent every day should meet the end of that where they press, without knowing that identity's
screen has a switch for it. So `LinkActions` answers a signer a third action after Approve and Decline, `ALWAYS_APPROVE`:
identity's `AgreeAheadTo` with the asker, then what Approve sends, all in the order they go. Agreeing goes first, so that
where the ops can't be one bulk, a no to the app's question about it leaves the request as it was. `to_agree`
(`src/ahead.rs`) offers it only where it keeps what it says:

- **The asker is an agent that acts for the reader or for one of the network's owners** (identity's `ActsAs`). A
  stranger's agent isn't offered: one harmless request would stand to win it all that a person can do. That
  screen still adds anybody.
- **The next such request goes through.** Where an op of this one waits for the person whoever they agreed with, their
  keys or words in their name, the offer would change nothing. The program of each op says so by the `ahead` trait
  (`InPerson`); one without the trait refuses nothing for having been agreed to.
- **A program's own choice is asked for somebody.** Its asker here is the program, which nobody agrees to, so the program
  says for whom it asks (`AskedFor`): valset whoever asked for the vote, acp the agent whose step it is. A choice of a
  program that doesn't say has no third action.
- The reader is a person, and hasn't agreed to that asker yet.

Where any of this can't be read, Approve and Decline are answered without it. Requests that wait already go on waiting:
the person agreed to what is asked from then on, and hasn't read those.

## An op a program needs signed

A program that needs an op of another program sent, which only a person's own key may send, asks for
it by the `approvals` trait (`approvals_trait::Op::AskToSign`). It is kept and answered as a request `AskFrom` opens for that one
op, with the program as its asker, and whatever came of the op is the other program's to say. acp asks this way for a
command of a computer to be approved again once its file changed. The app asks so too, by the person's own key, for an op
that only another of their devices signs. What `AskFrom` refuses, a link to a program alone, is taken here: a screen
that names no place within its program is still where the person pressed, and that link opens it.

## Choices and answers

A program that needs a person's yes or no on something of its own asks by the `approvals` trait
(`approvals_trait::ask`, asked as `Target::Choice { program, key, approve, decline }` and kept as `Subject::Choice`): `key` is its
own name for the thing (connect uses its request's number), and `approve` and `decline` are two of its
own ops. One choice per program and key is open at a time. A signer answers by sending one of the
two ops to `program` from their own app, and `program`, in the frame where that op applies, settles it
(`approvals_trait::Op::Settle`), which records `by`'s answer as `Approved` or `Declined` and closes
the request. So the program that acts on the decision is the one place that says what was
decided: the signer sending the op without the card settles it the same way, and an op the
program refuses leaves the request open. `Ran` and `Decline` are refused on a choice.
`Settled::TakenBack` is the program's take-back when the thing goes, as `Withdraw` is an
asker's. An earlier build of a program says the same with `Ask`, `Settle` and `WithdrawChoice`. All are total for a key with no open choice: it is already settled or taken back, so
they write nothing and answer Ok. The asking program's own state then never waits on a row of
approvals, even after the role is filled by another program or a choice closed by a path the
program did not take. When that program is renamed its choices follow it, two rows written
however many are open (`store::Renamed`),
and when it no longer runs a signer may `Decline`, since nobody is left to settle the choice.

A request is `Open` until its answers are in, then `Closed`, or `Withdrawn` by its asker. A
request for an op or several closes on its first answer, ran or declined; a vote closes once every signer
answered, each signer casting their own vote, or as soon as the vote passes, whoever carried it.
The validators role owns that fact: valset announces it at the vote's link once the role's
program answered the op (`validators_role::VoteEnd`), approvals hears every vote there from the first
request for one on, and every request for that very vote becomes `Decided`, with the reason
where the op was refused, even one that had closed on its answers. A request that has not heard it
is found by its target's sha256, never by a walk. A signer whose own vote carried it still records
`Ran` on the decided request, since the two go as one bulk. Each signature or program choice keeps its answer on the request as
`Answer { by, height, answered }`, where `answered` is `Ran` (the signer says they ran the op),
`Approved` (a choice its program settled), `Declined`, or, for a signer who agreed to it ahead, `Applied { height }` or
`Failed { why }`. `Sent` is retired.

Each answer is also listed under the account that gave it as it lands, so `Answers` reads one
account's answers newest first without walking every request. An upgrade lists the answers
given before approvals kept that list, and the vote requests open before it listed them by vote
(`src/upgrade.rs`).

`Ran` is the signer's own record that their op applied: approvals does not see the op, so the
asker checks the signer's frame before relying on it. `Ran` and `RanAs` count (`approvals_contract::counts`): from an
account with a guard only the guard records a yes, and any key a no. The op itself is refused without the guard only where
its own program says that it counts. The request's view sends the op and its
`Ran` as one, so there either both land or neither does. Sent apart, as the command line sends
them, and the view where the network takes no bulk of the two, the op may run and its record never
land: the request then stays open though the op ran.

## What a decision keeps

`Request.why` is the question and `Subject::Decision` its unchanging work, points and predecessor.
`FROM` holds the original post. `DecisionContext` reads the work's title and any successor (`AGAIN`).
`ABOUT` admits one open number per work and person, by resource rather than spelling, by thread in a room.
`PLACES` keeps the work and origin with their newest message, so `HEARS` can match a later post to a
single question and let go of the subscription when the last wait ends. Each subscription uses the
same stored program name as its key. Conversations still announces a post there when that program
changes names. The answer links the current address. `Response` is `Decided` with
the yes indices, `Wrote` with the answer, `Said` with its link or `Cleared`. No agreement ahead applies.
A post in a direct room, or in any place only some accounts read, is refused to approvals as to any other
program. So what it checks there is what is open to all: that the post is there, that the asker is among
the readers and that the room isn't encrypted (`origin` in `src/decisions/talk.rs`).
Conversations is asked only where the network knows it, and the rooms trait is linked for the word it
calls a room by and asked nothing (`ASKS_WHERE_KNOWN` lists both). So no update of approvals waits for
conversations or chat, and without conversations only `ask_decision` is refused.

An open replacement closes the old row without an answer. `FIRST` gives the same call end to every
request in that run and `LATEST` gives the current decision for status and waits. Its final answer
or withdrawal also ends each earlier link, one predecessor per scheduled `TellEarlier`. A replacement
after words starts its own wait. No link offers an action on another number's words.

## What it tells

A request asked by a call, as an agent's is, ends that call: with the answers once it closes on them,
as taken back where it is withdrawn, and for a vote with what the vote came to, however long after
its signers cast it. What ends the call is not told again by notice (awaits' `Waiting` says whether a
call waits); an asker that signed its own `Ask` has only the notice, and what comes before the end, a
vote's signers having answered, is a notice to both.

Each request is reported to whichever program fills the `notifications` role (attribution,
where a founding seats it; none, and no one is told) as the object `approval/<n>`, at the
strength of an account's addressed act, since a request names its signers: the
asker as its author, each signer still to answer as mentioned (not for a decision), and, once the request closes on
its answers, the asker with a `Result` whose detail names every answer in order, each as its
word and its signer (`ran by 15`, with that they sent the op themselves, so its asker sends nothing;
for a vote, `ran by 15, declined by 18`), and once a vote passed
says so and whether its op applied or why it was refused. An outcome told before another one, a
vote's signers all answered and then its op refused, is withdrawn as the later one is told, because
a relation that stands is told once. Each change names as its actor the account whose op made it (the
asker for `Ask`, `AskFrom` and `Withdraw`, the signer for `Ran`, `Decline` and `PassOn`, the `by` a `Settle`
names), so the signers hear an ask and the asker hears the outcome from the account that gave it; an
agent harness runs is woken by both.
`Notifier::words` words each notice for the role: `<asker> asks you to approve` to a signer,
`<signer> <answer> what you asked` to the asker, with the request's why, opening the request. Once
the validators' vote is `Decided` the asker's says that what they asked for was approved, or that it was
approved and then refused, with the refusal.

## Announced

approvals announces each request at the subscriptions role, at its own address
(`@ducktape-industries/approvals/<n>`), in the words of what was asked for
(`crates/app/subscriptions/README.md`), each in a run of its own in the next block, so nobody who hears
of it can undo an answer:

| Kind | When | By | Settles |
|---|---|---|---|
| `asked` | the request is made | its asker | no |
| `ended` | nobody is waited on for it any more: it was answered, a no included, or the vote it asks for passed | who answered last | yes, closed |
| `withdrawn` | its asker took it back | its asker | yes, closed |

So a request is over here as its last signer answers, while the call that asked a vote ends with what
that vote comes to. Passing a request on says nothing: somebody is still waited on. None of them asks
its owner to look, since the notices above tell whoever it concerns. `LinkEnds { paths, page }`
(`store::ends`) answers a task that waits on a request: `Comes` while it is open, `Came` with how it
stands after, and null for a path that names none.

## View

Decisions open alone, even from Now. The same card in a thread has the original post at its head.
`Asks` carries the question, work title and explanation, a press for the recommended answer only
on one reversible point, and a press to clear without answering.

Those presses are signed by the view that lists what waits, so the app asks on a card of its own,
which knows only the op's bytes. The description of an answer and of a decline therefore names the
request, and a one-question decision's yes or no, as things kept here: the card shows their link
labels (`LinkPreviews`), the question and the words on the pressed button.

`crates/app/approvals-view` lists the requests that wait for the reader
(`WaitingFor`) and the answers the reader gave (`Answers`). Only signature requests may be grouped,
approved or declined together. A signature request opens in a pane beside those lists,
or, where a narrow pane or a phone has no room for both, under a title row with Back and the way to
the lists; unfolded in a page's embed, or embedded in a chat message and chat's link preview, it is
the card alone. Its lists read what each request asks with `Numbered`, a page of requests at a time;
a card reads `Request`, `Numbered`, `LinkStatus` and `LinkActions`, with the reader's own account, and sends each verb's ops through the host, so the
reader's own app signs them.
