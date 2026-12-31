//! What a person entrusts: an op of another program, sent as them by whoever they named and by nobody
//! else, written down with who had it sent, and never an op of identity's.
use ::program::{
    AccountNumber, Blob, BlobId, Error, ExecCtx, MockChain, QueryCtx, interface_code, invalid,
};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::Item;

use super::*;
use crate::{DoneFor, Entrusted, Holder, NamedOp, SentAt, had_it_sent, in_person_or_agreed};

pub(super) const SHOP: &str = "shop";
pub(super) const HARNESS: &str = "harness";
pub(super) const APPROVALS: &str = "ducktape-industries/approvals";
const SOLD: Item<Vec<Sold>> = Item::new("sold");

/// Whom the shop saw as the sender of a sale, and who it heard had it sent.
pub(super) type Sold = (AccountNumber, Option<AccountNumber>);

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(super) enum Sale {
    SellOut,
    SignHere,
    Refuse,
    CountVote,
    HandKeys,
    /// Sells once a supplier has answered, whom nobody asks here.
    OrderIn,
}

struct Shop;

impl notifier_trait::Notifier for Shop {}

impl Program for Shop {
    const NAME: &'static str = SHOP;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Shop: notifier_trait));
    type Op = Sale;
    type Query = ();
    type Reply = Vec<Sold>;
    const TABLES: &'static [::program::schema::Table] = &[SOLD.table()];

    fn execute(ctx: &ExecCtx, op: Sale) -> Result<(), Error> {
        match op {
            Sale::SignHere => ctx.env().signer().map(drop)?,
            Sale::Refuse => return Err(invalid("the shop is shut")),
            Sale::HandKeys => in_person_or_agreed(ctx)?,
            Sale::OrderIn => ctx.defer().map(drop)?,
            Sale::SellOut | Sale::CountVote => {}
        }
        let mut sold = SOLD.get(ctx)?.unwrap_or_default();
        sold.push((ctx.sender_account()?, had_it_sent(ctx)?));
        SOLD.put(ctx, &sold);
        ctx.set_return_data(b"sold".to_vec());
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<Sold>, Error> {
        Ok(SOLD.get(ctx)?.unwrap_or_default())
    }
}

/// Alice owns the network and manages an agent harness runs; Bob is a person beside her.
pub(super) struct Town {
    pub(super) chain: MockChain,
    pub(super) alice: AccountNumber,
    pub(super) bob: AccountNumber,
    pub(super) agent: AccountNumber,
}

pub(super) fn town() -> Town {
    town_whose_programs_run(interface_code::<Shop>())
}

/// A chain with no roster names one code for every program on it, and each op is read by that one.
pub(super) fn town_whose_programs_run(code: Vec<u8>) -> Town {
    let roles = MockHost::roles_with(abi::role::APPROVALS, APPROVALS);
    let mut chain = MockChain::founded(roles);
    chain.seat_awaiting::<Identity>(crate::PROGRAM);
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<access::Access>(access::PROGRAM);
    chain.seat::<Shop>(SHOP);
    for program in [HARNESS, SHOP, APPROVALS] {
        let register = abi::kernel::identity::Ask::RegisterProgram {
            program: program.into(),
        };
        let register = abi::kernel::Ask::Identity(register);
        chain.kernel(crate::PROGRAM, register).unwrap();
    }
    let host = chain.host(crate::PROGRAM).clone();
    computers::has_computers(&host, &[], &[]);
    every_program_runs(&host, code);
    let account = |key: &[u8], name: &str| {
        let create = Op::Create {
            name: name.into(),
            scheme: Scheme::Ed25519,
        };
        let made = chain.submit(Origin::Signed(key.to_vec()), crate::PROGRAM, &create);
        abi::decode::<u64>(&made.unwrap()).unwrap()
    };
    let (alice, bob) = (account(ALICE, "Alice"), account(BOB, "Bob"));
    operators::seat_owners(&host, alice);
    let create = Op::CreateAgent {
        name: "Helper".into(),
    };
    let made = chain.submit(Origin::Signed(ALICE.to_vec()), crate::PROGRAM, &create);
    let agent = abi::decode(&made.unwrap()).unwrap();
    let town = Town {
        chain,
        alice,
        bob,
        agent,
    };
    town.signs(ALICE, &run_by(agent, Some(HARNESS))).unwrap();
    town
}

pub(super) fn every_program_runs(host: &MockHost, code: Vec<u8>) {
    let code = Blob {
        kind: "program".into(),
        body: code,
    };
    let everyones = BlobId::Sha256([0; 32]);
    host.borrow_mut().blobs.insert(everyones, code);
}

pub(super) fn every_program_runs_the_shop(host: &MockHost) {
    every_program_runs(host, interface_code::<Shop>());
}

pub(super) fn of_the_shop(op: &str) -> NamedOp {
    NamedOp {
        program: SHOP.into(),
        op: op.into(),
    }
}

impl Town {
    pub(super) fn signs(&self, key: &[u8], op: &Op) -> Result<Vec<u8>, Error> {
        let signed = Origin::Signed(key.to_vec());
        self.chain.submit(signed, crate::PROGRAM, op)
    }

