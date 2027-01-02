//! The programs role: which code runs under which name, and who changes it. A change is made by the vote
//! or by whoever holds its name, over the code it expects there; it lands at its block or never, as the
//! kernel says, and stands among the changes with what came of it. [`run`] checks every rule below.
use std::marker::PhantomData;

use abi::carrier::access::{Readable, Reader};
use abi::kernel::programs::{Ask, Genesis, Read, Reply as Told, Stored, Waiting};
use abi::{Refusal, Roles, carrier, role};
use awaits_role::{Op as End, WorkWent};
use identity_role::mock::HostIdentity as _;
use identity_role::{Kind, Profile};
use program::implements::Called;
use program::section::{CUSTOM, MODULE};
use program::source::{SECTION as SOURCE, Source};
use program::{
    AccountNumber, BlobId, Cause, Env, Error, HashKind, MockHost, Origin, Principal, Program,
    ProgramId, code,
};
use programs_role::{
    CODE_KIND, Came, Change, ChangeEnded, CodeSection, Course, ENDED_KIND, Entry, Holder,
    LET_UPDATE_KIND, NOTICE, Op, Open, PageRequest, PageRows, Pending, Provenance, Query, Reply,
    SCHEDULED_KIND, Scheduled, Section, SectionLayout, Step, UnderName, View, Which, Why,
    address_of, every_role, own_address,
};
use scheduler_role::Op as Booking;
use subscriptions_trait::Announced;

use crate::{ask, ask_in, env, execute, init, kernel, root, same_bytes, seat_validators};

/// Every programs rule, each on a fresh host.
pub fn run<P: Program>() {
    the_role_is_the_programs_bytes::<P>();
    what_was_founded_runs_and_its_screens_are_apart::<P>();
    every_role_is_answered_with_the_program_that_fills_it::<P>();
    a_set_lands_at_its_height_and_not_before::<P>();
    a_change_is_made_over_the_code_it_expects::<P>();
    a_remove_drops_at_its_height::<P>();
    a_hook_lands_at_its_height_and_goes_with_its_program::<P>();
    a_set_the_kernel_refused_leaves_the_code_that_ran::<P>();
    a_set_that_waits_is_named_to_the_kernel_and_runs_for_no_one_else::<P>();
    a_landing_not_heard_is_still_due::<P>();
    only_a_validator_says_that_it_prepared_a_code_that_waits::<P>();
    a_change_taken_back_never_lands::<P>();
    a_name_is_changed_by_whoever_holds_it_or_the_vote::<P>();
    what_fills_a_role_changes_its_code_alone_without_the_vote::<P>();
    a_renamed_program_is_found_by_its_old_name_and_keeps_its_holder::<P>();
    an_account_the_vote_lets_updates_every_name_and_nothing_else::<P>();
    what_may_update_every_name_is_changed_by_the_vote_alone::<P>();
    a_change_lands_after_what_it_needs_and_not_without_it::<P>();
    several_go_on_without_what_no_longer_stands_and_what_needs_it::<P>();
    an_account_hears_of_several_once_the_last_is_over::<P>();
    an_account_says_nothing_of_anothers_program_beside_its_own::<P>();
    what_a_code_carries_is_read_out_of_it::<P>();
    the_changes_are_read_a_page_at_a_time::<P>();
    the_vote_takes_the_place_of_an_accounts_change::<P>();
    a_new_name_names_its_owner::<P>();
    a_code_that_waits_is_held::<P>();
    what_becomes_of_a_change_is_told_at_its_name::<P>();
    a_name_kept_from_someone_is_in_no_answer_to_them::<P>();
}

const ADA: AccountNumber = 7;
const BEN: AccountNumber = 8;
const ACTS_AS_B: AccountNumber = 41;
const VALIDATOR: [u8; 32] = [5; 32];

fn program() -> String {
    MockHost::role(role::PROGRAMS)
}

fn vote(height: u64) -> Env {
    let validators = Origin::Program(MockHost::role(role::VALIDATORS));
    env(&program(), height, validators, None)
}

fn by(account: AccountNumber, height: u64) -> Env {
    let key = Origin::Signed(vec![account as u8; 32]);
    env(&program(), height, key, Some(Principal::Account(account)))
}

fn entry(program: &str, code: BlobId) -> Entry {
    Entry {
        program: program.into(),
        code,
        params: vec![],
    }
}

fn set(program: &str, code: BlobId) -> Change {
    Change::Set(entry(program, code))
}

fn at(height: u64, change: Change, expected: Option<BlobId>) -> Op {
    let scheduled = Scheduled { height, change };
    Op::ScheduleOver {
        scheduled,
        expected,
    }
}

fn in_blocks(blocks: u64, change: Change, expected: Option<BlobId>) -> Op {
    let step = Step {
        change,
        expected,
        after: Vec::new(),
    };
    let changes = vec![step];
    Op::Schedule { blocks, changes }
}

fn hand(program: &str, holder: Holder) -> Op {
    Op::Own {
        program: program.into(),
        holder,
    }
}

fn refusal() -> Refusal {
    Refusal::new(abi::reason::TRAP, "trapped")
}

fn roles() -> Roles {
    let every = role::REQUIRED.iter();
    every.map(|role| (*role, "a")).collect()
}

/// A network that runs `a`, which fills every role and hears every op, and `b`, and lists `lens`.
struct Network<P> {
    host: MockHost,
    runs: PhantomData<P>,
}

impl<P: Program> Network<P> {
    fn founded() -> Network<P> {
        let host = MockHost::default();
        seat_validators(&host, vec![VALIDATOR.to_vec()]);
        let profile = |number, name: &str, kind| Profile {
            number,
            name: name.into(),
            kind,
        };
        host.identity(vec![
            profile(ADA, "ada", Kind::User),
            profile(BEN, "ben", Kind::User),
            profile(ACTS_AS_B, "b", Kind::System("b".into())),
        ]);
        let network = Network {
            host,
            runs: PhantomData,
        };
        let genesis = Genesis {
            programs: vec![network.founding("b"), network.founding("a")],
            blobs: vec![Stored {
                name: "lens".into(),
                blob: network.held(b"lens"),
            }],
            hooks: vec!["a".into()],
            roles: roles(),
            founder: None,
            params: Vec::new(),
        };
        init::<P>(&network.host, &program(), &genesis);
        network
    }

    fn held(&self, body: &[u8]) -> BlobId {
        let ctx = self.host.exec(root(&program(), 0));
        ctx.blob_put(HashKind::Sha256, CODE_KIND, body.to_vec())
            .unwrap_or_else(|e| panic!("programs: holding code: {e:?}"))
    }

    fn founding(&self, name: &str) -> Entry {
        entry(name, self.held(name.as_bytes()))
    }

    /// The code `a` or `b` was founded with.
    fn ran(&self, name: &str) -> Option<BlobId> {
        Some(self.held(name.as_bytes()))
    }

