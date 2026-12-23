//! Live grants: who may publish and subscribe to a room's live tracks
//! through a node. The program that owns the room decides in its own code,
//! where it already decides who is a member, and writes the decision as a
//! row ([`abi::live`]); the node reads the row from blocks and enforces it:
//! a row counts from the block that writes it, not from the op's
//! preconfirmed answer, and an ask made before that block waits for it; a
//! row removed ends what it covered on the next block. An account's own row
//! is the whole of what it may do in the room; the `*` row counts only for
//! an account with no row of its own. No row for an account and no `*`
//! row: the account does nothing in the room.
//!
//! `{account}` in a pattern stands for the number of the account that
//! asks, so one `*` row binds each name to its own publisher: with
//! `publish: ["echo/{account}"]`, account 42 publishes `echo/42` and no
//! one else's. [`Grant::publishes`] and [`Grant::subscribes`] decide a name
//! for an account as the node does, so a program tests what its rows let
//! through.
//!
//! A person's app proves itself to the node it connects to, and that node
//! speaks and hears for them on every other. [`through`] names the nodes
//! that may, in one room: a node the person signed in at elsewhere then does
//! neither for them there. A program that lets people into a private room
//! names none for one asked in, and the node their app names, in the op they
//! sign, as they enter.
//!
//! ```ignore
//! // a program that keeps members, in the op that seats one: the
//! // members of a channel talk live in it
//! program::live::grant(ctx, &channel, Some(account), Grant::all());
//! // a lobby open to everyone who acts on the chain, each publishing under
//! // their own number and hearing all
//! let open = Grant {
//!     publish: vec!["echo/{account}".into()],
//!     subscribe: vec!["*".into()],
//! };
//! program::live::grant(ctx, "lobby", None, open);
//! ```
pub use abi::live::{Grant, MAX_NAMESPACE, MAX_TRACK_NAME, NODES, TABLE, key, nodes_key};

use crate::{AccountNumber, Error, ExecCtx, QueryCtx};

/// Lets `who` (one account, or with `None` every account that acts on the
/// chain) do what `grant` says in `room`; replaces the row it had. An
/// account's own row replaces the `*` row for it, not adds to it: with `*`
/// = `subscribe: ["*"]` and 42's row `publish: ["stage"]`, 42 publishes
/// `stage` and subscribes to nothing.
pub fn grant(ctx: &ExecCtx, room: &str, who: Option<AccountNumber>, grant: Grant) {
    ctx.put(key(room, who), &grant);
}

/// Takes `who`'s row in `room` away: what it covered ends on the next
/// block, unless a `*` row covers it.
pub fn revoke(ctx: &ExecCtx, room: &str, who: Option<AccountNumber>) {
    ctx.delete(key(room, who));
}

/// `account`'s apps speak and hear in `room` through `nodes` (each a node's
/// key) alone, from the next block: through none with an empty list.
/// Replaces what it named before; what the account may do is its grant's.
pub fn through(ctx: &ExecCtx, room: &str, account: AccountNumber, nodes: &[Vec<u8>]) {
    ctx.put(nodes_key(room, account), &nodes.to_vec());
}

/// `account`'s apps speak and hear in `room` through any node they prove
/// themselves to, as with no [`through`] ever sent.
pub fn through_any(ctx: &ExecCtx, room: &str, account: AccountNumber) {
    ctx.delete(nodes_key(room, account));
}

/// The nodes [`through`] named; `None` for any.
pub fn nodes(
    ctx: &QueryCtx,
    room: &str,
    account: AccountNumber,
) -> Result<Option<Vec<Vec<u8>>>, Error> {
    ctx.record(nodes_key(room, account))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MockHost;

    #[test]
    fn a_grant_is_the_row_the_node_reads_and_a_revoke_removes_it() {
        let host = MockHost::default();
        let ctx = host.exec(MockHost::env("echo"));
        grant(&ctx, "lobby", Some(42), Grant::all());
        grant(&ctx, "lobby", None, Grant::default());
        let row: Option<Grant> = ctx.record(b"live/lobby/42").unwrap();
        assert_eq!(row, Some(Grant::all()));
        let open: Option<Grant> = ctx.record(b"live/lobby/*").unwrap();
        assert_eq!(open, Some(Grant::default()));
        revoke(&ctx, "lobby", Some(42));
        assert_eq!(ctx.record::<Grant>(b"live/lobby/42").unwrap(), None);
    }

    #[test]
    fn the_nodes_named_are_the_row_the_node_reads_and_any_takes_it_away() {
        let host = MockHost::default();
        let ctx = host.exec(MockHost::env("echo"));
        assert_eq!(nodes(&ctx, "lobby", 42).unwrap(), None);
        through(&ctx, "lobby", 42, &[vec![7; 32]]);
        let row: Option<Vec<Vec<u8>>> = ctx.record(b"live-nodes/lobby/42").unwrap();
        assert_eq!(row, Some(vec![vec![7; 32]]));
        through(&ctx, "lobby", 42, &[]);
        assert_eq!(nodes(&ctx, "lobby", 42).unwrap(), Some(Vec::new()));
        through_any(&ctx, "lobby", 42);
        assert_eq!(nodes(&ctx, "lobby", 42).unwrap(), None);
    }
}
