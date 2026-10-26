# compute-view

The Compute view (J-566): every offer `ducktape-industries/resources` holds, kind by kind, with what each one runs. It re-reads whenever resources writes.

- **An offer:** its name, kind and tag (`<label>-<tag>-<seq>` names its runs), its provider's account, slots busy of slots offered, its state, how many blocks ago it beat, where it is reached (the egress service), and whether its kind admits it. A busy count past the slots is shown as it is: slots order egress's pick and never cap it.
- **A run:** each assignment the offer holds, with its request, state, attempt, the account it was asked for, and its age in blocks.
- **More** reads every list 20 longer.

It reads `Kinds`, `Offers`, `Holds` and `Request`, and follows `Changes<Resources>`.
