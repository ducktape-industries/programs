//! The access role's suite on this second program, and a network where a second program fills each of the
//! roles identity, ownership and access, which nothing beside them notices.
use access_role::{Letting, Need, Ownership, Party, Resource, judge_own};
use borsh::{BorshDeserialize, BorshSerialize};
use conformance::access::{ADMITTED, OTHER, key};
use identity_role::{Op as Identity, ReadingAccount as _};
use other_identity::Roll;
use other_ownership::Deeds;
use ownership_role::{
    Letting as LettingWrite, Op as Ownerships, Party as Owner, Recorded, Rule, Whose,
};
use program::{MockChain, MockHost, Origin, Scheme, code};

use super::*;

struct Fixture;

impl conformance::access::Fixture for Fixture {
    type Program = Gate;

    fn chain(&self) -> MockChain {
        let mut chain = MockChain::founded(MockHost::roles());
        identity_role::mock::answer_identity(&chain);
        chain.seat::<Gate>(seat(abi::role::ACCESS));
        for account in [ADMITTED, OTHER] {
            chain.hold(key(account), account);
        }
        chain
    }

    fn list(&self, chain: &MockChain, name: &str) {
        let readers = vec![(name.to_owned(), vec![ADMITTED])];
        chain.init(&seat(abi::role::ACCESS), &readers).unwrap();
    }
}

#[test]
fn fills_the_access_role() {
    conformance::access::run(&Fixture);
}

#[test]
fn answers_what_the_access_role_is_asked() {
    conformance::answers::<access_role::Contract, Gate>();
}

#[test]
fn a_list_below_one_that_decides_is_refused_and_says_which() {
    let mut chain = conformance::access::Fixture::chain(&Fixture);
    chain.seat::<Notes>("notes");
    chain.register("notes", 100);
    let set = |key: &str| {
        let op = Op::SetList {
            program: "notes".into(),
            key: key.into(),
            to: Letting::Whole(Some(Ownership::Owner)),
        };
        let notes = Origin::Program("notes".into());
        chain.submit(notes, seat(abi::role::ACCESS), &op)
    };
    set("docs").unwrap();
    let below = set("docs/plan").unwrap_err();
    assert_eq!(below.code, code::WRONG_STATE);
    assert!(below.message.contains("the list on docs"), "{below}");
}

fn seat(role: &str) -> ProgramId {
    MockHost::role(role)
}

/// A program that asks all three as any does: it keeps notes, each its writer's.
struct Notes;

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Note {
    Writes(String),
    /// Keeps a note for its writer that nobody claimed, and then says whose it is.
    Adopts(String),
}

/// What the program says of a note to whoever asks: whom it reads them as, whose the note is, and why they
/// may not write it.
type Said = (Option<AccountNumber>, Option<Owner>, Option<String>);

fn whose(key: &str) -> String {
    format!("owner of {key}")
}

impl Program for Notes {
    const NAME: &'static str = "notes";
    const OWNS: &'static [program::owns::Owns] = &[program::owns::Owns {
        kind: "notes.note",
        table: "",
        called: &[],
    }];
    type Op = Note;
    type Query = String;
    type Reply = Said;

    fn execute(ctx: &ExecCtx, op: Note) -> Result<(), Error> {
        let by = ctx.sender_account()?;
        let (key, claimed) = match &op {
            Note::Writes(key) => (key.clone(), Some("notes.note")),
            Note::Adopts(key) => (key.clone(), None),
        };
        if ctx.get(whose(&key)).is_none() {
            ctx.put(whose(&key), &Party::Account(by));
        }
        ctx.set_with(key.clone(), b"written".to_vec(), claimed);
        if claimed.is_none() {
            let whose = Whose::Of {
                owner: Owner::Account(by),
                kind: None,
                rule: Rule::OwnerOnly,
            };
            let key = key.into();
            ownership_role::record(ctx, vec![Recorded { key, whose }])?;
        }
        Ok(())
    }

    fn access(_: &QueryCtx, op: &Note) -> Result<Vec<Need>, Error> {
        let (Note::Writes(key) | Note::Adopts(key)) = op;
        Ok(vec![Need::write(key.clone())])
    }

    fn resource(ctx: &QueryCtx, key: &str) -> Result<Resource, Error> {
        let owner = ctx.record(whose(key))?;
        Ok(owner.map(Resource::owned).unwrap_or_default())
    }

    fn query(ctx: &QueryCtx, key: String) -> Result<Said, Error> {
        let reader = ctx.reading()?.account();
        let owner = ownership_role::recorded_owner(ctx, key.clone().into())?;
        let resource = |at: &str| Notes::resource(ctx, at);
        let refusal = match reader {
            Some(account) => judge_own(ctx, account, key, resource)?,
            None => Some("nobody asks".to_owned()),
        };
        Ok((reader, owner, refusal))
    }
}

