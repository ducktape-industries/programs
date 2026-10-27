# compute-view

The Compute view (J-566): every offer of the `compute` kind `ducktape-industries/resources` still holds, how busy it has been, and its runs. Other kinds (model accounts) are not read. It re-reads whenever resources writes.

- **The page:** titled Compute, captioned with the slots busy across every offer and the block it read at.
- **Totals:** four figures over the runs read: slots busy now, the peak of slots busy at once (each run counting the slots it asked for), how many runs and how many failed, and the median run in blocks, each over the blocks since the oldest run read.
- **An offer:** a row per offer under its kind's section head: its name; its provider's account, where it is reached, how many blocks ago it beat and the slots its provider says are free; its lifetime counts from `Record` (assigned, ended, and declined, missed or lost); its slots busy of slots offered with a meter; a line of slots busy across the runs read, against a line at its slots; a line per node its provider reports load for in its beat's readings (`node.<name>.cpu_used_m`, `cpu_m`, `memory_used`, `memory`: CPU in cores and memory in GiB, used of allocatable, each with a meter); a badge for its state, and a Not admitted badge while its kind doesn't admit it. A busy count past the slots is shown as it is: slots order egress's pick and never cap it. An offer resources lists as Gone is left out. Selecting a row (a button, keyboard reachable) shows its runs on its slots.
- **Its slots:** the selected offer's runs laid out on lanes, one bar per run from its start to its end (or now), a run taking free lanes from the first until they hold the slots it asked for, splitting one wider than it still needs (a lane names its slots, "slots 2–3"; lanes past the offer's slots read "over", so a lane is over only when more slots were held at once than offered).
- **Runs:** every run read, newest first (a run its provider took itself, resources `Took`, names the account the provider attests), filtered Running, Failed or All: its request, the account that asked, its offer, its attempt, how long it ran or has run, and a badge for its state.
- **Nothing offered:** an empty state saying a provider shows once it offers compute through resources.
- **Show more** reads every list longer: offers by 20, runs by 100.

It reads `Offers` (kind `compute`), `Record` and `Runs`, and follows `Changes<Resources>`.
