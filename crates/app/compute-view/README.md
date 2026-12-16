# compute-view

The Compute view: every node's offer of confined runs that the `ducktape-industries/compute` program holds, the runs each node runs now, and the runs no node has claimed yet, each with what it runs and who asked. It re-reads whenever compute writes. A desktop layout under a pointer, pages under a finger (`window.touch()`).

- **The page:** titled Compute, captioned with how many runs are running, how many are queued and the block it read at.
- **Offers (desktop: the left pane):** a row per offer (a button, keyboard reachable, saying when it is the one shown): its node by the first eight hex digits of its key, Open or Reserved and its labels, from the terms the network rules on the node's compute slot (compute `Terms`: a reserved slot takes only a run whose want names one of its labels), and how many runs it runs now. Show more reads offers by 20.
- **An offer (desktop: the right pane; phone: its own page with Back):** its node's whole key, the toolchains it holds, the paths a run may read beyond its own folders, and the ports it connects to ("any port", "no network" or the list); then Running, the runs its node runs now (compute `Handed`: every run handed to the node that it has not ended, one page of compute's bound).
- **Queued:** the runs no node has claimed yet, oldest first, the first 20 (compute `Queued`); the title says when more wait.
- **Runs:** on a desktop a table: run, state (Running or Queued), who asked ("tech · account 21": the account the run runs as, named from identity's `Profile`), what it runs (its label, else the folder it keeps to) and since which block (claimed at, or asked at). On a phone rows with the same words. A row is a button that opens the run.
- **A run (desktop: a panel beside the runs; phone: its own page with Back):** its state, who asked, the program it was asked through, since which block, its node, and what it runs, read from the run it asked: label, toolchain, command, input paths, environment names (never values) and the folder its log and out are kept to. A run whose ask does not read says so. Close (desktop) or Back (phone, and the phone's own Back) puts it away.
- **Nothing offered and nothing queued:** an empty state saying a node shows once its owner offers compute runs.

It reads compute's `Offers`, each offer's `Handed`, a page of `Queued`, reads each account's name once from identity's `Profile` (a refused read is asked again on the next change), and follows `Changes<Compute>`. compute keeps no load readings and no record of ended runs, so the view shows neither (J-928 D34).