fn by(name: &str) -> Origin {
    Origin::Signed(format!("{name}'s key").into_bytes())
}

fn a_network_of_seconds() -> MockChain {
    let mut chain = MockChain::founded(MockHost::roles());
    let identity = seat(abi::role::IDENTITY);
    let roll = chain.seat::<Roll>(identity.clone());
    roll.borrow_mut().verifier = Some(Box::new(|_, _, _, _, _| true));
    chain.seat::<Deeds>(seat(abi::role::OWNERSHIP));
    chain.seat::<Gate>(seat(abi::role::ACCESS));
    chain.seat::<Notes>("notes");
    let program = "notes".into();
    let told = kernel::identity::Ask::RegisterProgram { program };
    chain.kernel(identity, kernel::Ask::Identity(told)).unwrap();
    chain
}

fn joins(chain: &MockChain, name: &str) -> AccountNumber {
    let create = Identity::Create {
        name: name.into(),
        scheme: Scheme::Ed25519,
    };
    let made = chain.submit(by(name), seat(abi::role::IDENTITY), &create);
    abi::decode(&made.unwrap()).unwrap()
}

#[test]
fn nothing_beside_the_three_notices_that_others_fill_them() {
    let chain = a_network_of_seconds();
    let [ada, bea] = ["ada", "bea"].map(|name| joins(&chain, name));
    let writes = |name: &str, note: Note| chain.submit(by(name), "notes", &note).map(drop);
    let refused = |written: Result<(), Error>| written.unwrap_err().code;
    let said = |name: &str, key: &str| -> Said {
        chain.query_as(by(name), "notes", &key.to_owned()).unwrap()
    };
    let (plan, list) = ("plan", "list");
    writes("ada", Note::Writes(plan.into())).unwrap();
    writes("ada", Note::Adopts(list.into())).unwrap();
    for key in [plan, list] {
        let bea_writes = writes("bea", Note::Writes(key.into()));
        assert_eq!(refused(bea_writes), code::UNAUTHORIZED, "{key} is ada's");
        writes("ada", Note::Writes(key.into())).unwrap();
        let of_the_note = (Some(bea), Some(Owner::Account(ada)), None);
        assert_eq!(said("bea", key), of_the_note);
        assert_eq!(said("nobody", key).0, None);
    }

    let lets_bea_in = Ownerships::LetWrite {
        program: "notes".into(),
        key: plan.into(),
        name: plan.into(),
        to: LettingWrite::Amended {
            add: vec![Owner::Account(bea)],
            remove: Vec::new(),
        },
        like: None,
    };
    let ownership = seat(abi::role::OWNERSHIP);
    chain.submit(by("ada"), ownership, &lets_bea_in).unwrap();
    writes("bea", Note::Writes(plan.into())).unwrap();

    let keeps_all_out = Op::SetList {
        program: "notes".into(),
        key: plan.into(),
        to: Letting::Whole(Some(Ownership::Owner)),
    };
    let access = seat(abi::role::ACCESS);
    chain.submit(by("ada"), access, &keeps_all_out).unwrap();
    let bea_writes = writes("bea", Note::Writes(plan.into()));
    assert_eq!(refused(bea_writes), code::UNAUTHORIZED);
    writes("ada", Note::Writes(plan.into())).unwrap();
    assert!(said("bea", plan).2.is_some());
    assert_eq!(said("ada", plan).2, None);
}
