//! forge, the scheduler and the subscriptions role on one [`MockChain`]: once subscribed, the role
//! keeps every activity forge announces, in the frame that announced it. The
//! chain's roster is identity's: each key the account it holds, the
//! harness keys ([`HOLDERS`](super::HOLDERS)) from the start, each program
//! its account ([`PROGRAMS`]) and each agent its standing ([`agent`](MemorySandbox::agent)).
//! An agent writes through [`Runner`], the program that runs it.

use identity_contract::mock::Profiles as _;
use identity_contract::{Category, Kind, Profile, Script, Standing};
use program::within::Sealed;
use program::{Env, Error, MockChain, Origin, Principal, Program, ProgramId, Reply, Roles};
use program::{ExecCtx, MockHost, QueryCtx};
use subscriptions_trait::{Announced, Hears, Op as Subscribing};
use valset_contract::{Limits, QueryPolicy};

pub const VALIDATORS: &str = "valset";

const LIMITS: store::Item<Option<Limits>> = store::Item::new("limits");

/// What fills the validators' role: it says what a run may spend, the default until a test
/// [sets it](MemorySandbox::limit_runs_to).
pub struct Validators;

impl Program for Validators {
    const NAME: &'static str = VALIDATORS;
    type Op = ();
    type Query = valset_contract::Query;
    type Reply = valset_contract::Reply;

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(ctx: &QueryCtx, asked: Self::Query) -> Result<Self::Reply, Error> {
        match asked {
            valset_contract::Query::Limits => Ok(valset_contract::Reply::Limits {
                now: LIMITS.get(ctx)?.unwrap_or(Some(Limits::default())),
                next: None,
            }),
            valset_contract::Query::QueryPolicy => {
                Ok(valset_contract::Reply::QueryPolicy(QueryPolicy::Signed))
            }
            _ => Err(Error::new(
                program::code::UNSUPPORTED,
                "only what a run may spend and who may ask is asked here",
            )),
        }
    }
}

pub struct MemorySandbox {
    pub chain: MockChain,
    pub forge: MockHost,
    pub watcher: MockHost,
    pub access: MockHost,
    pub runner: MockHost,
}

/// The program that runs the sandbox's agents.
pub const RUNNER: &str = "runner";

/// A program that runs agents, as harness does: each op is one forge op it
/// sends for the agent it names, acting as that agent's account.
pub struct Runner;

impl Program for Runner {
    const NAME: &'static str = RUNNER;
    type Op = (u64, forge::Op);
    type Query = ();
    type Reply = ();

