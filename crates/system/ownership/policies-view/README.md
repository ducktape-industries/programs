# policies-view

The screen of the ownership program: the reader's own policies and what their new items start on, one policy with the
items under it, and one team with its members and policies. What every view shares is in
[Writing a view](../../../sdk/view/README.md), and a policy's facts in words are
[policy-view](../../../lib/screens/policy-view/README.md)'s, which every screen that shows an item's sharing draws too.

It rides ownership and is replaced with it. So it alone asks what only ownership can answer: the items linked to a
policy, the policies switched into one, an owner's defaults and the two policies ownership makes by itself. Every other
screen asks whichever program fills the `ownership` role, and leads here by the ways of `ownership_role::link`,
`group/<id>` and `policy/<id>`. A program of another make that fills the role brings a screen of its own under the
same two ways. People are shown on the screen of whoever fills `identity`; where that has none, their rows open nothing.

What an item under a policy is called is said by the program that keeps it, by the trait `resource`, and its kind by the
section `program::owns` in that program's code. So a program added to a network is named here, and a default can be set
for what it keeps, with nothing of this view changed. A program itself goes by its screen's title in the reader's
language (`Names::program_title`), and by its address where it has none.

A scope with nothing chosen says what it inherits from the wider one. `Everything` has none wider, so it says only what
new items start on, and the way back to nothing chosen is called the default.

An edit sends what it changed and never the list it started from, so what changed elsewhere meanwhile stands: a
policy's name and people go as `Amend`, and who may write, picked anew, as `Regrant`, which carries the pick and whom
the sheet added and never the name it read. The sheet holds only what the reader added, took off and typed; the rest is
drawn from the policy as it stands. A save holds its sheet until it is answered, and the sheet waits over the first page
where the reader left it. What is typed goes with another account or network (`view::Whose`).

The actions and the question before removal fit their contents. Choosing people or policies keeps the sheet at
one height so the choices stay under the finger as the list changes.