    fn sends(&self, env: Env, op: &Op) -> Result<(), Error> {
        let host = &self.host;
        host.undone_where_refused(|| execute::<P>(host, env, op))
    }

    fn does(&self, env: Env, op: &Op) {
        self.host.take_output();
        self.sends(env, op)
            .unwrap_or_else(|e| panic!("programs: {op:?}: {e:?}"));
    }

    fn refuses(&self, env: Env, op: &Op, why: &str) {
        match self.sends(env, op) {
            Err(refused) => assert_eq!(refused.code, why, "programs: {op:?}: {refused:?}"),
            Ok(()) => panic!("programs: {op:?} is refused as {why}"),
        }
    }

    fn reads(&self, height: u64, read: Read) -> Told {
        let asked = abi::kernel::Read::Programs(read.clone());
        let ctx = self.host.query(root(&program(), height));
        let reply = P::kernel_read(&ctx, asked)
            .unwrap_or_else(|e| panic!("programs: the kernel reads {read:?}: {e:?}"));
        abi::decode(&reply).unwrap_or_else(|e| {
            panic!("programs: {read:?} is answered as the kernel reads it: {e}")
        })
    }

    /// What the kernel is to run in a block, as it asks before it takes anything in.
    fn runs_at(&self, height: u64) -> Vec<Entry> {
        let mut entries = match self.reads(height, Read::At(height)) {
            Told::Programs(entries) => entries,
            other => panic!("programs: At({height}) answers Programs, not {other:?}"),
        };
        entries.sort_by(|one, other| one.program.cmp(&other.program));
        entries
    }

    fn names_at(&self, height: u64) -> Vec<ProgramId> {
        let runs = self.runs_at(height).into_iter();
        runs.map(|entry| entry.program).collect()
    }

    fn hooks_at(&self, height: u64) -> Vec<ProgramId> {
        match self.reads(height, Read::Hooks(height)) {
            Told::Hooks(mut hooks) => {
                hooks.sort();
                hooks
            }
            other => panic!("programs: Hooks({height}) answers Hooks, not {other:?}"),
        }
    }

    /// That the kernel, asked in block `from`, is sent to read the roster by block `due`.
    fn is_read_by(&self, from: u64, due: u64) {
        let lands = self.reads(from, Read::Lands(from));
        let read = matches!(lands, Told::Lands(Some(at)) if (from..=due).contains(&at));
        assert!(
            read,
            "programs: Lands({from}) names a block up to {due}, where something lands, not {lands:?}"
        );
    }

    fn tells(&self, height: u64, refused: &[&str], waits: &[&str]) {
        let named = |name: &&str| (*name).to_owned();
        let told = Ask::Landed {
            refused: refused
                .iter()
                .map(|name| (named(name), refusal()))
                .collect(),
            roles: Vec::new(),
            waits: waits.iter().map(named).collect(),
        };
        let env = root(&program(), height);
        let host = &self.host;
        host.attempt(|| kernel::<P>(host, env, abi::kernel::Ask::Programs(told)))
            .unwrap_or_else(|e| {
                panic!("programs: the kernel tells what landed at {height}: {e:?}")
            });
    }

    fn lands(&self, height: u64) {
        self.tells(height, &[], &[]);
    }

    /// What whoever fills the subscriptions role hears of an op, at once or in a run of its own.
    fn tells_of(&self, env: Env, op: &Op) -> Vec<Announced> {
        const HEARS: &str = "hears";
        let scheduler = MockHost::role(role::SCHEDULER);
        let roles = MockHost::roles_with(subscriptions_trait::NAME, HEARS);
        self.host.take_emissions();
        self.does(Env { roles, ..env }, op);
        let sent = self.host.take_emissions().into_iter();
        let sent = sent.map(|sent| match abi::decode(&sent.payload) {
            Ok(Booking::Book {
                target, payload, ..
            }) if sent.target == scheduler => (target, payload),
            _ => (sent.target, sent.payload),
        });
        let heard = sent.filter(|(target, _)| target == HEARS);
        let told = heard.filter_map(|(_, payload)| {
            match Called::opened::<subscriptions_trait::Op, _>(&payload) {
                Some(subscriptions_trait::Op::Announce { announced, .. }) => Some(announced),
                _ => None,
            }
        });
        told.collect()
    }

    /// What the last op told whoever fills the awaits role.
    fn said_of_ends(&self) -> Vec<End> {
        let awaits = MockHost::role(role::AWAITS);
        let sent = self.host.take_emissions().into_iter();
        let told = sent.filter(|sent| sent.target == awaits);
        let told = told.map(|sent| abi::decode(&sent.payload));
        told.collect::<Result<_, _>>()
            .unwrap_or_else(|e| panic!("programs: awaits is told by an op of its role: {e}"))
    }

    /// The names the last op left out of what it scheduled.
    fn left_out(&self) -> Vec<ProgramId> {
        let output = self.host.take_output();
        let mut names: Vec<ProgramId> = abi::decode(&output)
            .unwrap_or_else(|e| panic!("programs: Schedule returns names: {e}"));
        names.sort();
        names
    }

    fn is_told_at(&self, name: &str, kind: &str, told: &Announced) {
        let address = address_of(&program(), name);
        let address = address.expect("programs: a name has an address");
        assert!(
            told.addresses.contains(&address),
            "programs: {told:?} is told at {address}"
        );
        assert_eq!(told.kind, kind, "programs: {told:?}");
    }

    fn asks(&self, height: u64, query: &Query) -> Reply {
        ask::<P, Reply>(&self.host, &program(), height, query)
            .unwrap_or_else(|e| panic!("programs: {query:?}: {e:?}"))
    }

    fn code(&self, height: u64, name: &str) -> Option<BlobId> {
        match self.asks(height, &Query::Program(name.into())) {
            Reply::Program { entry, .. } => entry.map(|entry| entry.code),
            other => panic!("programs: Program answers Program, not {other:?}"),
        }
    }

    fn name(&self, height: u64, name: &str) -> UnderName {
        let asked = Query::Names {
            names: vec![name.into()],
            at_height: None,
        };
        let names = match self.asks(height, &asked) {
            Reply::Names(names) => names,
            other => panic!("programs: Names answers Names, not {other:?}"),
        };
        assert_eq!(names.len(), 1, "programs: Names has a row for each name");
        names[0]
            .read()
            .expect("programs: a name reads as what stands under it")
    }

    fn holder(&self, height: u64, name: &str) -> Option<Holder> {
        self.name(height, name).holder
    }

    fn page(&self, height: u64, of: Which, page: PageRequest) -> PageRows<Course> {
        let page = match self.asks(height, &Query::Changes { of, page }) {
            Reply::Changes { page, .. } => page,
            other => panic!("programs: Changes answers Changes, not {other:?}"),
        };
        let courses = page.items.into_iter();
        let read = courses.map(|course| course.read().expect("programs: a change reads"));
        PageRows {
            items: read.collect(),
            next: page.next,
        }
    }

