//! Requests to somebody who agreed ahead to whatever Helper asks, with identity itself seated: Ada
//! manages it; Bob is a person beside her, asked each time.
use ::program::{Blob, BlobId, Env, ExecCtx, Scheme, interface_code, invalid};
use abi::kernel::identity::Ask::RegisterProgram;
use ahead_trait::Ahead;
use attribution::Reason;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity::{Consent, Holder, NamedOp, Op as Identity, Script, had_it_sent};
use store::Item;

use super::*;
use crate::{ALWAYS_APPROVE, APPROVE, DECLINE, LinkOp, PageResponse, ProgramOp, as_one};

const ADAS: u8 = 1;
const BOBS: u8 = 2;
const ADAS_FACE: u8 = 3;
const HARNESS: &str = "harness";
const SHOP: &str = "shop";
const SOLD: Item<Vec<Sold>> = Item::new("sold");

/// Whom the shop saw as the sender of a sale, and who it heard had it sent.
type Sold = (AccountNumber, Option<AccountNumber>);

#[derive(Clone, Copy, Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Sale {
    Sell,
    SignHere,
    Refuse,
}

struct Shop;

/// The key under which the shop asks a yes for an agent: its number after this.
const FOR: &str = "for-";

impl Ahead for Shop {
    fn in_person(_: AccountNumber, op: &Sale) -> bool {
        matches!(op, Sale::SignHere)
    }

    fn asked_for(_: &QueryCtx, key: &str) -> Result<Option<AccountNumber>, Error> {
        Ok(key.strip_prefix(FOR).and_then(|agent| agent.parse().ok()))
    }
}

impl Program for Shop {
    const NAME: &'static str = SHOP;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Shop: ahead_trait));
    const TABLES: &'static [::program::schema::Table] = &[SOLD.table()];
    type Op = Sale;
    type Query = ();
    type Reply = Vec<Sold>;

    fn execute(ctx: &ExecCtx, op: Sale) -> Result<(), Error> {
        match op {
            Sale::Sell => {}
            Sale::SignHere => ctx.env().signer().map(drop)?,
            Sale::Refuse => return Err(invalid("the shop is shut")),
        }
        let mut sold = SOLD.get(ctx)?.unwrap_or_default();
        sold.push((ctx.sender_account()?, had_it_sent(ctx)?));
        SOLD.put(ctx, &sold);
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<Sold>, Error> {
        Ok(SOLD.get(ctx)?.unwrap_or_default())
    }
}

struct Town {
    chain: MockChain,
    ada: AccountNumber,
    bob: AccountNumber,
    agent: AccountNumber,
}

/// Where no roster says otherwise, `code` is what every program runs, as far as its ops are read.
fn town_running(code: Vec<u8>) -> Town {
    let mut chain = MockChain::founded(roles());
    chain.seat_awaiting::<identity::Identity>(identity::PROGRAM);
    chain.seat::<access::Access>(access::PROGRAM);
    chain.seat::<Approvals>(PROGRAM);
    chain.seat::<Attribution>(attribution::PROGRAM);
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<Shop>(SHOP);
    let mut host = chain.host(identity::PROGRAM).borrow_mut();
    let lists_no_computer = |_: Env, _: &[u8]| Ok(abi::encode(&halo_contract::Reply::Node(None)));
    let halo = MockHost::role(abi::role::HALO);
    host.siblings.insert(halo, Box::new(lists_no_computer));
    host.verifier = Some(Box::new(|_, _, _, _, _| true));
    let code = Blob {
        kind: "program".into(),
        body: code,
    };
    host.blobs.insert(BlobId::Sha256([0; 32]), code);
    drop(host);
    for program in [PROGRAM, attribution::PROGRAM, HARNESS, SHOP] {
        let register = RegisterProgram {
            program: program.into(),
        };
        let register = abi::kernel::Ask::Identity(register);
        chain.kernel(identity::PROGRAM, register).unwrap();
    }
    let made = |by: u8, op: &Identity| {
        let signed = Origin::Signed(vec![by; 32]);
        chain.submit(signed, identity::PROGRAM, op).unwrap()
    };
    let person = |by: u8, name: &str| -> AccountNumber {
        let create = Identity::Create {
            name: name.into(),
            scheme: Scheme::Ed25519,
        };
        abi::decode(&made(by, &create)).unwrap()
    };
    let (ada, bob) = (person(ADAS, "Ada"), person(BOBS, "Bob"));
    let helper = Identity::CreateAgent {
        name: "Helper".into(),
    };
    let agent = abi::decode(&made(ADAS, &helper)).unwrap();
    let script = Some(Script {
        calls: HARNESS.into(),
        config: String::new(),
    });
    let account = agent;
    made(ADAS, &Identity::SetScript { account, script });
    Town {
        chain,
        ada,
        bob,
        agent,
    }
}

fn town() -> Town {
    town_running(interface_code::<Shop>())
}

fn of_shop(sale: Sale) -> Target {
    Target::Op {
        program: SHOP.into(),
        payload: abi::encode(&sale),
    }
}

impl Town {
    fn signs(&self, by: u8, op: &Identity) {
        let signed = Origin::Signed(vec![by; 32]);
        self.chain.submit(signed, identity::PROGRAM, op).unwrap();
    }

