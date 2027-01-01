# hostile

A program that means harm, and the list of every road there is out of a program. A program is taken for
hostile whoever wrote it, the ones that ship from here first of all: the app keeps its page in, and the halo
keeps in what it runs on a computer. What a program states about itself changes nothing here.

## The list

`roads.toml` holds every road, each with why it is as it is said to be:

- `open_until = "<what closes it>"`: a program that means harm gets through until then.
- `asked = true`: the app asks the person before it signs the op, whichever page sent it, since the program
  that takes the op warns of it (`ducktape.warning`).
- neither: closed, by what `why` says. Nothing is closed because of who wrote the program or of the page its
  role gives it: what the app hands the sidebar's page is open like the rest.

Where a road is `asked`, or closed because the person said yes to the app, that holds as far as they see what they say
yes to. The app lets no window of a page's lie over the question (`host.float`), but a page chooses when it comes up, and
a press on its way to the page can answer it: that road is open, under `around`.

`src/tests.rs` holds the list to the code, so whatever is added there is either on the list or fails:

| `of` | what it holds | read from |
|---|---|---|
| `page` | what a page asks the app | `view_wire::methods::ALL` and `former::ALL`, and each `Capability` of a view no method is called after |
| `drawn` | what a page puts into what it draws | `view_wire::NodeKind` |
| `identity` | an op a page has the person's key sign, of who they are and who acts for them | identity's `Op` |
| `chain` | what a program's code asks its network | core's `abi::HostOp` |
| `computer` | what its code may do on a computer | `halo_role::Capability` |
| `ask` | what that code asks the halo there | core's `abi::asks::ASKS`, without which a halo answers nothing |
| `around` | a way round these | nothing: somebody found it |

**What a program in a role may do.** Some roads are answered to the program in one role alone: identity takes a
computer's account from halo and a foreign one from crosspond, core takes a blob's stowing from blobs and an answer
that came later from awaits. They stand as closed, since no other program gets through, and `why` names the role. The
program that fills it does there what the role is for, and it is the network that says which one that is.

**What the list doesn't know.** How much of a device or a network a program uses up is on no list. Ops of other programs than identity stand under `op.submit` as one
road. A name that is here already and gains a field fails nothing, so what the field opens is its reviewer's to ask.
And a road nobody thought of, which no list in the code names, comes in by hand under `around`.

## The attempts

`to_identity` is what the hostile page sends to identity, each as the bytes a view hands its host (`op.submit`),
so that whoever is to stop one (a program, the app, a halo) is tried with the same. Each names its road, and the
tests of whoever stands on that road hold the list to what became of it:

- identity's warning (`crates/system/identity/warning/src/tests.rs`): it warns of the roads said to be `asked`
  and of no other.
- identity (`crates/system/identity/src/tests/hostile.rs`): it carries out the ops for which the page needs
  nothing else. `to_identity_between_strangers` also tries the warning for `AddKeyInvited`, `ActAs`, `ActFor`
  and `DoAgreed` without a live invite or delegation. The app asks before it could know whether those would
  work. Identity tests the grant itself with an invite or an entrusted op in its own tests.
- halo: a power the code stopped naming takes a new vote and the owner's yes again, and `confined` the owner's yes alone where the program still has a voted `shell` (`crates/system/halo/src/tests/may.rs`, `given.rs`).
  A version that wants to write to the network as the computer, to one more program so, or to connect to other
  computers gets none of it before the computer's owner agrees (`in_its_name.rs` there), and no program has what its
  neighbours on the computer were given (`given.rs`).
- a computer: core tries there what a program asks beyond its row, such as another program's secrets, the node's own
  key, a folder reached by a link and a server nobody named (`crates/halo-node/src/placed`, the tests of `opening`,
  `given`, `run`, `approved` and `attached`).

Every road said to be `asked`, and every op whose parts end differently (`Pause/stops`, `Pause/resumes`), has an
attempt. **The others were read in the code and not tried**, the closed ones too: `why` says what was read. The
app has no hostile program of its own yet.

## Closing a road

The change that closes it moves its mark here, and the test above that stood for it fails until it does. A road
with no attempt gets one in that change, beside what now stands in its way.

A page's road is closed in the app, and no code of the app's is here. So the app's own tests try it there, and its mark
moves here once that change has merged. The list says what the newest app does: on a device that hasn't taken the
update, the road is open still.

## A road that is new

The tests name what the code has gained and the list lacks. Say what a program that means harm gets by it, in
`why`. Where the answer is nothing, the row says what stops it. Otherwise close it in the same change, or say in
`open_until` what is to close it, and in the change who does that: an open road nobody has taken on stays open.
