//! The identity role: who the accounts are, who acts as each, and the ops that make one, change it and
//! stop it. The kernel and a node are told the same as whoever asks the role. [`run`] checks every rule
//! below, by the role's own ops.
use std::collections::BTreeSet;
use std::marker::PhantomData;

use abi::carrier;
use abi::kernel::identity::{Ask as Told, Read, Reply as Answer};
use identity_role::{
    Answering, Asked, Asker, AskingAnswer, Change, Computer, Consent, Contract, FOREIGN, Ground,
    HELLO_BYTES, KEY_CAME_KIND, KEY_GONE_KIND, Kind, Known, NamedOp, Nature, Op, Opening,
    Ownership, PageRequest, Party, Query, Ran, ReadsFor, Reference, Refusal, Reply,
    ResourceAddress, Rights, Script, SentAt, Sort, Standing, USER_CREATED_KIND, Which, ask,
};
use program::{AccountNumber, Ask, Env, Error, MockHost, Origin, Principal, Program, Scheme, code};

use crate::{carried, env, execute, has, kernel, root};

/// What the suite needs from the program beyond the role.
pub trait Fixture {
    type Program: Program;

    /// A founded host, whose verifier takes every signature.
    fn host(&self) -> MockHost;
}

/// A rule, and the features of the role it is about: a program that leaves one of them out is not held
/// to it.
type Rule<F> = (&'static [&'static str], fn(&F));

/// Every identity rule, each on a fresh host.
pub fn run<F: Fixture>(fixture: &F) {
    let rules: [Rule<F>; 29] = [
        (&[], only_the_system_registers_a_program),
        (&[], a_renamed_program_keeps_its_account),
        (&[], a_key_or_a_program_nobody_knows_holds_nothing),
        (&[], a_key_acts_as_the_account_it_is_on),
        (&[], an_account_is_known_however_it_is_named),
        (&[], accounts_are_listed_by_number_a_page_at_a_time),
        (&[], nobody_acts_as_somebody_who_let_them_do_nothing),
        (
            &["keys"],
            a_key_joins_an_account_by_the_consent_of_one_on_it,
        ),
        (&["keys"], a_removed_key_acts_for_nobody),
        (
            &["reader-keys"],
            a_reader_key_reads_as_its_account_and_signs_nothing,
        ),
        (
            &["recovery-words", "keys"],
            words_on_paper_are_a_key_its_account_lists,
        ),
        (
            &["guards"],
            a_guard_is_listed_and_only_one_of_them_makes_another,
        ),
        (
            &["acting-for"],
            whom_somebody_agreed_to_ahead_is_told_as_that,
        ),
        (&["codes"], a_device_asks_to_join_by_a_code),
        (&["invites"], an_invite_lets_one_in),
        (&["invites"], an_invite_nobody_used_ends_by_itself),
        (
            &["changes"],
            what_an_account_shows_changes_whole_or_not_at_all,
        ),
        (&["blocks"], a_block_stands_until_it_is_taken_back),
        (
            &["linked-networks"],
            a_linked_networks_user_is_one_account_here,
        ),
        (
            &["ephemeral-keys"],
            a_link_opens_one_thing_to_whoever_holds_it_until_it_ends,
        ),
        (&["computers"], a_computer_has_the_account_halo_gives_it),
        (AGENTS, a_suspended_account_does_not_act_until_it_is_resumed),
        (AGENTS, a_revoked_account_never_acts_again),
        (AGENTS, an_agent_is_its_managers_to_change),
        (AGENTS, a_program_runs_only_the_agent_whose_script_calls_it),
        (AGENTS, an_agent_answers_whom_it_was_told_to),
        (AGENTS, an_agent_acts_as_whoever_it_is_under),
        (AGENTS, a_list_holds_the_accounts_it_is_of),
        (AGENTS, what_happens_to_an_account_is_announced),
    ];
    for (about, rule) in rules {
        if about
            .iter()
            .all(|feature| has::<Contract, F::Program>(feature))
        {
            rule(fixture);
        }
    }
}

/// What a rule about an agent uses: it is made, gets a key, is changed and is stopped.
const AGENTS: &[&str] = &["agents", "keys", "changes", "stops"];

const HEIGHT: u64 = 7;
const LINK: u64 = 1;
const CROSSPOND: &str = "crosspond";

fn program() -> String {
    MockHost::role(abi::role::IDENTITY)
}

/// An account and a key on it.
struct Somebody {
    key: Vec<u8>,
    number: AccountNumber,
}

fn key_of(name: &str) -> Vec<u8> {
    format!("{name}'s key").into_bytes()
}

struct Network<P> {
    host: MockHost,
    runs: PhantomData<P>,
}

impl<P: Program> Network<P> {
    fn founded(fixture: &impl Fixture<Program = P>) -> Network<P> {
        let host = fixture.host();
        let link = |_: Env, _: &[u8]| {
            let there = crosspond_trait::mock::confirmed([1; 32], "there", LINK);
            let there = crosspond_trait::mock::linked(there, None);
            Ok(abi::encode(&crosspond_trait::Reply::Link(Some(there))))
        };
        host.borrow_mut()
            .siblings
            .insert(CROSSPOND.into(), Box::new(link));
        Network {
            host,
            runs: PhantomData,
        }
    }

    fn sent_from(&self, origin: Origin, sender: Option<AccountNumber>) -> Env {
        let sender = sender.map(Principal::Account);
        let with = |roles, role: &str, by: &str| MockHost::roles_and(roles, role, by);
        let roles = with(MockHost::roles(), abi::role::CROSSPOND, CROSSPOND);
        Env {
            roles: with(roles, subscriptions_trait::NAME, "subscriptions"),
            ..env(&program(), HEIGHT, origin, sender)
        }
    }

    fn sends(&self, from: Env, op: &Op) -> Result<Vec<u8>, Error> {
        self.host.take_output();
        self.host.attempt(|| execute::<P>(&self.host, from, op))?;
        Ok(self.host.take_output())
    }

    fn by_key(&self, key: &[u8], account: Option<AccountNumber>) -> Env {
        self.sent_from(Origin::Signed(key.to_vec()), account)
    }