    fn changes(&self, height: u64, of: Which) -> Vec<Course> {
        self.page(height, of, PageRequest::first(20)).items
    }

    /// Why the change that ended last did not land.
    fn last_ended(&self, height: u64, name: &str) -> Why {
        let ended = self.changes(height, Which::Unlanded).into_iter();
        let mut of_it = ended.filter(|course| course.change.program() == name);
        match of_it.next().map(|course| course.came) {
            Some(Came::Unlanded { why, .. }) => why,
            other => panic!("programs: a change of {name} ended without landing, not {other:?}"),
        }
    }

    fn may_update(&self, account: AccountNumber) -> Option<bool> {
        match self.asks(1, &Query::MayUpdate { account }) {
            Reply::MayUpdate(may) => may,
            other => panic!("programs: MayUpdate answers MayUpdate, not {other:?}"),
        }
    }
}

pub fn the_role_is_the_programs_bytes<P: Program>() {
    let program = program();
    let nothing = BlobId::Sha256([1; 32]);
    let page = PageRequest::first(1);
    let of = Which::Waiting;
    for query in [Query::Program("a".into()), Query::Changes { of, page }] {
        same_bytes::<P::Query>(&program, "Query", &query);
    }
    for op in [
        at(5, set("a", nothing), None),
        hand("a", Holder::Accounts(vec![ADA])),
    ] {
        same_bytes::<P::Op>(&program, "Op", &op);
    }
    let reply = Reply::Program {
        height: 5,
        entry: Some(entry("a", nothing)),
    };
    same_bytes::<P::Reply>(&program, "Reply", &reply);
}

/// The kernel is named every program and no screen; whoever asks is answered both, apart.
pub fn what_was_founded_runs_and_its_screens_are_apart<P: Program>() {
    let network = Network::<P>::founded();
    let founded = [network.founding("a"), network.founding("b")];
    let lens = View {
        name: "lens".into(),
        view: network.held(b"lens"),
    };
    assert_eq!(
        network.runs_at(1),
        founded,
        "programs: what was founded runs"
    );
    match network.asks(1, &Query::Roster) {
        Reply::Roster {
            mut programs,
            views,
            ..
        } => {
            programs.sort_by(|one, other| one.program.cmp(&other.program));
            assert_eq!(programs, founded, "programs: Roster answers what runs");
            assert_eq!(
                views,
                std::slice::from_ref(&lens),
                "programs: and the screens apart"
            );
        }
        other => panic!("programs: Roster answers Roster, not {other:?}"),
    }
    let listed = network.name(1, "lens");
    assert_eq!(
        listed.view,
        Some(lens),
        "programs: a screen is under its name"
    );
    assert_eq!(listed.program, None, "programs: a screen has no program");
    for name in ["a", "b", "lens"] {
        let holder = network.holder(1, name);
        assert_eq!(
            holder,
            Some(Holder::Vote),
            "programs: the vote holds {name}"
        );
    }
    let nobodys = network.name(1, "o/none");
    assert_eq!(nobodys.program, None, "programs: nothing runs as o/none");
    assert_eq!(nobodys.holder, None, "programs: nobody holds o/none");
}

pub fn every_role_is_answered_with_the_program_that_fills_it<P: Program>() {
    let network = Network::<P>::founded();
    assert_eq!(
        network.reads(1, Read::Roles),
        Told::Roles(roles()),
        "programs: the kernel is answered the founding's roles"
    );
    let filled = match network.asks(1, &Query::Filled) {
        Reply::Filled(filled) => filled,
        other => panic!("programs: Filled answers Filled, not {other:?}"),
    };
    let offices = filled.iter().all(|filled| filled.office);
    assert!(offices, "programs: a role the kernel calls is an office");
    assert_eq!(
        every_role(filled),
        roles(),
        "programs: Filled is every role"
    );
}

/// Held code scheduled for a height runs from that height, not before: a new program is admitted, a
/// running one's code swapped, and the code before is kept to take it back.
pub fn a_set_lands_at_its_height_and_not_before<P: Program>() {
    let network = Network::<P>::founded();
    let code = network.held(b"new code");
    let [a, b] = ["a", "b"].map(|name| network.founding(name));
    network.does(vote(1), &at(5, set("o/new", code), None));
    network.does(vote(1), &at(6, set("a", code), network.ran("a")));
    let waiting = network.changes(1, Which::Waiting);
    let waits: Vec<_> = waiting
        .iter()
        .map(|course| (course.height, course.change.program(), course.by))
        .collect();
    assert_eq!(
        waits,
        [(5, "o/new", None), (6, "a", None)],
        "programs: what waits is listed by its height"
    );
    network.is_read_by(2, 5);
    assert_eq!(
        network.runs_at(4),
        [a.clone(), b.clone()],
        "programs: nothing scheduled at 5 runs at 4"
    );
    assert_eq!(
        network.runs_at(5),
        [a, b.clone(), entry("o/new", code)],
        "programs: at 5 the new program runs"
    );
    network.lands(5);
    network.is_read_by(6, 6);
    let new = [entry("a", code), b, entry("o/new", code)];
    assert_eq!(
        network.runs_at(6),
        new,
        "programs: at 6 a runs the new code"
    );
    network.lands(6);
    assert_eq!(network.runs_at(7), new, "programs: and goes on running it");
    for name in ["a", "o/new"] {
        let runs = network.code(7, name);
        assert_eq!(
            runs,
            Some(code),
            "programs: {name} is answered the new code"
        );
    }
    assert!(
        network.changes(7, Which::Waiting).is_empty(),
        "programs: what landed waits no more"
    );
    let landed = network.changes(7, Which::Landed);
    let came: Vec<_> = landed
        .iter()
        .map(|course| (course.change.program(), &course.came))
        .collect();
    let [
        ("a", Came::Landed { before: was, .. }),
        ("o/new", Came::Landed { before: None, .. }),
    ] = came.as_slice()
    else {
        panic!("programs: what landed is listed newest first with the code before, not {came:?}");
    };
    assert_eq!(*was, network.ran("a"), "programs: the code a ran before");
    let back = network.name(7, "a").before.map(|before| before.code);
    assert_eq!(
        back,
        network.ran("a"),
        "programs: the code that takes it back"
    );
    for (name, height) in [("a", 6), ("o/new", 5)] {
        let brought = network.name(7, name).brought.0;
        let brought = brought.map(|brought| (brought.height, brought.by));
        assert_eq!(
            brought,
            Some((height, None)),
            "programs: the change that brought the code of {name}"
        );
    }
    let from_the_start = network.name(7, "b").brought.0;
    assert_eq!(
        from_the_start, None,
        "programs: no change brought what the network was founded with"
    );
}