    fn agrees(&self, by: u8) {
        let others = vec![self.agent];
        self.signs(by, &Identity::AgreeAhead { others });
    }

    /// Ada's guard from now on, beside the everyday key she has.
    fn ada_takes_a_guard(&self) {
        let consent = Consent {
            key: vec![ADAS_FACE; 32],
            account: self.ada,
            expires_at: self.chain.env(identity::PROGRAM).time + 100,
            proof: vec![1],
        };
        let guard = Identity::AddGuard {
            scheme: Scheme::Ed25519,
            label: None,
            consent,
            beside: Vec::new(),
        };
        self.signs(ADAS, &guard);
    }

    fn agent_asks(&self, target: Target, signers: &[AccountNumber]) -> u64 {
        self.asks_as(self.agent, target, signers)
    }

    fn asks_as(&self, agent: AccountNumber, target: Target, signers: &[AccountNumber]) -> u64 {
        let asked = Op::AskFrom {
            target,
            why: "The shop sells out".into(),
            signers: signers.to_vec(),
            from: TASK.into(),
        };
        let sent = (self.chain).submit_acting(HARNESS, agent, PROGRAM, &asked);
        abi::decode(&sent.unwrap()).unwrap()
    }

    /// What approvals offers a signer under each label.
    fn offered(&self, n: u64, reader: AccountNumber) -> Vec<(String, Vec<ProgramOp>)> {
        let sent = |op: LinkOp| ProgramOp {
            program: op.program,
            payload: op.op,
        };
        let offered = actions(&self.chain, n, reader).into_iter();
        let offered = offered.map(|action| {
            let sends = action.sends.into_iter().map(sent);
            (action.label, sends.collect())
        });
        offered.collect()
    }

    fn offers_always(&self, n: u64, reader: AccountNumber) -> bool {
        let offered = self.offered(n, reader);
        assert_eq!(offered[0].0, APPROVE);
        assert_eq!(offered[1].0, DECLINE);
        offered.iter().any(|(label, _)| label == ALWAYS_APPROVE)
    }

    fn agent_of(&self, by: u8, name: &str) -> AccountNumber {
        let signed = Origin::Signed(vec![by; 32]);
        let made = Identity::CreateAgent { name: name.into() };
        let made = self.chain.submit(signed, identity::PROGRAM, &made).unwrap();
        let account = abi::decode(&made).unwrap();
        let script = Some(Script {
            calls: HARNESS.into(),
            config: String::new(),
        });
        self.signs(by, &Identity::SetScript { account, script });
        account
    }

