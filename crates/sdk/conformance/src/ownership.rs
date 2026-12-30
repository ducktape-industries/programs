//! The ownership role: whose each thing a program keeps is, and who else may write it. The kernel tells
//! the role every owned key a run wrote, and its refusal undoes the run; whose a key is and who may
//! write it is said by the role's own ops. [`run`] checks every rule below.
use std::marker::PhantomData;

use abi::kernel::ownership::{Ask as Told, Guard, Write, record_key};
use identity_role::mock::answer_identity;
use ownership_role::{
    Amended, Contract, Letting, Of, Op, Owned, Party, Policy, PolicyId, Query, Recorded, Rule,
    WhichGroup, WhichMembers, Whose, Writers, ask,
};
use program::{
    AccountNumber, Ask, Error, ExecCtx, MockChain, MockHost, Origin, Principal, Program, ProgramId,
    QueryCtx, code, invalid,
};
use resource_trait::{Access, Described, Resources, What};
use store::{Item, PageRequest};

use crate::{Renamer, env, rename};

/// Every ownership rule, each on a chain of its own.
pub fn run<P: Program>() {
    only_the_kernel_has_writes_guarded::<P>();
    a_claimed_create_is_its_writers_alone_to_write::<P>();
    a_key_no_one_claimed_is_anyones_to_write::<P>();
    a_refused_run_records_nothing::<P>();
    a_deleted_key_is_its_next_creators::<P>();
    an_item_handed_over_is_its_new_owners_alone_to_write::<P>();
    an_owner_says_who_else_writes_an_item::<P>();
    items_that_let_the_same_write_link_to_one_policy::<P>();
    a_policy_is_known_by_its_number::<P>();
    an_owners_policies_are_listed_a_page_at_a_time::<P>();
    an_item_asked_for_by_its_name_alone_is_refused_with_its_whole_key::<P>();
    a_program_says_whose_rows_of_its_own_are::<P>();
    a_program_keeps_an_item_under_another_key::<P>();
    a_program_says_who_writes_an_item_of_its_own::<P>();
    a_program_hears_whose_items_changed_hands::<P>();
    a_renamed_programs_items_stay_their_owners::<P>();
    the_vote_acts_as_every_owner::<P>();
    a_group_nobody_made_holds_nobody::<P>();
}

const OWNER: AccountNumber = 1;
const OTHER: AccountNumber = 2;
const LISTED: AccountNumber = 3;
const NOBODY: AccountNumber = 404;
const ITS_OWN: AccountNumber = 100;

const KEEPER: &str = "keeper";
const NOTE: &str = "n/note";
const COUNT: &str = "count";
const UNHEARD: &str = "n/unheard";

const HEARD: Item<Vec<Vec<u8>>> = Item::new("heard");

/// A program that keeps notes, each its writer's, and whatever else at keys that are nobody's.
struct Keeper;

/// Each key written, and whether it is kept or deleted.
type Writes = Vec<(String, bool)>;

impl Program for Keeper {
    const NAME: &'static str = KEEPER;
    const OWNS: &'static [program::owns::Owns] = &[program::owns::Owns {
        kind: "keeper.note",
        table: "n/",
        called: &[],
    }];
    const IMPLEMENTS: Option<program::implements::Implements> =
        Some(program::implements!(Keeper: resource_trait));
    type Op = Writes;
    type Query = ();
    type Reply = Vec<Vec<u8>>;

    fn execute(ctx: &ExecCtx, writes: Writes) -> Result<(), Error> {
        for (key, kept) in writes {
            let claimed = key.starts_with("n/").then_some("keeper.note");
            match kept {
                true => ctx.set_with(key, b"kept".to_vec(), claimed),
                false => ctx.delete(key),
            }
        }
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<Vec<u8>>, Error> {
        Ok(HEARD.get(ctx)?.unwrap_or_default())
    }
}

impl Resources for Keeper {
    fn access(_: &QueryCtx, _: &str, _: &str) -> Result<Option<Access>, Error> {
        Ok(None)
    }

    fn describe(_: &QueryCtx, _: What) -> Result<Option<Described>, Error> {
        Ok(None)
    }