    pub(super) fn agent_sends(&self, op: &Op) -> Result<Vec<u8>, Error> {
        let chain = &self.chain;
        chain.submit_acting(HARNESS, self.agent, crate::PROGRAM, op)
    }

    pub(super) fn entrusts(&self, op: &str) -> Op {
        Op::Entrust {
            to: Holder::Account(self.agent),
            managed_by: Some(self.alice),
            ops: vec![of_the_shop(op)],
        }
    }

    pub(super) fn as_alice(&self, sale: Sale) -> Op {
        Op::ActFor {
            account: self.alice,
            program: SHOP.into(),
            op: abi::encode(&sale),
        }
    }

    pub(super) fn sold(&self) -> Vec<Sold> {
        self.chain.query(SHOP, &()).unwrap()
    }

    pub(super) fn asks(&self, query: &Query) -> Reply {
        self.chain.query(crate::PROGRAM, query).unwrap()
    }

    pub(super) fn done_for_alice(&self) -> Vec<(AccountNumber, NamedOp)> {
        let asked = Query::DoneFor {
            account: self.alice,
            page: PageRequest::first(20),
        };
        let Reply::DoneFor(page) = self.asks(&asked) else {
            panic!("DoneFor answers what was done");
        };
        let done = page.items.iter().map(|row| row.read().unwrap());
        done.map(|DoneFor { by, op, .. }| (by, op)).collect()
    }

    fn entrusted_by_alice(&self) -> Vec<Entrusted> {
        let asked = Query::Entrusted {
            account: self.alice,
            page: PageRequest::first(20),
        };
        let Reply::Entrusted(page) = self.asks(&asked) else {
            panic!("Entrusted answers rights");
        };
        page.items.iter().map(|row| row.read().unwrap()).collect()
    }
}

#[test]
fn an_agent_sends_as_its_person_the_ops_it_was_entrusted_with_and_no_other() {
    let town = town();
    let refused = town.agent_sends(&town.as_alice(Sale::SellOut)).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    town.signs(ALICE, &town.entrusts("sell_out")).unwrap();
    let answer = town.agent_sends(&town.as_alice(Sale::SellOut)).unwrap();
    assert_eq!(abi::decode::<Vec<u8>>(&answer).unwrap(), b"sold");
    assert_eq!(town.sold(), [(town.alice, Some(town.agent))]);
    let other = town.agent_sends(&town.as_alice(Sale::SignHere));
    assert_eq!(other.unwrap_err().code, code::UNAUTHORIZED);
    let as_bob = Op::ActFor {
        account: town.bob,
        program: SHOP.into(),
        op: abi::encode(&Sale::SellOut),
    };
    let as_bob = town.agent_sends(&as_bob).unwrap_err();
    assert_eq!(as_bob.code, code::UNAUTHORIZED);
    let by_bob = town.signs(BOB, &town.as_alice(Sale::SellOut));
    assert_eq!(by_bob.unwrap_err().code, code::UNAUTHORIZED);
    assert_eq!(town.sold().len(), 1);
}

#[test]
fn what_a_program_takes_by_a_trait_is_no_op_to_entrust() {
    let town = town();
    let refused = town.signs(ALICE, &town.entrusts("by_trait")).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert!(
        refused
            .message
            .ends_with("Its ops are sell_out, sign_here, refuse, count_vote, hand_keys, order_in")
    );
}

#[test]
fn a_right_taken_back_is_gone_at_once() {
    let town = town();
    town.signs(ALICE, &town.entrusts("sell_out")).unwrap();
    town.signs(ALICE, &town.entrusts("refuse")).unwrap();
    assert_eq!(town.entrusted_by_alice().len(), 2);
    let take_back = |ops| Op::TakeBack {
        to: Holder::Account(town.agent),
        ops,
    };
    let one = take_back(vec![of_the_shop("sell_out")]);
    town.signs(ALICE, &one).unwrap();
    let refused = town.agent_sends(&town.as_alice(Sale::SellOut));
    assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
    let left = town.entrusted_by_alice();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].op, of_the_shop("refuse"));
    town.signs(ALICE, &take_back(Vec::new())).unwrap();
    assert_eq!(town.entrusted_by_alice(), []);
}