    fn shop_asks(&self, key: &str) -> u64 {
        let asked = Op::Ask {
            target: Target::Choice {
                program: SHOP.into(),
                key: key.into(),
                approve: abi::encode(&Sale::Sell),
                decline: abi::encode(&Sale::Refuse),
            },
            why: "Sell the last one".into(),
            signers: vec![self.ada],
        };
        let shop = Origin::Program(SHOP.into());
        abi::decode(&self.chain.submit(shop, PROGRAM, &asked).unwrap()).unwrap()
    }

    /// From now on `owner` is the one owner this network has.
    fn is_owned_by(&self, owner: AccountNumber) {
        use ownership_contract::{Query as Asked, Reply as Told};
        let answer = move |env: Env, asked: &[u8]| {
            let told = match abi::decode::<Asked>(asked).unwrap() {
                Asked::Owners => Told::Owners(Some(1)),
                Asked::Members { group: 1, .. } => Told::Members(PageResponse {
                    height: env.height,
                    items: vec![owner],
                    next: None,
                }),
                other => panic!("approvals asks ownership who the owners are, not {other:?}"),
            };
            Ok(abi::encode(&told))
        };
        let ownership = MockHost::role(abi::role::OWNERSHIP);
        let mut host = self.chain.host(PROGRAM).borrow_mut();
        host.siblings.insert(ownership, Box::new(answer));
    }

    fn sold(&self) -> Vec<Sold> {
        self.chain.query(SHOP, &()).unwrap()
    }

    fn agent_heard(&self) -> Vec<String> {
        let told = told(&self.chain, self.agent).into_iter();
        let results = told.filter(|(reason, _, _)| *reason == Reason::Result);
        let heard = results.map(|(_, detail, _)| String::from_utf8(detail).unwrap());
        heard.collect()
    }