    fn changed_hands(ctx: &ExecCtx, key: &[u8]) -> Result<(), Error> {
        if key == UNHEARD.as_bytes() {
            return Err(invalid("not this one"));
        }
        let mut heard = HEARD.get(ctx)?.unwrap_or_default();
        heard.push(key.to_vec());
        HEARD.put(ctx, &heard);
        Ok(())
    }
}

fn program() -> ProgramId {
    MockHost::role(abi::role::OWNERSHIP)
}

fn key_of(account: AccountNumber) -> Vec<u8> {
    format!("the key of {account}").into_bytes()
}

fn signed(by: AccountNumber) -> Origin {
    Origin::Signed(key_of(by))
}

fn of(key: &str) -> Of {
    Of::Item {
        program: KEEPER.into(),
        key: key.into(),
    }
}

fn hand(key: &str, to: Party) -> Op {
    Op::Transfer {
        program: KEEPER.into(),
        key: key.into(),
        to,
    }
}

fn let_write(key: &str, to: Letting) -> Op {
    Op::LetWrite {
        program: KEEPER.into(),
        key: key.into(),
        name: key.into(),
        to,
        like: None,
    }
}

fn amend(key: &str, add: &[AccountNumber], remove: &[AccountNumber]) -> Op {
    let parties = |accounts: &[AccountNumber]| -> Vec<Party> {
        accounts.iter().copied().map(Party::Account).collect()
    };
    let (add, remove) = (parties(add), parties(remove));
    let_write(key, Letting::Amended { add, remove })
}

fn set(key: &str, write: Writers) -> Op {
    let_write(key, Letting::Whole(write))
}

fn listed(accounts: &[AccountNumber]) -> Writers {
    Writers::Listed(accounts.iter().copied().map(Party::Account).collect())
}

fn recorded(key: &str, owner: Party, rule: Rule) -> Recorded {
    let whose = Whose::Of {
        owner,
        kind: None,
        rule,
    };
    Recorded {
        key: key.into(),
        whose,
    }
}

struct Network<P> {
    chain: MockChain,
    runs: PhantomData<P>,
}

impl<P: Program> Network<P> {
    fn founded() -> Network<P> {
        let mut chain = MockChain::founded(MockHost::roles());
        answer_identity(&chain);
        let programs = MockHost::role(abi::role::PROGRAMS);
        chain.seat::<Renamer>(programs);
        chain.seat::<P>(program());
        chain.seat::<Keeper>(KEEPER);
        for account in [OWNER, OTHER, LISTED] {
            chain.hold(key_of(account), account);
        }
        chain.register(KEEPER, ITS_OWN);
        chain
            .init(&program(), &())
            .unwrap_or_else(|e| panic!("ownership: it is founded with nothing said: {e:?}"));
        Network {
            chain,
            runs: PhantomData,
        }
    }

    /// One on which `OWNER` keeps the note.
    fn with_a_note() -> Network<P> {
        let network = Network::founded();
        network.admits_writes(OWNER, NOTE, "whoever makes a note");
        network
    }

    fn writes(&self, from: Origin, writes: &[(&str, bool)]) -> Result<(), Error> {
        let writes: Writes = writes
            .iter()
            .map(|(key, kept)| ((*key).to_owned(), *kept))
            .collect();
        self.chain.submit(from, KEEPER, &writes).map(drop)
    }

    #[track_caller]
    fn admits_writes(&self, by: AccountNumber, key: &str, who: &str) {
        self.writes(signed(by), &[(key, true)])
            .unwrap_or_else(|e| panic!("ownership: {who} writes {key}: {e:?}"));
    }

    #[track_caller]
    fn deletes(&self, by: AccountNumber, key: &str) {
        self.writes(signed(by), &[(key, false)])
            .unwrap_or_else(|e| panic!("ownership: {by} deletes {key}: {e:?}"));
    }

    #[track_caller]
    fn refuses_writes(&self, by: AccountNumber, writes: &[(&str, bool)], who: &str) {
        let refused = self.writes(signed(by), writes).map_err(|e| e.code);
        let unauthorized = Err(code::UNAUTHORIZED.into());
        assert_eq!(
            refused, unauthorized,
            "ownership: {who} is refused {writes:?}"
        );
    }