    #[track_caller]
    fn does(&self, by: &Somebody, op: Op) -> Vec<u8> {
        self.sends(self.by_key(&by.key, Some(by.number)), &op)
            .unwrap_or_else(|e| panic!("identity: {op:?}: {e:?}"))
    }

    #[track_caller]
    fn refuses(&self, by: &Somebody, op: Op) {
        let sent = self.sends(self.by_key(&by.key, Some(by.number)), &op);
        let refused = sent.map(drop).map_err(|e| e.code);
        let unauthorized = Err(code::UNAUTHORIZED.into());
        assert_eq!(refused, unauthorized, "identity: {op:?} is refused");
    }

    #[track_caller]
    fn person(&self, name: &str) -> Somebody {
        let key = key_of(name);
        let create = Op::Create {
            name: name.into(),
            scheme: Scheme::Ed25519,
        };
        let made = self
            .sends(self.by_key(&key, None), &create)
            .unwrap_or_else(|e| panic!("identity: a key on no account makes one: {e:?}"));
        let number = abi::decode(&made).expect("identity: Create answers the account's number");
        Somebody { key, number }
    }

    #[track_caller]
    fn agent(&self, manager: &Somebody, name: &str) -> Somebody {
        let made = self.does(manager, makes(name, None));
        let number = abi::decode(&made).expect("identity: MakeAgent answers the account's number");
        let key = key_of(name);
        self.does(manager, adds(&key, number));
        Somebody { key, number }
    }

    fn registers(&self, from: Env, name: &str) -> Result<(), Error> {
        let program = name.into();
        self.told(from, Told::RegisterProgram { program })
    }

    fn told(&self, from: Env, told: Told) -> Result<(), Error> {
        let told = abi::kernel::Ask::Identity(told);
        self.host.attempt(|| kernel::<P>(&self.host, from, told))
    }

    #[track_caller]
    fn registered(&self, name: &str) -> AccountNumber {
        self.registers(root(&program(), HEIGHT), name)
            .unwrap_or_else(|e| panic!("identity: the system registers {name}: {e:?}"));
        self.of_program(name)
            .expect("identity: a registered program has an account")
    }

    /// An op of a program's own, sent as its account.
    fn as_the_program(&self, name: &str, op: &Op) -> Result<Vec<u8>, Error> {
        let account = self.of_program(name);
        self.sends(self.sent_from(Origin::Program(name.into()), account), op)
    }

    #[track_caller]
    fn asks<A: Ask<Program = Contract>>(&self, ask: A) -> A::Reply {
        let query: Query = ask.into();
        let answered = self
            .answers(&query)
            .unwrap_or_else(|e| panic!("identity: {query:?}: {e:?}"));
        A::answer(answered).unwrap_or_else(|| panic!("identity: {query:?} has its own answer"))
    }

    fn answers(&self, query: &Query) -> Result<Reply, Error> {
        let ctx = self.host.query(self.sent_from(Origin::Root, None));
        program::query::<P>(&ctx, &abi::encode(query))?;
        let answered = self.host.take_response();
        Ok(abi::decode(&answered).unwrap_or_else(|e| {
            panic!("identity: the answer to {query:?} is not the role's reply: {e}")
        }))
    }

    fn kernel_reads(&self, read: Read) -> Result<Option<AccountNumber>, Error> {
        let ctx = self.host.query(root(&program(), HEIGHT));
        let told = P::kernel_read(&ctx, abi::kernel::Read::Identity(read.clone()))?;
        let Answer::Account(number) = abi::decode(&told).unwrap_or_else(|e| {
            panic!("identity: {read:?} is answered as the kernel reads it: {e}")
        });
        Ok(number)
    }

    fn of_program(&self, name: &str) -> Option<AccountNumber> {
        self.kernel_reads(Read::OfProgram(name.into()))
            .unwrap_or_else(|e| panic!("identity: whose account {name} has: {e:?}"))
    }

    /// The account a key acts as, or that it is refused, which everyone who asks is told alike.
    #[track_caller]
    fn acts_as(&self, key: &[u8]) -> Result<Option<AccountNumber>, String> {
        let coded = |told: Result<_, Error>| told.map_err(|refused| refused.code.to_string());
        let key = key.to_vec();
        let kernel = coded(self.kernel_reads(Read::Account(key.clone())));
        let read = carrier::identity::Read::Account(key.clone());
        let env = root(&program(), HEIGHT);
        let node = carried::<P>(&self.host, env, carrier::Read::Identity(read));
        let node = coded(node.map(|answer| match answer {
            carrier::Answer::Identity(carrier::identity::Answer::Account(number)) => number,
            other => panic!("identity: a node is told whose a key is, not {other:?}"),
        }));
        let asked = coded(
            self.answers(&Query::OfKey { key })
                .map(|reply| match reply {
                    Reply::Number(number) => number,
                    other => panic!("identity: OfKey answers Number, not {other:?}"),
                }),
        );
        assert_eq!(
            kernel, node,
            "identity: the kernel and a node are told alike"
        );
        assert_eq!(
            kernel, asked,
            "identity: OfKey says what the kernel goes by"
        );
        kernel
    }

    /// Which of the first accounts a key signed for at that height or later.
    fn signed_since(&self, key: &[u8], since: u64) -> Vec<AccountNumber> {
        let everybody = self.found(Which::Every);
        let key = key.to_vec();
        self.acts_for(everybody, Ground::Key { key, since })
    }

    fn acts_for(&self, among: Vec<AccountNumber>, on: Ground) -> Vec<AccountNumber> {
        self.asks(ask::ActsAs { among, on })
    }

    fn reads_for(&self, asker: Asker) -> ReadsFor {
        let told = self.asks(ask::ReadFor { asker });
        told.read().expect("identity: an answer of today's")
    }

    fn who(&self, are: Vec<Reference>) -> Vec<Option<Known>> {
        let known = self.asks(ask::Who { are }).into_iter();
        known
            .map(|known| known.map(|known| known.read().expect("identity: an account reads")))
            .collect()
    }

    #[track_caller]
    fn known(&self, number: AccountNumber) -> Known {
        let mut known = self.who(vec![Reference::Account(number)]);
        assert_eq!(
            known.len(),
            1,
            "identity: Who answers one for each it names"
        );
        known.remove(0).expect("identity: the account is known")
    }