/// Two who change one name do not overwrite each other: the later of them is told.
pub fn a_change_is_made_over_the_code_it_expects<P: Program>() {
    let network = Network::<P>::founded();
    let [code, other] = [b"new code".as_slice(), b"another"].map(|body| network.held(body));
    network.refuses(vote(1), &at(5, set("a", code), None), code::WRONG_STATE);
    network.refuses(
        vote(1),
        &at(5, set("a", code), Some(other)),
        code::WRONG_STATE,
    );
    let first = at(5, set("a", code), network.ran("a"));
    network.does(vote(1), &first);
    let second = at(6, set("a", other), network.ran("a"));
    network.refuses(vote(1), &second, code::WRONG_STATE);
    network.does(vote(2), &first);
    assert_eq!(
        network.changes(2, Which::Waiting).len(),
        1,
        "programs: the very same change sent again is the one that waits"
    );
    let gone_by = at(3, set("o/new", code), None);
    network.refuses(vote(3), &gone_by, code::INVALID_INPUT);
    let unheld = at(5, set("o/new", BlobId::Sha256([9; 32])), None);
    network.refuses(vote(3), &unheld, code::NOT_FOUND);
}

/// A program scheduled to stop at a height runs until it, and not from it.
pub fn a_remove_drops_at_its_height<P: Program>() {
    let network = Network::<P>::founded();
    let remove = Change::Remove("b".into());
    network.does(vote(1), &at(6, remove, network.ran("b")));
    assert_eq!(network.names_at(5), ["a", "b"], "programs: b runs until 6");
    assert_eq!(network.names_at(6), ["a"], "programs: b is dropped at 6");
    network.lands(6);
    let later = network.held(b"later");
    network.does(vote(7), &at(9, set("o/c", later), None));
    assert_eq!(network.names_at(8), ["a"], "programs: b stays dropped");
    assert_eq!(network.code(8, "b"), None, "programs: nothing runs as b");
    let lens = network.name(8, "lens").view;
    assert!(lens.is_some(), "programs: a screen stays as a program goes");
}

pub fn a_hook_lands_at_its_height_and_goes_with_its_program<P: Program>() {
    let network = Network::<P>::founded();
    assert_eq!(network.hooks_at(1), ["a"], "programs: the founding hooks a");
    let [a, b] = ["a", "b"].map(|name| network.ran(name));
    network.does(vote(1), &at(5, Change::SetHook("b".into()), b));
    network.does(vote(1), &at(6, Change::RemoveHook("a".into()), a));
    network.does(vote(1), &at(7, Change::Remove("b".into()), b));
    assert_eq!(
        network.hooks_at(4),
        ["a"],
        "programs: b is no hook before 5"
    );
    assert_eq!(network.hooks_at(5), ["a", "b"], "programs: b hooks from 5");
    network.lands(5);
    let hears = network.name(5, "b").hears_all;
    assert!(hears, "programs: Names says that b hears every op");
    assert_eq!(network.hooks_at(6), ["b"], "programs: a unhooks at 6");
    network.lands(6);
    assert!(
        network.hooks_at(7).is_empty(),
        "programs: a program dropped is no hook"
    );
}

/// Told that the kernel refused a set, the program answers the code that ran before it, from that
/// height on, and lists the change with the kernel's reason.
pub fn a_set_the_kernel_refused_leaves_the_code_that_ran<P: Program>() {
    let network = Network::<P>::founded();
    let code = network.held(b"trapping code");
    network.does(vote(1), &at(5, set("a", code), network.ran("a")));
    network.tells(5, &["a"], &[]);
    for height in [6, 7] {
        assert_eq!(
            network.runs_at(height),
            [network.founding("a"), network.founding("b")],
            "programs: at {height} the refused set changed nothing"
        );
    }
    assert_eq!(network.code(5, "a"), network.ran("a"));
    let why = network.last_ended(5, "a");
    assert_eq!(why, Why::Refused(refusal()), "programs: with the reason");
}

/// Told that a set waits, the program goes on naming it to the kernel at each later block, and answers
/// anyone else the code that runs, until the kernel says that it landed.
pub fn a_set_that_waits_is_named_to_the_kernel_and_runs_for_no_one_else<P: Program>() {
    let network = Network::<P>::founded();
    let code = network.held(b"unhurried code");
    network.does(vote(1), &at(5, set("a", code), network.ran("a")));
    let old = network.ran("a");
    network.is_read_by(5, 5);
    for height in [5, 6] {
        assert_eq!(
            network.runs_at(height)[0],
            entry("a", code),
            "programs: at {height} the kernel is named the code that waits"
        );
        network.tells(height, &[], &["a"]);
        assert_eq!(
            network.code(height, "a"),
            old,
            "programs: the old code runs"
        );
        let waits = network.changes(height, Which::Waiting).len();
        assert_eq!(waits, 1, "programs: at {height} the change still waits");
    }
    network.lands(7);
    assert_eq!(network.code(7, "a"), Some(code), "programs: at 7 it landed");
}

pub fn a_landing_not_heard_is_still_due<P: Program>() {
    let network = Network::<P>::founded();
    let code = network.held(b"prepared after the due block");
    network.does(vote(1), &at(5, set("a", code), network.ran("a")));
    network.is_read_by(5, 5);
    network.is_read_by(6, 6);
    network.lands(6);
    assert_eq!(network.code(6, "a"), Some(code));
    assert_eq!(network.reads(7, Read::Lands(7)), Told::Lands(None));
}

/// What waits to bring code is named to whoever prepares it, and once a node validates its word that it
/// did is kept for the kernel.
pub fn only_a_validator_says_that_it_prepared_a_code_that_waits<P: Program>() {
    let network = Network::<P>::founded();
    let [code, other] = [b"new code".as_slice(), b"another"].map(|body| network.held(body));
    network.does(vote(2), &at(9, set("a", code), network.ran("a")));
    let place = (2, 9, "a".to_owned());
    let waits = Waiting {
        place: place.clone(),
        code,
        by: None,
    };
    let waiting = |after| network.reads(3, Read::Waiting(after));
    assert_eq!(waiting(None), Told::Waiting(vec![waits]));
    assert_eq!(waiting(Some(place)), Told::Waiting(Vec::new()));
    let signed = || network.reads(3, Read::Prepared(vec![code, other]));
    let none_yet = Told::Prepared(vec![Some(Vec::new()), None]);
    assert_eq!(signed(), none_yet, "programs: nobody prepared it yet");
    let says = |key: [u8; 32], code| {
        let act = carrier::Act::Programs(carrier::programs::Act::Prepared { code });
        let env = env(&program(), 3, Origin::Signed(key.to_vec()), None);
        let host = &network.host;
        host.attempt(|| P::carrier(&host.exec(env), act))
    };
    assert!(
        says([6; 32], code).is_err(),
        "programs: no validator's word"
    );
    assert!(
        says(VALIDATOR, other).is_err(),
        "programs: nobody waits for it"
    );
    says(VALIDATOR, code)
        .unwrap_or_else(|e| panic!("programs: a validator prepared what waits: {e:?}"));
    let by_one = Told::Prepared(vec![Some(vec![VALIDATOR.to_vec()]), None]);
    assert_eq!(signed(), by_one, "programs: the validator's word is kept");
    assert_eq!(
        network.reads(3, Read::AsOne(0)),
        Told::AsOne(Vec::new()),
        "programs: nothing lands as one at block 0"
    );
}