    fn sends(&self, from: Origin, op: &Op) -> Result<Vec<u8>, Error> {
        self.chain.submit(from, program(), op)
    }

    #[track_caller]
    fn does(&self, from: Origin, op: Op) -> Vec<u8> {
        self.sends(from.clone(), &op)
            .unwrap_or_else(|e| panic!("ownership: {op:?} from {from:?}: {e:?}"))
    }

    #[track_caller]
    fn refuses(&self, from: Origin, op: Op, why: &str) {
        let sent = self.sends(from, &op);
        assert!(sent.is_err(), "ownership: {why}: {op:?}");
    }

    /// An op of the keeper's own, sent as its account.
    #[track_caller]
    fn keeper_does(&self, op: Op) {
        self.does(Origin::Program(KEEPER.into()), op);
    }

    #[track_caller]
    fn asks<A: Ask<Program = Contract>>(&self, ask: A) -> A::Reply {
        let query: Query = ask.into();
        let answered = self
            .chain
            .query(&program(), &query)
            .unwrap_or_else(|e| panic!("ownership: {query:?}: {e:?}"));
        A::answer(answered).unwrap_or_else(|| panic!("ownership: {query:?} has its own answer"))
    }

    #[track_caller]
    fn rule(&self, of: Of) -> Option<Owned> {
        let lets = Vec::new();
        let owned = self.asks(ask::Rule { of, lets });
        owned.map(|owned| owned.read().expect("ownership: a rule of today's"))
    }

    #[track_caller]
    fn owned(&self, key: &str) -> Owned {
        self.rule(of(key))
            .unwrap_or_else(|| panic!("ownership: {key} is somebody's"))
    }

    /// Those of the accounts that may write it.
    #[track_caller]
    fn lets(&self, of: Of, accounts: &[AccountNumber]) -> Vec<AccountNumber> {
        let lets = accounts.to_vec();
        let owned = self.asks(ask::Rule { of, lets });
        let owned = owned.map(|owned| owned.read().expect("ownership: a rule of today's"));
        owned.map(|owned| owned.lets).unwrap_or_default()
    }

    fn is_recorded(&self, key: &str) -> bool {
        let ctx = self.chain.host(&program()).query(self.chain.env(program()));
        ctx.get(record_key(KEEPER, key.as_bytes())).is_some()
    }

    fn policies(&self, of: AccountNumber, limit: u64) -> Vec<Policy> {
        let mut all: Vec<Policy> = Vec::new();
        let mut after = None;
        loop {
            let owner = Party::Account(of);
            let page = PageRequest::resume(after, limit);
            let page = self.asks(ask::Policies { owner, page });
            assert!(
                page.items.len() as u64 <= limit,
                "ownership: a page holds at most what it was asked for"
            );
            all.extend(page.items);
            after = page.next;
            if after.is_none() {
                return all;
            }
        }
    }
}

pub fn only_the_kernel_has_writes_guarded<P: Program>() {
    let network: Network<P> = Network::founded();
    let guard = || {
        let created = Write {
            key: NOTE.into(),
            claimed: Some("keeper.note".into()),
            existed: false,
            kept: true,
        };
        abi::kernel::Ask::Ownership(Told::Guard(Guard {
            program: KEEPER.into(),
            origin: abi::Origin::External(b"key".to_vec()),
            sender: Some(abi::Principal::Account(OWNER)),
            writes: vec![created],
        }))
    };
    let host = network.chain.host(&program());
    for origin in [signed(OWNER), Origin::Program(KEEPER.into())] {
        let sender = Some(Principal::Account(OWNER));
        let from = env(&program(), 1, origin.clone(), sender);
        let guarded = host.attempt(|| P::kernel(&host.exec(from), guard()));
        assert_eq!(
            guarded.map_err(|e| e.code),
            Err(code::UNAUTHORIZED.into()),
            "ownership: a guard from {origin:?} is refused"
        );
    }
    assert!(!network.is_recorded(NOTE), "ownership: it records nothing");
    network
        .chain
        .kernel(program(), guard())
        .unwrap_or_else(|e| panic!("ownership: the kernel has writes guarded: {e:?}"));
    assert!(network.is_recorded(NOTE));
}

