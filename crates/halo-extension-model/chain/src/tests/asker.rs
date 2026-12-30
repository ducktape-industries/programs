//! What model asks of whoever asked for an answer, where more of it landed, and how the answer ends
//! where that asker has had enough.
use halo_queue::WITHDRAWN;

use super::*;

const HURRIED: &str = "hurried";

/// An asker that has had enough of whatever it hears.
struct Hurried;

impl Program for Hurried {
    const NAME: &'static str = HURRIED;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Hurried: asker_trait));
    type Op = Fake;
    type Query = ();
    type Reply = Answers;

    fn query(ctx: &QueryCtx, (): ()) -> Result<Answers, Error> {
        Caller::query(ctx, ())
    }
}

impl Awaiting for Hurried {
    async fn execute(ctx: Ctx, fake: Fake) -> Result<(), Error> {
        <Caller as Awaiting>::execute(ctx, fake).await
    }
}

impl asker_trait::Asker for Hurried {
    fn enough(_: &QueryCtx, delivery: Delivery) -> Result<bool, Error> {
        Ok(delivery == streamed())
    }

    fn interrupts(_: &QueryCtx, _: Delivery, _: bool) -> Result<bool, Error> {
        Ok(false)
    }
}

fn asked_by(asker: &str) -> MockChain {
    let mut chain = chain();
    chain.seat_awaiting::<Hurried>(HURRIED);
    say(&chain, OWNER_KEY, NODE, "a");
    ask_delivered(&chain, asker, None, streamed());
    chain.at(2, 0);
    chain
}

fn has_enough_at_its_first_event(chain: &MockChain) -> bool {
    let heard = Report::Events(vec![Event {
        id: 1,
        seq: 0,
        data: b"heard".to_vec(),
    }]);
    let answered = node_says(chain, NODE, &on_attempt(chain, 1, heard)).unwrap();
    abi::decode(&answered).unwrap()
}

#[test]
fn whoever_writes_an_answer_is_told_whether_its_asker_has_had_enough() {
    assert!(has_enough_at_its_first_event(&asked_by(HURRIED)));
    assert!(!has_enough_at_its_first_event(&asked_by(HARNESS)));
}

#[test]
fn an_answer_its_asker_had_enough_of_ends_withdrawn_and_what_its_node_read_is_kept() {
    let chain = asked_by(HURRIED);
    assert!(has_enough_at_its_first_event(&chain));
    let rested = Report::Rested {
        evidence: Evidence {
            outcome: Use::Unconfirmed,
            windows: vec![availability::window("five_hour", 400_000, 200)],
            at: chain.env(PROGRAM).time,
        },
    };
    node_says(&chain, NODE, &on_attempt(&chain, 1, rested)).unwrap();
    assert!(assignment(&chain, 1).is_none());
    let [ended] = answers(&chain, HURRIED).try_into().unwrap();
    assert_eq!(ended.unwrap_err().code.as_str(), WITHDRAWN);
    let read = availability::status_row(&chain);
    assert_eq!(read.observations.periods[0].window.used, 400_000);
}