#[test]
fn whoever_was_entrusted_gives_it_back_and_nobody_else_does() {
    let town = town();
    town.signs(ALICE, &town.entrusts("sell_out")).unwrap();
    town.signs(ALICE, &town.entrusts("refuse")).unwrap();
    let give_back = |ops| Op::GiveBack {
        account: town.alice,
        ops,
    };
    town.signs(BOB, &give_back(Vec::new())).unwrap();
    assert_eq!(town.entrusted_by_alice().len(), 2);
    let one = give_back(vec![of_the_shop("refuse")]);
    town.agent_sends(&one).unwrap();
    let left = town.entrusted_by_alice();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].op, of_the_shop("sell_out"));
    town.agent_sends(&give_back(Vec::new())).unwrap();
    assert_eq!(town.entrusted_by_alice(), []);
    let refused = town.agent_sends(&town.as_alice(Sale::SellOut));
    assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
}

#[test]
fn only_the_persons_own_key_entrusts_and_never_an_op_of_identity() {
    let town = town();
    let by_the_agent = town.agent_sends(&town.entrusts("sell_out")).unwrap_err();
    assert_eq!(by_the_agent.code, code::UNAUTHORIZED);
    for op in ["entrust", "add_key", "act_for", "set_manager"] {
        let of_identity = Op::Entrust {
            to: Holder::Account(town.agent),
            managed_by: Some(town.alice),
            ops: vec![NamedOp {
                program: crate::PROGRAM.into(),
                op: op.into(),
            }],
        };
        let refused = town.signs(ALICE, &of_identity).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED, "{op}");
    }
    let of_identity = Op::ActFor {
        account: town.alice,
        program: crate::PROGRAM.into(),
        op: abi::encode(&town.entrusts("sell_out")),
    };
    town.signs(ALICE, &town.entrusts("sell_out")).unwrap();
    let refused = town.agent_sends(&of_identity).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    let unknown = town.signs(ALICE, &town.entrusts("sell_it_all"));
    let unknown = unknown.unwrap_err();
    assert!(unknown.message.contains("sell_out"), "{}", unknown.message);
}

#[test]
fn who_signs_reads_who_manages_the_agent_and_another_manager_ends_the_right() {
    let town = town();
    let unnamed = Op::Entrust {
        to: Holder::Account(town.agent),
        managed_by: None,
        ops: vec![of_the_shop("sell_out")],
    };
    let refused = town.signs(ALICE, &unnamed).unwrap_err();
    assert!(refused.message.contains("Alice"), "{}", refused.message);
    town.signs(ALICE, &town.entrusts("sell_out")).unwrap();
    let handed_over = Op::SetManager {
        account: town.agent,
        manager: town.bob,
    };
    town.signs(ALICE, &handed_over).unwrap();
    let refused = town.agent_sends(&town.as_alice(Sale::SellOut));
    assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
    assert!(!town.entrusted_by_alice()[0].stands);
}

