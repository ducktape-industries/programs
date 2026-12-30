//! A program that reports by the `notifications` trait: its reports number themselves, the role asks it
//! what they read as by the `notifier` trait, and what concerns an account a program acts for is
//! announced.
use ::program::implements::Implements;
use ::program::within::Sealed;
use abi::open::Later;
use subscriptions_trait::{Announced, Hears, Place};

use super::*;

const TELLS: &str = "tells";
const PASSES: &str = "passes";
const ANNOUNCED: Item<Vec<(Vec<String>, Change)>> = Item::new("announced");
const HEARING: Item<(String, ProgramId)> = Item::new("hearing");
const TITLE: Item<String> = Item::new("title");

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Act {
    Report(Vec<Noted>),
    Title(String),
}

struct Tells;

impl Program for Tells {
    const NAME: &'static str = TELLS;
    const IMPLEMENTS: Option<Implements> = Some(::program::implements!(Tells: notifier_trait));
    type Op = Act;
    type Query = ();
    type Reply = ();

    fn execute(ctx: &ExecCtx, op: Act) -> Result<(), Error> {
        match op {
            Act::Title(title) => TITLE.put(ctx, &title),
            Act::Report(relations) => {
                let report = notifications_trait::Report {
                    object: Object::new("task", "t")?,
                    actor: Actor::System,
                    relations,
                };
                notifications_trait::report(ctx, vec![report]);
            }
        }
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl notifier_trait::Notifier for Tells {
    fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Drawn>, Error> {
        let words = TITLE.get(ctx)?.map(|title| Words {
            title,
            body: change.reason.said(),
            link: None,
            filed: None,
            leave: None,
            waits: false,
        });
        Ok(words.map(Drawn::from))
    }

    fn panels(_: &QueryCtx, of: PanelsFor) -> Result<Vec<Panel>, Error> {
        Ok(vec![Panel {
            name: "work".into(),
            title: format!("{} rows for {}", of.rows, of.account),
            room: PanelRoom::Wide,
            count: None,
            rows: Vec::new(),
            link: None,
            titles: Later(Vec::new()),
            about: Later(None),
            progress: Later(None),
            drawn: Later(Vec::new()),
        }])
    }

    fn asks(_: &QueryCtx, of: PanelsFor) -> Result<Vec<PanelRow>, Error> {
        Ok(vec![PanelRow {
            who: Some(of.account),
            text: "Which milk?".into(),
            mark: PanelMark::Due,
            link: None,
            line: Later(String::new()),
            at: Later(None),
            more: Later(0),
            press: Later(None),
            clears: Later(None),
        }])
    }
}

/// Keeps what is announced, and one subscription.
struct Passes;

impl Program for Passes {
    const NAME: &'static str = PASSES;
    const IMPLEMENTS: Option<Implements> =
        Some(::program::implements!(Passes: subscriptions_trait));
    type Op = ();
    type Query = ();
    type Reply = Vec<(Vec<String>, Change)>;

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Self::Reply, Error> {
        Ok(ANNOUNCED.get(ctx)?.unwrap_or_default())
    }
}

impl subscriptions_trait::Subscriptions for Passes {
    fn announce(
        ctx: &ExecCtx,
        announced: Announced,
        readers: Option<Vec<AccountNumber>>,
    ) -> Result<(), Error> {
        let change: Change = abi::decode(&announced.event).unwrap();
        assert_eq!(readers, Some(vec![change.recipient]));
        let mut kept = ANNOUNCED.get(ctx)?.unwrap_or_default();
        kept.push((announced.addresses, change));
        ANNOUNCED.put(ctx, &kept);
        Ok(())
    }

    fn subscribe(ctx: &ExecCtx, at: Place, _: Hears) -> Result<(), Error> {
        if let Place::Address(address) = at {
            HEARING.put(ctx, &(address, ctx.env().sending_program()?));
        }
        Ok(())
    }

    fn unsubscribe(ctx: &ExecCtx, _: Place) -> Result<(), Error> {
        HEARING.remove(ctx);
        Ok(())
    }

    fn is_heard(ctx: &QueryCtx, address: String, by: Option<ProgramId>) -> Result<bool, Error> {
        let hearing = HEARING.get(ctx)?.filter(|(at, _)| *at == address);
        Ok(hearing.is_some_and(|(_, program)| by.is_none_or(|by| by == program)))
    }

    subscriptions_trait::nobody_did_anything!();
}

/// The subscriptions of a network that has yet to take it: it reads no trait.
struct Older;

impl Program for Older {
    const NAME: &'static str = PASSES;
    type Op = ();
    type Query = ();
    type Reply = ();

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

fn by_the_trait() -> MockChain {
    beside::<Passes>()
}

fn beside<P: Program>() -> MockChain {
    let roles = MockHost::roles_with(CARRIER, PUSH);
    let roles = MockHost::roles_and(roles, notifications_trait::NAME, PROGRAM);
    let roles = MockHost::roles_and(roles, subscriptions_trait::NAME, PASSES);
    let mut chain = chain_of(roles);
    chain.seat::<Tells>(TELLS);
    chain.seat::<P>(PASSES);
    chain.register(TELLS, 905);
    chain.register(PASSES, 906);
    scripted(chain)
}

fn act(chain: &MockChain, op: Act) {
    chain.submit(signed(ADA), TELLS, &op).unwrap();
}

fn tells(chain: &MockChain, to: &[AccountNumber]) {
    let owners = to.iter().map(|to| Noted {
        strength: Some(Strength::Alert),
        ..quietly(vec![owner(*to)]).remove(0)
    });
    act(chain, Act::Report(owners.collect()));
}

fn title(chain: &MockChain, seq: u64) -> Option<String> {
    let asked = asked_by(chain, signed(ADA), Query::Worded { seq }).unwrap();
    let Reply::Worded(worded) = asked else {
        panic!("Worded answers words");
    };
    worded.unwrap().words.map(|words| words.title)
}

fn announced(chain: &MockChain) -> Vec<(Vec<String>, AccountNumber)> {
    let kept: Vec<(Vec<String>, Change)> = chain.query(PASSES, &()).unwrap();
    let whom = kept.into_iter();
    whom.map(|(at, change)| (at, change.recipient)).collect()
}

#[test]
fn a_report_that_says_what_stands_already_records_nothing() {
    let chain = by_the_trait();
    let source = || Source {
        program: TELLS.into(),
        object: Object::new("task", "t").unwrap(),
    };
    tells(&chain, &[]);
    assert_eq!(relations(&chain, source()), None);
    for (to, revision, changes) in [
        (&[USER][..], 1, 1),
        (&[USER], 1, 1),
        (&[], 2, 2),
        (&[], 2, 2),
        (&[USER], 3, 3),
    ] {
        tells(&chain, to);
        assert_eq!(relations(&chain, source()).unwrap().revision, revision);
        assert_eq!(every_change(&chain).len(), changes);
    }
}

#[test]
fn a_notice_a_panel_and_what_waits_read_as_the_reporter_says_by_the_trait_whatever_it_registered_before()
 {
    let chain = by_the_trait();
    let from = || Origin::Program(TELLS.into());
    let query = 9;
    let ask = PanelsAsk { query, reply: 9 };
    for registers in [Op::RegisterPanels { ask }, Op::RegisterAsks { ask }] {
        chain.submit(from(), PROGRAM, &registers).unwrap();
    }
    let worded = Op::ReportWorded {
        report: crate::Report {
            object: Object::new("task", "before").unwrap(),
            revision: 1,
            actor: Actor::System,
            relations: quietly(vec![owner(USER)]),
            transfers: Vec::new(),
        },
        ask: WordsAsk { query, reply: 9 },
    };
    chain.submit(from(), PROGRAM, &worded).unwrap();
    let plain = title(&chain, 1);
    tells(&chain, &[USER]);
    assert_eq!(title(&chain, 2), None, "it has nothing to say of it now");
    act(&chain, Act::Title("Buy the milk".into()));
    for seq in [1, 2] {
        assert_eq!(title(&chain, seq).as_deref(), Some("Buy the milk"));
    }
    assert_ne!(plain.as_deref(), Some("Buy the milk"));

    let account = USER;
    let of = PanelsFor { account, rows: 3 };
    let Reply::Panels(panels) = asked_by(&chain, signed(ADA), Query::Panels { of }).unwrap() else {
        panic!("Panels answers panels");
    };
    let shown = panels
        .into_iter()
        .map(|(of, panel)| (of, panel.read().unwrap().title));
    assert_eq!(
        shown.collect::<Vec<_>>(),
        [(TELLS.into(), "3 rows for 1".into())]
    );
    let Reply::Asks(asks) = asked_by(&chain, signed(ADA), Query::Asks { of }).unwrap() else {
        panic!("Asks answers rows");
    };
    let waits = asks
        .into_iter()
        .map(|(of, row)| (of, row.read().unwrap().text));
    assert_eq!(
        waits.collect::<Vec<_>>(),
        [(TELLS.into(), "Which milk?".into())]
    );
}

fn subscribes(chain: &MockChain, program: &str) {
    let seat = ProgramId::from(PROGRAM);
    let asked = subscriptions_trait::Op::Subscribe {
        at: notifications_trait::hears_at(&seat).unwrap().into(),
        hears: Hears::All,
    };
    let sealed = Sealed::of::<subscriptions_trait::Op>(&asked);
    chain
        .submit(Origin::Program(program.into()), PASSES, &sealed)
        .unwrap();
}

#[test]
fn what_concerns_a_scripted_account_is_announced_and_handed_as_registered_until_its_program_hears()
{
    let chain = by_the_trait();
    let seat = ProgramId::from(PROGRAM);
    let at = |account| vec![notifications_trait::heard_at(&seat, account).unwrap()];
    tells(&chain, &[USER, SCRIPTED, UNREGISTERED, SUSPENDED]);
    assert_eq!(announced(&chain), [(at(UNREGISTERED), UNREGISTERED)]);
    assert_eq!(told(&chain, LISTENER), [(SCRIPTED, Kind::Added)]);

    subscribes(&chain, OTHER);
    tells(&chain, &[]);
    let withdrawn = (SCRIPTED, Kind::Withdrawn);
    assert_eq!(
        told(&chain, LISTENER).last(),
        Some(&withdrawn),
        "another program hears"
    );

    subscribes(&chain, LISTENER);
    tells(&chain, &[SCRIPTED]);
    assert_eq!(
        told(&chain, LISTENER).len(),
        2,
        "told once, and not both ways"
    );
    assert_eq!(announced(&chain).last(), Some(&(at(SCRIPTED), SCRIPTED)));
}

#[test]
fn a_registered_program_is_handed_what_concerns_it_beside_a_subscriptions_from_before_the_trait() {
    let chain = beside::<Older>();
    tells(&chain, &[USER, SCRIPTED]);
    assert_eq!(told(&chain, LISTENER), [(SCRIPTED, Kind::Added)]);
}

#[test]
fn work_given_while_the_agents_program_was_handed_changes_is_announced_once_it_hears() {
    let introduces = |chain: &MockChain| {
        let reports = Vec::new();
        let nothing = notifications_trait::Op::Report { reports };
        let sealed = Sealed::of::<notifications_trait::Op>(&nothing);
        chain
            .submit(Origin::Program(LISTENER.into()), PROGRAM, &sealed)
            .unwrap();
    };
    let gives = |chain: &MockChain, to: &[AccountNumber]| {
        let assigned = to.iter().map(|to| Relation {
            reason: Reason::Assignment,
            ..owner(*to)
        });
        act(chain, Act::Report(quietly(assigned.collect())));
    };
    let seat = ProgramId::from(PROGRAM);
    let at = vec![notifications_trait::heard_at(&seat, SCRIPTED).unwrap()];
    let given = vec![(at, SCRIPTED)];

    let chain = by_the_trait();
    gives(&chain, &[SCRIPTED]);
    introduces(&chain);
    assert_eq!(announced(&chain), [], "its program does not hear yet");
    subscribes(&chain, LISTENER);
    introduces(&chain);
    assert_eq!(announced(&chain), given);
    introduces(&chain);
    assert_eq!(announced(&chain), given, "told once");

    let chain = by_the_trait();
    tells(&chain, &[SCRIPTED]);
    subscribes(&chain, LISTENER);
    introduces(&chain);
    assert_eq!(
        announced(&chain),
        [],
        "what is no work was handed over then"
    );

    let chain = by_the_trait();
    gives(&chain, &[SCRIPTED]);
    gives(&chain, &[]);
    subscribes(&chain, LISTENER);
    introduces(&chain);
    let kept: Vec<(Vec<String>, Change)> = chain.query(PASSES, &()).unwrap();
    let kinds: Vec<Kind> = kept.into_iter().map(|(_, change)| change.kind).collect();
    assert_eq!(kinds, [Kind::Withdrawn], "only how it stands at last");
}