    fn execute(ctx: &ExecCtx, (agent, op): (u64, forge::Op)) -> Result<(), Error> {
        ctx.emit_as(agent, forge::PROGRAM, &op, Reply::None);
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

pub const WATCHER: &str = "watcher";

const HEARD: store::Item<Vec<Announced>> = store::Item::new("heard");
const LISTENING: store::Item<bool> = store::Item::new("listening");

/// The subscriptions role, as task subscribes at it: once subscribed it keeps every activity forge
/// announces.
pub struct Watcher;

impl Program for Watcher {
    const NAME: &'static str = WATCHER;
    type Op = ();
    type Query = ();
    type Reply = Vec<Announced>;
    const IMPLEMENTS: Option<program::implements::Implements> =
        Some(program::implements!(Watcher: subscriptions_trait));

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<Announced>, Error> {
        Ok(HEARD.get(ctx)?.unwrap_or_default())
    }
}

impl subscriptions_trait::Subscriptions for Watcher {
    fn announce(
        ctx: &ExecCtx,
        announced: subscriptions_trait::Announced,
        _: Option<Vec<u64>>,
    ) -> Result<(), Error> {
        if LISTENING.get(ctx)?.unwrap_or(false) {
            let mut heard = HEARD.get(ctx)?.unwrap_or_default();
            heard.push(announced);
            HEARD.put(ctx, &heard);
        }
        Ok(())
    }

    fn subscribe(
        ctx: &ExecCtx,
        _: subscriptions_trait::Place,
        _: subscriptions_trait::Hears,
    ) -> Result<(), Error> {
        LISTENING.put(ctx, &true);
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

pub const CHECKS: &str = "checks";
pub const CHECKS_ACCOUNT: u64 = 905;

const EVENTS: store::Item<Vec<forge::Watched>> = store::Item::new("events");
const REFUSED_CHANGE: store::Item<u64> = store::Item::new("refused-change");
const REFUSES_ALL: store::Item<bool> = store::Item::new("refuses-all");
const IS_OFF: store::Item<bool> = store::Item::new("is-off");

/// What fills the role `ci`: it keeps each event forge tells it, and refuses those it was told to.
pub struct Checks;

impl Program for Checks {
    const NAME: &'static str = CHECKS;
    type Op = forge_ci_contract::Op;
    type Query = forge_ci_contract::Query;
    type Reply = forge_ci_contract::Reply;

    fn execute(ctx: &ExecCtx, op: forge_ci_contract::Op) -> Result<(), Error> {
        let forge_ci_contract::Op::Happened { events: told } = op else {
            return Ok(());
        };
        let refused = REFUSED_CHANGE.get(ctx)?;
        let of_it = |event: &forge::Watched| matches!(event, forge::Watched::Staged { n, .. } if Some(*n) == refused);
        if told.iter().any(of_it) {
            return Err(program::wrong_state("it runs no checks here"));
        }
        if REFUSES_ALL.get(ctx)?.unwrap_or(false) {
            return Err(program::wrong_state("it is broken\nand says more"));
        }
        let mut events = EVENTS.get(ctx)?.unwrap_or_default();
        events.extend(told);
        EVENTS.put(ctx, &events);
        Ok(())
    }

    fn query(ctx: &QueryCtx, asked: Self::Query) -> Result<Self::Reply, Error> {
        match asked {
            forge_ci_contract::Query::Enrolled { .. } => {
                let is_off = IS_OFF.get(ctx)?.unwrap_or(false);
                let turned_on = forge_ci_contract::Enrolment { by: 11, height: 1 };
                let turned_on = (!is_off).then(|| turned_on.into());
                Ok(forge_ci_contract::Reply::Enrolled(turned_on))
            }
            _ => Err(program::wrong_state(
                "it is asked whether it is on, no more",
            )),
        }
    }
}

/// The person every agent of the roster is managed by.
pub const AGENT_MANAGER: u64 = 11;

/// The account identity registered for each program.
pub const PROGRAMS: [(&str, u64); 5] = [
    (forge::PROGRAM, 900),
    ("watcher", 901),
    ("access", 902),
    (CHECKS, CHECKS_ACCOUNT),
    (scheduler::PROGRAM, 906),
];

/// The program whose account `number` is.
pub fn program_of(number: u64) -> Option<&'static str> {
    PROGRAMS
        .iter()
        .find(|(_, account)| *account == number)
        .map(|(program, _)| *program)
}

impl Default for MemorySandbox {
    fn default() -> Self {
        MemorySandbox::with_roles(MockHost::roles())
    }
}

impl MemorySandbox {
    /// The sandbox on a chain founded with `roles`.
    pub fn with_roles(roles: Roles) -> Self {
        let roles = MockHost::roles_and(roles, subscriptions_trait::NAME, WATCHER);
        let mut chain = MockChain::founded(roles);
        identity_contract::mock::answer_identity(&chain);
        let forge = chain.seat_awaiting::<forge::Forge>(forge::PROGRAM);
        let watcher = chain.seat::<Watcher>(WATCHER);
        let access = chain.seat::<access::Access>("access");
        let runner = chain.seat::<Runner>(RUNNER);
        chain.seat::<Checks>(CHECKS);
        chain.seat::<Validators>(VALIDATORS);
        chain.seat::<awaits::Awaits>(awaits::PROGRAM);
        chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
        for (key, account) in super::HOLDERS {
            chain.hold(key, account);
        }
        for (program, number) in PROGRAMS {
            chain.register(program, number);
        }
        MemorySandbox {
            chain,
            forge,
            watcher,
            access,
            runner,
        }
    }
}

pub fn roles_with_checks() -> Roles {
    MockHost::roles_with(forge_ci_contract::ROLE, CHECKS)
}

pub fn without_access(roles: Roles) -> Roles {
    roles
        .iter()
        .filter(|(role, _)| *role != abi::role::ACCESS)
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .collect()
}

impl MemorySandbox {
    pub fn with_checks() -> Self {
        MemorySandbox::with_roles(roles_with_checks())
    }

    /// The sandbox as a network is founded: no program fills the access role, and ownership's
    /// policies alone say who may write.
    pub fn as_founded_networks_are(roles: Roles) -> Self {
        let mut sandbox = MemorySandbox::with_roles(without_access(roles));
        sandbox
            .chain
            .seat::<ownership::Ownership>(ownership::PROGRAM);
        sandbox
    }

    pub fn limit_runs_to(&self, limits: Option<Limits>) {
        let ctx = self.chain.host(VALIDATORS).exec(MockHost::env(VALIDATORS));
        LIMITS.put(&ctx, &limits);
    }

    pub fn checks_refuse_change(&self, n: u64) {
        REFUSED_CHANGE.put(&self.checks(), &n);
    }

    pub fn checks_are_off(&self) {
        IS_OFF.put(&self.checks(), &true);
    }

    pub fn checks_refuse_all(&self) {
        REFUSES_ALL.put(&self.checks(), &true);
    }

    fn checks(&self) -> ExecCtx {
        self.chain.host(CHECKS).exec(MockHost::env(CHECKS))
    }

    pub fn told_to_checks(&self) -> Vec<forge::Watched> {
        EVENTS.get(&self.checks()).unwrap().unwrap_or_default()
    }

    pub fn list_writers(
        &self,
        owner: &[u8],
        repo: &str,
        writers: &[Principal],
    ) -> Result<(), Error> {
        self.list_on(owner, &forge::repo_key(repo), writers)
    }

    pub fn list_on(&self, owner: &[u8], key: &str, writers: &[Principal]) -> Result<(), Error> {
        let parties = writers
            .iter()
            .filter_map(Principal::account)
            .map(program::Party::Account)
            .collect::<Vec<_>>();
        let list = match parties.is_empty() {
            true => program::Ownership::Owner,
            false => program::Ownership::Listed(parties),
        };
        let set = access::Op::Set {
            program: forge::PROGRAM.into(),
            key: key.to_owned(),
            list: Some(list),
        };
        self.chain
            .submit(Origin::Signed(owner.to_vec()), "access", &set)
            .map(drop)
    }

    pub fn open_to_anyone(&self, owner: &[u8], repo: &str) -> Result<(), Error> {
        let set = access::Op::Set {
            program: forge::PROGRAM.into(),
            key: forge::repo_key(repo),
            list: Some(program::Ownership::Anyone),
        };
        self.chain
            .submit(Origin::Signed(owner.to_vec()), "access", &set)
            .map(drop)
    }

    /// Seats `key` in `account`, as identity would.
    pub fn hold(&self, key: &[u8], account: u64) {
        self.chain.hold(key, account);
    }

    /// An agent [`AGENT_MANAGER`] manages and [`Runner`] runs, with its
    /// standing.
    pub fn agent(&self, number: u64, standing: Standing) {
        self.chain.profile(Profile {
            number,
            name: format!("account {number}"),
            kind: Kind::Program {
                script: Some(Script {
                    calls: RUNNER.into(),
                    config: String::new(),
                }),
                manager: AGENT_MANAGER,
                category: Category::Agent,
                standing,
            },
        });
    }

    fn env(&self, height: u64) -> Env {
        Env {
            height,
            time: super::TIME,
            ..MockHost::env(forge::PROGRAM)
        }
    }

    /// A write to forge's host at `height`, signed by the system.
    pub fn exec(&self, height: u64) -> ExecCtx {
        self.forge.exec(self.env(height))
    }

    /// A read of forge's host at `height`.
    pub fn reads(&self, height: u64) -> QueryCtx {
        self.forge.query(Env {
            sender: None,
            ..self.env(height)
        })
    }

    /// Who `key` signs as: the account it holds, if any.
    pub fn principal(&self, key: &[u8]) -> Option<Principal> {
        let account = self.chain.book().keys.get(key).copied();
        account.map(Principal::Account)
    }

    pub fn watch(&self) {
        self.chain.at(0, super::TIME);
        let subscribe = Subscribing::Subscribe {
            at: ducklink::path(forge::PROGRAM, &[]).unwrap().into(),
            hears: Hears::All,
        };
        let watcher = Origin::Program(WATCHER.into());
        self.chain
            .submit(watcher, WATCHER, &Sealed::of::<Subscribing>(&subscribe))
            .unwrap();
    }

    pub fn announced(&self) -> Vec<Announced> {
        self.chain.query(WATCHER, &()).unwrap()
    }

    pub fn heard(&self) -> Vec<forge::Watched> {
        let announced = self.announced().into_iter();
        announced
            .filter(|said| !said.event.is_empty())
            .map(|said| abi::decode(&said.event).unwrap())
            .collect()
    }

    /// `agent`'s forge op in a block at `height`, sent by [`Runner`] as
    /// harness sends an agent's write: its frame is the runner's, acting as
    /// the agent's account.
    pub fn run_for(&self, agent: u64, height: u64, op: forge::Op) -> Result<Vec<u8>, Error> {
        self.chain.at(height, super::TIME);
        let anyone = Origin::Signed(super::STRANGER.to_vec());
        self.chain.submit(anyone, RUNNER, &(agent, op))
    }

    /// forge's op signed by `origin` in a block at `height`, and what it
    /// emitted, in one frame as the kernel runs it: forge's output, or the
    /// refusal that failed the frame (which left every host as it was).
    pub fn frame(
        &self,
        origin: Origin,
        height: u64,
        time: u64,
        op: &forge::Op,
    ) -> Result<Vec<u8>, Error> {
        self.chain.at(height, time);
        self.chain.submit(origin, forge::PROGRAM, op)
    }

    pub fn blob_count(&self) -> usize {
        self.forge.borrow().blobs.len()
    }
}
