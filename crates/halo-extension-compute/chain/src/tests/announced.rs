//! Each run is announced at its own address as it is asked for, as a computer is handed it and once as
//! it closes: kept, refused, cut, cancelled or ended by a node that said nothing. Until then LinkEnds
//! says that its end is to come.
use ::program::{ExecCtx, ProgramId};
use store::ends::{LinkEnds, WaitEnd as Wake};
use subscriptions_trait::Announced;

use super::*;

const LISTENER: &str = "listener";
const SAID: Item<Vec<Announced>> = Item::new("said");

struct Listener;

impl Program for Listener {
    const NAME: &'static str = LISTENER;
    type Op = ();
    type Query = ();
    type Reply = Vec<Announced>;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Listener: subscriptions_trait));

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<Announced>, Error> {
        Ok(SAID.get(ctx)?.unwrap_or_default())
    }
}

impl subscriptions_trait::Subscriptions for Listener {
    fn announce(
        ctx: &ExecCtx,
        announced: subscriptions_trait::Announced,
        _: Option<Vec<u64>>,
    ) -> Result<(), Error> {
        let mut said = SAID.get(ctx)?.unwrap_or_default();
        said.push(announced);
        SAID.put(ctx, &said);
        Ok(())
    }

    fn subscribe(
        _: &ExecCtx,
        _: subscriptions_trait::Place,
        _: subscriptions_trait::Hears,
    ) -> Result<(), Error> {
        Ok(())
    }

    fn unsubscribe(_: &ExecCtx, _: subscriptions_trait::Place) -> Result<(), Error> {
        Ok(())
    }

    fn is_heard(_: &QueryCtx, _: String, _: Option<ProgramId>) -> Result<bool, Error> {
        Ok(true)
    }

    subscriptions_trait::nobody_did_anything!();
}

fn a_run_handed() -> World {
    let roles = MockHost::roles_with(subscriptions_trait::NAME, LISTENER);
    let mut chain = MockChain::founded(roles);
    chain.seat::<Listener>(LISTENER);
    let world = world_on(chain);
    offered(&world.chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    run(&world.chain, world.agent, &[]);
    world.chain.at(2, 0);
    world
}

fn announced(chain: &MockChain) -> Vec<Announced> {
    chain.query(LISTENER, &()).unwrap()
}

fn kinds(chain: &MockChain) -> Vec<String> {
    let said = announced(chain).into_iter();
    said.map(|said| said.kind).collect()
}

const GOES_ON: [&str; 2] = ["asked", "started"];

fn wake(chain: &MockChain, path: &[&str]) -> Option<Wake> {
    let asked = Query::LinkEnds(LinkEnds {
        paths: vec![path.iter().map(|part| (*part).to_owned()).collect()],
        page: PageRequest::default(),
    });
    let Reply::LinkEnds(mut page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("what ends a wait at {path:?}");
    };
    page.items.remove(0).1.map(|end| end.read().unwrap())
}

fn completes(chain: &MockChain, events: u64) {
    let end = Op::End {
        id: 1,
        events,
        end: End::Complete(stream::end()),
    };
    from_the_node(chain, &end).unwrap();
}

fn keeps_a_failure(chain: &MockChain, events: u64) {
    let kept = KeptFiles {
        outcome: Outcome::Failed,
        exit_code: Some(101),
        line: "exit code 101".into(),
        tail: "1 test failed".into(),
        files: Vec::new(),
        outputs: Vec::new(),
    };
    from_the_node(
        chain,
        &Op::KeptFiles {
            id: 1,
            events,
            kept,
        },
    )
    .unwrap();
}

fn refuses(chain: &MockChain) {
    let why = json!({ "run": 1, "error": "no such toolchain" }).to_string();
    let refused = Event {
        id: 1,
        seq: 0,
        data: stream::event(stream::REFUSED, &why),
    };
    from_the_node(chain, &Op::Events(vec![refused])).unwrap();
    assert_eq!(wake(chain, &["run", "1"]), Some(Wake::Comes));
    completes(chain, 1);
}

fn is_cut(chain: &MockChain) {
    let cut = Op::End {
        id: 1,
        events: 0,
        end: End::Cut("the halo was killed".into()),
    };
    from_the_node(chain, &cut).unwrap();
}

fn closes_once(world: &World, says: &str, kind: &str, asks: bool) {
    let [asked, started] = GOES_ON;
    assert_eq!(kinds(&world.chain), [asked, started, kind], "{says}");
    let said = announced(&world.chain).remove(2);
    let its_own = ducklink::path(PROGRAM, &["run", "1"]).unwrap();
    assert_eq!(said.addresses, [its_own]);
    let begins = format!("run 1 ended on node 070707070707: {says}");
    assert!(said.text.starts_with(&begins), "{}", said.text);
    let flags = (said.settles, said.asks, said.closed);
    assert_eq!(flags, (true, asks, true), "{says}");
    assert_eq!(said.by, Some(world.agent));
    assert!(state(&world.chain, 1).is_none());
    let over = wake(&world.chain, &["run", "1"]);
    assert!(matches!(over, Some(Wake::Came { .. })), "{over:?}");
}

#[test]
fn a_run_is_announced_once_as_it_closes_however_it_ended() {
    type Ends = fn(&World);
    let ends: [(Ends, &str, &str, bool); 5] = [
        (
            |world| keeps_a_failure(&world.chain, 0),
            "exit code 101",
            "ended",
            true,
        ),
        (
            |world| refuses(&world.chain),
            "no such toolchain",
            "errored",
            true,
        ),
        (
            |world| completes(&world.chain, 0),
            "its computer said nothing of how it ended",
            "errored",
            true,
        ),
        (|world| is_cut(&world.chain), "", "errored", true),
        (
            |world| ask(&world.chain, world.agent, Op::Cancel { id: 1 }),
            "run 1 was cancelled",
            "withdrawn",
            false,
        ),
    ];
    for (end, says, kind, asks) in ends {
        let world = a_run_handed();
        assert_eq!(wake(&world.chain, &["run", "1"]), Some(Wake::Comes));
        assert_eq!(kinds(&world.chain), GOES_ON);
        end(&world);
        closes_once(&world, says, kind, asks);
    }
}

#[test]
fn a_run_whose_last_events_are_still_to_come_is_announced_as_they_do() {
    let world = a_run_handed();
    keeps_a_failure(&world.chain, 1);
    assert_eq!(wake(&world.chain, &["run", "1"]), Some(Wake::Comes));
    assert_eq!(kinds(&world.chain), GOES_ON);
    from_the_node(&world.chain, &Op::Events(vec![beat(1, 0)])).unwrap();
    closes_once(&world, "exit code 101", "ended", true);
}

#[test]
fn nothing_ends_a_wait_at_a_path_compute_never_announces_at() {
    let world = a_run_handed();
    let never: [&[&str]; 6] = [
        &[],
        &["run"],
        &["1"],
        &["run", "01"],
        &["run", "2"],
        &["run", "1", "log"],
    ];
    for path in never {
        assert_eq!(wake(&world.chain, path), None, "{path:?}");
    }
}
