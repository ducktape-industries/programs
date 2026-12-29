// The suite run on the reference programs.

use conformance::env;
use program::{
    AccountNumber, BlobId, Error, HashKind, MockChain, MockHost, Origin, Principal, Program, Scheme,
};
use programs_contract::{Entry, View};
use valset_contract::Member;

const VALIDATOR: u8 = 5;

struct Identity;

impl Identity {
    fn run(host: &MockHost, key: &[u8], as_: Option<AccountNumber>, op: identity::Op) -> u64 {
        let env = env(
            "identity",
            1,
            Origin::Signed(key.to_vec()),
            as_.map(Principal::Account),
        );
        identity::Identity::execute(&host.exec(env), op).unwrap();
        let output = host.take_output();
        if output.is_empty() {
            0
        } else {
            abi::decode(&output).unwrap()
        }
    }

    fn add_key(key: &[u8], account: AccountNumber) -> identity::Op {
        identity::Op::AddKey {
            scheme: Scheme::Ed25519,
            label: None,
            consent: identity::Consent {
                key: key.to_vec(),
                account,
                expires_at: u64::MAX,
                proof: vec![],
            },
        }
    }

    fn get(host: &MockHost, number: AccountNumber) -> identity::Account {
        let env = env("identity", 1, Origin::Root, None);
        match identity::Identity::query(&host.query(env), identity::Query::Get { number }) {
            Ok(identity::Reply::Account(Some(account))) => account,
            other => panic!("Get({number}) answers the account, not {other:?}"),
        }
    }

    fn as_manager(host: &MockHost, agent: AccountNumber, op: identity::Op) {
        let identity::Control::Program { manager, .. } = Self::get(host, agent).control else {
            panic!("{agent} is a program account");
        };
        let key = Self::get(host, manager).keys()[0].key.clone();
        Self::run(host, &key, Some(manager), op);
    }

    fn user(host: &MockHost, key: &[u8]) -> AccountNumber {
        let op = identity::Op::Create {
            name: "user".into(),
            scheme: Scheme::Ed25519,
        };
        Self::run(host, key, None, op)
    }
}

impl conformance::identity::Fixture for Identity {
    type Program = identity::Identity;

    fn host(&self) -> MockHost {
        let host = MockHost::default();
        host.borrow_mut().verifier = Some(Box::new(|_, _, _, _, _| true));
        host.sibling::<valset::Valset>("valset", &MockHost::default());
        host.sibling::<halo::Halo>("halo", &MockHost::default());
        host
    }

    fn account(&self, host: &MockHost, key: &[u8]) -> AccountNumber {
        Self::user(host, key)
    }

    fn stopped(&self, host: &MockHost, key: &[u8]) -> AccountNumber {
        let agent = self.managed(host, key);
        Self::as_manager(host, agent, identity::Op::Suspend { account: agent });
        agent
    }

    fn drop_key(&self, host: &MockHost, account: AccountNumber, key: &[u8]) {
        let spare = [key, b"'s spare"].concat();
        Self::run(host, &spare, None, Self::add_key(key, account));
        let remove = identity::Op::RemoveKey {
            account,
            key: key.to_vec(),
        };
        Self::run(host, key, Some(account), remove);
    }

    fn managed(&self, host: &MockHost, key: &[u8]) -> AccountNumber {
        let manager_key = [key, b"'s manager"].concat();
        let manager = Self::user(host, &manager_key);
        let create = identity::Op::CreateAgent {
            name: "agent".into(),
        };
        let agent = Self::run(host, &manager_key, Some(manager), create);
        Self::as_manager(host, agent, Self::add_key(key, agent));
        agent
    }

    fn revoke(&self, host: &MockHost, account: AccountNumber) {
        Self::as_manager(host, account, identity::Op::Revoke { account });
    }

    fn script(&self, host: &MockHost, account: AccountNumber, program: &str) {
        let op = identity::Op::SetScript {
            account,
            script: Some(identity::Script {
                calls: program.into(),
                config: String::new(),
            }),
        };
        Self::as_manager(host, account, op);
    }
}

#[test]
fn identity_fills_the_identity_role() {
    conformance::identity::run(&Identity);
}

struct Valset;

impl Valset {
    fn run(host: &MockHost, signer: &[u8], op: valset::Op) -> Result<Vec<u8>, Error> {
        let env = env("valset", 1, Origin::Signed(signer.to_vec()), None);
        valset::Valset::execute(&host.exec(env), op)?;
        Ok(host.take_output())
    }

