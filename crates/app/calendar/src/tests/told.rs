//! What the people of an event have among their notices, and when.
use ::program::implements::Implements;
use notifications_trait::{Report, tells_no_one};
use notifier_trait::Reason;
use store::Item;

use super::*;

const TOLD: Item<Vec<Report>> = Item::new("told");

/// The program that keeps the notices here, as far as it is told of any.
pub(super) struct Notices;

impl Program for Notices {
    const NAME: &'static str = "acme/notices";
    type Op = ();
    type Query = ();
    type Reply = ();
    const IMPLEMENTS: Option<Implements> =
        Some(::program::implements!(Notices: notifications_trait));

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl notifications_trait::Notifications for Notices {
    fn report(ctx: &ExecCtx, reports: Vec<Report>) -> Result<(), Error> {
        let mut told = TOLD.get(ctx)?.unwrap_or_default();
        told.extend(reports);
        TOLD.put(ctx, &told);
        Ok(())
    }

    tells_no_one!();
}

impl World {
    /// Whom the last report concerns, each with why.
    fn told_last(&self) -> Vec<(AccountNumber, String)> {
        let host = self.chain.host(Notices::NAME);
        let ctx = host.query(MockHost::env(Notices::NAME));
        let told = TOLD.get(&ctx).unwrap().unwrap_or_default();
        let relations = told.last().map(|last| last.relations.clone());
        let relations = relations.unwrap_or_default().into_iter();
        let whys = relations.map(|noted| match &noted.reason {
            Reason::Defined(why) => (noted.recipient, why.clone()),
            other => panic!("calendar has words of its own for {other:?}"),
        });
        whys.collect()
    }
}

fn each(people: &[AccountNumber], why: &str) -> Vec<(AccountNumber, String)> {
    let whys = people.iter().map(|person| (*person, why.to_owned()));
    whys.collect()
}

#[test]
fn whoever_is_asked_in_is_told_and_all_who_come_ten_minutes_before() {
    let world = world();
    let people = vec![world.mina, world.jun, world.sora];
    let event = world.makes(Make {
        people,
        ..meeting("Weekly", "2027-02-01 15:00", "2027-02-01 16:00")
    });
    assert_eq!(world.told_last(), each(&[world.jun, world.sora], "invited"));
    world.does(SORA, says_no(event));
    world.at(START + 6 * HOUR - 11 * MINUTE);
    assert_eq!(world.told_last(), each(&[world.jun], "invited"));
    world.at(START + 6 * HOUR - 10 * MINUTE);
    assert_eq!(world.told_last(), each(&[world.mina, world.jun], "begins"));
}

fn says_no(event: EventId) -> Op {
    Op::Answer {
        event,
        time: None,
        answer: Answer::No,
    }
}

#[test]
fn what_is_put_within_ten_minutes_tells_its_people_once() {
    let world = world();
    let people = vec![world.mina, world.jun];
    let event = world.makes(Make {
        people,
        ..meeting("Quick one", "2027-02-01 09:05", "2027-02-01 09:20")
    });
    assert_eq!(world.told_last(), each(&[world.jun], "invited"));
    world.at(START + 5 * MINUTE);
    assert_eq!(world.told_last(), each(&[world.jun], "invited"));
    world.moves(
        event,
        time(1, 1),
        "2027-02-01 09:12",
        Some("2027-02-01 09:30"),
    );
    assert_eq!(world.told_last(), each(&[world.mina, world.jun], "moved"));
    world.at(START + 12 * MINUTE);
    assert_eq!(world.told_last(), each(&[world.mina, world.jun], "moved"));
}