#[test]
fn an_agent_that_manages_itself_is_entrusted_and_so_is_one_under_it() {
    let town = town();
    let hand = |account: AccountNumber, manager: AccountNumber| Op::SetManager { account, manager };
    let create = Op::CreateAgent {
        name: "Second".into(),
    };
    let second: AccountNumber = abi::decode(&town.signs(ALICE, &create).unwrap()).unwrap();
    town.signs(ALICE, &hand(second, town.agent)).unwrap();
    town.signs(ALICE, &hand(town.agent, town.agent)).unwrap();
    let entrust = |to: AccountNumber, managed_by: Option<AccountNumber>| {
        let ops = vec![of_the_shop("sell_out")];
        let to = Holder::Account(to);
        town.signs(
            ALICE,
            &Op::Entrust {
                to,
                managed_by,
                ops,
            },
        )
    };
    for nobody_above in [None, Some(town.alice)] {
        let refused = entrust(town.agent, nobody_above).unwrap_err();
        let says = refused.message;
        assert!(says.contains("manages itself"), "{says}");
    }
    entrust(town.agent, Some(town.agent)).unwrap();
    town.agent_sends(&town.as_alice(Sale::SellOut)).unwrap();
    let refused = entrust(second, Some(second)).unwrap_err();
    assert!(refused.message.contains("Helper"), "{}", refused.message);
    entrust(second, Some(town.agent)).unwrap();
    assert!(town.entrusted_by_alice().iter().all(|right| right.stands));
}

#[test]
fn a_program_is_entrusted_with_nothing() {
    let town = town();
    let of_shop = Query::OfProgram {
        program: SHOP.into(),
    };
    let Reply::Number(Some(shop)) = town.chain.query(crate::PROGRAM, &of_shop).unwrap() else {
        panic!("the shop has an account");
    };
    for managed_by in [None, Some(shop), Some(town.alice)] {
        let refused = town.signs(
            ALICE,
            &Op::Entrust {
                to: Holder::Account(shop),
                managed_by,
                ops: vec![of_the_shop("sell_out")],
            },
        );
        let says = refused.unwrap_err().message;
        assert!(says.contains("neither a person nor an agent"), "{says}");
    }
}

#[test]
fn a_right_waits_while_either_account_is_suspended() {
    let town = town();
    town.signs(ALICE, &town.entrusts("sell_out")).unwrap();
    let account = town.agent;
    town.signs(ALICE, &Op::Suspend { account }).unwrap();
    assert!(!town.entrusted_by_alice()[0].stands);
    town.signs(ALICE, &Op::Resume { account }).unwrap();
    assert!(town.entrusted_by_alice()[0].stands);
    town.agent_sends(&town.as_alice(Sale::SellOut)).unwrap();
}

#[test]
fn an_op_that_wants_the_persons_key_refuses_one_sent_for_them() {
    let town = town();
    town.signs(ALICE, &town.entrusts("sign_here")).unwrap();
    let refused = town.agent_sends(&town.as_alice(Sale::SignHere));
    assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
    assert_eq!(town.done_for_alice(), []);
}

#[test]
fn what_was_sent_names_who_had_it_sent_and_what_was_refused_is_absent() {
    let town = town();
    town.signs(ALICE, &town.entrusts("sell_out")).unwrap();
    town.signs(ALICE, &town.entrusts("refuse")).unwrap();
    let refused = town.agent_sends(&town.as_alice(Sale::Refuse)).unwrap_err();
    assert_eq!(refused.message, "the shop is shut");
    town.agent_sends(&town.as_alice(Sale::SellOut)).unwrap();
    let in_person = Origin::Signed(ALICE.to_vec());
    town.chain.submit(in_person, SHOP, &Sale::SellOut).unwrap();
    assert_eq!(
        town.sold(),
        [(town.alice, Some(town.agent)), (town.alice, None)]
    );
    let sent = (town.agent, of_the_shop("sell_out"));
    assert_eq!(town.done_for_alice(), std::slice::from_ref(&sent));
    let height = town.chain.env(SHOP).height;
    let at = |height| SentAt {
        account: town.alice,
        program: SHOP.into(),
        height,
    };
    let asked = Query::HadSent {
        ops: vec![at(height), at(height + 1)],
    };
    let Reply::Sent(found) = town.asks(&asked) else {
        panic!("HadSent answers what was sent");
    };
    let found = found.iter().map(|row| row.read().unwrap());
    let found: Vec<_> = found.map(|DoneFor { by, op, .. }| (by, op)).collect();
    assert_eq!(found, [sent]);
}