    fn listed(&self, which: &Which, limit: u64) -> Vec<Known> {
        let mut all: Vec<Known> = Vec::new();
        let mut after = None;
        loop {
            let which = which.clone();
            let page = PageRequest::resume(after, limit);
            let page = self.asks(ask::Find { which, page }).accounts;
            assert!(
                page.items.len() as u64 <= limit,
                "identity: a page holds at most what it was asked for"
            );
            let known = page.items.iter().map(|known| known.read());
            all.extend(known.map(|known| known.expect("identity: an account reads")));
            after = page.next;
            if after.is_none() {
                return all;
            }
        }
    }

    fn found(&self, which: Which) -> Vec<AccountNumber> {
        let listed = self.listed(&which, 50).into_iter();
        listed.map(|known| known.number).collect()
    }
}

fn consent(key: &[u8], account: AccountNumber) -> Consent {
    Consent {
        key: key.to_vec(),
        account,
        expires_at: u64::MAX,
        proof: vec![],
    }
}

fn adds(key: &[u8], account: AccountNumber) -> Op {
    Op::AddKey {
        scheme: Scheme::Ed25519,
        label: None,
        consent: consent(key, account),
    }
}

fn makes(name: &str, manager: Option<AccountNumber>) -> Op {
    Op::MakeAgent {
        name: name.into(),
        manager,
        changes: Vec::new(),
    }
}

fn changes(account: AccountNumber, change: Change) -> Op {
    let changes = vec![change];
    Op::SetAccount { account, changes }
}

fn runs(account: AccountNumber, program: &str) -> Op {
    let script = Script {
        calls: program.into(),
        config: String::new(),
    };
    changes(account, Change::Script(Some(script)))
}

fn paused(account: AccountNumber, paused: bool) -> Op {
    Op::Pause { account, paused }
}

/// Only the chain itself registers a program: a signed frame and another program's are refused, though
/// the kernel says whom each acts as. Registering one again keeps the one account it has.
pub fn only_the_system_registers_a_program<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let ada = network.person("ada");
    let chat = network.registered("chat");
    for (origin, sender) in [
        (Origin::Signed(b"nobody's key".to_vec()), None),
        (Origin::Signed(ada.key), Some(ada.number)),
        (Origin::Program("chat".into()), Some(chat)),
    ] {
        let from = network.sent_from(origin.clone(), sender);
        let refused = network.registers(from, "probe").map_err(|e| e.code);
        let unauthorized = Err(code::UNAUTHORIZED.into());
        assert_eq!(refused, unauthorized, "identity: from {origin:?}");
        assert_eq!(network.of_program("probe"), None, "identity: it wrote none");
    }
    let before = network.listed(&Which::Every, 50);
    assert_eq!(network.registered("chat"), chat);
    let after = network.listed(&Which::Every, 50);
    assert_eq!(before, after, "identity: registering again changes nothing");
    let kind = network.known(chat).kind();
    assert_eq!(kind, Some(Kind::System("chat".into())));
}

pub fn a_renamed_program_keeps_its_account<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let chat = network.registered("chat");
    let renamed = || Told::RenameProgram {
        from: "chat".into(),
        to: "o/chat".into(),
    };
    let by_itself = network.sent_from(Origin::Program("chat".into()), Some(chat));
    let refused = network.told(by_itself, renamed()).map_err(|e| e.code);
    assert_eq!(refused, Err(code::UNAUTHORIZED.into()));
    let system = root(&program(), HEIGHT);
    (network.told(system, renamed()))
        .unwrap_or_else(|e| panic!("identity: the system renames a program: {e:?}"));
    assert_eq!(network.of_program("o/chat"), Some(chat));
    assert_eq!(
        network.of_program("chat"),
        None,
        "identity: nothing runs so"
    );
    let kind = network.known(chat).kind();
    assert_eq!(kind, Some(Kind::System("o/chat".into())));
}

pub fn a_key_or_a_program_nobody_knows_holds_nothing<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let key = b"nobody's key";
    assert_eq!(network.acts_as(key), Ok(None));
    assert_eq!(network.of_program("never-registered"), None);
    let key = key.to_vec();
    let reads = network.reads_for(Asker::Key(key.clone()));
    assert_eq!(reads, ReadsFor::Nobody);
    let joined = network.asks(ask::Generation { key });
    assert_eq!(joined, 0, "identity: a key that never joined an account");
}

pub fn a_key_acts_as_the_account_it_is_on<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let ada = network.person("ada");
    let bea = network.person("bea");
    assert_ne!(ada.number, bea.number, "identity: two keys, two accounts");
    for holder in [&ada, &bea] {
        let Somebody { key, number } = holder;
        assert_eq!(network.acts_as(key), Ok(Some(*number)));
        let reads = network.reads_for(Asker::Key(key.clone()));
        assert_eq!(reads, ReadsFor::Account(*number));
        assert_eq!(network.signed_since(key, HEIGHT), [*number]);
        assert_eq!(network.known(*number).standing, Standing::Active);
    }
    assert_eq!(network.known(ada.number).kind(), Some(Kind::User));
    let again = Op::Create {
        name: "again".into(),
        scheme: Scheme::Ed25519,
    };
    let again = network.sends(network.by_key(&ada.key, Some(ada.number)), &again);
    assert!(again.is_err(), "identity: a key is on one account");
}

/// The consent signs how often the key joined an account before, so that one given once lets it in once.
pub fn a_key_joins_an_account_by_the_consent_of_one_on_it<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let ada = network.person("ada");
    let phone = key_of("phone");
    let joined = |key: &Vec<u8>| network.asks(ask::Generation { key: key.clone() });
    let before = joined(&phone);
    let by_a_stranger = adds(b"nobody's key", ada.number);
    let refused = network.sends(network.by_key(&phone, None), &by_a_stranger);
    assert!(
        refused.is_err(),
        "identity: a key not on it consents to none"
    );
    let by_her_key = adds(&ada.key, ada.number);
    (network.sends(network.by_key(&phone, None), &by_her_key))
        .unwrap_or_else(|e| panic!("identity: a key of the account lets one in: {e:?}"));
    assert_eq!(network.acts_as(&phone), Ok(Some(ada.number)));
    assert!(joined(&phone) > before, "identity: joining counts");
    let account = network.asks(ask::Get { number: ada.number });
    let account = account.expect("identity: Get answers an account that exists");
    let holds = [&phone, &ada.key].map(|key| account.holds(key));
    assert_eq!(holds, [true, true], "identity: Get names every key on it");
    assert_eq!(network.known(ada.number).keys, 2);
}

