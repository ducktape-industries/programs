# Quickchat requests from a view

Send a question and open its conversation as the same `Ask` from the active account. The reply is a conversation number, not the answer to the question. Choosing the agent and naming the context are the composing view's responsibilities, and so is offering the ask only while quickchat runs (`view::Running`). A refusal reads as `view::design::sentence` says it.

A view keeps an `Asking` where its question belongs (an account, a board) and hands `ask`, `again` and `look` the way to it. `ask` holds the question whole, agent, words and message id, until it is known whether it was posted, so no other words go out under that id. In doubt, `again` sends the held question as it was, and `look` asks whether its message was posted, which a view does when quickchat or the board moves. An id already taken locates the first conversation instead of opening another. `Asking` crosses a view's snapshot as the held question and comes back in doubt; a refused question is let go, with the reason.

`send` and `posted` are the two halves for a caller that keeps the question itself, as Tidy does in the account's settings. A caller that sends the op another way, as the sidebar's notifier does for a question asked in the app's own search, takes it from `op` and hands what came back to `settled`.

Each of them but `op` takes `runs_as`, the id quickchat runs under on this network: `session.runs_as(quickchat_contract::PROGRAM)`, from the session that names the account. A posted message names its quickchat by that id, so under any other the question reads as never posted.
