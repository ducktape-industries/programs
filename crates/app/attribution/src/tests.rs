//! attribution on a `MockChain`: a program reporting its own objects, and each change handed
//! only to the registered program its recipient's script calls.
use ::program::{Error, ExecCtx, MockChain, Origin, Program, QueryCtx, Reply as Wanted, code};
use borsh::{BorshDeserialize, BorshSerialize};
use identity_contract::mock::Profiles as _;
use identity_contract::{Category, Kind as Account, Profile, Script, Standing};
use notifications_contract::tables;
use store::Item;

use crate::*;

mod panels;
mod words;

const ADA: &[u8] = b"ada-key";
const REPORTER: &str = "reporter";
const LISTENER: &str = "listener";
const OTHER: &str = "other";

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Report {
    Send(Op),
}

struct Reporter;

impl Program for Reporter {
    const NAME: &'static str = REPORTER;
    type Op = Report;
    type Query = ();
    type Reply = ();

    fn execute(ctx: &ExecCtx, op: Report) -> Result<(), Error> {
        let Report::Send(op) = op;
        ctx.emit(PROGRAM, &op, Wanted::None);
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Listen {
    Register,
    Told(Box<Change>),
    Refuse,
}

const TOLD: Item<Vec<Change>> = Item::new("told");
const REFUSING: Item<bool> = Item::new("refusing");

struct Listener;

impl Program for Listener {
    const NAME: &'static str = LISTENER;
    type Op = Listen;
    type Query = ();
    type Reply = Vec<Change>;

    fn execute(ctx: &ExecCtx, op: Listen) -> Result<(), Error> {
        match op {
            Listen::Register => {
                let deliver = vec![1];
                ctx.emit(PROGRAM, &Op::Register { deliver }, Wanted::None);
                Ok(())
            }
            Listen::Told(change) => {
                ctx.sent_by(PROGRAM)?;
                if REFUSING.get(ctx)?.unwrap_or(false) {
                    return Err(::program::invalid("not now"));
                }
                let mut told = TOLD.get(ctx)?.unwrap_or_default();
                told.push(*change);
                TOLD.put(ctx, &told);
                Ok(())
            }
            Listen::Refuse => {
                REFUSING.put(ctx, &true);
                Ok(())
            }
        }
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<Change>, Error> {
        Ok(TOLD.get(ctx)?.unwrap_or_default())
    }
}

fn chain() -> MockChain {
    let mut chain = MockChain::default();
    chain.seat::<Attribution>(PROGRAM);
    chain.seat::<Reporter>(REPORTER);
    chain.seat::<Listener>(LISTENER);
    chain.seat::<Listener>(OTHER);
    for (program, number) in [
        (PROGRAM, 900),
        (REPORTER, 902),
        (LISTENER, 903),
        (OTHER, 904),
    ] {
        chain.register(program, number);
    }
    chain.hold(ADA.to_vec(), 1);
    identity_contract::mock::answer_identity(&chain);
    chain
}

fn signed(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

fn source(id: &str) -> Source {
    Source {
        program: REPORTER.into(),
        object: Object::new("task", id).unwrap(),
    }
}

fn relations(chain: &MockChain, source: Source) -> Option<Relations> {
    let Reply::Relations(relations) = chain.query(PROGRAM, &Query::Relations { source }).unwrap()
    else {
        panic!()
    };
    relations
}

fn changes_to(chain: &MockChain, recipient: AccountNumber) -> Vec<(String, Reason, Kind)> {
    let asked = Query::ChangesTo {
        recipient,
        page: PageRequest::default(),
    };
    let Reply::Changes(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    page.items
        .into_iter()
        .map(|change| {
            (
                change.source.object.id().to_owned(),
                change.reason,
                change.kind,
            )
        })
        .collect()
}

fn changes_to_after(
    chain: &MockChain,
    recipient: AccountNumber,
    after: u64,
    page: PageRequest,
) -> PageResponse<Change> {
    let asked = Query::ChangesToAfter {
        recipient,
        after,
        page,
    };
    let Reply::Changes(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    page
}

fn kinds(page: &PageResponse<Change>) -> Vec<(String, Kind)> {
    (page.items.iter())
        .map(|change| (change.source.object.id().to_owned(), change.kind.clone()))
        .collect()
}

#[test]
fn changes_after_a_seq_resume_past_it_withdrawals_included() {
    let chain = chain();
    report(&chain, update("t", 1, vec![owner(1)], Vec::new())).unwrap();
    let first = changes_to_after(&chain, 1, 0, PageRequest::default());
    let [added] = first.items.as_slice() else {
        panic!("{:?}", first.items)
    };
    assert_eq!(added.kind, Kind::Added);

    report(&chain, update("t", 2, Vec::new(), Vec::new())).unwrap();
    report(&chain, update("u", 1, vec![owner(1)], Vec::new())).unwrap();
    let after = changes_to_after(&chain, 1, added.seq, PageRequest::first(1));
    assert_eq!(kinds(&after), [("t".to_string(), Kind::Withdrawn)]);
    let rest = changes_to_after(&chain, 1, added.seq, PageRequest::resume(after.next, 1));
    assert_eq!(kinds(&rest), [("u".to_string(), Kind::Added)]);
    assert_eq!(rest.next, None);
    assert!(
        changes_to_after(&chain, 2, 0, PageRequest::default())
            .items
            .is_empty()
    );
}

fn change_at(chain: &MockChain, seq: u64) -> Option<Change> {
    let Reply::Change(change) = chain.query(PROGRAM, &Query::Change { seq }).unwrap() else {
        panic!()
    };
    change
}

fn update(id: &str, revision: u64, relations: Vec<Relation>, transfers: Vec<Transfer>) -> Op {
    Op::Report(crate::Report {
        object: Object::new("task", id).unwrap(),
        revision,
        actor: Actor::System,
        relations: quietly(relations),
        transfers,
    })
}

fn quietly(relations: Vec<Relation>) -> Vec<Noted> {
    let quiet = |relation: Relation| Noted {
        recipient: relation.recipient,
        reason: relation.reason,
        detail: relation.detail,
        strength: Some(Strength::Quiet),
    };
    relations.into_iter().map(quiet).collect()
}

fn owner(recipient: AccountNumber) -> Relation {
    Relation {
        recipient,
        reason: Reason::Ownership,
        detail: b"since today".to_vec(),
    }
}

fn report(chain: &MockChain, op: Op) -> Result<Vec<u8>, Error> {
    chain.submit(signed(ADA), REPORTER, &Report::Send(op))
}

#[test]
fn a_program_reports_only_its_own_objects_and_only_forward() {
    let chain = chain();
    let signed_by_hand = chain.submit(
        signed(ADA),
        PROGRAM,
        &update("t", 1, Vec::new(), Vec::new()),
    );
    assert_eq!(signed_by_hand.unwrap_err().code, code::UNAUTHORIZED);

    report(&chain, update("t", 5, vec![owner(1)], Vec::new())).unwrap();
    assert_eq!(
        relations(&chain, source("t")).unwrap().relations,
        [owner(1)]
    );
    let again = report(&chain, update("t", 5, Vec::new(), Vec::new()));
    assert_eq!(again.unwrap_err().code, code::STALE);

    let unmatched = Transfer {
        reason: Reason::Ownership,
        from: 1,
        to: 3,
    };
    let refused = report(&chain, update("t", 6, vec![owner(2)], vec![unmatched]));
    assert_eq!(refused.unwrap_err().code, code::INVALID_INPUT);
    let handed = Transfer {
        reason: Reason::Ownership,
        from: 1,
        to: 2,
    };
    report(&chain, update("t", 6, vec![owner(2)], vec![handed])).unwrap();
    assert_eq!(
        changes_to(&chain, 1),
        [
            ("t".into(), Reason::Ownership, Kind::Added),
            (
                "t".into(),
                Reason::Ownership,
                Kind::TransferredOut { to: 2 }
            )
        ]
    );
    assert_eq!(
        changes_to(&chain, 2),
        [(
            "t".into(),
            Reason::Ownership,
            Kind::TransferredIn { from: 1 }
        )]
    );

    for bad in [
        update("u", 1, vec![owner(0)], Vec::new()),
        update("u", 1, vec![owner(1), owner(1)], Vec::new()),
        update(
            "u",
            1,
            vec![Relation {
                recipient: 1,
                reason: Reason::Defined(String::new()),
                detail: Vec::new(),
            }],
            Vec::new(),
        ),
    ] {
        assert_eq!(report(&chain, bad).unwrap_err().code, code::INVALID_INPUT);
    }
}

fn told(chain: &MockChain, program: &str) -> Vec<(AccountNumber, Kind)> {
    let told: Vec<Change> = chain.query(program, &()).unwrap();
    told.into_iter()
        .map(|change| (change.recipient, change.kind))
        .collect()
}

const USER: AccountNumber = 1;
const SCRIPTED: AccountNumber = 2;
const UNREGISTERED: AccountNumber = 3;
const SUSPENDED: AccountNumber = 4;

fn program_account(number: AccountNumber, calls: &str, standing: Standing) -> Profile {
    Profile {
        number,
        name: format!("agent {number}"),
        kind: Account::Program {
            manager: USER,
            category: Category::Agent,
            standing,
            script: Some(Script {
                calls: calls.into(),
                config: "/shared/agent.md".into(),
            }),
        },
    }
}

fn scripted_chain() -> MockChain {
    let chain = chain();
    chain.profile(Profile {
        number: USER,
        name: "Ada".into(),
        kind: Account::User,
    });
    chain.profile(program_account(SCRIPTED, LISTENER, Standing::Active));
    chain.profile(program_account(UNREGISTERED, "nobody", Standing::Active));
    chain.profile(program_account(SUSPENDED, LISTENER, Standing::Suspended));
    for program in [LISTENER, OTHER] {
        chain
            .submit(signed(ADA), program, &Listen::Register)
            .unwrap();
    }
    chain
}

#[test]
fn a_renamed_programs_objects_answer_under_its_new_id_and_move_on_their_next_report() {
    let mut chain = chain();
    report(&chain, update("t1", 1, vec![owner(1)], Vec::new())).unwrap();
    chain.seat::<Reporter>("o/reporter");
    chain.register("o/reporter", 905);
    chain.rename(REPORTER, "o/reporter").unwrap();
    let moved = |id: &str| Source {
        program: "o/reporter".into(),
        ..source(id)
    };
    let held = relations(&chain, moved("t1")).unwrap();
    assert_eq!((held.source, held.revision), (moved("t1"), 1));
    let send = |op| chain.submit(signed(ADA), "o/reporter", &Report::Send(op));
    assert!(send(update("t1", 1, vec![owner(1)], Vec::new())).is_err());
    send(update("t1", 2, vec![owner(1)], Vec::new())).unwrap();
    assert_eq!(relations(&chain, source("t1")), None, "it moved");
    assert_eq!(relations(&chain, moved("t1")).unwrap().revision, 2);
    let asked = Query::ChangesOf {
        source: moved("t1"),
        page: PageRequest::default(),
    };
    let Reply::Changes(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    assert_eq!(page.items.len(), 1, "its change moved with it");
}

#[test]
fn a_program_registers_itself_only() {
    let chain = scripted_chain();
    let Reply::Registered(registered) = chain.query(PROGRAM, &Query::Registered).unwrap() else {
        panic!()
    };
    assert_eq!(registered, [LISTENER.to_owned(), OTHER.to_owned()]);
    let by_hand = chain.submit(signed(ADA), PROGRAM, &Op::Register { deliver: vec![1] });
    assert_eq!(by_hand.unwrap_err().code, code::UNAUTHORIZED);
}

#[test]
fn a_change_about_a_scripted_account_reaches_only_the_program_its_script_calls() {
    let chain = scripted_chain();
    report(&chain, update("t", 1, vec![owner(SCRIPTED)], Vec::new())).unwrap();
    assert_eq!(told(&chain, LISTENER), [(SCRIPTED, Kind::Added)]);
    assert_eq!(told(&chain, OTHER), []);
    let forged = Listen::Told(Box::new(
        chain.query::<_, Vec<Change>>(LISTENER, &()).unwrap()[0].clone(),
    ));
    assert_eq!(
        chain
            .submit(signed(ADA), LISTENER, &forged)
            .unwrap_err()
            .code,
        code::UNAUTHORIZED
    );
}

#[test]
fn a_users_change_and_an_unregistered_or_suspended_scripts_change_reach_no_program() {
    let chain = scripted_chain();
    let recipients = vec![owner(USER), owner(UNREGISTERED), owner(SUSPENDED)];
    report(&chain, update("t", 1, recipients, Vec::new())).unwrap();
    assert_eq!(told(&chain, LISTENER), []);
    assert_eq!(told(&chain, OTHER), []);
    let recorded: Vec<AccountNumber> = [USER, UNREGISTERED, SUSPENDED]
        .into_iter()
        .filter(|recipient| {
            changes_to(&chain, *recipient) == [("t".into(), Reason::Ownership, Kind::Added)]
        })
        .collect();
    assert_eq!(recorded, [USER, UNREGISTERED, SUSPENDED]);
}

#[test]
fn a_refusal_by_the_program_handed_a_change_changes_nothing() {
    let chain = scripted_chain();
    chain
        .submit(signed(ADA), LISTENER, &Listen::Refuse)
        .unwrap();
    report(&chain, update("t", 1, vec![owner(SCRIPTED)], Vec::new())).unwrap();
    assert_eq!(told(&chain, LISTENER), []);
    assert_eq!(
        relations(&chain, source("t")).unwrap().relations,
        [owner(SCRIPTED)]
    );
    assert_eq!(
        changes_to(&chain, SCRIPTED),
        [("t".into(), Reason::Ownership, Kind::Added)]
    );
}

#[test]
fn a_change_reads_back_by_its_seq() {
    let chain = chain();
    report(&chain, update("t", 1, vec![owner(1), owner(2)], Vec::new())).unwrap();
    let second = change_at(&chain, 2).unwrap();
    let read = (
        second.seq,
        second.recipient,
        second.source.object.id().to_owned(),
    );
    assert_eq!(read, (2, 2, "t".to_owned()));
    assert_eq!(second.kind, Kind::Added);
    assert_eq!(change_at(&chain, 3), None);
}

#[test]
fn migrate_moves_a_renamed_programs_objects_their_changes_and_its_registration() {
    let mut chain = scripted_chain();
    report(&chain, update("t", 1, vec![owner(SCRIPTED)], Vec::new())).unwrap();
    report(&chain, update("u", 1, vec![owner(USER)], Vec::new())).unwrap();
    chain.seat::<Reporter>("o/reporter");
    chain.register("o/reporter", 905);
    chain.seat::<programs_contract::mock::Renamer>("programs");
    let renames: Vec<(ProgramId, ProgramId)> = [(REPORTER, "o/reporter"), (LISTENER, "o/listener")]
        .into_iter()
        .map(|(from, to)| (from.to_owned(), to.to_owned()))
        .collect();
    chain.submit(signed(ADA), "programs", &renames).unwrap();
    let since = Report::Send(update("t", 1, vec![owner(USER)], Vec::new()));
    chain.submit(signed(ADA), "o/reporter", &since).unwrap();
    let migrate = |rows: Rows| {
        let op = Op::Migrate { height: 0, rows };
        chain.submit(signed(ADA), PROGRAM, &op).unwrap();
    };
    let at = |program: &str, id: &str| Source {
        program: program.into(),
        object: Object::new("task", id).unwrap(),
    };
    let key = |id: &str| Some((REPORTER.to_owned(), "task".to_owned(), id.to_owned()));
    migrate(Rows::Objects {
        first: key("u"),
        last: key("u"),
    });
    assert_eq!(relations(&chain, at(REPORTER, "u")), None, "u moved");
    let moved = relations(&chain, at("o/reporter", "u")).unwrap();
    assert_eq!(moved.source, at("o/reporter", "u"));
    assert_eq!(moved.relations, [owner(USER)]);
    assert!(
        relations(&chain, at(REPORTER, "t")).is_some(),
        "t is outside the range"
    );
    let objects = || Rows::Objects {
        first: None,
        last: None,
    };
    migrate(objects());
    assert_eq!(relations(&chain, at(REPORTER, "t")), None);
    assert_eq!(
        relations(&chain, at("o/reporter", "t")).unwrap().relations,
        [owner(USER)],
        "the object reported under the new id since is kept"
    );
    let of = || Rows::Of {
        first: None,
        last: None,
    };
    migrate(of());
    let changes_of = |source: Source| -> Vec<(u64, ProgramId)> {
        let asked = Query::ChangesOf {
            source,
            page: PageRequest::default(),
        };
        let Reply::Changes(page) = chain.query(PROGRAM, &asked).unwrap() else {
            panic!()
        };
        page.items
            .into_iter()
            .map(|change| (change.seq, change.source.program))
            .collect()
    };
    assert_eq!(
        changes_of(at("o/reporter", "t")),
        [(1, REPORTER.to_owned()), (3, "o/reporter".to_owned())],
        "each change keeps the id it was recorded with"
    );
    assert_eq!(changes_of(at(REPORTER, "t")), []);
    let registered = || Rows::Registered {
        first: None,
        last: None,
    };
    migrate(registered());
    let Reply::Registered(listed) = chain.query(PROGRAM, &Query::Registered).unwrap() else {
        panic!()
    };
    assert_eq!(listed, ["o/listener".to_owned(), OTHER.to_owned()]);
    let before = chain.host(PROGRAM).borrow().state.clone();
    for rows in [objects(), of(), registered()] {
        migrate(rows);
    }
    assert_eq!(
        chain.host(PROGRAM).borrow().state,
        before,
        "a second run writes nothing"
    );
}

fn live_to(chain: &MockChain, recipient: AccountNumber) -> Vec<(String, Reason, Kind)> {
    let asked = Query::LiveTo {
        recipient,
        page: PageRequest::default(),
    };
    let Reply::Changes(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    page.items
        .into_iter()
        .map(|change| {
            (
                change.source.object.id().to_owned(),
                change.reason,
                change.kind,
            )
        })
        .collect()
}

#[test]
fn an_account_holds_each_relation_newest_first_until_it_is_withdrawn_or_handed_on() {
    let chain = chain();
    report(&chain, update("t", 1, vec![owner(1)], Vec::new())).unwrap();
    report(&chain, update("u", 1, vec![owner(1)], Vec::new())).unwrap();
    assert_eq!(
        live_to(&chain, 1),
        [
            ("u".into(), Reason::Ownership, Kind::Added),
            ("t".into(), Reason::Ownership, Kind::Added)
        ]
    );
    report(&chain, update("t", 2, Vec::new(), Vec::new())).unwrap();
    assert_eq!(
        live_to(&chain, 1),
        [("u".into(), Reason::Ownership, Kind::Added)]
    );
    let handed = Transfer {
        reason: Reason::Ownership,
        from: 1,
        to: 2,
    };
    report(&chain, update("u", 2, vec![owner(2)], vec![handed])).unwrap();
    assert!(live_to(&chain, 1).is_empty());
    assert_eq!(
        live_to(&chain, 2),
        [(
            "u".into(),
            Reason::Ownership,
            Kind::TransferredIn { from: 1 }
        )]
    );
    report(&chain, update("t", 3, vec![owner(1)], Vec::new())).unwrap();
    assert_eq!(
        live_to(&chain, 1),
        [("t".into(), Reason::Ownership, Kind::Added)],
        "added again, it holds from its new change"
    );
}

#[test]
fn index_lists_the_relations_reported_before_attribution_kept_them_by_account() {
    let chain = chain();
    report(&chain, update("t", 1, vec![owner(1)], Vec::new())).unwrap();
    report(&chain, update("u", 1, vec![owner(1), owner(2)], Vec::new())).unwrap();
    report(&chain, update("v", 1, vec![owner(1)], Vec::new())).unwrap();
    report(&chain, update("v", 2, Vec::new(), Vec::new())).unwrap();
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    for held in crate::state::LIVE
        .scan(&ctx, crate::state::LIVE.prefix_of(&()))
        .unwrap()
    {
        crate::state::LIVE.remove(&ctx, &held);
    }
    assert!(
        live_to(&chain, 1).is_empty(),
        "as before the rows were kept"
    );

    let index = || {
        let out = chain
            .submit(signed(ADA), PROGRAM, &Op::Index { limit: 1 })
            .unwrap();
        ::program::abi::decode::<bool>(&out).unwrap()
    };
    while !index() {}
    assert_eq!(
        live_to(&chain, 1),
        [
            ("u".into(), Reason::Ownership, Kind::Added),
            ("t".into(), Reason::Ownership, Kind::Added)
        ]
    );
    assert_eq!(
        live_to(&chain, 2),
        [("u".into(), Reason::Ownership, Kind::Added)]
    );
    assert!(index(), "a walk that ended answers done");
    let refused = chain.submit(signed(ADA), PROGRAM, &Op::Index { limit: 0 });
    assert_eq!(refused.unwrap_err().code, code::INVALID_INPUT);
}

fn noted(recipient: AccountNumber, strength: Option<Strength>) -> Noted {
    Noted {
        recipient,
        reason: Reason::Mention,
        detail: Vec::new(),
        strength,
    }
}

fn telling(id: &str, revision: u64, actor: Actor, relations: Vec<Noted>) -> crate::Report {
    crate::Report {
        object: Object::new("task", id).unwrap(),
        revision,
        actor,
        relations,
        transfers: Vec::new(),
    }
}

fn tell(chain: &MockChain, told: crate::Report) {
    report(chain, Op::Report(told)).unwrap();
}

fn notices_after(chain: &MockChain, recipient: AccountNumber, after: u64) -> Vec<Notice> {
    let asked = Query::Notices {
        recipient,
        after,
        page: PageRequest::default(),
    };
    let Reply::Notices(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    page.items
}

fn told_at(notices: &[Notice]) -> Vec<(String, Kind, Strength)> {
    (notices.iter())
        .map(|notice| {
            let change = &notice.change;
            (
                change.source.object.id().to_owned(),
                change.kind.clone(),
                notice.strength,
            )
        })
        .collect()
}

fn notices(chain: &MockChain, recipient: AccountNumber) -> Vec<(String, Kind, Strength)> {
    told_at(&notices_after(chain, recipient, 0))
}

fn live_notices(chain: &MockChain, recipient: AccountNumber) -> Vec<(String, Kind, Strength)> {
    let asked = Query::LiveNotices {
        recipient,
        page: PageRequest::default(),
    };
    let Reply::Notices(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    told_at(&page.items)
}

fn at(id: &str, kind: Kind, strength: Strength) -> (String, Kind, Strength) {
    (id.to_string(), kind, strength)
}

#[test]
fn an_account_that_blocks_the_actor_keeps_its_relation_and_is_told_nothing_of_it() {
    let chain = scripted_chain();
    let actor = 9;
    chain.block(USER, actor);
    chain.block(SCRIPTED, actor);
    let alerted = |recipient| noted(recipient, Some(Strength::Alert));
    let relations = vec![alerted(USER), alerted(SCRIPTED), alerted(UNREGISTERED)];
    tell(&chain, telling("t", 1, Actor::Account(actor), relations));
    assert_eq!(relations_held(&chain, "t"), [USER, SCRIPTED, UNREGISTERED]);
    assert!(notices(&chain, USER).is_empty());
    assert!(notices(&chain, SCRIPTED).is_empty());
    assert_eq!(told(&chain, LISTENER), []);
    assert_eq!(
        notices(&chain, UNREGISTERED),
        [at("t", Kind::Added, Strength::Alert)]
    );
    let by_another = vec![alerted(USER)];
    tell(&chain, telling("u", 1, Actor::Account(8), by_another));
    assert_eq!(
        notices(&chain, USER),
        [at("u", Kind::Added, Strength::Alert)]
    );
}

fn relations_held(chain: &MockChain, id: &str) -> Vec<AccountNumber> {
    let held = relations(chain, source(id)).unwrap();
    held.relations.iter().map(|held| held.recipient).collect()
}

#[test]
fn a_report_tells_each_account_at_the_strength_it_names_and_no_one_of_a_relation_with_none() {
    let chain = chain();
    let relations = vec![noted(1, Some(Strength::Alert)), noted(2, None)];
    tell(&chain, telling("t", 1, Actor::System, relations));
    let alerted = [at("t", Kind::Added, Strength::Alert)];
    assert_eq!(notices(&chain, 1), alerted);
    assert_eq!(live_notices(&chain, 1), alerted);
    assert!(notices(&chain, 2).is_empty());
    assert!(live_notices(&chain, 2).is_empty());
    assert_eq!(
        changes_to(&chain, 2),
        [("t".into(), Reason::Mention, Kind::Added)],
        "a relation with no strength is recorded all the same"
    );

    report(&chain, update("u", 1, vec![owner(1)], Vec::new())).unwrap();
    assert_eq!(
        notices(&chain, 1),
        [
            at("t", Kind::Added, Strength::Alert),
            at("u", Kind::Added, Strength::Quiet)
        ],
        "a quiet relation is a notice too"
    );
    assert_eq!(
        live_notices(&chain, 1),
        [
            at("u", Kind::Added, Strength::Quiet),
            at("t", Kind::Added, Strength::Alert)
        ],
        "newest first"
    );
}

#[test]
fn an_account_is_not_told_what_it_did_itself() {
    let chain = chain();
    let relations = vec![
        noted(1, Some(Strength::Alert)),
        noted(2, Some(Strength::Alert)),
    ];
    tell(&chain, telling("t", 1, Actor::Account(1), relations));
    assert!(notices(&chain, 1).is_empty());
    assert!(live_notices(&chain, 1).is_empty());
    let alerted = at("t", Kind::Added, Strength::Alert);
    assert_eq!(notices(&chain, 2), [alerted]);

    tell(&chain, telling("t", 2, Actor::Account(2), Vec::new()));
    assert!(
        notices(&chain, 1).is_empty(),
        "what was no notice ends as none"
    );
    assert_eq!(
        notices(&chain, 2),
        [
            at("t", Kind::Added, Strength::Alert),
            at("t", Kind::Withdrawn, Strength::Alert)
        ],
        "a notice ends as one, whoever withdraws it"
    );
}

#[test]
fn a_withdrawal_is_told_at_the_strength_its_relation_was_added_with() {
    let chain = chain();
    let relations = vec![noted(1, Some(Strength::Ring)), noted(2, None)];
    tell(&chain, telling("t", 1, Actor::System, relations));
    let rung = notices_after(&chain, 1, 0);
    let [ring] = rung.as_slice() else {
        panic!("{rung:?}")
    };
    assert_eq!(ring.strength, Strength::Ring);

    tell(&chain, telling("t", 2, Actor::Account(1), Vec::new()));
    assert_eq!(
        told_at(&notices_after(&chain, 1, ring.change.seq)),
        [at("t", Kind::Withdrawn, Strength::Ring)],
        "answered on one device, the ring comes down on every other"
    );
    assert!(live_notices(&chain, 1).is_empty());
    assert!(
        notices(&chain, 2).is_empty(),
        "what was no notice ends as none"
    );
}

fn asked_by(chain: &MockChain, origin: Origin, query: Query) -> Result<Reply, Error> {
    chain.query_as(origin, PROGRAM, &query)
}

#[test]
fn notices_are_answered_to_their_account_its_program_and_the_chain_alone() {
    let chain = chain();
    let relations = vec![
        noted(1, Some(Strength::Alert)),
        noted(903, Some(Strength::Alert)),
    ];
    tell(&chain, telling("t", 1, Actor::System, relations));
    let asked = |origin: Origin, query: Query| asked_by(&chain, origin, query);
    let after = |recipient| Query::Notices {
        recipient,
        after: 0,
        page: PageRequest::default(),
    };
    let held = |recipient| Query::LiveNotices {
        recipient,
        page: PageRequest::default(),
    };
    let program = |name: &str| Origin::Program(name.into());

    assert!(asked(signed(ADA), after(1)).is_ok());
    assert!(asked(signed(ADA), held(1)).is_ok());
    assert!(asked(program(LISTENER), after(903)).is_ok());
    assert!(asked(program(LISTENER), held(903)).is_ok());
    for (origin, query) in [
        (signed(ADA), after(903)),
        (signed(ADA), held(903)),
        (signed(b"a key of no account"), after(1)),
        (program(LISTENER), after(1)),
        (program(REPORTER), held(1)),
    ] {
        let refused = asked(origin, query);
        assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
    }

    let told = notices_after(&chain, 1, 0);
    let [notice] = told.as_slice() else {
        panic!("{told:?}")
    };
    let seq = notice.change.seq;
    let one = Reply::Notice(Some(notice.clone()));
    let own = asked(signed(ADA), Query::Notice { seq });
    assert_eq!(own.unwrap(), one);
    assert_eq!(
        asked(program(REPORTER), Query::Notice { seq }).unwrap(),
        one,
        "the program whose object it is about"
    );
    for origin in [
        signed(b"a key of no account"),
        program(LISTENER),
        program(OTHER),
    ] {
        let refused = asked(origin, Query::Notice { seq });
        assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
    }
    let none = asked(program(OTHER), Query::Notice { seq: seq + 9 });
    assert_eq!(none.unwrap(), Reply::Notice(None));
}

#[test]
fn index_notices_tells_quietly_of_the_changes_recorded_before_notices_were_kept() {
    let chain = chain();
    report(&chain, update("t", 1, vec![owner(1)], Vec::new())).unwrap();
    report(&chain, update("u", 1, vec![owner(1), owner(2)], Vec::new())).unwrap();
    report(&chain, update("u", 2, vec![owner(1)], Vec::new())).unwrap();
    let by_its_holder = Op::Report(crate::Report {
        object: Object::new("task", "v").unwrap(),
        revision: 1,
        actor: Actor::Account(1),
        relations: quietly(vec![owner(1)]),
        transfers: Vec::new(),
    });
    report(&chain, by_its_holder).unwrap();
    let recorded = 5;
    assert!(change_at(&chain, recorded).is_some());
    assert!(change_at(&chain, recorded + 1).is_none());

    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    for (told, _) in notifications_contract::tables::NOTICES.all(&ctx).unwrap() {
        notifications_contract::tables::NOTICES.remove(&ctx, &told);
    }
    for held in crate::state::LIVE_NOTICES.all(&ctx).unwrap() {
        crate::state::LIVE_NOTICES.remove(&ctx, &held);
    }
    crate::state::NOTICES_SINCE.put(&ctx, &(recorded + 1));
    assert!(
        notices(&chain, 1).is_empty(),
        "as it was before notices were kept"
    );

    report(&chain, update("t", 2, Vec::new(), Vec::new())).unwrap();
    assert_eq!(
        notices(&chain, 1),
        [at("t", Kind::Withdrawn, Strength::Quiet)],
        "a relation older than the notices ends quietly before the walk reaches it"
    );

    let index = || {
        let out = chain
            .submit(signed(ADA), PROGRAM, &Op::IndexNotices { limit: 1 })
            .unwrap();
        ::program::abi::decode::<bool>(&out).unwrap()
    };
    while !index() {}
    assert_eq!(
        notices(&chain, 1),
        [
            at("t", Kind::Added, Strength::Quiet),
            at("u", Kind::Added, Strength::Quiet),
            at("t", Kind::Withdrawn, Strength::Quiet)
        ],
        "its own act stays out"
    );
    assert_eq!(
        notices(&chain, 2),
        [
            at("u", Kind::Added, Strength::Quiet),
            at("u", Kind::Withdrawn, Strength::Quiet)
        ]
    );
    assert_eq!(
        live_notices(&chain, 1),
        [at("u", Kind::Added, Strength::Quiet)],
        "only what still stands"
    );
    assert!(live_notices(&chain, 2).is_empty());
    assert!(index(), "a walk that ended answers done");
    let refused = chain.submit(signed(ADA), PROGRAM, &Op::IndexNotices { limit: 0 });
    assert_eq!(refused.unwrap_err().code, code::INVALID_INPUT);
}

#[test]
fn an_account_records_how_far_it_received_its_notices_forward_only_and_reads_it_alone() {
    let chain = chain();
    let alert = || vec![noted(1, Some(Strength::Alert))];
    tell(&chain, telling("t", 1, Actor::System, alert()));
    tell(&chain, telling("u", 1, Actor::System, alert()));
    let Reply::Head(newest) = chain.query(PROGRAM, &Query::Head).unwrap() else {
        panic!()
    };
    let receive = |through| chain.submit(signed(ADA), PROGRAM, &Op::Received { through });
    let read = |origin| asked_by(&chain, origin, Query::Received { account: 1 });
    assert_eq!(read(signed(ADA)).unwrap(), Reply::Received(None));

    receive(newest).unwrap();
    receive(newest - 1).unwrap();
    assert_eq!(
        read(signed(ADA)).unwrap(),
        Reply::Received(Some(newest)),
        "it never moves back"
    );
    let past = receive(newest + 1);
    assert_eq!(past.unwrap_err().code, code::INVALID_INPUT);
    assert_eq!(read(signed(ADA)).unwrap(), Reply::Received(Some(newest)));
    let kept = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let on = tables::RECEIVED_ON.get(&kept, &1).unwrap();
    assert_eq!(on, Some(ADA.to_vec()), "the key that moved it");

    for origin in [
        signed(b"a key of no account"),
        Origin::Program(LISTENER.into()),
    ] {
        assert_eq!(read(origin).unwrap_err().code, code::UNAUTHORIZED);
    }
}

fn sealed(place: u8, said: &[u8]) -> SealedRead {
    SealedRead {
        place: [place; 32],
        sealed: said.to_vec(),
    }
}

fn reads_after(chain: &MockChain, origin: Origin, after: u64) -> Result<Vec<KeptRead>, Error> {
    let mut read = Vec::new();
    let mut page = PageRequest::first(2);
    loop {
        let asked = Query::Reads {
            account: 1,
            after,
            page: page.clone(),
        };
        let Reply::Reads(answered) = asked_by(chain, origin.clone(), asked)? else {
            panic!()
        };
        read.extend(answered.items);
        let Some(next) = answered.next else {
            return Ok(read);
        };
        page.after = Some(next);
    }
}

#[test]
fn how_far_an_account_read_reaches_its_other_devices_once_a_place_and_no_one_else() {
    let chain = chain();
    let read = |after, reads| chain.submit(signed(ADA), PROGRAM, &Op::Read { after, reads });
    let kept = |after| reads_after(&chain, signed(ADA), after).unwrap();
    let row = |at, place, said: &[u8]| KeptRead {
        at,
        read: sealed(place, said),
    };
    let first = vec![sealed(1, b"a"), sealed(2, b"b"), sealed(3, b"c")];
    read(0, first).unwrap();
    assert_eq!(kept(0), [row(1, 1, b"a"), row(2, 2, b"b"), row(3, 3, b"c")]);

    read(3, vec![sealed(1, b"further")]).unwrap();
    assert_eq!(
        kept(3),
        [row(4, 1, b"further")],
        "a device that took in three goes on with the fourth alone"
    );
    assert_eq!(
        kept(0),
        [row(2, 2, b"b"), row(3, 3, b"c"), row(4, 1, b"further")],
        "a new device reads each place once, as it stands"
    );

    for origin in [
        signed(b"a key of no account"),
        Origin::Program(LISTENER.into()),
    ] {
        let refused = reads_after(&chain, origin, 0).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
    }
}

#[test]
fn a_device_that_was_away_never_puts_an_older_read_over_a_newer_one() {
    let chain = chain();
    let read = |after, reads| chain.submit(signed(ADA), PROGRAM, &Op::Read { after, reads });
    read(0, vec![sealed(1, b"far")]).unwrap();
    let before = reads_after(&chain, signed(ADA), 0).unwrap();

    let behind = read(0, vec![sealed(2, b"elsewhere"), sealed(1, b"near")]);
    assert_eq!(behind.unwrap_err().code, code::STALE);
    assert_eq!(
        reads_after(&chain, signed(ADA), 0).unwrap(),
        before,
        "refused whole, the other place too"
    );
    read(0, vec![sealed(2, b"elsewhere")])
        .expect("a place no one told of since is taken whatever else moved");
    let twice = read(2, vec![sealed(1, b"x"), sealed(1, b"y")]);
    assert_eq!(twice.unwrap_err().code, code::INVALID_INPUT);
}

#[test]
fn a_reader_asks_which_of_its_notices_still_stand_and_is_answered_alone() {
    let chain = chain();
    let alert = || vec![noted(1, Some(Strength::Alert))];
    tell(&chain, telling("t", 1, Actor::System, alert()));
    tell(&chain, telling("u", 1, Actor::System, alert()));
    tell(&chain, telling("t", 2, Actor::Account(1), Vec::new()));
    let told = notices_after(&chain, 1, 0);
    let seqs: Vec<u64> = told.iter().map(|notice| notice.change.seq).collect();
    let [taken_back, kept, withdrawal] = seqs[..] else {
        panic!("{seqs:?}")
    };
    let ask = |origin, seqs| {
        let asked = Query::Standing { recipient: 1, seqs };
        asked_by(&chain, origin, asked)
    };
    assert_eq!(
        ask(signed(ADA), vec![withdrawal, kept, taken_back, 999]).unwrap(),
        Reply::Standing(vec![kept]),
        "only the notice no later change withdrew stands, in the order asked"
    );
    for origin in [
        signed(b"a key of no account"),
        Origin::Program(LISTENER.into()),
    ] {
        assert_eq!(
            ask(origin, vec![kept]).unwrap_err().code,
            code::UNAUTHORIZED
        );
    }
}

#[test]
fn what_an_account_is_told_is_refused_to_every_other_reader_by_whatever_query_it_is_asked() {
    let chain = chain();
    let relations = vec![
        noted(1, Some(Strength::Alert)),
        noted(903, Some(Strength::Alert)),
    ];
    tell(&chain, telling("t", 1, Actor::System, relations));
    let page = PageRequest::default;
    let stranger = || signed(b"a key of no account");
    let by_recipient = |recipient| {
        [
            Query::ChangesTo {
                recipient,
                page: page(),
            },
            Query::LiveTo {
                recipient,
                page: page(),
            },
            Query::ChangesToAfter {
                recipient,
                after: 0,
                page: page(),
            },
        ]
    };
    for query in by_recipient(1) {
        assert!(asked_by(&chain, signed(ADA), query.clone()).is_ok());
        let refused = asked_by(&chain, stranger(), query);
        assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
    }
    for query in by_recipient(903) {
        let refused = asked_by(&chain, signed(ADA), query);
        assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
    }
    let to_ada = notices_after(&chain, 1, 0)[0].change.seq;
    let refused = asked_by(&chain, stranger(), Query::Change { seq: to_ada });
    assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
    assert!(asked_by(&chain, signed(ADA), Query::Change { seq: to_ada }).is_ok());

    let recipients = |origin: Origin, query: Query| -> Vec<AccountNumber> {
        let Reply::Changes(page) = asked_by(&chain, origin, query).unwrap() else {
            panic!("a listing answers changes");
        };
        page.items
            .into_iter()
            .map(|change| change.recipient)
            .collect()
    };
    let every = Query::Changes { page: page() };
    let of_the_task = Query::ChangesOf {
        source: source("t"),
        page: page(),
    };
    for query in [every, of_the_task] {
        assert_eq!(recipients(stranger(), query.clone()), [0; 0]);
        assert_eq!(recipients(signed(ADA), query.clone()), [1]);
        assert_eq!(
            recipients(Origin::Program(REPORTER.into()), query),
            [1, 903],
            "the program whose object it is"
        );
    }
    let related = |origin: Origin| -> Vec<AccountNumber> {
        let asked = Query::Relations {
            source: source("t"),
        };
        let Reply::Relations(relations) = asked_by(&chain, origin, asked).unwrap() else {
            panic!("Relations answers relations");
        };
        (relations.into_iter())
            .flat_map(|held| held.relations)
            .map(|relation| relation.recipient)
            .collect()
    };
    assert_eq!(related(stranger()), [0; 0]);
    assert_eq!(related(signed(ADA)), [1]);
    assert_eq!(related(Origin::Program(REPORTER.into())), [1, 903]);
}

#[test]
fn an_object_named_with_a_slash_or_not_at_all_is_made_by_no_one_and_refused_off_the_wire() {
    let chain = chain();
    for (kind, id) in [("task", "a/b"), ("a/b", "t"), ("task", ""), ("", "t")] {
        let unmade = Object::new(kind, id).unwrap_err();
        assert_eq!(unmade.code, code::INVALID_INPUT, "{kind:?} {id:?}");
        let decoded: Object = abi::decode(&abi::encode(&(kind, id))).unwrap();
        let named = Op::Report(crate::Report {
            object: decoded,
            revision: 1,
            actor: Actor::System,
            relations: quietly(vec![owner(1)]),
            transfers: Vec::new(),
        });
        let refused = report(&chain, named).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT, "{kind:?} {id:?}");
    }
}

#[test]
fn an_upgrade_walks_every_move_over_what_an_earlier_build_kept() {
    let chain = chain();
    report(&chain, update("t", 1, Vec::new(), Vec::new())).unwrap();
    moves::walked(
        || chain.host(PROGRAM).exec(chain.env(PROGRAM)),
        crate::upgrade::MOVES,
    );
}
