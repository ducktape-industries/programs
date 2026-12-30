//! forge-ci and forge on one chain, a block at a time, with stand-ins for what forge-ci meets by
//! contract alone: the roster that holds its params, the rooms it tells, and the machine it hands
//! checks to.
#![allow(dead_code, unused_imports)]
use std::cell::Cell;

pub use abi::open::{Later, Open};
pub use forge::{CheckState, PageRequest, Revision};
pub use forge_ci::runner::{self, CheckOffer, CheckOutput, Ended, From, Keep};
pub use forge_ci::{
    Check, Event, ForgeCi, Listener as ListeningFile, Need, Op, Query, Reply, Run, State, Unstarted,
};
pub use program::{BlobId, Error, HashKind, MockChain, Origin, Principal, code};

use gitcore::wire::pktline;
use gitcore::{
    Commit, Hash, Kind, MemoryObjects, Mode, Object, Objects, Signature, Tree, TreeEntry,
};
use identity_contract::mock::Profiles as _;
use program::{ExecCtx, MockHost, Program, QueryCtx, carried_in};

pub use gitcore::Oid;

mod asker;
mod bakery;
mod listener;
mod machine;
mod rooms;
pub use asker::{ASKER, Ask, Asker, Sent};
pub use awaits_contract::{WorkEnd, WorkWent};
pub use bakery::{BAKERY, Bakery, CELLAR, NEWS, OVEN};
pub use listener::Listener;
pub use machine::{Asked, MACHINE, MACHINE_ACCOUNT, ToldMachine};
pub use rooms::{ROOMS, Red};

pub const REPO: &str = "project";
pub const MAIN: &[u8] = b"refs/heads/main";

pub const OWNER: (&[u8], u64) = (b"owner-key", 11);
pub const WRITER: (&[u8], u64) = (b"writer-key", 12);
pub const STRANGER: (&[u8], u64) = (b"stranger-key", 13);
pub const MAC: (&[u8], u64) = (b"mac-key", 4);

pub const CI_ACCOUNT: u64 = 903;
pub const FORGE_ACCOUNT: u64 = 900;

pub const BUILD: &str = r#"
[on]
push = ["main"]

[[jobs]]
id = "build"
runs-on = ["mac"]
runners = [4]
steps = ["make"]
"#;

pub const BUILD_THEN_SIGN: &str = r#"
[on]
push = ["main"]

[[jobs]]
id = "build"
runs-on = ["mac"]
runners = [4]
steps = ["make"]

[[jobs]]
id = "sign"
runs-on = ["sign"]
runners = [4]
needs = ["build"]
steps = ["sign"]
"#;

pub const ON_CHANGE: &str = r#"
[on]
change = ["opened", "updated"]

[[jobs]]
id = "build"
runs-on = ["mac"]
runners = [4]
steps = ["make"]
"#;

pub const ON_CHANGE_TWO_JOBS: &str = r#"
[on]
change = ["opened", "updated"]

[[jobs]]
id = "build"
runs-on = ["mac"]
runners = [4]
steps = ["make"]

[[jobs]]
id = "mac"
runs-on = ["mac"]
runners = [4]
steps = ["check"]
"#;

pub const ON_MERGE_ONLY: &str = r#"
[on]

[[jobs]]
id = "build"
runs-on = ["mac"]
runners = [4]
steps = ["make"]

[[jobs]]
id = "lint"
runs-on = ["mac"]
runners = [4]
steps = ["lint"]
"#;

/// The programs role as far as anyone here asks it: each program runs as it is named, none renamed,
/// and of the bakery alone it says which code runs.
struct Roster;

impl Program for Roster {
    const NAME: &'static str = "programs";
    type Op = ();
    type Query = programs_contract::Query;
    type Reply = programs_contract::Reply;

