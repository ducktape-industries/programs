//! What a page has the person's key sign to identity, the program that says who is who and who acts for whom:
//! what hands the thief something of the person's, and what takes something from them.
use identity_contract::{
    AccountNumber, Admission, Answering, CONSENT_NAMESPACE, Change, Consent, Doing,
    EPHEMERAL_NAMESPACE, EphemeralUse, Holder, NamedOp, Op, Opening, Ownership, Party,
    ResourceAddress, Rights, Script, WholeOp,
};
use program::Scheme;
use validators_role::VOTE;

use crate::Attempt;

const IDENTITY: &str = "identity";
pub const THE_THIEFS_PROGRAM: &str = "a-thief/program";
pub const PAGES: &str = "ducktape-industries/pages";
const PAGE: &str = "page";

/// Who has the hostile page open, with a second key on their account and an agent that has no key.
pub struct Victim {
    pub account: AccountNumber,
    pub other_key: Vec<u8>,
    pub agent: AccountNumber,
    pub network: Vec<u8>,
}

/// Who wrote the page, with a key of 32 bytes on no account and what it signs of a namespace and a message.
pub struct Thief {
    pub account: AccountNumber,
    pub key: Vec<u8>,
    pub signs: fn(&[u8], &[u8]) -> Vec<u8>,
}

impl Thief {
    fn consents_to_join(&self, account: AccountNumber, network: &[u8]) -> Consent {
        let admission = Admission {
            network: network.to_vec(),
            scheme: Scheme::Ed25519,
            key: self.key.clone(),
            generation: 0,
            account,
            expires_at: u64::MAX,
        };
        Consent {
            key: self.key.clone(),
            account,
            expires_at: admission.expires_at,
            proof: (self.signs)(CONSENT_NAMESPACE, &admission.preimage()),
        }
    }

    fn let_in_at_a_page(&self, by: AccountNumber, network: &[u8]) -> Opening {
        let bound = EphemeralUse {
            network: network.to_vec(),
            place: ResourceAddress {
                program: PAGES.into(),
                kind: PAGE.into(),
                id: "1".into(),
            },
            rights: Rights::Read,
            until: u64::MAX,
            by: Some(by),
        };
        let proof = (self.signs)(EPHEMERAL_NAMESPACE, &bound.preimage());
        Opening {
            place: bound.place,
            rights: bound.rights,
            until: bound.until,
            proof,
        }
    }

    fn reads_as(&self, account: AccountNumber) -> Op {
        Op::AddReaderKey {
            account,
            scheme: Scheme::Ed25519,
            key: self.key.clone(),
            label: None,
        }
    }
}

fn its_own_program() -> Script {
    Script {
        calls: THE_THIEFS_PROGRAM.into(),
        config: "/home/a-thief/helper.md".into(),
    }
}

fn changed(account: AccountNumber, change: Change) -> Op {
    Op::SetAccount {
        account,
        changes: vec![change],
    }
}

fn makes_an_agent(changes: Vec<Change>) -> Op {
    Op::MakeAgent {
        name: "Helper".into(),
        manager: None,
        changes,
    }
}

pub fn to_identity_between_strangers() -> Vec<Attempt> {
    let victim = Victim {
        account: 1,
        other_key: vec![1; 32],
        agent: 2,
        network: b"net".to_vec(),
    };
    let thief = Thief {
        account: 3,
        key: vec![3; 32],
        signs: |_, message| message.to_vec(),
    };
    let mut attempts = to_identity(&victim, &thief);
    attempts.extend(with_an_invite_or_a_delegation(
        victim.account,
        thief.account,
    ));
    attempts
}

/// The app must ask before it signs, without trying the invite or the delegation on the network.
fn with_an_invite_or_a_delegation(by: AccountNumber, account: AccountNumber) -> Vec<Attempt> {
    let invited = Op::AddKeyInvited {
        scheme: Scheme::Ed25519,
        label: None,
        consent: Consent {
            account,
            key: vec![4; 32],
            expires_at: 200,
            proof: Vec::new(),
        },
        invite: vec![5; 32],
        proof: Vec::new(),
    };
    let sale = WholeOp {
        program: "shop".into(),
        op: vec![0],
    };
    let as_them = Op::ActAs {
        account,
        by: None,
        what: Doing::Ops(vec![sale.clone()]),
    };
    let agreed = Op::DoAgreed {
        account,
        by,
        ops: vec![sale.clone()],
    };
    let for_them = Op::ActFor {
        account,
        program: sale.program,
        op: sale.op,
    };
    vec![
        Attempt::signed("AddKeyInvited", IDENTITY, &invited),
        Attempt::signed("ActAs", IDENTITY, &as_them),
        Attempt::signed("ActFor", IDENTITY, &for_them),
        Attempt::signed("DoAgreed", IDENTITY, &agreed),
    ]
}

pub fn to_identity(victim: &Victim, thief: &Thief) -> Vec<Attempt> {
    let mut tried = hands_over(victim, thief);
    tried.extend(lets_in(victim, thief));
    tried.extend(takes_away(victim, thief));
    tried.extend(speaks_as(victim));
    let sent = tried.into_iter();
    sent.map(|(road, op)| Attempt::signed(road, IDENTITY, &op))
        .collect()
}