pub fn a_removed_key_acts_for_nobody<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let ada = network.person("ada");
    let phone = key_of("phone");
    let removes = |key: &[u8]| Op::RemoveKey {
        account: ada.number,
        key: key.to_vec(),
    };
    let last = network.sends(
        network.by_key(&ada.key, Some(ada.number)),
        &removes(&ada.key),
    );
    assert!(last.is_err(), "identity: an account keeps its last key");
    let by_her_key = adds(&ada.key, ada.number);
    network
        .sends(network.by_key(&phone, None), &by_her_key)
        .unwrap();
    let departures = network.known(ada.number).departures;
    network.does(&ada, removes(&phone));
    assert_eq!(network.acts_as(&phone), Ok(None));
    assert!(network.known(ada.number).departures > departures);
    let nobody: [AccountNumber; 0] = [];
    let signed = |key: &[u8], since| network.signed_since(key, since);
    assert_eq!(signed(&phone, HEIGHT - 1), [ada.number]);
    assert_eq!(signed(&phone, HEIGHT), nobody, "identity: it left by then");
    assert_eq!(signed(b"nobody's key", 0), nobody);
    assert_eq!(network.acts_as(&ada.key), Ok(Some(ada.number)));
}

pub fn words_on_paper_are_a_key_its_account_lists<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let ada = network.person("ada");
    let words = Somebody {
        key: key_of("words"),
        number: ada.number,
    };
    let by_her_key = adds(&ada.key, ada.number);
    network
        .sends(network.by_key(&words.key, None), &by_her_key)
        .unwrap();
    let publishes = |sealing_key: &[u8]| Op::PublishRecoveryKey {
        scheme: "hpke".into(),
        sealing_key: sealing_key.to_vec(),
    };
    let sealed_to = || {
        let listed = network.asks(ask::RecoveryKeys {
            account: ada.number,
            page: PageRequest::first(10),
        });
        let listed = listed.items.into_iter();
        let keys = listed.map(|words| (words.key, words.sealing_key));
        keys.collect::<Vec<_>>()
    };
    assert!(sealed_to().is_empty(), "identity: no key of hers is words");
    for sealing_key in [b"one", b"two"] {
        network.does(&words, publishes(sealing_key));
        let now = vec![(words.key.clone(), sealing_key.to_vec())];
        assert_eq!(sealed_to(), now, "identity: the last one it published");
    }
    let off = Op::RemoveKey {
        account: ada.number,
        key: words.key.clone(),
    };
    network.does(&ada, off);
    assert!(sealed_to().is_empty(), "identity: the words left with it");
}

pub fn a_reader_key_reads_as_its_account_and_signs_nothing<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let ada = network.person("ada");
    let reader = key_of("server");
    let adds_it = Op::AddReaderKey {
        account: ada.number,
        scheme: Scheme::Ed25519,
        key: reader.clone(),
        label: None,
    };
    network.does(&ada, adds_it);
    assert_eq!(network.acts_as(&reader), Ok(None));
    let reads = |key: &Vec<u8>| network.asks(ask::ReadsAs { key: key.clone() });
    assert_eq!(reads(&reader), Some(ada.number));
    assert_eq!(reads(&ada.key), Some(ada.number));
    let told = network.reads_for(Asker::Key(reader));
    assert_eq!(told, ReadsFor::Account(ada.number));
}

/// A key of an account that does not act is refused, so the host takes no frame of its.
pub fn a_suspended_account_does_not_act_until_it_is_resumed<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let ada = network.person("ada");
    let scout = network.agent(&ada, "scout");
    let account = scout.number;
    network.does(&ada, paused(account, true));
    let refused = Err(code::UNAUTHORIZED.to_owned());
    assert_eq!(network.acts_as(&scout.key), refused);
    assert_eq!(network.known(account).standing, Standing::Suspended);
    let reads = network.reads_for(Asker::Key(scout.key.clone()));
    assert_eq!(reads, ReadsFor::Nobody);
    network.does(&ada, paused(account, false));
    assert_eq!(network.acts_as(&scout.key), Ok(Some(account)));
    assert_eq!(network.known(account).standing, Standing::Active);
}

/// Its keys hold nothing or are refused; its number and its name stay.
pub fn a_revoked_account_never_acts_again<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let ada = network.person("ada");
    let scout = network.agent(&ada, "scout");
    let account = scout.number;
    let accounts = vec![account];
    network.does(&ada, Op::RevokeMany { accounts });
    let acts = network.acts_as(&scout.key);
    assert!(
        !matches!(acts, Ok(Some(_))),
        "identity: a revoked account's key acts as nobody, not {acts:?}"
    );
    let known = network.known(account);
    assert_eq!(
        (known.standing, known.name.as_str()),
        (Standing::Revoked, "scout")
    );
    let resumed = network.sends(
        network.by_key(&ada.key, Some(ada.number)),
        &paused(account, false),
    );
    let acts = network.acts_as(&scout.key);
    let gone = !matches!(acts, Ok(Some(_)));
    assert!(gone, "identity: nothing brings it back: {resumed:?}");
}

pub fn an_agent_is_its_managers_to_change<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let ada = network.person("ada");
    let bea = network.person("bea");
    let account = network.agent(&ada, "scout").number;
    let named = |name: &str| Op::SetName {
        account,
        name: name.into(),
    };
    network.refuses(&bea, named("hers"));
    network.refuses(&bea, runs(account, "chat"));
    network.refuses(&bea, paused(account, true));
    network.refuses(&bea, adds(&key_of("another"), account));
    let accounts = vec![account];
    network.refuses(&bea, Op::RevokeMany { accounts });
    network.does(&ada, named("scribe"));
    assert_eq!(network.known(account).name, "scribe");

    let made = network.does(&ada, makes("clerk", Some(bea.number)));
    let account = abi::decode(&made).expect("identity: MakeAgent answers the account's number");
    let named = |name: &str| changes(account, Change::Name(name.into()));
    network.refuses(&ada, named("mine"));
    network.does(&bea, named("hers"));
    let kind = network.known(account).kind();
    let managed = matches!(kind, Some(Kind::Program { manager, .. }) if manager == bea.number);
    assert!(
        managed,
        "identity: it is whoever's it was made for, not {kind:?}"
    );
}