pub fn a_change_taken_back_never_lands<P: Program>() {
    let network = Network::<P>::founded();
    let code = network.held(b"new code");
    let cancel = |height| Op::Cancel {
        height,
        program: "b".into(),
    };
    network.does(vote(1), &at(5, set("b", code), network.ran("b")));
    network.refuses(by(BEN, 2), &cancel(5), code::UNAUTHORIZED);
    network.does(vote(2), &cancel(5));
    network.does(vote(3), &cancel(5));
    assert!(network.changes(3, Which::Waiting).is_empty());
    let why = network.last_ended(3, "b");
    assert_eq!(why, Why::Cancelled { by: None }, "programs: and by whom");
    assert_eq!(network.runs_at(5)[1], network.founding("b"));
    network.does(vote(5), &at(8, set("b", code), network.ran("b")));
    network.lands(8);
    network.refuses(vote(9), &cancel(8), code::WRONG_STATE);
    assert_eq!(network.code(9, "b"), Some(code), "programs: it had landed");
}

/// A free name is the first account's that sets it. Whoever holds one changes it, a notice ahead, and
/// shares it or hands it on.
pub fn a_name_is_changed_by_whoever_holds_it_or_the_vote<P: Program>() {
    let network = Network::<P>::founded();
    let [code, other] = [b"new code".as_slice(), b"another"].map(|body| network.held(body));
    let new = |code, expected| in_blocks(NOTICE, set("o/new", code), expected);
    let hurried = in_blocks(NOTICE - 1, set("o/new", code), None);
    network.refuses(by(ADA, 1), &hurried, code::INVALID_INPUT);
    let keyless = env(&program(), 1, Origin::Signed(vec![9; 32]), None);
    network.refuses(keyless, &new(code, None), code::UNAUTHORIZED);
    network.does(by(ADA, 1), &new(code, None));
    let waits = network.changes(1, Which::Waiting);
    assert_eq!(waits[0].by, Some(ADA), "programs: with who made the change");
    let hers = Some(Holder::Account(ADA));
    assert_eq!(network.holder(1, "o/new"), hers, "programs: it is hers");
    let next = 1 + NOTICE;
    network.lands(next);
    assert_eq!(network.code(next, "o/new"), Some(code));

    let change = new(other, Some(code));
    let takes = hand("o/new", Holder::Account(BEN));
    network.refuses(by(BEN, next), &change, code::UNAUTHORIZED);
    network.refuses(by(BEN, next), &takes, code::UNAUTHORIZED);
    let both = Holder::Accounts(vec![ADA, BEN]);
    network.does(by(ADA, next), &hand("o/new", both.clone()));
    assert_eq!(network.holder(next, "o/new"), Some(both));
    network.does(by(BEN, next), &change);
    let nobodys = hand("o/none", Holder::Account(ADA));
    network.refuses(by(ADA, next), &nobodys, code::NOT_FOUND);

    let hers = in_blocks(NOTICE, set("b", code), network.ran("b"));
    network.refuses(by(ADA, next), &hers, code::UNAUTHORIZED);
    network.does(vote(next), &hand("b", Holder::Account(ADA)));
    network.does(by(ADA, next), &hers);
}

pub fn what_fills_a_role_changes_its_code_alone_without_the_vote<P: Program>() {
    let network = Network::<P>::founded();
    let code = network.held(b"new code");
    for name in ["a", "b"] {
        network.does(vote(1), &hand(name, Holder::Account(ADA)));
    }
    let publish = Change::Publish {
        entry: entry("b", code),
        roles: vec![role::SCHEDULER.into()],
    };
    let hook = Change::SetHook("b".into());
    let changes = [
        (Change::Remove("a".into()), network.ran("a")),
        (publish.clone(), network.ran("b")),
        (hook, network.ran("b")),
    ];
    for (change, runs) in changes {
        let op = in_blocks(NOTICE, change, runs);
        network.refuses(by(ADA, 1), &op, code::UNAUTHORIZED);
    }
    let sets = in_blocks(NOTICE, set("a", code), network.ran("a"));
    network.does(by(ADA, 1), &sets);
    network.does(vote(1), &at(5, publish, network.ran("b")));
    network.lands(5);
    let filled = match network.asks(5, &Query::Filled) {
        Reply::Filled(filled) => every_role(filled),
        other => panic!("programs: Filled answers Filled, not {other:?}"),
    };
    let scheduler = filled.get(role::SCHEDULER).map(String::as_str);
    assert_eq!(scheduler, Some("b"), "programs: the vote gives b the role");
}

pub fn a_renamed_program_is_found_by_its_old_name_and_keeps_its_holder<P: Program>() {
    let network = Network::<P>::founded();
    network.does(vote(1), &hand("b", Holder::Account(ADA)));
    let rename = Change::Rename {
        from: "b".into(),
        to: "o/b".into(),
    };
    network.does(vote(1), &at(5, rename, network.ran("b")));
    let pair = vec![("b".to_owned(), "o/b".to_owned())];
    assert_eq!(
        network.names_at(5),
        ["a", "o/b"],
        "programs: it runs as o/b"
    );
    assert_eq!(
        network.reads(5, Read::Renames(5)),
        Told::Renames(pair.clone()),
        "programs: the kernel is told what to rename"
    );
    network.lands(5);
    let renames = network.asks(6, &Query::Renames(6));
    assert_eq!(renames, Reply::Renames(pair), "programs: as is who asks");
    for asked in ["b", "o/b"] {
        let runs = network.asks(6, &Query::Program(asked.into()));
        let Reply::Program { entry, .. } = runs else {
            panic!("programs: Program answers Program, not {runs:?}");
        };
        let runs = entry.map(|entry| entry.program);
        assert_eq!(runs.as_deref(), Some("o/b"), "programs: {asked} is o/b");
        let name = network.name(6, asked);
        assert_eq!(name.names, ["o/b", "b"], "programs: every name it had");
        assert_eq!(name.holder, Some(Holder::Account(ADA)), "programs: hers");
    }
    let code = network.held(b"new code");
    let over_the_old_name = at(9, set("b", code), None);
    let taken = network.sends(vote(6), &over_the_old_name);
    assert!(
        taken.is_err(),
        "programs: whoever asks for b would meet another"
    );
}

