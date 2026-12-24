//! The guard over a native chain: `notes` writes the keys each op names (claiming each `n/` key as a
//! `test.note`, a shared `c/` counter), and `bot` sends `notes` the same op as its own account.

use ::program::{
    Error, ExecCtx, MockChain, MockHost, Origin, Program, QueryCtx, Reply as Wanted, Roles, Work,
    code,
};
use identity_contract::mock::Profiles as _;

use crate::*;

mod describes;
mod groups;
mod handing;
mod revisions;
mod transferred;
mod watching;

type Writes = Vec<(String, Option<String>)>;

struct Notes;

impl Program for Notes {
    const NAME: &'static str = "notes";
    type Op = Writes;
    type Query = ();
    type Reply = ();
    fn execute(ctx: &ExecCtx, writes: Writes) -> Result<(), Error> {
        for (key, value) in writes {
            let claim = key.starts_with("n/").then_some("test.note");
            match value {
                Some(value) => ctx.set_with(key, value, claim),
                None => ctx.delete(key),
            }
        }
        let count: u64 = ctx.record("c/count")?.unwrap_or(0);
        ctx.put("c/count", &(count + 1));
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

struct Bot;

impl Program for Bot {
    const NAME: &'static str = "bot";
    type Op = Writes;
    type Query = ();
    type Reply = ();

    fn execute(ctx: &ExecCtx, writes: Writes) -> Result<(), Error> {
        ctx.emit("notes", &writes, Wanted::None);
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

const ADA: Party = Party::Account(1);
const BOB: Party = Party::Account(2);

fn chain() -> MockChain {
    chain_with(MockHost::roles())
}

fn chain_with(roles: Roles) -> MockChain {
    let mut chain = MockChain::founded(roles);
    identity_contract::mock::answer_identity(&chain);
    chain.seat::<programs_contract::mock::Renamer>("programs");
    chain.seat::<Notes>("notes");
    chain.seat::<Bot>("bot");
    chain.seat::<Ownership>(PROGRAM);
    chain.init(PROGRAM, &()).unwrap();
    chain.register("notes", 100);
    chain.register("bot", 101);
    chain.hold(b"ada".to_vec(), 1);
    chain.hold(b"bob".to_vec(), 2);
    chain
}

fn by(who: &str) -> Origin {
    Origin::Signed(who.as_bytes().to_vec())
}

fn note(chain: &MockChain, who: &str, key: &str, value: Option<&str>) -> Result<(), Error> {
    let writes: Writes = vec![(key.into(), value.map(str::to_owned))];
    chain.submit(by(who), "notes", &writes).map(drop)
}

fn act(chain: &MockChain, who: &str, op: &Op) -> Result<Vec<u8>, Error> {
    chain.submit(by(who), PROGRAM, op)
}

fn made(chain: &MockChain, who: &str, name: &str, write: Writers) -> PolicyId {
    let op = Op::Create {
        name: name.into(),
        write,
    };
    abi::decode(&act(chain, who, &op).unwrap()).unwrap()
}

fn ask(chain: &MockChain, query: Query) -> Reply {
    chain.query(PROGRAM, &query).unwrap()
}

fn record(chain: &MockChain, key: &str) -> Option<Record> {
    let query = Query::Record {
        program: "notes".into(),
        key: key.as_bytes().to_vec(),
    };
    let Reply::Record(record) = ask(chain, query) else {
        panic!("Record answers a record")
    };
    record
}

fn effective(chain: &MockChain, key: &str) -> Option<Policy> {
    let query = Query::Effective {
        program: "notes".into(),
        key: key.as_bytes().to_vec(),
    };
    let Reply::Policy(policy) = ask(chain, query) else {
        panic!("Effective answers a policy")
    };
    policy
}

fn switched_into(chain: &MockChain, policy: PolicyId) -> Vec<PolicyId> {
    let page = PageRequest::default();
    let Reply::SwitchedInto(switched) = ask(chain, Query::SwitchedInto { policy, page }) else {
        panic!("SwitchedInto answers policies")
    };
    switched.items
}

fn default(chain: &MockChain, who: &str, scope: Scope, policy: Option<PolicyId>) {
    act(chain, who, &Op::SetDefault { scope, policy }).unwrap();
}

fn notes(chain: &MockChain, key: &str) -> Option<Vec<u8>> {
    chain
        .host("notes")
        .borrow()
        .state
        .get(key.as_bytes())
        .cloned()
}

#[test]
fn a_new_key_is_its_writers_and_only_theirs_until_they_choose() {
    let chain = chain();
    note(&chain, "ada", "n/a", Some("hers")).unwrap();
    let policy = effective(&chain, "n/a").unwrap();
    let kind = Some("test.note".to_owned());
    assert_eq!(
        record(&chain, "n/a"),
        Some(Record {
            owner: ADA,
            policy: policy.id,
            kind
        })
    );
    assert_eq!(
        (policy.name.as_str(), &policy.write, &policy.owner),
        (ONLY_ME, &Writers::Owner, &ADA)
    );
    let Reply::OnlyMe(only_me) = ask(&chain, Query::OnlyMe { owner: ADA }) else {
        panic!("OnlyMe answers OnlyMe")
    };
    assert_eq!(only_me, Some(policy.id));
    let refused = note(&chain, "bob", "n/a", Some("his")).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert_eq!(notes(&chain, "n/a"), Some(b"hers".to_vec()));
    assert_eq!(record(&chain, "c/count"), None, "a shared key has no owner");
    let page = PageRequest::default();
    let Reply::Linked(linked) = ask(
        &chain,
        Query::Linked {
            policy: policy.id,
            page,
        },
    ) else {
        panic!()
    };
    let item = Linked {
        program: "notes".into(),
        key: b"n/a".to_vec(),
    };
    assert_eq!(linked.items, [item]);
}

#[test]
fn a_narrowed_default_refuses_others_and_their_whole_frame() {
    let chain = chain();
    let mine = made(&chain, "ada", "mine", Writers::Owner);
    default(&chain, "ada", Scope::Global, Some(mine));
    note(&chain, "ada", "n/b", Some("hers")).unwrap();
    assert_eq!(record(&chain, "n/b").unwrap().policy, mine);
    let count = notes(&chain, "c/count");
    for change in [Some("his"), None] {
        let refused = note(&chain, "bob", "n/b", change).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
        assert!(refused.message.contains("mine"), "{refused}");
    }
    assert_eq!(notes(&chain, "n/b"), Some(b"hers".to_vec()));
    assert_eq!(
        notes(&chain, "c/count"),
        count,
        "the shared write went with the frame"
    );
    note(&chain, "bob", "n/c", Some("his")).unwrap();
    assert_eq!(record(&chain, "n/c").unwrap().owner, BOB);
    note(&chain, "ada", "n/b", Some("again")).unwrap();
    note(&chain, "ada", "n/b", None).unwrap();
    assert_eq!(
        record(&chain, "n/b"),
        None,
        "a deleted key drops its record"
    );
    let page = PageRequest::default();
    let Reply::Linked(linked) = ask(&chain, Query::Linked { policy: mine, page }) else {
        panic!()
    };
    assert!(linked.items.is_empty());
}

#[test]
fn the_most_specific_default_wins() {
    let chain = chain();
    let [global, program, kind] =
        ["global", "program", "kind"].map(|name| made(&chain, "ada", name, Writers::Owner));
    default(&chain, "ada", Scope::Global, Some(global));
    default(&chain, "ada", Scope::Program("notes".into()), Some(program));
    default(&chain, "ada", Scope::Kind("test.note".into()), Some(kind));
    let linked = |key: &str| {
        note(&chain, "ada", key, Some("x")).unwrap();
        record(&chain, key).unwrap().policy
    };
    assert_eq!(linked("n/1"), kind);
    default(&chain, "ada", Scope::Kind("test.note".into()), None);
    assert_eq!(linked("n/2"), program);
    default(&chain, "ada", Scope::Program("notes".into()), None);
    assert_eq!(linked("n/3"), global);
    let page = PageRequest::default();
    let Reply::Defaults(defaults) = ask(&chain, Query::Defaults { owner: ADA, page }) else {
        panic!()
    };
    let only = ScopeDefault {
        scope: Scope::Global,
        policy: global,
    };
    assert_eq!(defaults.items, [only]);
}

#[test]
fn a_listed_program_counts_only_as_its_own_account() {
    let chain = chain();
    let write = Writers::Listed(vec![Party::Program("bot".into())]);
    let listed = made(&chain, "ada", "bot", write);
    default(&chain, "ada", Scope::Global, Some(listed));
    note(&chain, "ada", "n/d", Some("hers")).unwrap();
    let through_bot: Writes = vec![("n/d".into(), Some("bot's".into()))];
    chain.submit(by("bob"), "bot", &through_bot).unwrap();
    assert_eq!(notes(&chain, "n/d"), Some(b"bot's".to_vec()));
    let refused = note(&chain, "bob", "n/d", Some("his")).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    let op = Op::Edit {
        policy: listed,
        name: "bob".into(),
        write: Writers::Listed(vec![BOB]),
    };
    assert_eq!(
        act(&chain, "bob", &op).unwrap_err().code,
        code::UNAUTHORIZED
    );
    act(&chain, "ada", &op).unwrap();
    note(&chain, "bob", "n/d", Some("his")).unwrap();
    let refused = chain.submit(by("bob"), "bot", &through_bot).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
}

fn amended(
    chain: &MockChain,
    policy: PolicyId,
    name: Option<&str>,
    add: Vec<Party>,
    remove: Vec<Party>,
) -> (String, Writers) {
    let op = Op::Amend {
        policy,
        name: name.map(str::to_owned),
        add,
        remove,
    };
    act(chain, "ada", &op).unwrap();
    let Reply::Policy(Some(policy)) = ask(chain, Query::Policy { id: policy }) else {
        panic!("Policy answers the policy made")
    };
    (policy.name, policy.write)
}

#[test]
fn an_amend_changes_only_the_parties_it_names_and_the_name_it_gives() {
    let chain = chain();
    let bot = || Party::Program("bot".into());
    let team = made(&chain, "ada", "team", Writers::Listed(vec![BOB]));
    let listed = |name: &str, parties: Vec<Party>| (name.to_owned(), Writers::Listed(parties));
    let taken_away = amended(&chain, team, None, vec![], vec![BOB]);
    assert_eq!(taken_away, listed("team", vec![]));
    for _ in 0..2 {
        let added = amended(&chain, team, None, vec![bot()], vec![]);
        assert_eq!(added, listed("team", vec![bot()]), "bob is not let back in");
    }
    for _ in 0..2 {
        let swapped = amended(&chain, team, Some("crew"), vec![BOB], vec![bot()]);
        assert_eq!(swapped, listed("crew", vec![BOB]));
    }
    let in_both = amended(&chain, team, None, vec![BOB], vec![BOB]);
    assert_eq!(in_both, listed("crew", vec![BOB]));
    let refused = act(
        &chain,
        "bob",
        &Op::Amend {
            policy: team,
            name: None,
            add: vec![bot()],
            remove: Vec::new(),
        },
    );
    assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
}

#[test]
fn an_amend_starts_a_list_for_an_owner_alone_and_never_narrows_anyone() {
    let chain = chain();
    let mine = made(&chain, "ada", "mine", Writers::Owner);
    let renamed = amended(&chain, mine, Some("notes"), vec![], vec![BOB]);
    assert_eq!(renamed, ("notes".to_owned(), Writers::Owner));
    let started = amended(&chain, mine, None, vec![BOB], vec![]);
    assert_eq!(started, ("notes".to_owned(), Writers::Listed(vec![BOB])));
    let open = made(&chain, "ada", "open", Writers::Anyone);
    for (add, remove) in [(vec![BOB], vec![]), (vec![], vec![BOB])] {
        let still = amended(&chain, open, None, add, remove);
        assert_eq!(still, ("open".to_owned(), Writers::Anyone));
    }
}

#[test]
fn an_amend_knows_a_listed_program_under_every_id_it_had() {
    let mut chain = chain();
    let bot = |id: &str| Party::Program(id.into());
    let team = made(&chain, "ada", "team", Writers::Listed(vec![bot("bot")]));
    renamed(&mut chain, &[("bot", "o/bot")]);
    let added = amended(&chain, team, None, vec![bot("bot"), bot("o/bot")], vec![]);
    assert_eq!(added.1, Writers::Listed(vec![bot("o/bot")]), "once");
    let removed = amended(&chain, team, None, vec![], vec![bot("bot")]);
    assert_eq!(removed.1, Writers::Listed(vec![]));
}

#[test]
fn a_retired_policy_still_protects_until_its_items_are_switched() {
    let chain = chain();
    note(&chain, "ada", "n/first", Some("x")).unwrap();
    let strict = made(&chain, "ada", "strict", Writers::Owner);
    default(&chain, "ada", Scope::Global, Some(strict));
    note(&chain, "ada", "n/e", Some("hers")).unwrap();
    act(&chain, "ada", &Op::Retire { policy: strict }).unwrap();
    let page = PageRequest::default();
    let Reply::Defaults(defaults) = ask(&chain, Query::Defaults { owner: ADA, page }) else {
        panic!()
    };
    assert!(
        defaults.items.is_empty(),
        "retiring drops the defaults naming it"
    );
    assert_eq!(
        note(&chain, "bob", "n/e", Some("his")).unwrap_err().code,
        code::UNAUTHORIZED
    );
    let again = Op::SetDefault {
        scope: Scope::Global,
        policy: Some(strict),
    };
    assert_eq!(
        act(&chain, "ada", &again).unwrap_err().code,
        code::WRONG_STATE
    );
    let loose = made(&chain, "ada", "loose", Writers::Anyone);
    let switch = Op::Switch {
        from: strict,
        to: loose,
    };
    assert_eq!(
        act(&chain, "bob", &switch).unwrap_err().code,
        code::UNAUTHORIZED
    );
    act(&chain, "ada", &switch).unwrap();
    assert_eq!(effective(&chain, "n/e").unwrap().id, loose);
    assert_eq!(switched_into(&chain, loose), [strict]);
    assert!(switched_into(&chain, strict).is_empty());
    note(&chain, "bob", "n/e", Some("his")).unwrap();
    assert_eq!(
        act(&chain, "ada", &switch).unwrap_err().code,
        code::WRONG_STATE
    );
}

#[test]
fn the_switches_made_before_they_were_noted_are_answered_until_and_after_they_are() {
    let chain = chain();
    let kept = made(&chain, "ada", "kept", Writers::Owner);
    let old = made(&chain, "ada", "old", Writers::Owner);
    let older = made(&chain, "ada", "older", Writers::Owner);
    for from in [old, older] {
        act(&chain, "ada", &Op::Switch { from, to: kept }).unwrap();
    }
    let ctx = chain.host(PROGRAM).exec(MockHost::env(PROGRAM));
    crate::rules::SWITCHED.remove(&ctx, &(kept, old));
    crate::rules::SWITCHED.remove(&ctx, &(kept, older));
    ctx.delete(b"switched-noted");
    assert_eq!(switched_into(&chain, kept), [old, older]);
    while !crate::rules::note_switches(&ctx, 1).unwrap() {}
    assert_eq!(switched_into(&chain, kept), [old, older]);
}

#[test]
fn only_an_items_owner_relinks_or_transfers_it() {
    let chain = chain();
    note(&chain, "ada", "n/f", Some("hers")).unwrap();
    let strict = made(&chain, "ada", "strict", Writers::Owner);
    let relink = Op::Relink {
        program: "notes".into(),
        key: b"n/f".to_vec(),
        policy: strict,
    };
    assert_eq!(
        act(&chain, "bob", &relink).unwrap_err().code,
        code::UNAUTHORIZED
    );
    act(&chain, "ada", &relink).unwrap();
    assert_eq!(
        note(&chain, "bob", "n/f", Some("his")).unwrap_err().code,
        code::UNAUTHORIZED
    );
    let transfer = |to| Op::Transfer {
        program: "notes".into(),
        key: b"n/f".to_vec(),
        to,
    };
    assert_eq!(
        act(&chain, "bob", &transfer(BOB)).unwrap_err().code,
        code::UNAUTHORIZED
    );
    let nobody = transfer(Party::Account(999));
    assert_eq!(
        act(&chain, "ada", &nobody).unwrap_err().code,
        code::NOT_FOUND
    );
    act(&chain, "ada", &transfer(BOB)).unwrap();
    assert_eq!(record(&chain, "n/f").unwrap().owner, BOB);
    note(&chain, "bob", "n/f", Some("his")).unwrap();
    assert_eq!(
        note(&chain, "ada", "n/f", Some("hers")).unwrap_err().code,
        code::UNAUTHORIZED
    );
    assert_eq!(
        act(&chain, "bob", &relink).unwrap_err().code,
        code::INVALID_INPUT
    );
}

#[test]
fn the_kernel_reads_a_record_at_the_key_records_keep_it() {
    for (program, key) in [("chat", b"m\0/7".as_slice()), ("", b""), ("notes", b"n/a")] {
        let at = (program.to_owned(), key.to_vec());
        assert_eq!(
            crate::RECORDS.key(&at),
            ownership_contract::record_key(program, key)
        );
    }
}

#[test]
fn a_key_created_with_no_claim_has_no_owner() {
    let chain = chain();
    note(&chain, "ada", "c/loose", Some("hers")).unwrap();
    assert_eq!(record(&chain, "c/loose"), None);
    note(&chain, "bob", "c/loose", Some("his")).unwrap();
    note(&chain, "bob", "c/loose", None).unwrap();
}

#[derive(Debug, borsh::BorshSerialize, borsh::BorshDeserialize)]
enum Adopting {
    Write(String),
    Adopt(Vec<Adopted>),
    Page(String),
    Relay(AccountNumber, String),
}

struct Adopter;

impl Program for Adopter {
    const NAME: &'static str = "adopter";
    type Op = Adopting;
    type Query = ();
    type Reply = ();

    fn execute(ctx: &ExecCtx, op: Adopting) -> Result<(), Error> {
        match op {
            Adopting::Write(key) => ctx.set_with(key, b"v".to_vec(), Some("test.old")),
            Adopting::Adopt(items) => crate::adopt(ctx, items)?,
            Adopting::Page(key) => match identity_contract::by_itself(ctx)? {
                true => ctx.set_with(key, b"v".to_vec(), Some("test.old")),
                false => {
                    ctx.emit("adopter", &Adopting::Page(key), Wanted::None);
                }
            },
            Adopting::Relay(account, key) => {
                ctx.emit_as(account, "adopter", &Adopting::Page(key), Wanted::None);
            }
        }
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

fn adopting() -> MockChain {
    let mut chain = chain();
    chain.seat::<Adopter>("adopter");
    chain.register("adopter", 102);
    chain
}

fn item(key: &str, owner: Party, rule: Rule) -> Adopted {
    Adopted {
        key: key.as_bytes().to_vec(),
        owner,
        kind: Some("test.old".into()),
        rule,
    }
}

fn adopted(chain: &MockChain, key: &str) -> (Record, Policy) {
    let query = Query::Record {
        program: "adopter".into(),
        key: key.as_bytes().to_vec(),
    };
    let Reply::Record(Some(record)) = ask(chain, query) else {
        panic!("{key} is recorded");
    };
    let Reply::Policy(Some(policy)) = ask(chain, Query::Policy { id: record.policy }) else {
        panic!("its policy is kept");
    };
    (record, policy)
}

fn send(chain: &MockChain, op: &Adopting) -> Result<Vec<u8>, Error> {
    chain.submit(by("ada"), "adopter", op)
}

#[test]
fn a_program_records_owners_from_before_the_guard_once_and_on_todays_rule() {
    let chain = adopting();
    let room = Rule::List {
        at: "room".into(),
        write: Writers::Listed(vec![Party::Program("bot".into())]),
        by: ADA,
    };
    let items = vec![
        item("n/mine", ADA, Rule::OwnerOnly),
        item("n/open", ADA, Rule::Open),
        item("n/room-1", ADA, room.clone()),
        item("n/room-2", BOB, room),
    ];
    send(&chain, &Adopting::Adopt(items)).unwrap();
    let (mine, only) = adopted(&chain, "n/mine");
    assert_eq!(
        (&mine.owner, mine.kind.as_deref()),
        (&ADA, Some("test.old"))
    );
    assert_eq!(
        (only.name.as_str(), &only.write, &only.owner),
        (ONLY_ME, &Writers::Owner, &ADA)
    );
    let open = adopted(&chain, "n/open").1;
    assert_eq!(open.name, OPEN_POLICY);
    for (built_in, other) in [(open.id, only.id), (only.id, open.id)] {
        for op in [
            Op::Retire { policy: built_in },
            Op::Switch {
                from: built_in,
                to: other,
            },
            Op::Edit {
                policy: built_in,
                name: "changed".into(),
                write: Writers::Listed(vec![BOB]),
            },
            Op::Amend {
                policy: built_in,
                name: Some("changed".into()),
                add: vec![BOB],
                remove: Vec::new(),
            },
        ] {
            let refused = act(&chain, "ada", &op).unwrap_err();
            assert_eq!(refused.code, code::WRONG_STATE, "{op:?}");
        }
    }
    let (first, listed) = adopted(&chain, "n/room-1");
    let (second, _) = adopted(&chain, "n/room-2");
    assert_eq!(first.policy, second.policy, "one policy per list");
    assert_eq!(second.owner, BOB);
    assert_eq!(listed.name, "adopter room (as before)");
    let again = vec![item("n/mine", BOB, Rule::Open)];
    send(&chain, &Adopting::Adopt(again)).unwrap();
    assert_eq!(adopted(&chain, "n/mine").0, mine);
    send(&chain, &Adopting::Write("n/written".into())).unwrap();
    assert_eq!(
        adopted(&chain, "n/written").0.owner,
        Party::Account(1),
        "ada's frame wrote it"
    );
    assert_eq!(
        adopted(&chain, "n/written").0.policy,
        only.id,
        "one Only me per owner, adopted or new"
    );
    let ours = chain.submit(
        Origin::Program("adopter".into()),
        "adopter",
        &Adopting::Write("n/ours".into()),
    );
    ours.unwrap();
    assert_eq!(adopted(&chain, "n/ours").0.owner, Party::Account(102));
    let reassign = vec![
        item("n/ours", BOB, Rule::OwnerOnly),
        item("n/written", BOB, Rule::OwnerOnly),
    ];
    send(&chain, &Adopting::Adopt(reassign)).unwrap();
    assert_eq!(adopted(&chain, "n/ours").0.owner, BOB);
    assert_eq!(
        adopted(&chain, "n/written").0.owner,
        ADA,
        "ada's stays hers"
    );
    let direct = Op::Adopt {
        items: vec![item("n/else", ADA, Rule::Open)],
    };
    assert_eq!(
        act(&chain, "ada", &direct).unwrap_err().code,
        code::UNAUTHORIZED
    );
}

#[test]
fn an_accounts_op_the_program_relays_in_its_own_name_pages_and_records_nothing_as_it() {
    use identity_contract::{Category, Kind, Profile, Script, Standing};
    let chain = adopting();
    chain.profile(Profile {
        number: 103,
        name: "relayed agent".into(),
        kind: Kind::Program {
            script: Some(Script {
                calls: "adopter".into(),
                config: String::new(),
            }),
            manager: 1,
            category: Category::Agent,
            standing: Standing::Active,
        },
    });
    send(&chain, &Adopting::Relay(103, "n/relayed".into())).unwrap();
    assert_eq!(
        adopted(&chain, "n/relayed").0.owner,
        Party::Account(102),
        "the program's own message wrote it, not the agent's relayed op"
    );
    send(&chain, &Adopting::Page("n/paged".into())).unwrap();
    assert_eq!(adopted(&chain, "n/paged").0.owner, Party::Account(102));
}

#[test]
fn todays_access_answer_reads_as_a_rule() {
    use access_contract::{Ownership as Listing, Party as Lister, Writers as Today};
    let listed = |owner: Option<Lister>, list| Today::Listed {
        at: "room".into(),
        owner,
        list,
    };
    assert_eq!(rule_of(&ADA, &Today::Anyone), Rule::Open);
    assert_eq!(
        rule_of(&ADA, &listed(Some(Lister::Account(1)), Listing::Anyone)),
        Rule::Open
    );
    assert_eq!(
        rule_of(&ADA, &listed(Some(Lister::Account(1)), Listing::Owner)),
        Rule::OwnerOnly
    );
    assert_eq!(
        rule_of(&ADA, &listed(None, Listing::Owner)),
        Rule::OwnerOnly
    );
    let board = Listing::Listed(vec![Lister::Program("board".into())]);
    assert_eq!(
        rule_of(&ADA, &listed(Some(Lister::Account(1)), board)),
        Rule::List {
            at: "room".into(),
            write: Writers::Listed(vec![Party::Program("board".into())]),
            by: ADA,
        }
    );
    assert_eq!(
        rule_of(&ADA, &listed(Some(Lister::Account(2)), Listing::Owner)),
        Rule::List {
            at: "room".into(),
            write: Writers::Listed(vec![BOB]),
            by: BOB,
        }
    );
}

#[test]
fn a_record_left_on_its_owners_open_policy_moves_to_todays_rule_and_no_other_record_does() {
    let chain = adopting();
    send(
        &chain,
        &Adopting::Adopt(vec![item("n/seed", ADA, Rule::Open)]),
    )
    .unwrap();
    let Reply::Open(Some(open)) = ask(&chain, Query::Open { owner: ADA }) else {
        panic!("an open row makes its owner's open policy");
    };
    default(&chain, "ada", Scope::Global, Some(open));
    let keys = [
        "n/fallback",
        "n/kept",
        "n/listed",
        "n/narrowed",
        "n/given",
        "n/claimed",
    ];
    for key in keys {
        send(&chain, &Adopting::Write(key.into())).unwrap();
        assert_eq!(adopted(&chain, key).0.policy, open, "{key}");
    }
    default(&chain, "ada", Scope::Global, None);
    let mine = made(&chain, "ada", "mine", Writers::Owner);
    let relink = Op::Relink {
        program: "adopter".into(),
        key: b"n/narrowed".to_vec(),
        policy: mine,
    };
    act(&chain, "ada", &relink).unwrap();
    let transfer = Op::Transfer {
        program: "adopter".into(),
        key: b"n/given".to_vec(),
        to: BOB,
    };
    act(&chain, "ada", &transfer).unwrap();
    let room = Rule::List {
        at: "room".into(),
        write: Writers::Listed(vec![BOB]),
        by: ADA,
    };
    let items = vec![
        item("n/fallback", ADA, Rule::OwnerOnly),
        item("n/kept", ADA, Rule::Open),
        item("n/listed", ADA, room),
        item("n/narrowed", ADA, Rule::Open),
        item("n/given", BOB, Rule::OwnerOnly),
        item("n/claimed", BOB, Rule::OwnerOnly),
    ];
    let others = ["n/kept", "n/narrowed", "n/given", "n/claimed"];
    let untouched = others.map(|key| adopted(&chain, key).0);
    send(&chain, &Adopting::Adopt(items.clone())).unwrap();
    let Reply::OnlyMe(Some(only)) = ask(&chain, Query::OnlyMe { owner: ADA }) else {
        panic!("moving a row to Only me makes it");
    };
    let fallback = Record {
        owner: ADA,
        policy: only,
        kind: Some("test.old".into()),
    };
    assert_eq!(adopted(&chain, "n/fallback").0, fallback);
    let listed = adopted(&chain, "n/listed").1;
    assert_eq!(
        (listed.name.as_str(), &listed.write),
        ("adopter room (as before)", &Writers::Listed(vec![BOB]))
    );
    assert_eq!(others.map(|key| adopted(&chain, key).0), untouched);
    let write = Adopting::Write("n/fallback".into());
    let refused = chain.submit(by("bob"), "adopter", &write).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    let page = PageRequest::default();
    let Reply::Linked(linked) = ask(&chain, Query::Linked { policy: open, page }) else {
        panic!("Linked answers its items");
    };
    let left: Vec<Vec<u8>> = linked.items.into_iter().map(|item| item.key).collect();
    let expected = ["n/claimed", "n/kept", "n/seed"].map(|key| key.as_bytes().to_vec());
    assert_eq!(left, expected);
    let settled = keys.map(|key| adopted(&chain, key).0);
    send(&chain, &Adopting::Adopt(items)).unwrap();
    assert_eq!(keys.map(|key| adopted(&chain, key).0), settled);
}

fn renamed(chain: &mut MockChain, renames: &[(&str, &str)]) {
    chain.seat::<programs_contract::mock::Renamer>("programs");
    let renames: Vec<(ProgramId, ProgramId)> = renames
        .iter()
        .map(|(from, to)| ((*from).to_owned(), (*to).to_owned()))
        .collect();
    chain.submit(by("ada"), "programs", &renames).unwrap();
    for (from, to) in &renames {
        chain.rename(from, to).unwrap();
    }
}

fn record_of(chain: &MockChain, program: &str, key: &str) -> Option<Record> {
    let query = Query::Record {
        program: program.into(),
        key: key.as_bytes().to_vec(),
    };
    let Reply::Record(record) = ask(chain, query) else {
        panic!("Record answers a record")
    };
    record
}

fn defaults_of(chain: &MockChain, owner: Party) -> Vec<(Scope, PolicyId)> {
    let page = PageRequest::default();
    let Reply::Defaults(defaults) = ask(chain, Query::Defaults { owner, page }) else {
        panic!("Defaults answers defaults")
    };
    defaults
        .items
        .into_iter()
        .map(|row| (row.scope, row.policy))
        .collect()
}

fn built_ins(chain: &MockChain, owner: Party) -> (Option<PolicyId>, Option<PolicyId>) {
    let Reply::OnlyMe(only) = ask(
        chain,
        Query::OnlyMe {
            owner: owner.clone(),
        },
    ) else {
        panic!("OnlyMe answers OnlyMe")
    };
    let Reply::Open(open) = ask(chain, Query::Open { owner }) else {
        panic!("Open answers Open")
    };
    (only, open)
}

#[test]
fn a_rename_guards_a_renamed_programs_records_at_its_new_id_from_its_own_step() {
    let mut chain = chain();
    for key in ["n/a", "n/b"] {
        note(&chain, "ada", key, Some("hers")).unwrap();
    }
    chain.seat::<Notes>("o/notes");
    chain.register("o/notes", 104);
    for key in ["n/a", "n/b"] {
        let kept = (key.as_bytes().to_vec(), b"hers".to_vec());
        chain
            .host("o/notes")
            .borrow_mut()
            .state
            .insert(kept.0, kept.1);
    }
    chain.rename("notes", "o/notes").unwrap();
    assert_eq!(record_of(&chain, "o/notes", "n/a").unwrap().owner, ADA);
    let his: Writes = vec![("n/a".into(), Some("his".into()))];
    let refused = chain.submit(by("bob"), "o/notes", &his).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    let hers: Writes = vec![("n/b".into(), Some("still hers".into()))];
    chain.submit(by("ada"), "o/notes", &hers).unwrap();
    assert!(!kept_under(&chain, "notes", "n/b"), "her write moved it");
    assert!(kept_under(&chain, "o/notes", "n/b"));
    assert_eq!(record_of(&chain, "o/notes", "n/b").unwrap().owner, ADA);
}

fn kept_under(chain: &MockChain, program: &str, key: &str) -> bool {
    let at = RECORDS.key(&(program.to_owned(), key.as_bytes().to_vec()));
    chain
        .host(PROGRAM)
        .borrow()
        .state
        .contains_key(at.as_slice())
}

#[test]
fn an_owner_names_a_renamed_program_by_either_id_and_reaches_what_it_keeps_now() {
    let mut chain = chain();
    note(&chain, "ada", "n/a", Some("hers")).unwrap();
    chain.seat::<Notes>("o/notes");
    chain.register("o/notes", 104);
    chain
        .host("o/notes")
        .borrow_mut()
        .state
        .insert(b"n/a".to_vec(), b"hers".to_vec());
    renamed(&mut chain, &[("notes", "o/notes")]);
    let notes = || Party::Program("notes".into());
    let o_notes = || Party::Program("o/notes".into());
    let mine = made(&chain, "ada", "mine", Writers::Listed(vec![notes(), BOB]));
    let Reply::Policy(Some(kept)) = ask(&chain, Query::Policy { id: mine }) else {
        panic!("mine is kept")
    };
    assert_eq!(kept.write, Writers::Listed(vec![o_notes(), BOB]));
    let relink = Op::Relink {
        program: "notes".into(),
        key: b"n/a".to_vec(),
        policy: mine,
    };
    act(&chain, "ada", &relink).unwrap();
    assert!(kept_under(&chain, "o/notes", "n/a") && !kept_under(&chain, "notes", "n/a"));
    assert_eq!(record_of(&chain, "o/notes", "n/a").unwrap().policy, mine);
    assert_eq!(
        record_of(&chain, "notes", "n/a"),
        record_of(&chain, "o/notes", "n/a")
    );
    let bobs: Writes = vec![("n/a".into(), Some("his".into()))];
    chain.submit(by("bob"), "o/notes", &bobs).unwrap();
    default(&chain, "ada", Scope::Program("notes".into()), Some(mine));
    assert_eq!(
        defaults_of(&chain, ADA),
        [(Scope::Program("o/notes".into()), mine)]
    );
}

#[test]
fn a_rename_is_the_same_work_however_many_policies_and_defaults_name_the_program() {
    let rename_with = |policies: usize| {
        let chain = adopting();
        for at in 0..policies {
            let named = Writers::Listed(vec![Party::Program("adopter".into()), BOB]);
            let key = format!("n/{at}");
            let list = Rule::List {
                at: key.clone(),
                write: named,
                by: ADA,
            };
            send(&chain, &Adopting::Adopt(vec![item(&key, ADA, list)])).unwrap();
        }
        chain.host(PROGRAM).borrow_mut().work = Work::default();
        chain.rename("adopter", "o/adopter").unwrap();
        chain.host(PROGRAM).borrow().work
    };
    assert_eq!(rename_with(1), rename_with(40));
}

#[test]
fn a_renamed_program_keeps_its_policies_and_built_ins_and_is_listed_as_its_id_now() {
    let mut chain = adopting();
    let bot = |id: &str| Party::Program(id.to_owned());
    let items = vec![
        item("n/only", bot("bot"), Rule::OwnerOnly),
        item("n/open", bot("bot"), Rule::Open),
    ];
    send(&chain, &Adopting::Adopt(items)).unwrap();
    let named = Writers::Listed(vec![bot("bot"), BOB]);
    let team = made(&chain, "ada", "team", named);
    let (Some(only), Some(open)) = built_ins(&chain, bot("bot")) else {
        panic!("adopting makes bot's built-ins")
    };
    let policies = |chain: &MockChain, owner| {
        let page = PageRequest::default();
        let Reply::Policies(policies) = ask(chain, Query::Policies { owner, page }) else {
            panic!("Policies answers policies")
        };
        let policies = policies.items.into_iter();
        policies
            .map(|policy| (policy.id, policy.owner))
            .collect::<Vec<_>>()
    };
    let renames = [("bot", "o/bot"), ("o/bot", "p/bot")];
    for (landed, (from, now)) in renames.into_iter().enumerate() {
        chain.rename(from, now).unwrap();
        chain.seat::<programs_contract::mock::Renamer>("programs");
        let told: Vec<(ProgramId, ProgramId)> = renames[..=landed]
            .iter()
            .map(|(from, to)| ((*from).to_owned(), (*to).to_owned()))
            .collect();
        chain.submit(by("ada"), "programs", &told).unwrap();
        for id in ["bot", now] {
            assert_eq!(built_ins(&chain, bot(id)), (Some(only), Some(open)), "{id}");
            let owned = [(only, bot(now)), (open, bot(now))];
            assert_eq!(policies(&chain, bot(id)), owned, "{id}");
        }
        let Reply::Policy(Some(listed)) = ask(&chain, Query::Policy { id: team }) else {
            panic!("team is kept")
        };
        assert_eq!(listed.write, Writers::Listed(vec![bot(now), BOB]));
        assert_eq!(adopted(&chain, "n/only").0.owner, bot(now));
    }
}

#[test]
fn a_renamed_program_keeps_the_defaults_scoped_to_it_and_the_policy_of_each_list_it_had() {
    let mut chain = adopting();
    let [moved, kept] = ["moved", "kept"].map(|name| made(&chain, "ada", name, Writers::Owner));
    let scope = |id: &str| Scope::Program(id.to_owned());
    default(&chain, "ada", scope("adopter"), Some(moved));
    default(&chain, "ada", Scope::Global, Some(kept));
    let room = Rule::List {
        at: "room".into(),
        write: Writers::Listed(vec![BOB]),
        by: ADA,
    };
    let adopt = |key: &str| Adopting::Adopt(vec![item(key, ADA, room.clone())]);
    send(&chain, &adopt("n/room")).unwrap();
    let converted = adopted(&chain, "n/room").0.policy;
    chain.seat::<Adopter>("o/adopter");
    chain.register("o/adopter", 105);
    renamed(&mut chain, &[("adopter", "o/adopter")]);
    let hers = [(scope("o/adopter"), moved), (Scope::Global, kept)];
    assert_eq!(defaults_of(&chain, ADA), hers);
    chain
        .submit(by("ada"), "o/adopter", &adopt("n/room-2"))
        .unwrap();
    let relisted = record_of(&chain, "o/adopter", "n/room-2").unwrap();
    assert_eq!(relisted.policy, converted, "one policy per list");
    default(&chain, "ada", scope("adopter"), Some(kept));
    let set_since = [(scope("o/adopter"), kept), (Scope::Global, kept)];
    assert_eq!(defaults_of(&chain, ADA), set_since);
}

#[test]
fn a_name_listed_again_after_its_rename_is_read_as_itself() {
    let mut chain = chain();
    chain.seat::<Notes>("o/notes");
    chain.register("o/notes", 104);
    chain.rename("notes", "o/notes").unwrap();
    renamed(&mut chain, &[]);
    chain.seat::<Notes>("notes");
    note(&chain, "ada", "n/b", Some("hers")).unwrap();
    assert_eq!(record(&chain, "n/b").unwrap().owner, ADA);
    let mine = made(&chain, "ada", "mine", Writers::Listed(vec![BOB]));
    let relink = Op::Relink {
        program: "notes".into(),
        key: b"n/b".to_vec(),
        policy: mine,
    };
    act(&chain, "ada", &relink).unwrap();
    assert!(kept_under(&chain, "notes", "n/b") && !kept_under(&chain, "o/notes", "n/b"));
    assert_eq!(record(&chain, "n/b").unwrap().policy, mine);
}

#[test]
fn an_upgrade_walks_every_move_over_what_an_earlier_build_kept() {
    let chain = chain();
    moves::walked(
        || chain.host(PROGRAM).exec(chain.env(PROGRAM)),
        crate::upgrade::MOVES,
    );
}