    fn validators(host: &MockHost) -> Vec<Vec<u8>> {
        let env = env("valset", 1, Origin::Root, None);
        match valset::Valset::query(&host.query(env), valset::Query::Validators) {
            Ok(valset::Reply::Validators(validators)) => validators,
            other => panic!("Validators answers Validators, not {other:?}"),
        }
    }

    fn pass(host: &MockHost, motion: valset::Motion) -> Result<(), Error> {
        for voter in Self::validators(host) {
            let output = Self::run(host, &voter, valset::Op::Vote(motion.clone()))?;
            let voted: valset::Voted = abi::decode(&output).unwrap();
            if voted == valset::Voted::Enacted {
                return Ok(());
            }
        }
        Err(program::wrong_state(
            "every validator voted and the motion did not pass",
        ))
    }

    fn follows(host: &MockHost, key: &[u8], caught_up: u64) -> Result<(), Error> {
        use abi::carrier;
        let runs = carrier::Runs {
            commit: None,
            core: None,
            protocol: abi::version::Version::Limits as u64,
            leaves: valset::Later(None),
            went_back: valset::Later(None),
            starts_again: valset::Later(false),
            caught_up: valset::Later(Some(caught_up)),
        };
        let told = carrier::valset::Act::Runs(valset::Open::of(&runs));
        let env = env("valset", 1, Origin::Signed(key.to_vec()), None);
        valset::Valset::carrier(&host.exec(env), carrier::Act::Valset(told))
    }

    fn invite(host: &MockHost, invitee: &[u8]) -> valset::Invite {
        host.borrow_mut().verifier = Some(Box::new(|_, key, _, message, signature| {
            signature == [key, message].concat()
        }));
        let issuer = Self::validators(host).remove(0);
        let grant = valset::Grant {
            network: env("valset", 1, Origin::Root, None).chain_id,
            nonce: invitee[..16].try_into().unwrap(),
            expires: u64::MAX,
        };
        let signature = [issuer.as_slice(), &grant.preimage()].concat();
        valset::Invite {
            issuer,
            grant,
            signature,
        }
    }
}

impl conformance::validators::Fixture for Valset {
    type Program = valset::Valset;

    fn seat(&self, host: &MockHost, member: Member) -> Result<(), Error> {
        let enroll = valset::Op::Enroll {
            address: member.address,
            halo: member.halo,
            invite: Some(Self::invite(host, &member.key)),
        };
        Self::run(host, &member.key, enroll)?;
        Self::follows(host, &member.key, 0)?;
        for voter in Self::validators(host) {
            let key = member.key.clone();
            let promote = valset::Op::Vote(valset::Motion::Promote { key });
            Self::run(host, &voter, promote)?;
        }
        Self::follows(host, &member.key, 1)
    }

    fn unseat(&self, host: &MockHost, key: &[u8]) -> Result<(), Error> {
        Self::pass(host, valset::Motion::Demote { key: key.to_vec() })
    }
}

#[test]
fn valset_fills_the_validators_role() {
    conformance::validators::run(&Valset);
}

struct Programs {
    blobs: MockHost,
}

impl Programs {
    fn new() -> Programs {
        let valset = MockHost::default();
        let genesis = valset::Genesis {
            validators: vec![Member {
                key: vec![VALIDATOR; 32],
                address: None,
                halo: "validator.example.org:9100".into(),
            }],
            member_cap: 4,
            queries: valset_contract::QueryPolicy::Signed,
        };
        valset::Valset::init(
            &valset.exec(conformance::root("valset", 0)),
            &abi::encode(&genesis),
        )
        .unwrap();
        let blobs = MockHost::default();
        blobs.sibling::<valset::Valset>(MockHost::role(abi::role::VALIDATORS), &valset);
        Programs { blobs }
    }

    fn blobs(&self, op: blobs::Op, signer: Vec<u8>) -> Result<Vec<u8>, Error> {
        let env = env(
            "blobs",
            1,
            Origin::Signed(signer),
            Some(Principal::Account(1)),
        );
        blobs::Blobs::execute(&self.blobs.exec(env), op)?;
        Ok(self.blobs.take_output())
    }

    fn run(host: &MockHost, height: u64, op: programs::Op) -> Result<(), Error> {
        let validators = Origin::Program(MockHost::role(abi::role::VALIDATORS));
        let env = env("programs", height, validators, None);
        programs::Programs::execute(&host.exec(env), op)
    }