/// The right to put new code under every name, whoever holds it: asked for by the account, given by the
/// vote, and never a right to params, to another name or to anything but code.
pub fn an_account_the_vote_lets_updates_every_name_and_nothing_else<P: Program>() {
    let network = Network::<P>::founded();
    let code = network.held(b"new code");
    let lets = |may| Op::LetUpdate { account: ADA, may };
    network.refuses(vote(1), &lets(true), code::WRONG_STATE);
    network.refuses(by(BEN, 1), &lets(true), code::UNAUTHORIZED);
    assert_eq!(network.may_update(ADA), None, "programs: she does not ask");
    network.does(by(ADA, 1), &lets(true));
    assert_eq!(network.may_update(ADA), Some(false), "programs: she asks");
    let told = network.tells_of(vote(1), &lets(true));
    let [let_in] = told.as_slice() else {
        panic!("programs: that the vote let her is told once, not {told:?}");
    };
    assert_eq!(let_in.kind, LET_UPDATE_KIND, "programs: {let_in:?}");
    assert_eq!(let_in.addresses, Vec::from_iter(own_address(&program())));
    let whom: AccountNumber = abi::decode(&let_in.event).expect("programs: whom the vote let");
    assert_eq!(whom, ADA);
    assert_eq!(
        network.may_update(ADA),
        Some(true),
        "programs: the vote lets"
    );
    let new_params = Entry {
        params: vec![1],
        ..entry("b", code)
    };
    for change in [Change::Set(new_params), Change::Remove("b".into())] {
        let op = in_blocks(NOTICE, change, network.ran("b"));
        network.refuses(by(ADA, 1), &op, code::UNAUTHORIZED);
    }
    let takes = hand("b", Holder::Account(ADA));
    network.refuses(by(ADA, 1), &takes, code::UNAUTHORIZED);
    let update = in_blocks(NOTICE, set("b", code), network.ran("b"));
    network.does(by(ADA, 1), &update);
    let holder = network.holder(1, "b");
    assert_eq!(holder, Some(Holder::Vote), "programs: b stays the vote's");
    network.does(by(ADA, 1), &lets(false));
    assert_eq!(network.may_update(ADA), None, "programs: she gave it up");
    let another = in_blocks(NOTICE, set("a", code), network.ran("a"));
    network.refuses(by(ADA, 1), &another, code::UNAUTHORIZED);
}

/// Else whoever holds the name of a program with that right would have it too.
pub fn what_may_update_every_name_is_changed_by_the_vote_alone<P: Program>() {
    let network = Network::<P>::founded();
    let code = network.held(b"new code");
    let change = in_blocks(NOTICE, set("b", code), network.ran("b"));
    let lets = Op::LetUpdate {
        account: ACTS_AS_B,
        may: true,
    };
    let itself = env(
        &program(),
        1,
        Origin::Program("b".into()),
        Some(Principal::Account(ACTS_AS_B)),
    );
    network.does(vote(1), &hand("b", Holder::Account(ADA)));
    network.does(itself, &lets);
    network.does(by(ADA, 1), &change);
    network.refuses(vote(1), &lets, code::WRONG_STATE);
    let cancel = Op::Cancel {
        height: 1 + NOTICE,
        program: "b".into(),
    };
    network.does(by(ADA, 1), &cancel);
    network.does(vote(1), &lets);
    network.refuses(by(ADA, 1), &change, code::UNAUTHORIZED);
    network.does(vote(1), &at(5, set("b", code), network.ran("b")));
}

pub fn a_change_lands_after_what_it_needs_and_not_without_it<P: Program>() {
    let code = |network: &Network<P>| network.held(b"new code");
    let waiting = || {
        let network = Network::<P>::founded();
        let step = |name: &str, after| Step {
            change: set(name, code(&network)),
            expected: network.ran(name),
            after,
        };
        let changes = vec![step("b", vec!["a".to_owned()]), step("a", vec![])];
        network.does(vote(1), &Op::Schedule { blocks: 4, changes });
        network
    };
    let network = waiting();
    let waits = network.changes(1, Which::Waiting).into_iter();
    let mut needs: Vec<_> = waits
        .map(|course| (course.change.program().to_owned(), course.came))
        .collect();
    needs.sort_by(|(one, _), (other, _)| one.cmp(other));
    let after = |after: &[&str]| Came::Waits {
        after: after.iter().map(|name| (*name).to_owned()).collect(),
    };
    let said = [
        ("a".to_owned(), after(&[])),
        ("b".to_owned(), after(&["a"])),
    ];
    assert_eq!(needs, said, "programs: what waits says what it waits for");
    let ran = network.founding("b");
    assert_eq!(network.runs_at(5)[1], ran, "programs: b waits for a");
    network.lands(5);
    network.is_read_by(6, 6);
    let runs = &network.runs_at(6)[1];
    assert_eq!(runs.code, code(&network), "programs: and lands after it");

    let network = waiting();
    network.tells(5, &["a"], &[]);
    network.lands(6);
    assert!(network.changes(6, Which::Waiting).is_empty());
    let why = network.last_ended(6, "b");
    assert!(matches!(why, Why::Refused(_)), "programs: b ended: {why:?}");
    assert_eq!(network.code(6, "b"), network.ran("b"));
}

pub fn several_go_on_without_what_no_longer_stands_and_what_needs_it<P: Program>() {
    let network = Network::<P>::founded();
    let code = network.held(b"new code");
    let step = |name: &str, expected, after: &[&str]| Step {
        change: set(name, code),
        expected,
        after: after.iter().map(|name| (*name).to_owned()).collect(),
    };
    let together = |changes| Op::Schedule { blocks: 4, changes };
    let stands = step("a", network.ran("a"), &[]);
    let twice = together(vec![stands.clone(), stands.clone()]);
    network.refuses(vote(1), &twice, code::INVALID_INPUT);
    network.refuses(vote(1), &together(Vec::new()), code::INVALID_INPUT);
    let moved = step("b", Some(code), &[]);
    let needs_it = step("o/new", None, &["b"]);
    let none_stands = together(vec![moved.clone(), needs_it.clone()]);
    network.refuses(vote(1), &none_stands, code::WRONG_STATE);
    network.does(vote(1), &together(vec![stands, moved, needs_it]));
    let left_out = network.left_out();
    assert_eq!(left_out, ["b", "o/new"], "programs: what is left out");
    let waits = network.changes(1, Which::Waiting);
    let waits: Vec<_> = waits
        .iter()
        .map(|course| (course.height, course.change.program()))
        .collect();
    assert_eq!(waits, [(5, "a")], "programs: and the rest goes on");
    for name in ["b", "o/new"] {
        let why = network.last_ended(1, name);
        assert!(matches!(why, Why::Refused(_)), "programs: {name}: {why:?}");
    }
}

