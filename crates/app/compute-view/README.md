# compute-view

The Compute view (J-566): every offer `ducktape-industries/resources` still holds, kind by kind, with what each one runs. It re-reads whenever resources writes.

- **The page:** titled Compute, captioned with the slots busy across every offer and the block it read at. Each kind with an offer left is a section, its head the kind's name and its slots busy.
- **An offer:** a row with its name; its slots busy of slots offered and how many blocks ago it beat; its provider's account, its tag (`<label>-<tag>-<seq>` names its runs) and where it is reached (the egress service); a badge for its state, and a Not admitted badge while its kind doesn't admit it. A busy count past the slots is shown as it is: slots order egress's pick and never cap it. An offer resources lists as Gone holds nothing and is left out.
- **A run:** a row nested under its offer for each assignment the offer holds: its request, the account it was asked for, its attempt and its age in blocks, and a badge for its state.
- **Nothing offered:** an empty state saying a provider shows once it offers compute through resources.
- **Show more** reads every list 20 longer.

It reads `Kinds`, `Offers`, `Holds` and `Request`, and follows `Changes<Resources>`.