    fn schedule(
        host: &MockHost,
        height: u64,
        at: u64,
        change: programs::Change,
    ) -> Result<(), Error> {
        let validators = Origin::Program(MockHost::role(abi::role::VALIDATORS));
        let read = host.query(env("programs", height, validators, None));
        let asked = programs::Query::At(at - 1);
        let running = match programs::Programs::query(&read, asked)? {
            programs::Reply::Programs(running) => running,
            other => panic!("programs: At answers Programs, not {other:?}"),
        };
        let expected = running
            .into_iter()
            .find(|entry| entry.program == change.program())
            .map(|entry| entry.code);
        let scheduled = programs::Scheduled { height: at, change };
        let op = programs::Op::ScheduleOver {
            scheduled,
            expected,
        };
        Self::run(host, height, op)
    }
}

impl conformance::programs::Fixture for Programs {
    type Program = programs::Programs;

    fn hold(&self, host: &MockHost, body: &[u8]) -> Result<BlobId, Error> {
        host.sibling::<blobs::Blobs>(MockHost::role(abi::role::BLOBS), &self.blobs);
        let framed = blob::frame(programs::CODE_KIND, body).unwrap();
        let entry = blobs::Entry::of(&framed).unwrap();
        let code = entry.id;
        let put = blobs::Op::Put { blobs: vec![entry] };
        let bundle: u64 = abi::decode(&self.blobs(put, vec![1; 32])?).unwrap();
        self.blobs(blobs::Op::Receipt { bundle }, vec![VALIDATOR; 32])?;
        let ctx = host.exec(env("programs", 1, Origin::Root, None));
        let kept = ctx.blob_put(HashKind::Sha256, programs::CODE_KIND, body.to_vec())?;
        assert_eq!(kept, code);
        Ok(code)
    }

    fn set(&self, host: &MockHost, height: u64, at: u64, entry: Entry) -> Result<(), Error> {
        Self::schedule(host, height, at, programs::Change::Set(entry))
    }

    fn remove(&self, host: &MockHost, height: u64, at: u64, program: &str) -> Result<(), Error> {
        let change = programs::Change::Remove(program.into());
        Self::schedule(host, height, at, change)
    }

    fn set_hook(&self, host: &MockHost, height: u64, at: u64, program: &str) -> Result<(), Error> {
        let change = programs::Change::SetHook(program.into());
        Self::schedule(host, height, at, change)
    }

    fn remove_hook(
        &self,
        host: &MockHost,
        height: u64,
        at: u64,
        program: &str,
    ) -> Result<(), Error> {
        let change = programs::Change::RemoveHook(program.into());
        Self::schedule(host, height, at, change)
    }

    fn views(&self, host: &MockHost, height: u64) -> Vec<View> {
        let env = env("programs", height, Origin::Root, None);
        let query = programs::Query::ViewsAt { at_height: height };
        match programs::Programs::query(&host.query(env), query).unwrap() {
            programs::Reply::Views(views) => views,
            other => panic!("Views answers Views, not {other:?}"),
        }
    }
}

#[test]
fn program_programs_fills_the_programs_role() {
    conformance::programs::run(&Programs::new());
}

struct Awaits;

impl conformance::awaits::Fixture for Awaits {
    type Program = awaits::Awaits;

    fn host(&self) -> MockHost {
        MockHost::default()
    }
}

#[test]
fn awaits_fills_the_awaits_role() {
    conformance::awaits::run(&Awaits);
}

struct Halo;

impl conformance::halo::Fixture for Halo {
    type Program = halo::Halo;

    fn host(&self) -> MockHost {
        MockHost::default()
    }
}

#[test]
fn halo_fills_the_halo_role() {
    conformance::halo::run(&Halo);
}

struct Scheduler;

impl conformance::scheduler::Fixture for Scheduler {
    type Program = scheduler::Scheduler;

    fn host(&self) -> MockHost {
        MockHost::default()
    }
}

#[test]
fn scheduler_fills_the_scheduler_role() {
    conformance::scheduler::run(&Scheduler);
}

// the policy `let_in` made
#[derive(Default)]
struct Ownership(std::cell::Cell<ownership::PolicyId>);

impl conformance::ownership::Fixture for Ownership {
    type Program = ownership::Ownership;

    fn chain(&self) -> MockChain {
        use conformance::ownership::{LISTED, OTHER, OWNER};
        let chain = founded();
        chain.hold(b"owner".to_vec(), OWNER);
        chain.hold(b"other".to_vec(), OTHER);
        chain.hold(b"listed".to_vec(), LISTED);
        chain
    }

    fn transfer(&self, chain: &MockChain, program: &str, key: &[u8]) {
        let op = ownership::Op::Transfer {
            program: program.into(),
            key: key.to_vec(),
            to: ownership::Party::Account(conformance::ownership::OTHER),
        };
        by_owner(chain, &op);
    }