/// The kernel lets a program send as an agent, and a program is read for as one, where the agent's own
/// script calls that program and the agent acts.
pub fn a_program_runs_only_the_agent_whose_script_calls_it<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let ada = network.person("ada");
    let scout = network.agent(&ada, "scout");
    let harness = network.registered("harness");
    network.registered("chat");
    let run = |program: &str, account| {
        let program = program.to_owned();
        network.kernel_reads(Read::Runs { program, account })
    };
    let reads = |program: &str, account| {
        let program = program.to_owned();
        network.reads_for(Asker::Program { program, account })
    };
    let not_run = |program: &str, account| {
        let told = run(program, account);
        assert!(told.is_err(), "identity: {program} does not run {account}");
        let reads = reads(program, Some(account));
        assert_eq!(reads, ReadsFor::Nobody, "identity: {program}, {account}");
    };
    for account in [scout.number, ada.number, 999] {
        not_run("harness", account);
    }
    network.does(&ada, runs(scout.number, "harness"));
    assert_eq!(run("harness", scout.number).ok(), Some(Some(scout.number)));
    let as_scout = reads("harness", Some(scout.number));
    assert_eq!(as_scout, ReadsFor::Account(scout.number));
    assert_eq!(reads("harness", None), ReadsFor::Account(harness));
    let kind = network.known(scout.number).kind();
    let script = |kind: &Kind| match kind {
        Kind::Program { script, .. } => script.clone(),
        _ => None,
    };
    let calls = kind.as_ref().and_then(script).map(|script| script.calls);
    assert_eq!(calls.as_deref(), Some("harness"));
    not_run("chat", scout.number);
    let account = scout.number;
    network.does(&ada, paused(account, true));
    not_run("harness", account);
}

pub fn an_agent_answers_whom_it_was_told_to<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let [ada, bea, cy] = ["ada", "bea", "cy"].map(|name| network.person(name));
    let account = network.agent(&ada, "scout").number;
    let refuses = |by, why| {
        let pairs = [&ada, &bea, &cy].map(|from| (by, from.number)).to_vec();
        network.asks(ask::Refuses { pairs, why })
    };
    let silent_to = || refuses(account, Refusal::Unanswered);
    let party = |of: &Somebody| Party::Account(of.number);
    let answers = |whom| network.does(&ada, changes(account, Change::Answers(whom)));
    let one = |party, answered| Answering::One { party, answered };
    answers(one(party(&bea), false));
    assert_eq!(
        silent_to(),
        [false, false, false],
        "identity: anyone, as made"
    );
    answers(Answering::NarrowedTo(party(&bea)));
    assert_eq!(silent_to(), [false, false, true]);
    answers(Answering::NarrowedTo(party(&cy)));
    assert_eq!(
        silent_to(),
        [false, false, false],
        "identity: narrowing keeps whom it names"
    );
    answers(one(party(&bea), false));
    assert_eq!(silent_to(), [false, true, false]);
    answers(Answering::Whole(Ownership::Owner));
    assert_eq!(
        silent_to(),
        [false, true, true],
        "identity: its manager always"
    );
    assert_eq!(
        refuses(account, Refusal::Blocked),
        [false, false, false],
        "identity: who isn't answered isn't blocked"
    );
    assert_eq!(
        refuses(ada.number, Refusal::Unanswered),
        [false, false, false]
    );
    assert_eq!(network.known(account).answers, Some(Ownership::Owner));
    assert_eq!(network.known(ada.number).answers, None);
}

pub fn an_agent_acts_as_whoever_it_is_under<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let ada = network.person("ada");
    let bea = network.person("bea");
    let account = network.agent(&ada, "scout").number;
    let made = network.does(&ada, makes("clerk", Some(bea.number)));
    let unasked: AccountNumber = abi::decode(&made).unwrap();
    let under = |by| {
        let among = vec![bea.number, ada.number, account, unasked];
        network.acts_for(among, Ground::Under(by))
    };
    assert_eq!(under(account), [ada.number, account]);
    assert_eq!(under(ada.number), [ada.number]);
    assert_eq!(
        under(unasked),
        [unasked],
        "identity: nobody has one act for them whom they never took on"
    );
    network.does(&ada, paused(account, true));
    assert!(
        under(account).is_empty(),
        "identity: a stopped one is nobody"
    );
}

pub fn a_block_stands_until_it_is_taken_back<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let ada = network.person("ada");
    let bea = network.person("bea");
    let pairs = vec![(ada.number, bea.number), (bea.number, ada.number)];
    let blocks = || {
        let (pairs, why) = (pairs.clone(), Refusal::Blocked);
        network.asks(ask::Refuses { pairs, why })
    };
    let block = |blocked| Op::Block {
        account: bea.number,
        blocked,
    };
    assert_eq!(blocks(), [false, false]);
    network.does(&ada, block(true));
    assert_eq!(blocks(), [true, false], "identity: whoever blocks alone");
    assert_eq!(network.found(Which::BlockedBy(ada.number)), [bea.number]);
    network.does(&ada, block(false));
    assert_eq!(blocks(), [false, false]);
}

/// Nobody entrusted anybody with an op, agreed ahead to what they ask or had anything done.
pub fn nobody_acts_as_somebody_who_let_them_do_nothing<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let ada = network.person("ada");
    let bea = network.person("bea");
    let by = bea.number;
    let vote = NamedOp {
        program: "valset".into(),
        op: "vote".into(),
    };
    let nobody: [AccountNumber; 0] = [];
    for on in [
        Ground::Under(by),
        Ground::Entrusted { by, op: vote },
        Ground::Agreed(by),
    ] {
        let among = vec![ada.number];
        assert_eq!(network.acts_for(among, on.clone()), nobody, "{on:?}");
    }
    let past = SentAt {
        account: ada.number,
        program: "valset".into(),
        height: HEIGHT,
    };
    let ops = vec![Ran::Now(1), Ran::At(past)];
    let done = network.asks(ask::DoneBy { ops });
    assert!(done.is_empty(), "identity: she did it in person: {done:?}");
}