/// Of what an account sends one stands over other code than it expects: the rest goes on, and the call ends
/// with the last of it, saying that not all is done.
pub fn an_account_hears_of_several_once_the_last_is_over<P: Program>() {
    const LANDS: u64 = 1 + NOTICE;
    let network = Network::<P>::founded();
    let step = |name: &str, expected| Step {
        change: set(name, network.held(b"new code")),
        expected,
        after: Vec::new(),
    };
    let changes = vec![
        step("o/one", None),
        step("o/moved", network.ran("b")),
        step("o/two", None),
    ];
    let blocks = NOTICE;
    let called = Env {
        cause: Cause::Call { ticket: 3 },
        ..by(ADA, 1)
    };
    network.host.take_emissions();
    network.does(called, &Op::Schedule { blocks, changes });
    let left_out = network.left_out();
    assert_eq!(left_out, ["o/moved"], "programs: nothing runs there");
    let unlanded = network.changes(1, Which::Unlanded).into_iter();
    let unlanded: Vec<_> = unlanded.map(|course| course.by).collect();
    assert_eq!(unlanded, [Some(ADA)], "programs: and says who sent it");

    let later = network.said_of_ends().into_iter();
    let mut later = later.filter_map(|said| match said {
        End::Later { ticket, work, .. } => Some((ticket, work)),
        _ => None,
    });
    let work = match (later.next(), later.next()) {
        (Some((3, work)), None) => work,
        other => panic!("programs: the call is told once that its end comes later, not {other:?}"),
    };
    let came = || {
        let said = network.said_of_ends().into_iter();
        let mut ends = said.filter_map(|said| match said {
            End::End { work: of, outcome } if of == work => Some(outcome.went),
            _ => None,
        });
        ends.next()
    };
    let taken_back = Op::Cancel {
        height: LANDS,
        program: "o/two".into(),
    };
    network.does(by(ADA, 2), &taken_back);
    assert_eq!(came(), None, "programs: o/one is still to land");
    network.lands(LANDS);
    let went = came();
    assert_eq!(went, Some(WorkWent::Failed), "programs: one did not change");
}

/// Everybody reads what was left out under its program's name, so an account's op leaves out nothing of a
/// name it may not change: it is refused whole, whatever code it expects there.
pub fn an_account_says_nothing_of_anothers_program_beside_its_own<P: Program>() {
    let network = Network::<P>::founded();
    let code = network.held(b"new code");
    let step = |name: &str, expected| Step {
        change: set(name, code),
        expected,
        after: Vec::new(),
    };
    for expected in [network.ran("b"), Some(code)] {
        let changes = vec![step("o/new", None), step("b", expected)];
        let together = Op::Schedule {
            blocks: NOTICE,
            changes,
        };
        network.refuses(by(ADA, 1), &together, code::UNAUTHORIZED);
        for of in [Which::Waiting, Which::Unlanded] {
            assert_eq!(network.changes(1, of), [], "programs: nothing is kept");
        }
    }
}

