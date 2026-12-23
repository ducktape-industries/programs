# trust-view

What a person does about someone else, drawn once for every view that offers it: reporting a
message or an account to whoever runs the network, blocking an account, and suspending one.
conversations-view offers it on a message and in Reports, members-view on a profile, and
settings-view unblocks from Account. It links `identity-contract` and `conversations-contract`,
and no program.

- `Trust`: the one dialog a view may have open and the one act it may have under way. A view keeps
  it in a slot and passes a lens to it (`fn(&mut V) -> &mut Trust`).
- `ask(view, lens, asking, window, cx)` opens a dialog. `Asking::Report` holds a `TextField` for
  the note and sends conversations' `Report`; its answer opens `Asking::Sent`, which offers to
  block the author. `Asking::Block` sends identity's `Block`, `Asking::Suspend` identity's
  `Suspend`. `unblock` and `resume` send at once, since each gives back what was taken.
- `over(trust, screen, (chain, fit_base), lens, ..)` draws the dialog over the view's whole screen,
  a centred card in the pointer look and in the touch look alike. `quoted` is the message a report
  is about, as its dialog and an operator's Reports both show it.
- `Dialog` and `dialog_over` are the card alone, for a view that asks about something else
  (deleting a reported message, deleting one's own account).
- `words` holds every sentence. A report of a sealed message says the network's operators do not
  see what it says, because the network holds no text of it.

The dialog's answers are the programs' own: a refusal shows in the dialog and leaves it open.

## Repository overview

what a person does about someone else (report, block, suspend), its dialogs, words and ops, once
for every view that offers it
