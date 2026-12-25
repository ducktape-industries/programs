# awaits

awaits keeps a ticket for each call a parked frame waits on, and hands the frame its
answer when the called program resolves the ticket; a wait has no deadline. It also brings the end of
a call to whoever asked for it, however long after the call's first answer that end comes.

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
fall together: its answer, and the end of the work it started. Three words carry the second:

- `Hold { call, to }`, from whoever wants the end: the program that makes the call, just before it
  runs, or any program that learns of one still open. `to` is an op of its own that awaits finishes
  with what came (`CallBrought`), or work the holder owes an end of itself, which then ends the same
  way.
- `Later { ticket, work, about }`, from the program that was called, in the run that answers: this
  answer is not the end. The work goes on under a name that program gives it, and `about` is its
  address in the form `ducklink::path` gives, for whoever shows it.
- `End { work, outcome }`, from the same program: that work is over. `outcome` says how it went
  (`Done`, `Failed`, `Withdrawn`) in one sentence, with a link and bytes where there are some.

The called program names its work and awaits keeps which calls wait on it, so a program says one End
however many wait, and nobody makes its op dearer by calling it often. Several calls may wait on one
piece of work, and a call may have several holders. awaits hands an end on a block later (`Bring`,
which it books itself), one holder a run: a holder that fails undoes nothing, its refusal stays on it
(`Holders`), and anyone may send `Bring` again.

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

A program that also tells its caller another way, as approvals does by notice, asks `Waited` first,
so each end is said once.

Every type here that another program's op can hold (`WorkEnd`, `WorkWent`, `CallBrought`, `CallCame`,
`AwaitedCall`) has a name no program would give a type of its own, because a program's schema names
each type once and refuses two that share a name.

## Who may call each op

| Op | Who |
|---|---|
| `Resolve` | the program a ticket's call went to, through the kernel |
| `Hold` | a program, for itself: what comes goes to an op or work of its own |
| `Later` | the program that was called |
| `End` | the program that said `Later` of that work |
| `Bring`, `Stopped`, `Migrate` | anyone: what they do is read from what awaits and `programs` hold, never from the sender |

Queries answer anyone: `Ticket`, `Owed`, `Held`, `HeldFrom`, `Holders`, `Waited`.