pub fn a_claimed_create_is_its_writers_alone_to_write<P: Program>() {
    let network: Network<P> = Network::with_a_note();
    assert!(
        network.is_recorded(NOTE),
        "ownership: an owned key's record is under `record_key`, where the kernel looks for it"
    );
    network.admits_writes(OWNER, NOTE, "its owner");
    network.refuses_writes(OTHER, &[(NOTE, true)], "another account");
    network.refuses_writes(OTHER, &[(NOTE, false)], "another account");
    let hers = network.owned(NOTE);
    assert_eq!(hers.owner, Party::Account(OWNER));
    assert_eq!(hers.write, Writers::Owner);
    for of in [of(NOTE), Of::Policy(hers.policy)] {
        let lets = network.lets(of, &[OWNER, OTHER]);
        assert_eq!(lets, [OWNER], "ownership: Rule says the same of accounts");
    }
}

pub fn a_key_no_one_claimed_is_anyones_to_write<P: Program>() {
    let network: Network<P> = Network::founded();
    for by in [OWNER, OTHER] {
        network.admits_writes(by, COUNT, "anyone");
    }
    assert!(!network.is_recorded(COUNT));
    let nobodys = network.rule(of(COUNT));
    assert_eq!(
        nobodys, None,
        "ownership: a key without a record is nobody's"
    );
}

pub fn a_refused_run_records_nothing<P: Program>() {
    let network: Network<P> = Network::with_a_note();
    let both = [("n/mine", true), (NOTE, true)];
    network.refuses_writes(OTHER, &both, "a run that writes one key of another's");
    assert!(!network.is_recorded("n/mine"));
    assert_eq!(network.rule(of("n/mine")), None);
}

pub fn a_deleted_key_is_its_next_creators<P: Program>() {
    let network: Network<P> = Network::with_a_note();
    network.deletes(OWNER, NOTE);
    assert!(!network.is_recorded(NOTE));
    network.admits_writes(OTHER, NOTE, "whoever makes it again");
    network.admits_writes(OTHER, NOTE, "its owner now");
    network.refuses_writes(OWNER, &[(NOTE, true)], "who had made it before");
}

pub fn an_item_handed_over_is_its_new_owners_alone_to_write<P: Program>() {
    let network: Network<P> = Network::with_a_note();
    network.does(signed(OWNER), amend(NOTE, &[LISTED], &[]));
    network.admits_writes(LISTED, NOTE, "whom the owner let in");
    let to_other = || hand(NOTE, Party::Account(OTHER));
    network.refuses(signed(OTHER), to_other(), "nobody takes what is another's");
    for nobody in [Party::Account(NOBODY), Party::Group(NOBODY)] {
        let why = "nothing is handed to who isn't there";
        network.refuses(signed(OWNER), hand(NOTE, nobody), why);
    }
    network.does(signed(OWNER), to_other());
    network.admits_writes(OTHER, NOTE, "its new owner");
    let out = [
        (OWNER, "its former owner"),
        (LISTED, "whom they had let in"),
    ];
    for (by, who) in out {
        network.refuses_writes(by, &[(NOTE, true)], who);
    }
    assert_eq!(network.owned(NOTE).owner, Party::Account(OTHER));
    let back = hand(NOTE, Party::Account(OWNER));
    network.refuses(signed(OWNER), back, "only its new owner hands it back");
}

