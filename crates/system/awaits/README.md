# awaits

When one program calls another and has to have its answer, awaits keeps the open call as a ticket: who called, who owes
the answer, since when. It also carries the end of longer work, which often comes long after the first answer ("it is in
line", then "it is merged"), to whoever asked to hear it. A call has no deadline.

To wait for something yourself, have a task wait on its link (task's guide, `## Wait for something`). Come here to see
what a call that does not end is waiting for, or to write a program that calls or is called.

## See what a call waits for

A run, a request or a page was asked for, and nothing comes back:

1. `owed` with the program that should answer, such as `ducktape-industries/egress`, lists each call it has not answered,
   who called and at which height. The oldest one says since when it stands still.
2. `held_from` lists the calls it did answer whose work is not over yet, each with the address of that work: look there.
3. Look at the program that owes it, most often for its computer: halo's guide, `## When a computer is in trouble`. A
   program that is taken off the network ends all it owes as refused, so nobody waits for one that is gone.
4. A call of your own you no longer want is let go through harness (`let_go`).

An end that came and did not reach whoever asked for it stands in `holders` with its refusal. Once that is mended, `bring`
sends it again.

## Answer later from a program of your own

A call is answered once, often before the work is over. So answer what you know at once, and say in the same run that this is
not the end:

1. `later` with the call's ticket, a name you give the work (`merge 7`), and its address, so that whoever shows it can link it.
2. `end` with the same name when it is over: how it went (`done`, `failed`, `withdrawn`), one sentence anyone can read, and a
   link where there is one. Say it once, however many wait on it.

Saying either where nobody waits is right and costs nothing, so do it always. An answer that is a refusal is the end by itself.
An op that may end its work within itself says `later` first.

A program that wants the end of a call it makes sends `hold` just before the call, naming the op of its own that is to
hear it. One that tells its caller another way as well asks `waiting` first, so that each end is said once.

# Inside awaits

From protocol version `Settled` (core's `abi::version::Version`) the kernel resumes the frame
after the submission that resolved it, on a budget and depth of the frame's own, so neither what
the answerer spent nor how many frames wait on one another leaves a frame parked. Below it the
frame resumes inside the resolve, on what the answerer has left, and one that finds nothing left
stays parked.

Every wait ends by one of three words, and its caller hears each: the answer of the program it
called; that program's end, `Stopped`, which `programs` sends as a removal lands, so awaits refuses
what the program owed, a page at a time; or the end of its own frame. A frame hears one refusal a
run, since the kernel resumes it once: its other calls to the program that ended are refused in the
runs that follow. An answer that comes before the caller waits, sent in the run that deferred it or
in what that run sent, has no ticket to close yet, so the caller's frame is refused naming the
program that sent it: a program that knows its answer returns it. Only the program that was called
refuses its caller so; anyone else's word on a ticket that is not open changes nothing.

A program renamed while tickets name it keeps them: a ticket keeps the ids it was opened with, and
`store::Renamed` reads them as the ones they run under now, so a rename is the same work whether one
ticket is open or many.

## The end of a call

A call is answered once, and a program often has to use that answer on "it is in line" or "it rings".
What the work came to is known later, when no call is left to answer. So a call has two ends that may
fall together: its answer, and the end of the work it started. `Hold`, `Later` and `End` carry the second.
A holder is an op of a program's own that awaits finishes with what came (`CallBrought`), or work the
holder owes an end of itself, which then ends the same way.

The called program names its work and awaits keeps which calls wait on it, so a program says one End
however many wait, and nobody makes its op dearer by calling it often. Several calls may wait on one
piece of work, and a call may have several holders. awaits hands an end on a block later (`Bring`,
which it books itself), one holder a run: a holder that fails undoes nothing, its refusal stays on it
(`Holders`), and any account may send `Bring` again.

What nobody holds is let be, never refused, since a refused message would undo the op that sent it: a
program may say `Later` of a call nobody asked the end of, and `End` twice or of work nobody waits
on. An op whose work may end inside itself says `Later` first. In the same way:

- An answer that is a refusal is the end, whatever was said of `Later`.
- An answer that is the end is not brought to a caller whose run is still there: it has it. If that
  run is gone, the answer is brought (`CallCame::Answer`), so a caller cut off by its own new code
  still hears.
- A removed program's work ends `Failed` as its removal lands (`Stopped`), and a call it had not
  answered yet is refused then, brought to the caller if the run that made it is gone.

A program that a network mends itself with (valset, programs, blobs, scheduler, release, crosspond)
says all this through `Unhindered(&ctx)`: awaits' refusal then comes back to its own `reply`, so no
fault here undoes a vote, a landing or a delivery. The others spare the frame each wanted reply costs.

`Waiting` answers one call that is not over, by its ticket or by the work it goes on as: who called whom
and when, whether its caller is parked on it, and the work and address once `Later` was said. A program
that also tells its caller another way, as approvals does by notice, asks it first (`Ends::awaited`), so
each end is said once.

Every type here that another program's op can hold (`WorkEnd`, `WorkWent`, `CallBrought`, `CallCame`,
`AwaitedCall`) has a name no program would give a type of its own, because a program's schema names
each type once and refuses two that share a name.

`Resolve` comes from the program a ticket's call went to, through the kernel. `Bring` and `Stopped` are any account's: what
they do is read from what awaits and `programs` hold, never from the sender.