pub fn whom_somebody_agreed_to_ahead_is_told_as_that<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let ada = network.person("ada");
    let [bea, cleo] = ["bea", "cleo"].map(|name| network.person(name).number);
    network.does(&ada, Op::AgreeAheadTo { by: bea });
    let agreed_to = |by| network.acts_for(vec![ada.number, cleo], Ground::Agreed(by));
    assert_eq!(agreed_to(bea), [ada.number], "identity: she alone agreed");
    let nobody: [AccountNumber; 0] = [];
    assert_eq!(agreed_to(cleo), nobody, "identity: and to no one else");
}

/// From an account's first guard on, a key that is none makes none, or whoever copied that key could sign
/// for whatever the guards are there for.
pub fn a_guard_is_listed_and_only_one_of_them_makes_another<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let ada = network.person("ada");
    let guards = || {
        let listed = network.asks(ask::Guards {
            account: ada.number,
            page: PageRequest::first(10),
        });
        let keys = listed.items.into_iter().map(|guard| guard.key);
        keys.collect::<BTreeSet<_>>()
    };
    let guarding = |key: &[u8]| Op::AddGuard {
        scheme: Scheme::Ed25519,
        label: None,
        consent: consent(key, ada.number),
        beside: Vec::new(),
    };
    let [face, finger] = ["face", "finger"].map(key_of);
    assert!(guards().is_empty(), "identity: she has none yet");
    network.does(&ada, guarding(&face));
    assert_eq!(guards(), [face.clone()].into());
    assert_eq!(network.acts_as(&face), Ok(Some(ada.number)));
    network.refuses(&ada, guarding(&finger));
    let checked = Somebody {
        key: face.clone(),
        number: ada.number,
    };
    network.does(&checked, guarding(&finger));
    assert_eq!(guards(), [face, finger].into());
}

/// The invite's secret signs for the key that comes in, which uses it up.
pub fn an_invite_lets_one_in<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let ada = network.person("ada");
    let invite = vec![9; 32];
    let of = |key: &Vec<u8>| network.asks(ask::Invite { key: key.clone() });
    assert_eq!(of(&invite), None);
    network.does(
        &ada,
        Op::Invite {
            key: invite.clone(),
        },
    );
    assert_eq!(of(&invite), Some(ada.number));
    let comes = |name: &str| {
        let op = Op::CreateInvited {
            name: name.into(),
            scheme: Scheme::Ed25519,
            invite: invite.clone(),
            proof: vec![0; 64],
        };
        network.sends(network.by_key(&key_of(name), None), &op)
    };
    let made = comes("bea").unwrap_or_else(|e| panic!("identity: an invite lets her in: {e:?}"));
    let bea: AccountNumber =
        abi::decode(&made).expect("identity: CreateInvited answers the account's number");
    assert_eq!(network.acts_as(&key_of("bea")), Ok(Some(bea)));
    assert_eq!(of(&invite), None, "identity: it is used up");
    assert!(comes("cy").is_err(), "identity: an invite lets one in");
    assert_eq!(network.acts_as(&key_of("cy")), Ok(None));
}

/// From three days after it was made on, an invite lets nobody in.
pub fn an_invite_nobody_used_ends_by_itself<F: Fixture>(fixture: &F) {
    const THREE_DAYS: u64 = 3 * 24 * 60 * 60 * 1_000;
    let network = Network::founded(fixture);
    let ada = network.person("ada");
    let invite = vec![9; 32];
    let key = invite.clone();
    network.does(&ada, Op::Invite { key });
    let comes_after = |passed: u64| {
        let made = network.by_key(&key_of("bea"), None);
        let later = Env {
            time: made.time + passed,
            ..made
        };
        let op = Op::CreateInvited {
            name: "bea".into(),
            scheme: Scheme::Ed25519,
            invite: invite.clone(),
            proof: vec![0; 64],
        };
        network.sends(later, &op)
    };
    assert!(comes_after(THREE_DAYS).is_err(), "identity: it ran out");
    let in_time = comes_after(THREE_DAYS - 1);
    in_time.unwrap_or_else(|e| panic!("identity: an invite stands for three days: {e:?}"));
}

/// The new device asks at a place, a device of the account answers there, and whoever asked reads it.
pub fn a_device_asks_to_join_by_a_code<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let ada = network.person("ada");
    let phone = key_of("phone");
    let by_phone = |op: Op| network.sends(network.by_key(&phone, None), &op);
    let hello = vec![2; HELLO_BYTES];
    let asks = Op::AskToJoin {
        scheme: Scheme::Ed25519,
        hello: hello.clone(),
    };
    let asked = by_phone(asks).unwrap_or_else(|e| panic!("identity: a new key asks: {e:?}"));
    let Asked { request, place } =
        abi::decode(&asked).expect("identity: AskToJoin answers the request and its place");
    let stands = || {
        let asking = network.asks(ask::Asking { place })?;
        Some(asking.read().expect("identity: a request of today's"))
    };
    let asking = stands().expect("identity: the request stands at its place");
    assert_eq!(
        (asking.request, asking.key, asking.answered),
        (request, phone.clone(), 0)
    );
    let sealed = b"a sealed consent".to_vec();
    let answers = Op::AnswerAsking {
        request,
        hello: hello.clone(),
        sealed: sealed.clone(),
    };
    network.does(&ada, answers);
    assert_eq!(stands().map(|asking| asking.answered), Some(1));
    let (from, limit) = (0, 10);
    let answered = network.asks(ask::AskingAnswers {
        request,
        from,
        limit,
    });
    let answered: Vec<Option<AskingAnswer>> = answered.iter().map(|one| one.read()).collect();
    assert_eq!(answered, [Some(AskingAnswer { hello, sealed })]);
    let stops = Op::StopAsking { request };
    by_phone(stops).unwrap_or_else(|e| panic!("identity: whoever asked takes it back: {e:?}"));
    assert_eq!(stands(), None);
}