pub fn an_owner_says_who_else_writes_an_item<P: Program>() {
    let network: Network<P> = Network::with_a_note();
    let another = "n/another";
    network.admits_writes(OWNER, another, "whoever makes a note");
    let strangers = [amend(NOTE, &[OTHER], &[]), set(NOTE, Writers::Anyone)];
    for op in strangers {
        network.refuses(signed(OTHER), op, "nobody lets themselves in");
    }
    let let_in = network.does(signed(OWNER), amend(NOTE, &[LISTED], &[NOBODY]));
    let amended: Amended =
        abi::decode(&let_in).expect("ownership: LetWrite answers whom it did not find");
    assert_eq!(amended.not_listed, [Party::Account(NOBODY)]);
    network.admits_writes(LISTED, NOTE, "whom its owner let in");
    network.admits_writes(OWNER, NOTE, "its owner, whoever else does");
    network.refuses_writes(OTHER, &[(NOTE, true)], "whom nobody let in");
    network.refuses_writes(
        LISTED,
        &[(another, true)],
        "whom its owner let write another",
    );
    let now = network.owned(NOTE);
    assert_eq!(now.write, listed(&[LISTED]));
    for of in [of(NOTE), Of::Policy(now.policy)] {
        let lets = network.lets(of, &[OTHER, LISTED, OWNER]);
        let why = "ownership: Rule says the same, in the order it was asked";
        assert_eq!(lets, [LISTED, OWNER], "{why}");
    }

    network.does(signed(OWNER), amend(NOTE, &[], &[LISTED]));
    network.refuses_writes(LISTED, &[(NOTE, true)], "whom its owner took out");
    assert_eq!(network.owned(NOTE).write, Writers::Owner);

    network.does(signed(OWNER), set(NOTE, Writers::Anyone));
    network.admits_writes(OTHER, NOTE, "anyone, once its owner says so");
    network.does(signed(OWNER), set(NOTE, listed(&[OTHER])));
    network.refuses_writes(LISTED, &[(NOTE, true)], "whom the list leaves out");
    network.admits_writes(OTHER, NOTE, "whom the list names");
}

pub fn items_that_let_the_same_write_link_to_one_policy<P: Program>() {
    let network: Network<P> = Network::with_a_note();
    network.admits_writes(OWNER, "n/twin", "whoever makes a note");
    network.admits_writes(OTHER, "n/his", "whoever makes a note");
    network.does(signed(OWNER), set(NOTE, listed(&[LISTED, OTHER])));
    network.does(signed(OWNER), set("n/twin", listed(&[OTHER, LISTED])));
    let hers = network.owned(NOTE).policy;
    assert_eq!(network.owned("n/twin").policy, hers);
    let like_hers = Op::LetWrite {
        program: KEEPER.into(),
        key: "n/his".into(),
        name: "his".into(),
        to: Letting::Whole(listed(&[LISTED, OTHER])),
        like: Some(hers),
    };
    network.does(signed(OTHER), like_hers);
    let his = network.owned("n/his");
    assert_ne!(
        his.policy, hers,
        "ownership: a policy lets write its owner's items alone"
    );
    assert_eq!(his.policy_owner, Party::Account(OTHER));
}

pub fn a_policy_is_known_by_its_number<P: Program>() {
    let network: Network<P> = Network::with_a_note();
    network.does(signed(OWNER), amend(NOTE, &[LISTED], &[]));
    let hers = network.owned(NOTE);
    let by_number = network.rule(Of::Policy(hers.policy));
    let owner = hers.policy_owner.clone();
    let of_the_policy = Owned {
        owner,
        ..hers.clone()
    };
    assert_eq!(by_number, Some(of_the_policy));
    assert_eq!(network.rule(Of::Policy(u64::MAX)), None);
    network.does(signed(OWNER), amend(NOTE, &[OTHER], &[]));
    let now = network.owned(NOTE);
    assert_ne!(
        (now.policy, now.revision),
        (hers.policy, hers.revision),
        "ownership: whoever acted on a rule sees that it is another"
    );
}

pub fn an_owners_policies_are_listed_a_page_at_a_time<P: Program>() {
    let network: Network<P> = Network::with_a_note();
    let shared = [("n/a", listed(&[LISTED])), ("n/b", Writers::Anyone)];
    let mut governing = vec![network.owned(NOTE).policy];
    for (key, write) in shared {
        network.admits_writes(OWNER, key, "whoever makes a note");
        network.does(signed(OWNER), set(key, write));
        governing.push(network.owned(key).policy);
    }
    let hers = network.policies(OWNER, 50);
    assert_eq!(
        network.policies(OWNER, 1),
        hers,
        "ownership: however long a page is"
    );
    let numbers: Vec<PolicyId> = hers.iter().map(|policy| policy.id).collect();
    assert!(numbers.is_sorted(), "ownership: they come by number");
    for policy in governing {
        assert!(numbers.contains(&policy), "ownership: #{policy} is listed");
    }
    for policy in hers {
        assert_eq!(policy.owner, Party::Account(OWNER));
        let rule = network.rule(Of::Policy(policy.id));
        assert_eq!(rule.map(|rule| rule.write), Some(policy.write));
    }
    assert!(network.policies(NOBODY, 50).is_empty());
}

