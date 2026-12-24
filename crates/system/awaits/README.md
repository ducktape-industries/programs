# awaits

awaits keeps a ticket for each call a parked frame waits on, and hands the frame its
answer when the called program resolves the ticket; a wait has no deadline.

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
