//! The calling convention between the host and a NOTIFIER: the headless
//! half of a program's view, exported from the view's own module beside the
//! view's five exports, which the host runs once per network, whether or not
//! a pane shows the view. It draws nothing and hears no input: it follows
//! what it names, asks what it asks, and posts what its program decides is
//! a notice. It shares the view's `alloc`, memory and panic import
//! ([`crate::abi`]), and its manifest is the custom section
//! `ducktape.notify.manifest` (`manifest::NOTIFIER_MANIFEST_SECTION`):
//!
//! ```text
//! export notify_init()
//! export notify_tick(ptr: u32, len: u32) -> u64
//! ```
//!
//! `notify_tick` takes a `Vec<`[`Answer`]`>` (the answers and stream items owed to
//! it, in order) and answers a [`Turn`], packed as a view's answer is
//! ([`crate::abi::pack`]), both in the wire's codec ([`crate::encode`]); a
//! notifier built before [`crate::BODIES_LEVEL`] has them in borsh. It links
//! neither the tree nor the events a view's frame carries. There is no
//! snapshot: what a notifier keeps
//! across runs it keeps in its store (`store.set`), and a new deployment
//! starts it again.
//!
//! Code packed before this carries its notifier as a module of its own, the
//! `ducktape.notify` section of the program's code, exporting `alloc`,
//! `init` and a `tick` of this shape, its manifest in
//! `ducktape.view.manifest`. A host reads both, and runs the view module's
//! notifier when that module carries the notifier manifest.
use borsh::{BorshDeserialize, BorshSerialize};
use serde::{Deserialize, Serialize};

use crate::{Error, Request};

/// One answer the host owes a notifier: to request `id`, or one item of
/// the subscription `id` (`done` ends it), as a view's `Event::Response`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Answer {
    pub id: u64,
    #[serde(with = "crate::codec::bin")]
    pub result: Result<Vec<u8>, Error>,
    pub done: bool,
}

/// What one tick of a notifier produced: what it asked, what it stopped
/// waiting on, and whether it ran out of budget with work still ready (a
/// view's `Frame` with no tree).
#[derive(
    Clone, Debug, Default, PartialEq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Turn {
    pub requests: Vec<Request>,
    pub cancels: Vec<u64>,
    pub busy: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_and_its_answers_round_trip() {
        let turn = Turn {
            requests: vec![Request {
                id: 3,
                kind: "notify.post".into(),
                payload: vec![1, 2],
            }],
            cancels: vec![2],
            busy: true,
        };
        let answers = vec![
            Answer {
                id: 3,
                result: Ok(vec![0]),
                done: true,
            },
            Answer {
                id: 4,
                result: Err(Error::new("not_connected", "no node")),
                done: true,
            },
        ];
        assert_eq!(crate::decode(&crate::encode(&turn)), Ok(turn));
        assert_eq!(crate::decode(&crate::encode(&answers)), Ok(answers));
    }
}