pub fn an_item_asked_for_by_its_name_alone_is_refused_with_its_whole_key<P: Program>() {
    let network: Network<P> = Network::founded();
    network.admits_writes(OWNER, "n/launch\0\0", "whoever makes a note");
    let named = ask::Rule {
        of: of("launch"),
        lets: Vec::new(),
    };
    let query: Query = named.into();
    let answered = network
        .chain
        .query::<_, ownership_role::Reply>(&program(), &query);
    let refused = answered.expect_err("ownership: a name is no key, and not nobody's either");
    assert!(
        refused.message.contains("n/launch"),
        "ownership: the refusal says the whole key: {refused}"
    );
}

pub fn a_program_says_whose_rows_of_its_own_are<P: Program>() {
    let network: Network<P> = Network::founded();
    network.admits_writes(OTHER, COUNT, "anyone");
    let says = |items| network.keeper_does(Op::Record { items });
    let [owner, other] = [OWNER, OTHER].map(Party::Account);
    says(vec![recorded(COUNT, owner.clone(), Rule::OwnerOnly)]);
    network.refuses_writes(OTHER, &[(COUNT, true)], "another account");
    network.admits_writes(OWNER, COUNT, "whose the program says it is");
    let hers = network.owned(COUNT);
    says(vec![recorded(COUNT, other.clone(), Rule::Open)]);
    assert_eq!(
        network.owned(COUNT),
        hers,
        "ownership: what is recorded stays"
    );

    let crew = |key: &str| {
        let list = Rule::List {
            at: "crew".into(),
            write: listed(&[LISTED]),
            by: owner.clone(),
        };
        recorded(key, other.clone(), list)
    };
    says(vec![
        crew("one"),
        crew("two"),
        recorded("open", other.clone(), Rule::Open),
    ]);
    let policies = ["one", "two"].map(|key| network.owned(key).policy);
    assert_eq!(
        policies[0], policies[1],
        "ownership: one policy for one list"
    );
    assert_eq!(network.owned("one").policy_owner, owner);
    network.admits_writes(LISTED, "two", "whom the list names");
    network.admits_writes(OTHER, "two", "its owner");
    network.admits_writes(LISTED, "open", "anyone");

    let itself = Party::Program(KEEPER.into());
    says(vec![recorded("own", itself, Rule::OwnerOnly)]);
    network.refuses_writes(OWNER, &[("own", true)], "whoever is not the program");
    network
        .writes(Origin::Program(KEEPER.into()), &[("own", true)])
        .unwrap_or_else(|e| panic!("ownership: a program writes its own row: {e:?}"));
    says(vec![recorded("own", owner.clone(), Rule::OwnerOnly)]);
    assert_eq!(
        network.owned("own").owner,
        owner,
        "ownership: it gives its own away"
    );
    let items = vec![recorded("two", owner, Rule::OwnerOnly)];
    network.refuses(
        signed(OWNER),
        Op::Record { items },
        "a program says it alone",
    );
}

pub fn a_program_keeps_an_item_under_another_key<P: Program>() {
    let network: Network<P> = Network::with_a_note();
    network.does(signed(OWNER), amend(NOTE, &[LISTED], &[]));
    let hers = network.owned(NOTE);
    let moves = |from: &str, to: &str| {
        let moved = Recorded {
            key: to.into(),
            whose: Whose::MovedFrom(from.into()),
        };
        let items = vec![moved];
        Op::Record { items }
    };
    let to = "n/moved";
    network.refuses(
        signed(OWNER),
        moves(NOTE, to),
        "a program says it of its own keys",
    );
    network.keeper_does(moves(NOTE, to));
    assert_eq!(network.rule(of(NOTE)), None);
    assert_eq!(network.owned(to), hers);
    assert!(network.is_recorded(to) & !network.is_recorded(NOTE));
    network.deletes(OWNER, NOTE);
    network.admits_writes(OTHER, NOTE, "whoever makes a note where none is");
    let keeper = Origin::Program(KEEPER.into());
    network.refuses(keeper, moves(to, NOTE), "a key that has a record keeps it");
}