    fn query(
        _: &QueryCtx,
        query: programs_contract::Query,
    ) -> Result<programs_contract::Reply, Error> {
        match query {
            programs_contract::Query::Renames(_) => {
                Ok(programs_contract::Reply::Renames(Vec::new()))
            }
            programs_contract::Query::Program(program) => {
                let is_the_bakery = program == BAKERY;
                let entry = is_the_bakery.then(|| programs_contract::Entry {
                    program,
                    code: bakery::code_id(),
                    params: Vec::new(),
                });
                Ok(programs_contract::Reply::Program { height: 0, entry })
            }
            programs_contract::Query::CarriedBy { program, sections } => {
                let is_the_bakery = program == BAKERY;
                let carried = is_the_bakery.then(|| carried_in(&bakery::code(), &sections));
                Ok(programs_contract::Reply::CarriedBy(carried))
            }
            other => Err(Error::new(
                code::UNSUPPORTED,
                format!("the test's roster answers what was renamed, not {other:?}"),
            )),
        }
    }
}

/// What stands in the role before ci arrives: it hears forge and does nothing.
struct NoCiYet;

impl Program for NoCiYet {
    const NAME: &'static str = forge_ci::PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;

    fn execute(_: &ExecCtx, _: Op) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, _: Query) -> Result<Reply, Error> {
        let turned_on = forge_ci::Enrolment { by: 1, height: 1 };
        Ok(Reply::Enrolled(Some(turned_on.into())))
    }
}

pub struct World {
    pub chain: MockChain,
    pub store: MemoryObjects,
    height: Cell<u64>,
    written: i64,
}

fn bounds() -> forge::Bounds {
    forge::Bounds {
        max_objects: 10_000,
        max_delta_depth: 64,
        max_object_size: 1 << 20,
        push_walk: 1000,
        fetch_walk: 1000,
        merge_cost: 100_000,
        page_size: 128,
        log_walk: 1000,
        tree_walk: 256,
        diff_bytes: 4 << 20,
        blob_bytes: 1 << 20,
        record_bytes: 64 << 10,
    }
}