    fn let_in(&self, chain: &MockChain, program: &str, key: &[u8]) {
        let listed = ownership::Party::Account(conformance::ownership::LISTED);
        let made = ownership::Op::Create {
            name: "let in".into(),
            write: ownership::Writers::Listed(vec![listed]),
        };
        self.0.set(abi::decode(&by_owner(chain, &made)).unwrap());
        let linked = ownership::Op::Relink {
            program: program.into(),
            key: key.to_vec(),
            policy: self.0.get(),
        };
        by_owner(chain, &linked);
    }

    fn open_up(&self, chain: &MockChain) {
        let opened = ownership::Op::Edit {
            policy: self.0.get(),
            name: "let in".into(),
            write: ownership::Writers::Anyone,
        };
        by_owner(chain, &opened);
    }
}

fn by_owner(chain: &MockChain, op: &ownership::Op) -> Vec<u8> {
    let owner = Origin::Signed(b"owner".to_vec());
    chain.submit(owner, ownership::PROGRAM, op).unwrap()
}

fn founded() -> MockChain {
    let mut chain = MockChain::founded(MockHost::roles());
    identity_contract::mock::answer_identity(&chain);
    chain.seat::<programs_contract::mock::Renamer>("programs");
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    chain.seat::<access::Access>(access::PROGRAM);
    chain.init(ownership::PROGRAM, &()).unwrap();
    chain.register("keeper", 100);
    chain.register("valset", 101);
    chain
}

#[test]
fn ownership_fills_the_ownership_role() {
    conformance::ownership::run(&Ownership::default());
}

struct Access;

impl conformance::access::Fixture for Access {
    type Program = access::Access;

    fn chain(&self) -> MockChain {
        use conformance::access::{ADMITTED, OTHER, key};
        let chain = founded();
        chain.hold(key(ADMITTED), ADMITTED);
        chain.hold(key(OTHER), OTHER);
        chain
    }

    fn list(&self, chain: &MockChain, name: &str) {
        let made = ownership::Op::Create {
            name: name.into(),
            write: ownership::Writers::Owner,
        };
        let admitted = Origin::Signed(conformance::access::key(conformance::access::ADMITTED));
        let policy = chain.submit(admitted, ownership::PROGRAM, &made).unwrap();
        let listed = access::Op::SetReaders {
            program: name.into(),
            policy: Some(abi::decode(&policy).unwrap()),
        };
        let vote = Origin::Program("valset".into());
        chain.submit(vote, access::PROGRAM, &listed).unwrap();
    }
}

#[test]
fn access_fills_the_access_roles_read_half() {
    conformance::access::run(&Access);
}

struct Blobs;

impl conformance::blobs::Fixture for Blobs {
    type Program = blobs::Blobs;

    fn host(&self) -> MockHost {
        MockHost::default()
    }
}

#[test]
fn blobs_fills_the_blobs_role() {
    conformance::blobs::run(&Blobs);
}

struct Sessions;

impl conformance::sessions::Fixture for Sessions {
    type Program = sessions::Sessions;

    fn host(&self) -> MockHost {
        MockHost::default()
    }
}

#[test]
fn sessions_fills_the_sessions_role() {
    conformance::sessions::run(&Sessions);
}

struct Crosspond;

impl conformance::crosspond::Fixture for Crosspond {
    type Program = crosspond::Crosspond;

    fn chain(&self) -> MockChain {
        let roles = MockHost::roles_with(abi::role::CROSSPOND, crosspond::PROGRAM);
        let mut chain = MockChain::founded(roles);
        identity_contract::mock::answer_identity(&chain);
        chain.seat_awaiting::<crosspond::Crosspond>(crosspond::PROGRAM);
        chain.seat::<crosspond_rig::halo::Halo>(halo::PROGRAM);
        chain.register("valset", 101);
        let here: crosspond::NetworkId = [0x11; 32];
        chain.init(crosspond::PROGRAM, &here).unwrap();
        chain
    }

    fn link(
        &self,
        chain: &MockChain,
        network: crosspond::NetworkId,
        name: &str,
    ) -> crosspond::LinkId {
        let open = crosspond::Op::Open {
            network,
            name: name.into(),
            epoch_length: 4,
            epoch: 0,
            kind: crosspond::CertificateKind::Ed25519SimplexFinalize,
            validators: vec![vec![VALIDATOR; 32]],
            peer: None,
        };
        let vote = Origin::Program("valset".into());
        let opened = chain.submit(vote, crosspond::PROGRAM, &open).unwrap();
        abi::decode(&opened).unwrap()
    }
}

#[test]
fn crosspond_fills_the_crosspond_roles_read_half() {
    conformance::crosspond::run(&Crosspond);
}