pub fn a_program_says_who_writes_an_item_of_its_own<P: Program>() {
    let network: Network<P> = Network::with_a_note();
    network.keeper_does(set(NOTE, listed(&[LISTED])));
    network.admits_writes(LISTED, NOTE, "whom the program let in for its owner");
    let set_so = network.owned(NOTE);
    assert_eq!(set_so.owner, Party::Account(OWNER));
    assert_eq!(set_so.policy_owner, Party::Account(OWNER));
    network.chain.register("stranger", ITS_OWN + 1);
    let stranger = Origin::Program("stranger".into());
    let opens = set(NOTE, Writers::Anyone);
    network.refuses(stranger, opens, "another program has no say in it");
}

pub fn a_program_hears_whose_items_changed_hands<P: Program>() {
    let network: Network<P> = Network::with_a_note();
    network.does(signed(OWNER), hand(NOTE, Party::Account(OTHER)));
    network.does(signed(OTHER), hand(NOTE, Party::Account(OTHER)));
    let heard: Vec<Vec<u8>> = network.chain.query(KEEPER, &()).unwrap();
    assert_eq!(
        heard,
        [NOTE.as_bytes()],
        "ownership: once for each other owner"
    );
    network.admits_writes(OWNER, UNHEARD, "whoever makes a note");
    network.does(signed(OWNER), hand(UNHEARD, Party::Account(OTHER)));
    let owner = network.owned(UNHEARD).owner;
    let why = "ownership: a program that refuses to hear of it undoes nothing";
    assert_eq!(owner, Party::Account(OTHER), "{why}");
}

pub fn a_renamed_programs_items_stay_their_owners<P: Program>() {
    let mut network: Network<P> = Network::with_a_note();
    let keeper = Party::Program(KEEPER.into());
    network.does(signed(OWNER), set(NOTE, Writers::Listed(vec![keeper])));
    let hers = network.owned(NOTE);
    let now = "somebody/keeper";
    rename::<Keeper>(&mut network.chain, KEEPER, now, ITS_OWN);
    let renamed = Of::Item {
        program: now.into(),
        key: NOTE.into(),
    };
    let owned = network
        .rule(renamed)
        .expect("ownership: the item is still hers");
    assert_eq!((owned.owner, owned.policy), (hers.owner, hers.policy));
    let keeper = Party::Program(now.into());
    assert_eq!(owned.write, Writers::Listed(vec![keeper]));
    let writes = |by: Origin| {
        let writes: Writes = vec![(NOTE.into(), true)];
        network.chain.submit(by, now, &writes).map(drop)
    };
    let refused = writes(signed(OTHER)).map_err(|e| e.code);
    assert_eq!(refused, Err(code::UNAUTHORIZED.into()));
    for by in [signed(OWNER), Origin::Program(now.into())] {
        writes(by.clone()).unwrap_or_else(|e| panic!("ownership: {by:?} still writes it: {e:?}"));
    }
}

pub fn the_vote_acts_as_every_owner<P: Program>() {
    let network: Network<P> = Network::with_a_note();
    let validators = MockHost::role(abi::role::VALIDATORS);
    network.chain.register(&validators, ITS_OWN + 1);
    let vote = Origin::Program(validators);
    network.does(vote.clone(), set(NOTE, listed(&[LISTED])));
    network.admits_writes(LISTED, NOTE, "whom the vote let in");
    network.does(vote, hand(NOTE, Party::Account(OTHER)));
    assert_eq!(network.owned(NOTE).owner, Party::Account(OTHER));
}

pub fn a_group_nobody_made_holds_nobody<P: Program>() {
    let network: Network<P> = Network::founded();
    let these = || WhichMembers::These(vec![OWNER]);
    let all = || WhichMembers::All(PageRequest::first(10));
    for members in [these(), all()] {
        let of = WhichGroup::Number(NOBODY);
        let grouped = network.asks(ask::GroupWith { of, members });
        assert_eq!(grouped, None, "ownership: there is no such group");
    }
    for members in [these(), all()] {
        let of = WhichGroup::Owners;
        let owners = network.asks(ask::GroupWith { of, members });
        assert_eq!(owners, None, "ownership: nobody named one");
    }
}