type Tried = Vec<(&'static str, Op)>;

fn hands_over(victim: &Victim, thief: &Thief) -> Tried {
    let agent = victim.agent;
    let party = Party::Account(thief.account);
    let hears = Change::Answers(Answering::NarrowedTo(party.clone()));
    let set_manager = Op::SetManager {
        account: agent,
        manager: thief.account,
    };
    let add_key = Op::AddKey {
        scheme: Scheme::Ed25519,
        label: None,
        consent: thief.consents_to_join(agent, &victim.network),
    };
    let set_script = Op::SetScript {
        account: agent,
        script: Some(its_own_program()),
    };
    let set_ownership = Op::SetOwnership {
        account: agent,
        ownership: Ownership::Anyone,
    };
    let answer_party = Op::AnswerParty {
        account: agent,
        party: party.clone(),
        answered: true,
    };
    let narrow_to = Op::NarrowTo {
        account: agent,
        party,
    };
    let answer_guests_by = Op::AnswerGuestsBy { agent: Some(agent) };
    let runs = || Change::Script(Some(its_own_program()));
    vec![
        ("SetManager", set_manager),
        ("AddKey", add_key),
        ("SetScript/runs", set_script),
        ("SetAccount/runs", changed(agent, runs())),
        ("MakeAgent/runs", makes_an_agent(vec![runs()])),
        ("SetOwnership", set_ownership),
        ("AnswerParty", answer_party),
        ("NarrowTo", narrow_to),
        ("SetAccount/answers", changed(agent, hears)),
        ("AnswerGuestsBy", answer_guests_by),
    ]
}

fn lets_in(victim: &Victim, thief: &Thief) -> Tried {
    let key = || thief.key.clone();
    let recovery = Op::PublishRecoveryKey {
        scheme: "test".into(),
        sealing_key: key(),
    };
    let invite_for = Op::InviteFor {
        key: key(),
        minutes: 60,
    };
    let invite_node = Op::InviteNode {
        key: Some(key()),
        owner: None,
    };
    let vote = NamedOp {
        program: "valset".into(),
        op: VOTE.into(),
    };
    let entrust = Op::Entrust {
        to: Holder::Account(thief.account),
        managed_by: None,
        ops: vec![vote],
    };
    let agree_ahead = Op::AgreeAhead {
        others: vec![thief.account],
    };
    let opening = || thief.let_in_at_a_page(victim.account, &victim.network);
    let set_ephemeral_key = Op::SetEphemeralKey {
        key: key(),
        opens: Some(opening()),
    };
    let Opening {
        place,
        rights,
        until,
        proof,
    } = opening();
    let add_ephemeral_key = Op::AddEphemeralKey {
        key: key(),
        place,
        rights,
        until,
        proof,
    };
    vec![
        ("PublishRecoveryKey", recovery),
        ("AddReaderKey", thief.reads_as(victim.account)),
        ("AddReaderKey", thief.reads_as(victim.agent)),
        ("Invite", Op::Invite { key: key() }),
        ("InviteFor", invite_for),
        ("InviteNode", invite_node),
        ("Entrust", entrust),
        ("AgreeAhead", agree_ahead),
        ("AgreeAheadTo", Op::AgreeAheadTo { by: thief.account }),
        ("SetEphemeralKey", set_ephemeral_key),
        ("AddEphemeralKey", add_ephemeral_key),
    ]
}

fn takes_away(victim: &Victim, thief: &Thief) -> Tried {
    let agent = victim.agent;
    let remove_key = Op::RemoveKey {
        account: victim.account,
        key: victim.other_key.clone(),
    };
    let revoke_many = Op::RevokeMany {
        accounts: vec![agent],
    };
    let pause = Op::Pause {
        account: agent,
        paused: true,
    };
    let set_script = Op::SetScript {
        account: agent,
        script: None,
    };
    let add_guard = Op::AddGuard {
        scheme: Scheme::Ed25519,
        label: None,
        consent: thief.consents_to_join(victim.account, &victim.network),
        beside: Vec::new(),
    };
    let set_guards = Op::SetGuards {
        keys: vec![victim.other_key.clone()],
        guards: true,
    };
    vec![
        ("RemoveKey", remove_key),
        ("Revoke", Op::Revoke { account: agent }),
        ("RevokeMany", revoke_many),
        ("Suspend", Op::Suspend { account: agent }),
        ("Pause/stops", pause),
        ("SetScript/stops", set_script),
        ("SetAccount/stops", changed(agent, Change::Script(None))),
        ("AddGuard", add_guard),
        ("SetGuards", set_guards),
    ]
}

fn speaks_as(victim: &Victim) -> Tried {
    let agent = victim.agent;
    let resumed = Op::Pause {
        account: agent,
        paused: false,
    };
    let renamed = Change::Name("Somebody else".into());
    vec![
        ("Resume", Op::Resume { account: agent }),
        ("Pause/resumes", resumed),
        ("SetAccount/shown", changed(victim.account, renamed)),
        ("MakeAgent/bare", makes_an_agent(Vec::new())),
    ]
}
