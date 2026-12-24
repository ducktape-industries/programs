//! EndReadCustody: the vote or harness's name holder lets blobs go of the reads harness's old
//! bundles name, a page a block, up to the bundle it says and of no other kind.
use super::*;
use blob::contract::{Op as Blobs, Released};

const PAGE: u64 = 2;
const ASKED: &[u8] = b"asked/";

struct Shelf;

impl ::program::Program for Shelf {
    const NAME: &'static str = "blobs";
    type Op = Blobs;
    type Query = ();
    type Reply = Vec<(u64, u64, String)>;

    fn execute(ctx: &::program::ExecCtx, op: Blobs) -> Result<(), ::program::Error> {
        let Blobs::Release { from, to, kind } = op else {
            return Err(::program::invalid("the shelf only lets go"));
        };
        let mut key = ASKED.to_vec();
        key.extend(from.to_be_bytes());
        ctx.put(key, &(from, to, kind));
        let reached = from + PAGE;
        let released = Released {
            released: reached.min(to) - from,
            next: (reached < to).then_some(reached),
        };
        ctx.set_return_data(abi::encode(&released));
        Ok(())
    }

    fn query(ctx: &::program::QueryCtx, _: ()) -> Result<Self::Reply, ::program::Error> {
        let asked = ctx.scan(::program::Range::prefix(ASKED));
        Ok(asked
            .iter()
            .map(|entry| abi::decode(&entry.value).unwrap())
            .collect())
    }
}

fn asked(chain: &MockChain) -> Vec<(u64, u64, String)> {
    chain.query("blobs", &()).unwrap()
}

#[test]
fn old_reads_are_let_go_a_page_a_block_up_to_the_bundle_named() {
    let mut world = world();
    world.chain.seat::<Shelf>("blobs");
    let chain = &world.chain;
    let end = Op::EndReadCustody { from: 1, to: 6 };
    chain.at(3, 0);
    assert!(chain.submit(signed(BO), PROGRAM, &end).is_err());
    assert_eq!(asked(chain), Vec::new());

    let vote = Origin::Program(::program::MockHost::role(abi::role::VALIDATORS));
    chain.submit(vote, PROGRAM, &end).unwrap();
    let read = |from| (from, 6, "read".to_owned());
    assert_eq!(asked(chain), [read(1)]);
    chain.at(5, 0);
    assert_eq!(asked(chain), [read(1), read(3)]);
    chain.at(20, 0);
    assert_eq!(asked(chain), [read(1), read(3), read(5)]);
}

#[test]
fn no_old_read_is_let_go_before_the_frames_that_name_them_hold_them() {
    let mut world = world();
    world.chain.seat::<Shelf>("blobs");
    let chain = &world.chain;
    let run = || chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let walk = crate::transcript::READS_HELD.to_owned();
    store::REACHED.remove(&run(), &walk);
    let end = Op::EndReadCustody { from: 1, to: 6 };
    let vote = || Origin::Program(::program::MockHost::role(abi::role::VALIDATORS));
    let refused = chain.submit(vote(), PROGRAM, &end).unwrap_err();
    assert!(refused.message.contains(&walk), "{}", refused.message);
    assert_eq!(asked(chain), Vec::new());

    moves::walked(run, crate::upgrade::MOVES);
    chain.submit(vote(), PROGRAM, &end).unwrap();
    assert_eq!(asked(chain).len(), 1);
}

#[test]
fn an_agents_own_tool_call_that_harness_relays_lets_nothing_go() {
    use super::schedule::{refused, schemed, turn};
    let mut world = schemed();
    world.chain.seat::<Shelf>("blobs");
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    let end = json!({
        "program": PROGRAM,
        "op": { "end_read_custody": { "from": 1, "to": 6 } },
    });
    turn(&world, 3, &[("c1", "network_call", end)]);
    let why = refused(chain, thread, "c1");
    assert!(why.contains(code::UNAUTHORIZED), "{why}");
    assert_eq!(asked(chain), Vec::new());
}