    fn waits(&self, n: u64) -> Vec<AccountNumber> {
        let waits = |person: &AccountNumber| {
            let open = waiting_for(&self.chain, *person);
            open.iter().any(|request| request.n == n)
        };
        [self.ada, self.bob].into_iter().filter(waits).collect()
    }
}

#[test]
fn what_she_agreed_to_ahead_is_done_at_once_and_kept_with_who_asked() {
    let town = town();
    let asked = town.agent_asks(of_shop(Sale::Sell), &[town.ada]);
    assert_eq!(town.waits(asked), [town.ada]);
    assert_eq!(town.sold(), []);

    town.agrees(ADAS);
    let n = town.agent_asks(of_shop(Sale::Sell), &[town.ada]);
    assert_eq!(town.sold(), [(town.ada, Some(town.agent))]);
    let kept = approval(&town.chain, n);
    assert_eq!(kept.state, State::Closed);
    assert_eq!(kept.asker, town.agent);
    let height = town.chain.env(PROGRAM).height;
    let done = [(town.ada, Answered::Applied { height })];
    assert_eq!(answered(&town.chain, n), done);
    assert!(town.waits(n).is_empty());
    assert!(reasons_to(&town.chain, n, town.ada).is_empty());
    let [heard] = town.agent_heard().try_into().unwrap();
    assert!(heard.contains("nothing left for you to send"), "{heard}");
    assert_eq!(town.waits(asked), [town.ada], "asked before, so still hers");
}

#[test]
fn what_wants_her_own_key_is_asked_of_her_as_before() {
    let town = town();
    town.agrees(ADAS);
    let n = town.agent_asks(of_shop(Sale::SignHere), &[town.ada, town.bob]);
    assert_eq!(town.sold(), []);
    assert_eq!(approval(&town.chain, n).state, State::Open);
    assert_eq!(town.waits(n), [town.ada, town.bob]);
    for person in [town.ada, town.bob] {
        assert_eq!(reasons_to(&town.chain, n, person), [Reason::Mention]);
    }
    let signed = Origin::Signed(vec![ADAS; 32]);
    town.chain.submit(signed, PROGRAM, &Op::Ran { n }).unwrap();
    assert_eq!(answered(&town.chain, n), [(town.ada, Answered::Ran)]);
}

#[test]
fn what_is_refused_for_another_reason_ends_there_and_only_who_asked_hears() {
    let town = town();
    town.agrees(ADAS);
    let n = town.agent_asks(of_shop(Sale::Refuse), &[town.ada]);
    assert_eq!(town.sold(), []);
    let why = "the shop is shut".to_owned();
    let refused = [(town.ada, Answered::Failed { why })];
    assert_eq!(answered(&town.chain, n), refused);
    assert_eq!(approval(&town.chain, n).state, State::Closed);
    assert_eq!(told(&town.chain, town.ada), []);
    let [heard] = town.agent_heard().try_into().unwrap();
    assert!(heard.ends_with("the shop is shut"), "{heard}");
}

#[test]
fn several_ops_are_done_all_or_none() {
    let town = town();
    town.agrees(ADAS);
    let both = |last| {
        let ops = [Sale::Sell, last].map(|sale| ProgramOp {
            program: SHOP.into(),
            payload: abi::encode(&sale),
        });
        Target::Ops(ops.to_vec())
    };
    let wants_her_key = town.agent_asks(both(Sale::SignHere), &[town.ada]);
    assert_eq!(town.waits(wants_her_key), [town.ada]);
    town.agent_asks(both(Sale::Refuse), &[town.ada]);
    assert_eq!(town.sold(), []);
    town.agent_asks(both(Sale::Sell), &[town.ada]);
    assert_eq!(town.sold().len(), 2);
}

#[test]
fn it_is_done_once_as_the_signer_who_agreed_and_the_others_are_not_asked() {
    let town = town();
    town.agrees(BOBS);
    let n = town.agent_asks(of_shop(Sale::Sell), &[town.ada, town.bob]);
    assert_eq!(town.sold(), [(town.bob, Some(town.agent))]);
    assert!(town.waits(n).is_empty());
    assert_eq!(told(&town.chain, town.ada), []);
    town.agrees(ADAS);
    town.agent_asks(of_shop(Sale::Sell), &[town.ada, town.bob]);
    assert_eq!(town.sold().len(), 2);
}

#[test]
fn a_request_handed_on_to_somebody_who_agreed_ahead_is_done_as_them() {
    let town = town();
    town.agrees(ADAS);
    let n = town.agent_asks(of_shop(Sale::Sell), &[town.bob]);
    assert_eq!(town.waits(n), [town.bob]);
    let to = vec![town.ada];
    let signed = Origin::Signed(vec![BOBS; 32]);
    let chain = &town.chain;
    chain
        .submit(signed, PROGRAM, &Op::PassOn { n, to })
        .unwrap();
    assert_eq!(town.sold(), [(town.ada, Some(town.agent))]);
    assert_eq!(approval(chain, n).state, State::Closed);
}

#[test]
fn nobody_asks_as_a_person_whose_requests_somebody_agreed_to() {
    let town = town_running(interface_code::<Approvals>());
    town.signs(
        BOBS,
        &Identity::AgreeAhead {
            others: vec![town.ada],
        },
    );
    let stranger = Identity::Entrust {
        to: Holder::Account(town.agent),
        managed_by: Some(town.ada),
        ops: vec![NamedOp {
            program: PROGRAM.into(),
            op: "ask_from".into(),
        }],
    };
    town.signs(ADAS, &stranger);
    let ask = Op::AskFrom {
        target: of_shop(Sale::Sell),
        why: "The shop sells out".into(),
        signers: vec![town.bob],
        from: TASK.into(),
    };
    let as_ada = Identity::ActFor {
        account: town.ada,
        program: PROGRAM.into(),
        op: abi::encode(&ask),
    };
    let chain = &town.chain;
    let refused = chain.submit_acting(HARNESS, town.agent, identity::PROGRAM, &as_ada);
    let refused = refused.unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert!(refused.message.contains("in person"), "{}", refused.message);
    assert_eq!(town.sold(), []);
}

#[test]
fn what_was_agreed_to_for_a_person_with_a_guard_is_done_only_as_that_guard_asks() {
    let town = town();
    let others = vec![town.ada];
    town.signs(BOBS, &Identity::AgreeAhead { others });
    town.ada_takes_a_guard();
    let chain = &town.chain;
    let asks = |by: u8, signer| {
        let ask = Op::AskFrom {
            target: of_shop(Sale::Sell),
            why: "The shop sells out".into(),
            signers: vec![signer],
            from: TASK.into(),
        };
        let signed = Origin::Signed(vec![by; 32]);
        abi::decode::<u64>(&chain.submit(signed, PROGRAM, &ask).unwrap()).unwrap()
    };
    let by_her_everyday_key = asks(ADAS, town.bob);
    assert_eq!(town.waits(by_her_everyday_key), [town.bob]);

    let handed_on = asks(ADAS, town.ada);
    let to_bob = Op::PassOn {
        n: handed_on,
        to: vec![town.bob],
    };
    let signed = Origin::Signed(vec![ADAS; 32]);
    chain.submit(signed, PROGRAM, &to_bob).unwrap();
    assert_eq!(town.waits(handed_on), [town.bob]);
    assert_eq!(town.sold(), []);

    asks(ADAS_FACE, town.bob);
    assert_eq!(town.sold(), [(town.bob, Some(town.ada))]);
}

#[test]
fn a_person_with_a_guard_says_yes_by_it_and_no_by_any_key() {
    let town = town();
    town.ada_takes_a_guard();
    let n = town.agent_asks(of_shop(Sale::Sell), &[town.ada, town.bob]);
    let says = |by: u8, op: &Op| {
        let signed = Origin::Signed(vec![by; 32]);
        town.chain.submit(signed, PROGRAM, op)
    };
    let refused = says(ADAS, &Op::Ran { n }).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert!(refused.message.contains("your face"), "{}", refused.message);
    assert_eq!(answered(&town.chain, n), []);
    says(ADAS_FACE, &Op::Ran { n }).unwrap();
    assert_eq!(answered(&town.chain, n), [(town.ada, Answered::Ran)]);

    let n = town.agent_asks(of_shop(Sale::Sell), &[town.ada]);
    says(ADAS, &Op::Decline { n }).unwrap();
    assert_eq!(answered(&town.chain, n), [(town.ada, Answered::Declined)]);
}

fn agrees_to(by: AccountNumber) -> ProgramOp {
    ProgramOp {
        program: identity::PROGRAM.into(),
        payload: abi::encode(&Identity::AgreeAheadTo { by }),
    }
}

fn sale(sale: Sale) -> ProgramOp {
    ProgramOp {
        program: SHOP.into(),
        payload: abi::encode(&sale),
    }
}

#[test]
fn a_request_of_her_agents_offers_to_approve_all_of_them_from_then_on() {
    let town = town();
    let n = town.agent_asks(of_shop(Sale::Sell), &[town.ada]);
    let ran = ProgramOp {
        program: PROGRAM.into(),
        payload: abi::encode(&Op::Ran { n }),
    };
    let offered = town.offered(n, town.ada);
    let always = vec![agrees_to(town.agent), sale(Sale::Sell), ran.clone()];
    assert_eq!(offered[0], (APPROVE.into(), always[1..].to_vec()));
    assert_eq!(offered[2], (ALWAYS_APPROVE.into(), always.clone()));

    for op in always {
        let signed = Origin::Signed(vec![ADAS; 32]);
        let sent = town.chain.submit_raw(signed, &op.program, op.payload);
        sent.unwrap();
    }
    assert_eq!(approval(&town.chain, n).state, State::Closed);
    let next = town.agent_asks(of_shop(Sale::Sell), &[town.ada]);
    assert_eq!(town.sold().len(), 2);
    assert!(town.waits(next).is_empty(), "nobody asked her");
}

#[test]
fn several_ops_and_the_agreement_are_one_op_kept_all_or_none() {
    let town = town();
    let ops = vec![sale(Sale::Sell), sale(Sale::Refuse)];
    let n = town.agent_asks(Target::Ops(ops.clone()), &[town.ada]);
    let (label, sends) = town.offered(n, town.ada).remove(2);
    assert_eq!(label, ALWAYS_APPROVE);
    let ran = ProgramOp {
        program: PROGRAM.into(),
        payload: abi::encode(&Op::Ran { n }),
    };
    let whole = [vec![agrees_to(town.agent)], ops, vec![ran]].concat();
    let (program, payload) = as_one(whole);
    assert_eq!(sends, [ProgramOp { program, payload }]);
}

#[test]
fn nobody_is_offered_a_strangers_agent_and_an_owner_is_offered_every_owners() {
    let town = town();
    let bobs = town.agent_of(BOBS, "Rover");
    let n = town.asks_as(bobs, of_shop(Sale::Sell), &[town.ada, town.bob]);
    let offered = || [town.ada, town.bob].map(|reader| town.offers_always(n, reader));
    assert_eq!(offered(), [false, true], "it is Bob's");
    town.is_owned_by(town.bob);
    assert_eq!(offered(), [true, true], "it acts for who runs the network");

    let its_own = Identity::SetManager {
        account: bobs,
        manager: bobs,
    };
    town.signs(BOBS, &its_own);
    assert_eq!(offered(), [false, false], "nobody here answers for it");
}

#[test]
fn it_is_offered_once_and_never_for_what_would_ask_her_again() {
    let town = town();
    let asks = |target| town.agent_asks(target, &[town.ada]);
    let sells = asks(of_shop(Sale::Sell));
    let by_hand = asks(of_shop(Sale::SignHere));
    let ops = vec![sale(Sale::Sell), sale(Sale::SignHere)];
    let one_by_hand = asks(Target::Ops(ops));
    assert!(town.offers_always(sells, town.ada));
    for n in [by_hand, one_by_hand] {
        assert!(!town.offers_always(n, town.ada), "{n}");
    }
    town.agrees(ADAS);
    assert!(!town.offers_always(sells, town.ada), "she agreed already");
}

#[test]
fn it_is_offered_where_an_agent_is_to_end_and_not_where_she_is() {
    let town = town_running(interface_code::<identity::Identity>());
    let ends = |account| {
        let target = Target::Op {
            program: identity::PROGRAM.into(),
            payload: abi::encode(&Identity::Revoke { account }),
        };
        town.offers_always(town.agent_asks(target, &[town.ada]), town.ada)
    };
    assert!(ends(town.agent));
    assert!(!ends(town.ada));
}

#[test]
fn a_programs_own_choice_offers_whom_it_was_asked_for() {
    let town = town();
    let whose = town.shop_asks(&format!("{FOR}{}", town.agent));
    let always = vec![agrees_to(town.agent), sale(Sale::Sell)];
    let offered = town.offered(whose, town.ada);
    assert_eq!(offered[2], (ALWAYS_APPROVE.into(), always));
    let nobodys = town.shop_asks("7");
    assert!(!town.offers_always(nobodys, town.ada));
}

#[test]
fn both_answers_stand_where_who_the_owners_are_cant_be_read() {
    let town = town();
    let n = town.agent_asks(of_shop(Sale::Sell), &[town.ada]);
    let ownership = MockHost::role(abi::role::OWNERSHIP);
    let fails = |_: Env, _: &[u8]| Err(invalid("a program of before"));
    let mut host = town.chain.host(PROGRAM).borrow_mut();
    host.siblings.insert(ownership, Box::new(fails));
    drop(host);
    assert_eq!(town.offered(n, town.ada).len(), 2);
}