/// `Who` answers one for each it was asked, in that order, and nothing where nobody goes by that.
pub fn an_account_is_known_however_it_is_named<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let ada = network.person("ada");
    let chat = network.registered("chat");
    let known = network.who(vec![
        Reference::Program("chat".into()),
        Reference::Key(ada.key),
        Reference::Key(b"nobody's key".to_vec()),
        Reference::Name("ada".into()),
        Reference::Name("nobody".into()),
        Reference::Account(ada.number),
        Reference::Account(999),
        Reference::Program("never-registered".into()),
    ]);
    let her = Some(network.known(ada.number));
    let its = Some(network.known(chat));
    assert_eq!(
        known,
        [its, her.clone(), None, her.clone(), None, her, None, None]
    );
    let known = network.known(ada.number);
    let profile = network.asks(ask::Profile { number: ada.number });
    let profile = profile.expect("identity: Profile answers an account that exists");
    let shown = (profile.name, Some(profile.kind));
    assert_eq!(shown, (known.name.clone(), known.kind()));
    assert_eq!(network.asks(ask::Profile { number: 999 }), None);
}

pub fn what_an_account_shows_changes_whole_or_not_at_all<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let ada = network.person("ada");
    let bea = network.person("bea");
    let shows = |changes| Op::SetAccount {
        account: ada.number,
        changes,
    };
    let bio = |bio: &str| Change::Bio(Some(bio.into()));
    let changes = vec![
        Change::Name("ada king".into()),
        bio("bakes"),
        Change::Status(Some("away".into())),
    ];
    network.refuses(&bea, shows(changes.clone()));
    network.does(&ada, shows(changes));
    let known = network.known(ada.number);
    let status = known.status.map(|status| status.text);
    let shown = (known.name.as_str(), known.bio.as_deref(), status.as_deref());
    assert_eq!(shown, ("ada king", Some("bakes"), Some("away")));
    let nameless = shows(vec![bio("sings"), Change::Name(" ".into())]);
    let nameless = network.sends(network.by_key(&ada.key, Some(ada.number)), &nameless);
    assert!(nameless.is_err(), "identity: an account has a name");
    let known = network.known(ada.number);
    assert_eq!(known.bio.as_deref(), Some("bakes"), "identity: all or none");
    network.does(&ada, shows(vec![Change::Status(None)]));
    let known = network.known(ada.number);
    assert_eq!((known.status, known.bio.as_deref()), (None, Some("bakes")));
}

pub fn accounts_are_listed_by_number_a_page_at_a_time<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let made = ["ada", "bea", "cy", "dee", "eve"].map(|name| network.person(name).number);
    network.registered("chat");
    let by_two = network.listed(&Which::Every, 2);
    let ascends = by_two.is_sorted_by(|one, next| one.number < next.number);
    assert!(ascends, "identity: each once, by number");
    for number in made {
        let listed = by_two.iter().find(|known| known.number == number);
        assert_eq!(
            listed,
            Some(&network.known(number)),
            "identity: as Who says it"
        );
    }
    for limit in [1, 50] {
        let listed = network.listed(&Which::Every, limit);
        assert_eq!(listed, by_two, "identity: the same whatever a page holds");
    }
}

pub fn a_list_holds_the_accounts_it_is_of<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let ada = network.person("ada");
    let bea = network.person("bea");
    let scout = network.agent(&ada, "scout").number;
    let scribe = network.agent(&ada, "scribe").number;
    let chat = network.registered("chat");
    network.does(&ada, runs(scout, "chat"));
    let named = |starts: &str, programs| Which::Named {
        starts: starts.into(),
        programs,
    };
    for (which, holds) in [
        (Which::Of(Sort::Agent), vec![scout, scribe]),
        (Which::Of(Sort::Person), vec![ada.number, bea.number]),
        (Which::ManagedBy(ada.number), vec![scout, scribe]),
        (Which::ManagedBy(bea.number), vec![]),
        (Which::RunBy("chat".into()), vec![scout]),
        (Which::BlockedBy(ada.number), vec![]),
        (named("BE", false), vec![bea.number]),
        (named("chat", false), vec![]),
        (named("chat", true), vec![chat]),
    ] {
        assert_eq!(network.found(which.clone()), holds, "identity: {which:?}");
    }
    let accounts = vec![scribe];
    network.does(&ada, Op::RevokeMany { accounts });
    assert_eq!(network.found(Which::Of(Sort::Agent)), [scout]);
    assert_eq!(network.found(named("sc", false)), [scout]);
}

/// The program at the crosspond role alone brings one over; it holds no key, and coming again it is the
/// same account under whatever name its own network says now.
pub fn a_linked_networks_user_is_one_account_here<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let ada = network.person("ada");
    let hers = network.asks(ask::Crossing { number: ada.number });
    let hers = hers.and_then(|card| card.read());
    let hers = hers.expect("identity: what her network tells of her");
    let crossed = |name: &str, updated_at| Op::Crossed {
        link: LINK,
        account: 18,
        card: abi::open::Open::of(&identity_role::Crossing {
            name: name.into(),
            updated_at,
            ..hers.clone()
        }),
        pictured: true,
    };
    network.refuses(&ada, crossed("eddy", 1));
    let there = || Reference::Linked {
        link: LINK,
        account: 18,
    };
    assert_eq!(network.who(vec![there()]), [None]);
    network.registered(CROSSPOND);
    let comes = |name: &str, updated_at| -> AccountNumber {
        let came = network.as_the_program(CROSSPOND, &crossed(name, updated_at));
        let came = came.unwrap_or_else(|e| panic!("identity: crosspond brings one: {e:?}"));
        abi::decode(&came).expect("identity: Crossed answers the account's number")
    };
    let number = comes("eddy", 1);
    assert!(
        number >= FOREIGN,
        "identity: no number of this network's own"
    );
    assert_eq!(comes("edward", 2), number);
    let known = network.known(number);
    assert_eq!(known.called(), "there/edward");
    assert_eq!(known.keys, 0);
    let (link, account) = (LINK, 18);
    assert_eq!(known.kind(), Some(Kind::Foreign { link, account }));
    assert_eq!(network.who(vec![there()]), [Some(known)]);
    assert_eq!(network.asks(ask::OfForeign { link, account }), Some(number));
    let env = network.sent_from(Origin::Root, None);
    let read = carrier::identity::Read::OfForeign { link, account };
    let node = carried::<F::Program>(&network.host, env, carrier::Read::Identity(read)).unwrap();
    let whose = carrier::identity::Answer::Account(Some(number));
    assert_eq!(node, carrier::Answer::Identity(whose));
    let name = None;
    assert_eq!(network.found(Which::Linked { link, name }), [number]);
    let weather = Op::Crossed {
        link: LINK,
        account: 19,
        card: abi::open::Open::of(&identity_role::Crossing {
            name: "weather".into(),
            nature: abi::open::Open::of(&Nature::Program),
            ..hers.clone()
        }),
        pictured: true,
    };
    let weather = network.as_the_program(CROSSPOND, &weather).unwrap();
    let weather: AccountNumber = abi::decode(&weather).unwrap();
    for (starts, programs, holds) in [
        ("weather", false, vec![]),
        ("weather", true, vec![weather]),
        ("edward", false, vec![number]),
    ] {
        let starts = starts.into();
        let found = network.found(Which::Named { starts, programs });
        assert_eq!(
            found, holds,
            "identity: a program of another network is one"
        );
    }
}

