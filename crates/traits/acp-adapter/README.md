# acp-adapter

The `acp-adapter` trait: what one coding agent does its own way, behind a program of its own. The Agent Client Protocol
(ACP) says how a program talks with any agent, and leaves some of it open. An agent is added to a network by adding such
a program, with no new version of acp, harness, the app or a node. Every type and what it means stands in `src/lib.rs`,
`src/about.rs` and `src/set_up.rs`; how to write an adapter, step by step, is acp's guide (`## Write an adapter`), which
every network that runs acp carries.

An adapter is asked and does nothing else. It keeps nothing, sends nothing and starts nothing. It answers:

- `About`: what a person knows of the agent before they start it, what the file is called that it is started by, how
  its keys and sign-ins begin, and which PDFs, films and sounds its models read. acp takes one that names none to read
  none, so that nobody is handed a file that fills its talk with letters.
- `SetUp`: the one line that installs it on a person's computer, the line that signs them in, and the command they
  approve. Where no such installation can work, the adapter refuses the query with the reason and what to do instead.
- `Opens`: whether an agent that answered `initialize` so is this one, in which mode it asks before a step, where it
  takes the network's words, whether it takes a further prompt while it works, the words it is asked with how much of its
  person's plan is left, and whether what it says it used sums all its prompts.
- `Calls`: whether a step is a call of one of the network's tools and nothing beside it.
- `Left`: the limits of the plan, out of what the agent answered to those words.

`About` and `SetUp` are asked on chain. `Opens`, `Calls` and `Left` hold what an agent said, so acp runs the adapter's code
beside itself on the computer the agent is on (`QUERY_HERE`), and no other computer reads them. Run so, an adapter has
nothing of the network to read. It does have a say in which steps pass without a question, and people paste its line into
a terminal, so the network's owners turn one on.

Beside the questions stands what most adapters share, each written once: the line and its parts (`Line`, `Fetch`), the
Node that some agents run on (`node`), a step whose input names the server, the tool and its arguments (`Named`), and how
much the files of one answer may have together, out of the longest line an agent takes (`files_in_a_line`).
`program!` makes an `Adapter` a whole program.

## The line

`Line` fetches each file from its maker by its version, holds it to its sha256 before it is unpacked, and runs nothing a
package brings, since the line has all the rights of the person who pastes it. The build that stood before is replaced
only once the new one is whole. What the agent is made of lies in the folder's `bin`, which an approved command can't
write, and its settings and sign-in in `home`, the one place it can. A line holds no doubled backslash, because fish
reads one there where `sh` reads two.

A command is told apart by the name of the file that a person approved. So a file that says nothing of the product, as
the `node` that some agents run on, is started by one with the product's name: `Line::starts` writes `start/<name>`,
which also sets the variables the agent needs, since an approved command has none but its folder.