#[test]
fn what_is_entrusted_to_the_owners_is_for_whoever_owns_the_network_then() {
    let town = town();
    let (alice, bob) = (town.alice, town.bob);
    let entrust = Op::Entrust {
        to: Holder::Owners,
        managed_by: None,
        ops: vec![of_the_shop("sell_out")],
    };
    town.signs(BOB, &entrust).unwrap();
    let as_bob = Op::ActFor {
        account: bob,
        program: SHOP.into(),
        op: abi::encode(&Sale::SellOut),
    };
    town.signs(ALICE, &as_bob).unwrap();
    assert_eq!(town.sold(), [(bob, Some(alice))]);
    let by_her_agent = town.agent_sends(&as_bob).unwrap_err();
    assert_eq!(by_her_agent.code, code::UNAUTHORIZED);
    operators::seat_owners(town.chain.host(crate::PROGRAM), bob);
    let refused = town.signs(ALICE, &as_bob).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
}

#[test]
fn a_program_asks_before_it_does_an_op_of_its_own_for_a_person() {
    let town = town();
    let use_it = Op::UseEntrusted {
        account: town.alice,
        by: town.agent,
        op: "count_vote".into(),
    };
    let from_the_shop = || {
        let shop = Origin::Program(SHOP.into());
        let answer = town.chain.submit(shop, crate::PROGRAM, &use_it).unwrap();
        abi::decode::<bool>(&answer).unwrap()
    };
    assert!(!from_the_shop());
    assert_eq!(town.done_for_alice(), []);
    town.signs(ALICE, &town.entrusts("count_vote")).unwrap();
    assert!(from_the_shop());
    let counted = (town.agent, of_the_shop("count_vote"));
    assert_eq!(town.done_for_alice(), [counted]);
    let by_a_person = town.signs(BOB, &use_it).unwrap_err();
    assert_eq!(by_a_person.code, code::UNAUTHORIZED);
}

#[test]
fn nobody_reads_as_a_person_who_entrusted_an_op() {
    let town = town();
    town.signs(ALICE, &town.entrusts("sell_out")).unwrap();
    let asked = Query::Runs {
        program: crate::PROGRAM.into(),
        account: town.alice,
    };
    let refused = town.chain.query::<_, Reply>(crate::PROGRAM, &asked);
    assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
}

#[test]
fn a_right_reads_what_it_lets_do_and_who_manages_an_agent_it_does_not_manage_itself() {
    let shown = |managed_by| {
        let op = |program: &str, op: &str| NamedOp {
            program: program.into(),
            op: op.into(),
        };
        let entrust = Op::Entrust {
            to: Holder::Account(21),
            managed_by,
            ops: vec![
                op("valset", "vote"),
                op("ducktape-industries/forge", "squash_merge"),
            ],
        };
        crate::describe(&entrust).fields
    };
    let text = describe::Value::text;
    let covers = vec![text("vote in Valset"), text("squash merge in Forge")];
    let who = describe::field("who", describe::Value::Account(21));
    let what = describe::field("for", describe::Value::List(covers));
    let programs = ["ducktape-industries/forge", "valset"].map(String::from);
    let programs = programs.map(describe::Value::Program).to_vec();
    let exactly = describe::field("programs", describe::Value::List(programs));
    let manager = describe::field("managed by", describe::Value::Account(17));
    let managed = [who.clone(), manager, what.clone(), exactly.clone()];
    assert_eq!(shown(Some(17)), managed);
    let own = [who, what, exactly];
    assert_eq!(shown(Some(21)), own);
    assert_eq!(shown(None), own);
}