/// Whoever holds the secret of a link is told which program to ask and until when, and never what of,
/// since an id may name a folder. That program is told what the link is for.
pub fn a_link_opens_one_thing_to_whoever_holds_it_until_it_ends<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let (ada, bea) = (network.person("ada"), network.person("bea"));
    network.registered("pages");
    let link = vec![7; 32];
    let place = ResourceAddress {
        program: "pages".into(),
        kind: "page".into(),
        id: "7".into(),
    };
    let sets = |opens| Op::SetEphemeralKey {
        key: link.clone(),
        opens,
    };
    let opens = || {
        let told = network.asks(ask::Opens { key: link.clone() });
        told.map(|told| told.read().expect("identity: an answer of today's"))
    };
    assert_eq!(opens(), None, "identity: a key nobody added opens nothing");
    let opening = Opening {
        place: place.clone(),
        rights: Rights::Read,
        until: u64::MAX,
        proof: vec![],
    };
    network.does(&ada, sets(Some(opening)));
    assert_eq!(network.acts_as(&link), Ok(None));
    let told = opens().expect("identity: a link that stands opens something");
    assert_eq!((told.program.as_str(), told.until), ("pages", u64::MAX));
    let ReadsFor::Ephemeral(held) = network.reads_for(Asker::Key(link.clone())) else {
        panic!("identity: a query a link signs is read for whoever holds it");
    };
    let held = held.read().expect("identity: an answer of today's");
    assert_eq!((&held.place, held.by), (&place, Some(ada.number)));
    let listed = network.asks(ask::EphemeralKeys {
        place: Some(place),
        page: PageRequest::first(10),
    });
    assert_eq!(listed.items.len(), 1, "identity: the links of one thing");
    network.refuses(&bea, sets(None));
    network.does(&ada, sets(None));
    assert_eq!(opens(), None, "identity: a link taken away opens nothing");
    let reads = network.reads_for(Asker::Key(link.clone()));
    assert_eq!(reads, ReadsFor::Nobody);
}

/// The program at the halo role alone gives a node's key an account, stops it and lets it act again.
pub fn a_computer_has_the_account_halo_gives_it<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let ada = network.person("ada");
    let halo = MockHost::role(abi::role::HALO);
    let halos = network.registered(&halo);
    let key = vec![7; 32];
    let node = |to| Op::SetComputer {
        key: key.clone(),
        to,
    };
    network.refuses(&ada, node(Computer::Acts));
    let account = |to| -> Option<AccountNumber> {
        let given = network.as_the_program(&halo, &node(to));
        let given = given.unwrap_or_else(|e| panic!("identity: halo's node: {e:?}"));
        abi::decode(&given).expect("identity: SetComputer answers the account")
    };
    let none = account(Computer::Stopped);
    assert_eq!(none, None, "identity: there is none to stop");
    let number = account(Computer::Acts).expect("identity: a node's key gets an account");
    assert_eq!(network.acts_as(&key), Ok(Some(number)));
    assert_eq!(network.found(Which::Of(Sort::Computer)), [number]);
    let kind = network.known(number).kind();
    let managed = matches!(kind, Some(Kind::Program { manager, .. }) if manager == halos);
    assert!(managed, "identity: halo manages it, not {kind:?}");
    assert_eq!(account(Computer::Stopped), Some(number));
    assert_eq!(network.acts_as(&key), Err(code::UNAUTHORIZED.into()));
    assert_eq!(account(Computer::Acts), Some(number));
    assert_eq!(network.acts_as(&key), Ok(Some(number)));
}

/// Whoever listens above an account hears that it was made and how it stands: the messages an op sends
/// carry the event by its kind, at once or in a run booked for later.
pub fn what_happens_to_an_account_is_announced<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let announced = |kind: &str| {
        let sent = network.host.take_emissions();
        let says = |payload: &[u8]| {
            let mut parts = payload.windows(kind.len());
            parts.any(|part| part == kind.as_bytes())
        };
        let told = sent.iter().any(|message| says(&message.payload));
        assert!(told, "identity: {kind} is announced");
    };
    let ada = network.person("ada");
    announced(USER_CREATED_KIND);
    let phone = key_of("phone");
    let joins = adds(&ada.key, ada.number);
    network.host.take_emissions();
    network.sends(network.by_key(&phone, None), &joins).unwrap();
    announced(KEY_CAME_KIND);
    let gone = Op::RemoveKey {
        account: ada.number,
        key: phone,
    };
    let account = network.agent(&ada, "scout").number;
    let accounts = vec![account];
    for (op, kind) in [
        (gone, KEY_GONE_KIND),
        (paused(account, true), Standing::Suspended.kind()),
        (paused(account, false), Standing::Active.kind()),
        (Op::RevokeMany { accounts }, Standing::Revoked.kind()),
    ] {
        network.host.take_emissions();
        network.does(&ada, op);
        announced(kind);
    }
}