fn leb(mut n: usize) -> Vec<u8> {
    let mut out = Vec::new();
    while n > 0x7f {
        out.push(n as u8 | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
    out
}

fn module(sections: &[(&str, &[u8])]) -> Vec<u8> {
    let mut module = MODULE.to_vec();
    for (name, payload) in sections {
        let body = [&leb(name.len()), name.as_bytes(), payload].concat();
        module.push(CUSTOM);
        module.extend(leb(body.len()));
        module.extend(body);
    }
    module
}

pub fn what_a_code_carries_is_read_out_of_it<P: Program>() {
    const GUIDE: &str = "ducktape.guide";
    let network = Network::<P>::founded();
    let source = Source {
        repo: "notes".into(),
        commit: "0a1b".into(),
    };
    let stamp = abi::encode(&source);
    let guide = vec![b'g'; 200];
    let body = module(&[(SOURCE, &stamp), (GUIDE, &guide)]);
    let code = network.held(&body);
    network.does(vote(1), &at(5, set("o/new", code), None));
    network.lands(5);

    let carries = |programs: &[&str]| {
        let asked = Query::Carries {
            programs: programs.iter().map(|name| (*name).to_owned()).collect(),
            sections: vec![GUIDE.into(), "none".into()],
            page: PageRequest::first(20),
        };
        match network.asks(5, &asked) {
            Reply::Carries(page) => page.items,
            other => panic!("programs: Carries answers Carries, not {other:?}"),
        }
    };
    let new = carries(&["o/none", "o/new"]);
    assert_eq!(new.len(), 1, "programs: a row for each that runs: {new:?}");
    assert_eq!(new[0].program, "o/new");
    assert_eq!(
        new[0].sections,
        [Section::Read(guide.clone()), Section::Absent]
    );
    let mut every: Vec<_> = carries(&[]).into_iter().map(|row| row.program).collect();
    every.sort();
    assert_eq!(
        every,
        ["a", "b", "o/new"],
        "programs: named none, all of them"
    );

    let page = PageRequest::first(20);
    let mut layouts = match network.asks(5, &Query::Sections { page }) {
        Reply::Sections(page) => page.items,
        other => panic!("programs: Sections answers Sections, not {other:?}"),
    };
    layouts.sort_by(|one, other| one.program.cmp(&other.program));
    assert_eq!(layouts[0].layout, SectionLayout::NoModule);
    let SectionLayout::Module(sections) = &layouts[2].layout else {
        panic!("programs: o/new's code is a module: {layouts:?}");
    };
    let read = |section: &CodeSection| {
        let from = section.offset as usize;
        let to = from + section.len as usize;
        (section.name.clone(), body[from..to].to_vec())
    };
    let read: Vec<_> = sections.iter().map(read).collect();
    assert_eq!(
        read,
        [(SOURCE.to_owned(), stamp), (GUIDE.to_owned(), guide)]
    );

    let built = match network.asks(5, &Query::Sources) {
        Reply::Sources { programs, .. } => programs,
        other => panic!("programs: Sources answers Sources, not {other:?}"),
    };
    let from = |name: &str| {
        let built = built.iter().find(|built| built.program == name);
        built.map(|built| built.source.clone())
    };
    assert_eq!(from("o/new"), Some(Provenance::Commit(source)));
    assert_eq!(from("a"), Some(Provenance::Unstamped));
}

pub fn the_changes_are_read_a_page_at_a_time<P: Program>() {
    let network = Network::<P>::founded();
    let code = network.held(b"new code");
    for (height, name) in [(3, "o/one"), (4, "o/two"), (5, "o/three")] {
        network.does(vote(1), &at(height, set(name, code), None));
    }
    for height in 3..=5 {
        network.lands(height);
    }
    let mut read = Vec::new();
    let mut page = PageRequest::first(2);
    loop {
        let rows = network.page(6, Which::Landed, page);
        assert!(
            rows.items.len() <= 2,
            "programs: no more than was asked for"
        );
        read.extend(rows.items.iter().map(|course| course.height));
        let Some(next) = rows.next else {
            break;
        };
        page = PageRequest {
            after: Some(next),
            limit: Some(2),
        };
    }
    assert_eq!(read, [5, 4, 3], "programs: each once, newest first");
}

/// While its own change of a name waits, nobody else makes one.
pub fn the_vote_takes_the_place_of_an_accounts_change<P: Program>() {
    let network = Network::<P>::founded();
    let [hers, votes] = [b"new code".as_slice(), b"another"].map(|body| network.held(body));
    network.does(vote(1), &hand("b", Holder::Account(ADA)));
    let scheduled = in_blocks(NOTICE, set("b", hers), network.ran("b"));
    network.does(by(ADA, 1), &scheduled);
    network.does(vote(2), &at(5, set("b", votes), network.ran("b")));
    let waits = network.changes(2, Which::Waiting);
    let waits: Vec<_> = waits.iter().map(|it| (it.height, it.by)).collect();
    assert_eq!(waits, [(5, None)], "programs: the vote's change alone");
    assert_eq!(network.last_ended(2, "b"), Why::Overruled);
    let again = in_blocks(NOTICE, set("b", hers), Some(votes));
    network.refuses(by(ADA, 2), &again, code::WRONG_STATE);
    network.lands(5);
    assert_eq!(network.code(5, "b"), Some(votes));
    network.does(by(ADA, 5), &again);
}

pub fn a_new_name_names_its_owner<P: Program>() {
    let network = Network::<P>::founded();
    let code = network.held(b"new code");
    let of_the_kernel = format!("{}/new", abi::KERNEL_OWNER);
    for name in ["new", "O/New", "o/n/ew", &of_the_kernel] {
        let new = at(5, set(name, code), None);
        network.refuses(vote(1), &new, code::INVALID_INPUT);
    }
    network.does(vote(1), &at(5, set("o/new", code), None));
}

/// Else it could be gone by its block.
pub fn a_code_that_waits_is_held<P: Program>() {
    let network = Network::<P>::founded();
    let code = network.held(b"new code");
    let is_held = || {
        network
            .host
            .borrow()
            .lines
            .values()
            .any(|held| *held == code)
    };
    assert!(!is_held(), "programs: nothing holds what nothing brings");
    network.does(vote(1), &at(5, set("o/new", code), None));
    assert!(is_held(), "programs: what waits is held");
    network.lands(5);
    assert!(is_held(), "programs: and so is what runs");
}

/// Whoever waits for a change hears of it at the address of its name.
pub fn what_becomes_of_a_change_is_told_at_its_name<P: Program>() {
    let network = Network::<P>::founded();
    let change = set("b", network.held(b"new code"));
    let op = at(5, change.clone(), network.ran("b"));
    let told = network.tells_of(vote(1), &op);
    let [scheduled] = told.as_slice() else {
        panic!("programs: that a change waits is told once, not {told:?}");
    };
    network.is_told_at("b", SCHEDULED_KIND, scheduled);
    let waits = Pending {
        height: 5,
        change,
        by: None,
    };
    let event: Pending = abi::decode(&scheduled.event).expect("programs: a change that waits");
    assert_eq!(event, waits);

    let program = "b".to_owned();
    let cancel = Op::Cancel { height: 5, program };
    let told = network.tells_of(vote(2), &cancel);
    let [ended] = told.as_slice() else {
        panic!("programs: that a change ended is told once, not {told:?}");
    };
    network.is_told_at("b", ENDED_KIND, ended);
    let event: ChangeEnded = abi::decode(&ended.event).expect("programs: a change that ended");
    let taken_back = ChangeEnded {
        height: 5,
        program: "b".into(),
        unlanded: Some(Why::Cancelled { by: None }),
    };
    assert_eq!(event, taken_back);
}

/// By a read list of whoever fills the access role.
pub fn a_name_kept_from_someone_is_in_no_answer_to_them<P: Program>() {
    use access_role::{Query as Lists, Reply as Answer};
    const STRANGER: [u8; 32] = [9; 32];
    let network = Network::<P>::founded();
    let code = network.held(b"new code");
    for name in ["a", "b"] {
        network.does(vote(1), &at(5, set(name, code), network.ran(name)));
    }
    let lists = |_: Env, asked: &[u8]| {
        let Ok(Lists::Readable { reader }) = abi::decode(asked) else {
            panic!("programs: access is asked what someone may read");
        };
        let is_stranger = reader == Reader::Key(STRANGER.to_vec());
        let unread = is_stranger.then(|| "b".to_owned()).into_iter().collect();
        let readable = Readable {
            account: None,
            unread,
        };
        Ok(abi::encode(&Answer::Readable(readable)))
    };
    let access = MockHost::role(role::ACCESS);
    let mut mock = network.host.borrow_mut();
    mock.siblings.insert(access, Box::new(lists));
    drop(mock);

    let sees = |key: [u8; 32]| {
        let asks = |query: Query| -> Reply {
            let env = env(&program(), 2, Origin::Signed(key.to_vec()), None);
            ask_in::<P, Reply>(&network.host, env, &query)
                .unwrap_or_else(|e| panic!("programs: {query:?}: {e:?}"))
        };
        let page = PageRequest::first(20);
        let mut seen = Vec::new();
        if let Reply::Roster { programs, .. } = asks(Query::Roster) {
            seen.extend(programs.into_iter().map(|entry| entry.program));
        }
        if let Reply::Sources { programs, .. } = asks(Query::Sources) {
            seen.extend(programs.into_iter().map(|built| built.program));
        }
        if let Reply::Sections(page) = asks(Query::Sections { page: page.clone() }) {
            seen.extend(page.items.into_iter().map(|row| row.program));
        }
        if let Reply::Program { entry, .. } = asks(Query::Program("b".into())) {
            seen.extend(entry.map(|entry| entry.program));
        }
        let of = Which::Waiting;
        let changes = Query::Changes {
            of,
            page: page.clone(),
        };
        if let Reply::Changes { page, .. } = asks(changes) {
            let courses = page.items.iter().filter_map(Open::read);
            seen.extend(courses.map(|course| course.change.program().to_owned()));
        }
        let named = Query::Names {
            names: vec!["b".into()],
            at_height: None,
        };
        if let Reply::Names(names) = asks(named) {
            let names = names.iter().filter_map(Open::read);
            seen.extend(names.filter_map(|name| name.program.map(|entry| entry.program)));
        }
        let carries = Query::Carries {
            programs: vec!["b".into()],
            sections: vec![SOURCE.into()],
            page,
        };
        if let Reply::Carries(page) = asks(carries) {
            seen.extend(page.items.into_iter().map(|row| row.program));
        }
        seen.into_iter().filter(|name| name == "b").count()
    };
    assert_eq!(sees(VALIDATOR), 7, "programs: every answer names b");
    assert_eq!(sees(STRANGER), 0, "programs: and none to the stranger");
}