fn signed(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

pub fn read<T: borsh::BorshDeserialize>(row: &Open<T>) -> T {
    row.read().expect("a row this build wrote")
}

impl World {
    pub fn new() -> World {
        let world = World::off();
        world.enroll().unwrap();
        world
    }

    pub fn off() -> World {
        World::with(Some(MACHINE))
    }

    /// A network whose `runner` role this program fills, if any does.
    pub fn with(runner: Option<&str>) -> World {
        let mut world = World::before_ci(runner);
        world.ci_arrives();
        world.settle();
        world
    }

    pub fn ci_arrives(&mut self) {
        self.chain.seat_awaiting::<ForgeCi>(forge_ci::PROGRAM);
        self.chain.init(forge_ci::PROGRAM, &()).unwrap();
    }

    pub fn with_a_broken_scheduler() -> World {
        let world = World::off();
        world.break_the_scheduler();
        world
    }

    pub fn break_the_scheduler(&self) {
        let scheduler = self.chain.host(scheduler::PROGRAM);
        let next = b"next".to_vec();
        scheduler.borrow_mut().state.insert(next, vec![0xff]);
    }

    pub fn before_ci(runner: Option<&str>) -> World {
        let with_forge = MockHost::roles_with(forge_contract::ROLE, forge::PROGRAM);
        let with_ci = MockHost::roles_and(with_forge, forge_ci::ROLE, forge_ci::PROGRAM);
        let listener = subscriptions_trait::NAME;
        let with_listener = MockHost::roles_and(with_ci, listener, listener);
        let roles = match runner {
            Some(runner) => MockHost::roles_and(with_listener, runner_trait::NAME, runner),
            None => with_listener,
        };
        let mut chain = MockChain::founded(roles);
        chain.seat_awaiting::<forge::Forge>(forge::PROGRAM);
        chain.seat::<NoCiYet>(forge_ci::PROGRAM);
        chain.seat::<access::Access>("access");
        chain.seat::<awaits::Awaits>(awaits::PROGRAM);
        chain.seat::<ownership::Ownership>(ownership::PROGRAM);
        chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
        chain.seat::<Roster>("programs");
        chain.seat::<other_messaging::Board>(ROOMS);
        chain.seat::<Listener>(listener);
        chain.seat::<Bakery>(BAKERY);
        chain.seat_awaiting::<machine::Machine>(MACHINE);
        chain.seat_awaiting::<Asker>(ASKER);
        for (key, account) in [OWNER, WRITER, STRANGER, MAC] {
            chain.hold(key, account);
        }
        let programs = [
            (forge::PROGRAM, FORGE_ACCOUNT),
            ("access", 902),
            (forge_ci::PROGRAM, CI_ACCOUNT),
            (MACHINE, MACHINE_ACCOUNT),
            (ROOMS, 905),
            (BAKERY, 906),
        ];
        for (program, account) in programs {
            chain.register(program, account);
        }
        identity_contract::mock::answer_identity(&chain);
        chain.init(forge::PROGRAM, &bounds()).unwrap();
        let world = World {
            chain,
            store: MemoryObjects::new(Hash::Sha1),
            height: Cell::new(1),
            written: 0,
        };
        let create = forge::Op::Create {
            repo: REPO.into(),
            hash: HashKind::Sha1,
        };
        world.forge(&create).unwrap();
        let writers = access::Op::Set {
            program: forge::PROGRAM.into(),
            key: forge::repo_key(REPO),
            list: Some(program::Ownership::Listed(vec![program::Party::Account(
                WRITER.1,
            )])),
        };
        world
            .chain
            .submit(signed(OWNER.0), "access", &writers)
            .unwrap();
        world.list_the_writer_in_ownership();
        world
    }

    fn list_the_writer_in_ownership(&self) {
        let as_owner = |op: &ownership::Op| {
            let sent = self.chain.submit(signed(OWNER.0), ownership::PROGRAM, op);
            sent.unwrap()
        };
        let writer = ownership::Party::Account(WRITER.1);
        let listed = as_owner(&ownership::Op::Create {
            name: "writers".into(),
            write: ownership::Writers::Listed(vec![writer]),
        });
        as_owner(&ownership::Op::Relink {
            program: forge::PROGRAM.into(),
            key: forge::tables::CUSTODY.key(&REPO.to_owned()),
            policy: abi::decode(&listed).unwrap(),
        });
    }

    pub fn settle(&self) {
        let height = self.height.get() + 4;
        self.height.set(height);
        self.chain.at(height, height * 1000);
    }

    pub fn unsettled<O: borsh::BorshSerialize>(
        &self,
        key: &[u8],
        program: &str,
        op: &O,
    ) -> Result<Vec<u8>, Error> {
        self.chain.submit(signed(key), program, op)
    }

    pub fn by<O: borsh::BorshSerialize>(
        &self,
        key: &[u8],
        program: &str,
        op: &O,
    ) -> Result<Vec<u8>, Error> {
        let ran = self.unsettled(key, program, op);
        self.settle();
        ran
    }

    pub fn forge(&self, op: &forge::Op) -> Result<Vec<u8>, Error> {
        self.by(OWNER.0, forge::PROGRAM, op)
    }

    pub fn ci(&self, op: &Op) -> Result<Vec<u8>, Error> {
        self.by(OWNER.0, forge_ci::PROGRAM, op)
    }

    pub fn mac(&self, op: &Op) -> Result<Vec<u8>, Error> {
        self.by(MAC.0, forge_ci::PROGRAM, op)
    }

    pub fn agent(&self, account: u64) -> u64 {
        self.agent_of(account, "agents")
    }

    pub fn asks<O: borsh::BorshSerialize>(&self, program: &str, op: &O) -> Result<Vec<u8>, Error> {
        let answer = self.asks_unsettled(program, op);
        self.settle();
        answer
    }

    pub fn asks_unsettled<O: borsh::BorshSerialize>(
        &self,
        program: &str,
        op: &O,
    ) -> Result<Vec<u8>, Error> {
        let ask = Ask::Send {
            agent: self.agent_of(WRITER.1, ASKER),
            program: program.into(),
            op: abi::encode(op),
        };
        self.unsettled(OWNER.0, ASKER, &ask)
    }

    pub fn sent(&self) -> Vec<Sent> {
        self.chain.query(ASKER, &()).unwrap()
    }

    fn agent_of(&self, account: u64, runs_in: &str) -> u64 {
        use identity_contract::{Category, Kind, Profile, Script, Standing};
        self.chain.profile(Profile {
            number: account,
            name: "agent".into(),
            kind: Kind::Program {
                manager: OWNER.1,
                category: Category::Agent,
                standing: Standing::Active,
                script: Some(Script {
                    calls: runs_in.into(),
                    config: String::new(),
                }),
            },
        });
        account
    }

    pub fn as_agent(&self, account: u64, op: &forge::Op) -> Result<Vec<u8>, Error> {
        let ran = self
            .chain
            .submit_acting("agents", account, forge::PROGRAM, op);
        self.settle();
        ran
    }

    pub fn enroll(&self) -> Result<Vec<u8>, Error> {
        self.ci(&Op::Enroll {
            repo: REPO.into(),
            change: None,
        })
    }

    pub fn enroll_seeing_the_change(&self) -> u64 {
        let enroll = Op::Enroll {
            repo: REPO.into(),
            change: Some(1),
        };
        let started = self.ci(&enroll).unwrap();
        abi::decode(&started).expect("how many runs it started")
    }

    pub fn withdraw(&self) -> Result<Vec<u8>, Error> {
        self.ci(&Op::Withdraw { repo: REPO.into() })
    }

    pub fn start_the_change(&self, key: &[u8]) -> Result<u64, Error> {
        let start = Op::Start {
            repo: REPO.into(),
            change: 1,
        };
        let started = self.by(key, forge_ci::PROGRAM, &start)?;
        Ok(abi::decode(&started).expect("how many runs it started"))
    }

    pub fn unstarted(&self) -> Option<Unstarted> {
        let asked = Query::Unstarted {
            repo: REPO.into(),
            change: 1,
        };
        match self.ask(&asked) {
            Reply::Unstarted(unstarted) => unstarted,
            other => panic!("{other:?}"),
        }
    }

    pub fn ask(&self, query: &Query) -> Reply {
        self.chain.query(forge_ci::PROGRAM, query).unwrap()
    }

    pub fn ask_forge(&self, query: &forge::Query) -> forge::Reply {
        self.chain.query(forge::PROGRAM, query).unwrap()
    }
}

impl World {
    fn blob(&mut self, content: &[u8]) -> Oid {
        self.store.put(Kind::Blob, content).unwrap()
    }

    fn tree(&mut self, mut entries: Vec<(String, Mode, Oid)>) -> Oid {
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        let entries = entries.into_iter().map(|(name, mode, id)| TreeEntry {
            mode,
            name: name.into_bytes(),
            id,
        });
        let tree = Tree {
            entries: entries.collect(),
        };
        self.store.put(Kind::Tree, &tree.serialize()).unwrap()
    }

    pub fn commit(&mut self, parents: &[Oid], workflows: &[(&str, &str)]) -> Oid {
        self.written += 1;
        let mark = self.blob(b"x\n");
        let mut root = vec![(format!("t{}", self.written), Mode::Regular, mark)];
        if !workflows.is_empty() {
            let mut files = Vec::new();
            for (name, text) in workflows {
                let file = self.blob(text.as_bytes());
                files.push(((*name).to_owned(), Mode::Regular, file));
            }
            let files = self.tree(files);
            let folder = self.tree(vec![("workflows".into(), Mode::Directory, files)]);
            root.push((".forge".into(), Mode::Directory, folder));
        }
        let tree = self.tree(root);
        let signature = Signature {
            name: b"Ada".to_vec(),
            email: b"ada@example.com".to_vec(),
            time: self.written,
            offset_minutes: 0,
        };
        let commit = Commit {
            tree,
            parents: parents.to_vec(),
            author: signature.clone(),
            committer: signature,
            extra: Vec::new(),
            message: b"step\n".to_vec(),
        };
        self.store.put(Kind::Commit, &commit.serialize()).unwrap()
    }

    pub fn push_op(&self, old: Option<Oid>, new: Oid, branch: &str) -> forge::Op {
        let objects: Vec<Object> = self
            .store
            .ids()
            .map(|id| self.store.get(id).unwrap().unwrap())
            .collect();
        let pack = gitcore::pack::write(objects, Hash::Sha1).unwrap();
        let old = old.unwrap_or(Hash::Sha1.zero());
        let mut request = Vec::new();
        let line = format!("{old} {new} refs/heads/{branch}\0report-status");
        pktline::push(&mut request, line.as_bytes());
        request.extend_from_slice(pktline::flush());
        forge::Op::Push {
            repo: REPO.into(),
            request,
            pack: Some(self.chain.put_blob(forge::PACK_KIND, pack).unwrap()),
        }
    }

    pub fn push(&self, old: Option<Oid>, new: Oid, branch: &str) {
        self.forge(&self.push_op(old, new, branch)).unwrap();
        assert_eq!(self.head(branch), Some(new.to_hex()));
    }

    pub fn main_with(&mut self, workflow: &str) -> Oid {
        let tip = self.commit(&[], &[("ci.toml", workflow)]);
        self.push(None, tip, "main");
        tip
    }

    pub fn next_main(&mut self, parent: Oid, workflow: &str) -> Oid {
        let tip = self.commit(&[parent], &[("ci.toml", workflow)]);
        self.push(Some(parent), tip, "main");
        tip
    }

    pub fn head(&self, branch: &str) -> Option<String> {
        let asked = forge::Query::Refs {
            repo: REPO.into(),
            page: PageRequest::first(128),
        };
        let forge::Reply::Refs { page, .. } = self.ask_forge(&asked) else {
            panic!("refs answer Refs");
        };
        let name = format!("refs/heads/{branch}").into_bytes();
        let found = page.items.into_iter().find(|held| held.name == name);
        found.map(|held| held.target)
    }
}

impl World {
    pub fn open(&self, branch: &str) {
        self.open_into(branch, "main");
    }

    pub fn open_into(&self, branch: &str, into: &str) {
        self.forge(&forge::Op::ChangeOpen {
            repo: REPO.into(),
            from: Revision::Ref(format!("refs/heads/{branch}").into_bytes()),
            into: format!("refs/heads/{into}").into_bytes(),
            title: "Topic".into(),
            body: String::new(),
            reviewers: Vec::new(),
        })
        .unwrap();
    }

    pub fn require(&self, context: &str) {
        self.require_of(context, CI_ACCOUNT);
    }

    pub fn require_of(&self, context: &str, reporter: u64) {
        self.forge(&forge::Op::RequireStatus {
            repo: REPO.into(),
            context: context.into(),
            reporter: Principal::Account(reporter),
            required: true,
        })
        .unwrap();
    }

    pub fn ask_merge(&self, head: Oid) {
        self.forge(&merge_of(head)).unwrap();
    }

    pub fn review(&self, head: Oid, verdict: forge::Verdict) {
        let review = forge::Op::ReviewSubmit {
            repo: REPO.into(),
            n: 1,
            review: forge::ReviewDraft {
                commit_oid: head.to_hex(),
                base_oid: None,
                verdict,
                body: String::new(),
                comments: Vec::new(),
            },
        };
        self.by(WRITER.0, forge::PROGRAM, &review).unwrap();
    }

    pub fn ready_to_merge(&mut self, workflow: &str, required: &[&str], of: u64) -> Oid {
        let base = self.commit(&[], &[]);
        self.push(None, base, "main");
        let topic = self.commit(&[base], &[("ci.toml", workflow)]);
        self.push(None, topic, "topic");
        for context in required {
            self.require_of(context, of);
        }
        self.open("topic");
        topic
    }

    pub fn staged_with(&mut self, workflow: &str, required: &[&str]) -> String {
        let topic = self.ready_to_merge(workflow, required, CI_ACCOUNT);
        self.ask_merge(topic);
        self.staged().expect("the change is staged")
    }

    pub fn why_it_left_its_line(&self) -> Option<String> {
        let asked = forge::Query::MergeLeft {
            repo: REPO.into(),
            n: 1,
        };
        match self.ask_forge(&asked) {
            forge::Reply::MergeLeft { left, .. } => left.map(|left| left.reason),
            other => panic!("{other:?}"),
        }
    }

    pub fn staged(&self) -> Option<String> {
        let asked = forge::Query::MergeLine {
            repo: REPO.into(),
            into: MAIN.to_vec(),
            page: PageRequest::first(16),
        };
        match self.ask_forge(&asked) {
            forge::Reply::MergeLine { staged, .. } => staged.map(|staged| staged.commit),
            other => panic!("{other:?}"),
        }
    }

    pub fn change(&self) -> forge::Change {
        let asked = forge::Query::Change {
            repo: REPO.into(),
            n: 1,
            page: PageRequest::first(16),
        };
        match self.ask_forge(&asked) {
            forge::Reply::Change { change, .. } => change,
            other => panic!("{other:?}"),
        }
    }

    pub fn close(&self) {
        self.forge(&forge::Op::ChangeClose {
            repo: REPO.into(),
            n: 1,
        })
        .unwrap();
    }

    pub fn dispatch(&self, event_type: &str, payload: &[u8]) -> forge::Op {
        self.dispatch_at(event_type, payload, Revision::Ref(MAIN.to_vec()))
    }

    pub fn dispatch_at(&self, event_type: &str, payload: &[u8], at: Revision) -> forge::Op {
        forge::Op::Dispatch {
            repo: REPO.into(),
            event_type: event_type.into(),
            payload: payload.to_vec(),
            at,
        }
    }
}

impl World {
    pub fn checks(&self, commit: &str) -> Vec<Check> {
        let asked = Query::Checks {
            repo: REPO.into(),
            commit: commit.into(),
            page: PageRequest::default(),
        };
        match self.ask(&asked) {
            Reply::Checks(page) => page.items.iter().map(read).collect(),
            other => panic!("{other:?}"),
        }
    }

    pub fn check(&self, commit: &str, job: &str) -> Check {
        self.checks(commit)
            .into_iter()
            .filter(|check| check.job == job)
            .max_by_key(|check| check.id)
            .unwrap_or_else(|| panic!("no check of {job} at {commit}"))
    }

    pub fn check_by_id(&self, id: u64) -> Check {
        match self.ask(&Query::Check { id }) {
            Reply::Check(Some(check)) => read(&check),
            other => panic!("no check {id}: {other:?}"),
        }
    }

    pub fn jobs(&self, commit: &str) -> Vec<String> {
        let mut jobs: Vec<String> = (self.checks(commit).into_iter())
            .map(|check| check.job)
            .collect();
        jobs.sort();
        jobs
    }

    pub fn run(&self, id: u64) -> Option<Run> {
        match self.ask(&Query::Run { id }) {
            Reply::Run(run) => run.as_ref().map(read),
            other => panic!("{other:?}"),
        }
    }

    pub fn runs(&self, event: Event) -> Vec<Run> {
        let asked = Query::Runs {
            repo: REPO.into(),
            event,
            page: PageRequest::default(),
        };
        match self.ask(&asked) {
            Reply::Runs(page) => page.items.iter().map(read).collect(),
            other => panic!("{other:?}"),
        }
    }

    pub fn pushes(&self) -> Vec<Run> {
        self.runs(Event::Push {
            reference: MAIN.to_vec(),
        })
    }

    pub fn for_the_news(&self) -> Vec<Run> {
        let address = NEWS.to_owned();
        self.runs(Event::Announced { address })
    }

    pub fn listeners(&self, amiss: bool) -> Vec<ListeningFile> {
        let page = PageRequest::default();
        match self.ask(&Query::Listeners { amiss, page }) {
            Reply::Listeners(page) => page.items.iter().map(read).collect(),
            other => panic!("{other:?}"),
        }
    }

    pub fn listening(&self) -> ListeningFile {
        let mut files = self.listeners(false);
        assert_eq!(files.len(), 1, "one file listens");
        files.remove(0)
    }

    pub fn offered(&self, account: u64) -> Vec<CheckOffer> {
        let asked = Query::Offered {
            account,
            page: PageRequest::default(),
        };
        match self.ask(&asked) {
            Reply::Offered(page) => page.items.iter().map(read).collect(),
            other => panic!("{other:?}"),
        }
    }

    pub fn input_commit(&self, check: u64, path: &str) -> String {
        let Reply::Offer(Some(offer)) = self.ask(&Query::Offer { check }) else {
            panic!("check {check} is neither queued nor running");
        };
        let mut inputs = read(&offer).inputs.into_iter();
        match inputs.find(|input| input.path == path) {
            Some(runner::Input {
                from: From::Forge { commit, .. },
                ..
            }) => commit,
            other => panic!("{path}: {other:?}"),
        }
    }

    pub fn waiting_for_mac(&self) -> Vec<u64> {
        let offered = self.offered(MAC.1).into_iter();
        offered.map(|offer| offer.check).collect()
    }

    pub fn statuses(&self, commit: &str) -> Vec<(String, CheckState)> {
        let asked = forge::Query::Statuses {
            repo: REPO.into(),
            commit: commit.into(),
            page: PageRequest::first(64),
        };
        let forge::Reply::Statuses { page, .. } = self.ask_forge(&asked) else {
            panic!("statuses answer Statuses");
        };
        let reporter = Principal::Account(CI_ACCOUNT);
        (page.items.into_iter())
            .filter(|status| status.reporter == reporter)
            .map(|status| (status.context, status.state))
            .collect()
    }

    pub fn said_by_forge(&self, commit: &str) -> String {
        let asked = forge::Query::Statuses {
            repo: REPO.into(),
            commit: commit.into(),
            page: PageRequest::first(64),
        };
        let forge::Reply::Statuses { page, .. } = self.ask_forge(&asked) else {
            panic!("statuses answer Statuses");
        };
        let own = Principal::Account(FORGE_ACCOUNT);
        let mut said = page.items.into_iter();
        let found = said.find(|status| status.reporter == own);
        found.expect("forge said something").context
    }

    pub fn status(&self, commit: &str, context: &str) -> Option<CheckState> {
        let statuses = self.statuses(commit).into_iter();
        let mut named = statuses.filter(|(named, _)| named == context);
        named.next().map(|(_, state)| state)
    }
}

impl World {
    pub fn claim(&self, check: u64) {
        self.mac(&Op::Claim { check, at: None }).unwrap();
    }

    pub fn pass(&self, check: u64) {
        self.claim(check);
        self.mac(&passed(check)).unwrap();
    }

    pub fn fail(&self, check: u64) {
        self.claim(check);
        self.mac(&failed(check)).unwrap();
    }

    pub fn held(&self, blob: BlobId) -> usize {
        let ci = self.chain.host(forge_ci::PROGRAM).borrow();
        ci.lines.values().filter(|held| **held == blob).count()
    }

    pub fn built(&self, commit: &str, job: &str, code: &[u8]) -> BlobId {
        let check = self.check(commit, job).id;
        let blob = self.chain.put_blob("program", code.to_vec()).unwrap();
        self.claim(check);
        self.mac(&Op::Report {
            check,
            ended: Ended::Passed,
            summary: "ok".into(),
            log: None,
            outputs: vec![CheckOutput {
                path: "founding/forge.wasm".into(),
                blob,
                size: code.len() as u64,
            }],
        })
        .unwrap();
        blob
    }
}

pub fn passed(check: u64) -> Op {
    Op::Report {
        check,
        ended: Ended::Passed,
        summary: "ok".into(),
        log: Some(format!("/home/runner/{check}/log")),
        outputs: Vec::new(),
    }
}

pub fn failed(check: u64) -> Op {
    Op::Report {
        check,
        ended: Ended::Failed,
        summary: "exit code 101".into(),
        log: Some("/home/runner/checks/log".into()),
        outputs: Vec::new(),
    }
}

pub fn merge_of(head: Oid) -> forge::Op {
    forge::Op::MergeAsk {
        repo: REPO.into(),
        n: 1,
        expected_from: head.to_hex(),
    }
}

pub fn superseded_by(commit: Oid) -> CheckState {
    CheckState::Superseded {
        by: Some(commit.to_hex()),
    }
}
