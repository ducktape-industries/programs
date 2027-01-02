# trust-view

What a person does about someone else, drawn once for every view that offers it: reporting a
message or an account to whoever runs the network, blocking an account, and suspending one.
conversations-view offers it on a message, in Reports and for an account a link asks to report,
members-view on a profile, and
settings-view unblocks from Account. It asks by the `identity` role and the `resource` trait, and links no
program.

- `Trust`: the one dialog a view may have open, and each act by the account or the message it is
  about. A view holds one as an entity (`cx.new(|_| Trust::default())`), which sends and hears for
  itself, so an answer is told of what it was asked about whatever the view shows by then.
- `ask(asking, window, cx)` opens a dialog. `Asking::Report` holds a `TextField` for
  the note and sends the report as the view said it is sent (`Trust::reporting_by`): the view of the
  program that takes reports alone asks it, and any other links there
  (`messaging_trait::link::report_account`). Its answer opens `Asking::Sent`, which offers to
  block the author. `Asking::Block` sends the role's `Block`, `Asking::Suspend` its
  `Pause`. `unblock` and `resume` send at once, since each gives back what was taken.
- `is_busy(account)` and `problem(account)`: whether an act about that account is under way, and
  why its last one did not go through where no open dialog says it. What the person declined on the
  app's own card is no problem: the dialog stands as it did.
- `Landed` is emitted as an act about an account lands, when nothing is under way any more. A view
  whose button would stand there again until it has read what the act did holds that button itself
  (settings-view's Unblock).
- `close` lets go of the dialog but not while its act is under way. `leave` lets go of it as what
  it is about leaves the screen; the act goes on, and its refusal is that account's `problem`.
- `over(trust, screen, (chain, fit_base), ..)` draws the dialog over the view's whole screen,
  a centred card in the pointer look and in the touch look alike. `quoted` is the message a report
  is about, as its dialog and an operator's Reports both show it.
- `told(trust, cx)` goes in the root of every view that draws `over`: a person who does not see the
  dialog go is told what their act did ("Blocked Mina"). While a dialog stands `over` tells it in
  the dialog, since what is under one is not heard.
- `Dialog` and `dialog_over` are the card alone, for a view that asks about something else
  (deleting a reported message, deleting one's own account).
- `words` holds every sentence. A report of a sealed message says the network's operators do not
  see what it says, because the network holds no text of it.

The dialog's answers are the programs' own: a refusal shows in the dialog and leaves it open. An
act whose block is not known yet (`Host::ended`) is under way until a block tells; a view that sends
one needs `Capability::Chain` and `Capability::Program` beside `Op` for it.

## Repository overview

what a person does about someone else (report, block, suspend), its dialogs, words and ops, once
for every view that offers it
