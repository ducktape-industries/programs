//! The one door a program opens to other networks: the entry crosspond's deliveries take in
//! place of the program's own `Op`, and the protocol versions the program speaks there with the
//! record each version is the sha256 of.
use borsh::schema::BorshSchemaContainer;

use crate::{AccountNumber, Env, Error, ExecCtx, Need, Origin, Principal, Program, QueryCtx};

pub const SECTION: &str = "ducktape.protocols";

pub const RECORDS_SECTION: &str = "ducktape.records";

pub const DELIVERED_SECTION: &str = "ducktape.delivered";

pub type Version = [u8; 32];

pub type Run = fn(&ExecCtx, AccountNumber, &[u8]) -> Result<(), Error>;

pub type Needs = fn(&QueryCtx, AccountNumber, &[u8]) -> Result<Vec<Need>, Error>;

pub const PROTOCOL_ROLES: &str = "crosspond/";

pub fn is_protocol_role(role: &str) -> bool {
    role.strip_prefix(PROTOCOL_ROLES)
        .is_some_and(crate::is_name)
}

/// What a program takes from other networks: each protocol role with the versions it speaks,
/// oldest first, their records, and the functions a delivery's bytes run and are judged by.
#[derive(Clone, Copy)]
pub struct Entry {
    pub speaks: &'static [(&'static str, &'static [Version])],
    pub records: fn() -> Records,
    pub run: Run,
    pub needs: Needs,
}

/// A packet crosspond hands a protocol role: the role it came through there (none: a plain Send).
/// It may only gain a field at its end, as an `abi::open::Later`: [`Delivered::read`] passes over one.
#[derive(
    Clone, Debug, PartialEq, Eq, borsh::BorshSerialize, borsh::BorshDeserialize, borsh::BorshSchema,
)]
pub struct Delivered {
    pub via: Option<String>,
    pub op: Vec<u8>,
}

impl Delivered {
    pub fn read(bytes: &[u8]) -> Option<Delivered> {
        abi::open::read(bytes)
    }
}

pub fn delivered<P: Program>() -> Option<BorshSchemaContainer> {
    let an_end_of_it = P::DELIVERS || P::CROSSPOND.is_some();
    an_end_of_it.then(BorshSchemaContainer::for_type::<Delivered>)
}

pub type Spoken = Vec<(String, Vec<Version>)>;

/// Each protocol role a program speaks with the record of each version, oldest first.
pub type Records = Vec<(String, Vec<Vec<u8>>)>;

pub fn versions_in(spoken: Spoken, role: &str) -> Vec<Version> {
    spoken
        .into_iter()
        .find(|(spoken_role, _)| spoken_role == role)
        .map(|(_, versions)| versions)
        .unwrap_or_default()
}

pub fn spoken<P: Program>() -> Spoken {
    let Some(entry) = P::CROSSPOND else {
        return Spoken::new();
    };
    entry
        .speaks
        .iter()
        .map(|(role, versions)| ((*role).to_owned(), versions.to_vec()))
        .collect()
}

pub fn records<P: Program>() -> Records {
    P::CROSSPOND
        .map(|entry| (entry.records)())
        .unwrap_or_default()
}

pub fn records_in(records: Records, role: &str) -> Vec<Vec<u8>> {
    records
        .into_iter()
        .find(|(recorded_role, _)| recorded_role == role)
        .map(|(_, records)| records)
        .unwrap_or_default()
}

impl Env {
    /// The foreign account a frame carries when the crosspond role's program runs it for a
    /// packet another network sent: the only frames a program's entry takes.
    pub fn delivery(&self) -> Option<AccountNumber> {
        let crosspond = self.roles.get(abi::role::CROSSPOND)?;
        let from_crosspond = matches!(&self.origin, Origin::Program(sender) if sender == crosspond);
        let Some(Principal::Account(account)) = &self.sender else {
            return None;
        };
        let account = *account;
        let of_another_network = account & abi::FOREIGN != 0;
        let delivered = from_crosspond && of_another_network;
        delivered.then_some(account)
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::{MockHost, access, code, execute};

    mod before {
        #[derive(borsh::BorshSerialize, borsh::BorshSchema)]
        pub struct Envelope {
            pub version: [u8; 32],
            pub op: Vec<u8>,
        }
    }

    mod later {
        #[derive(borsh::BorshSerialize, borsh::BorshSchema)]
        pub struct Delivered {
            pub via: Option<String>,
            pub op: Vec<u8>,
            pub at: abi::open::Later<u64>,
        }
    }

    mod cut {
        #[derive(borsh::BorshSerialize, borsh::BorshSchema)]
        pub struct Delivered {
            pub via: Option<String>,
            pub op: Vec<u8>,
            pub at: u64,
        }
    }

    fn breaks(hands: &BorshSchemaContainer, takes: &BorshSchemaContainer) -> bool {
        crate::schema::diff::delivered(hands, takes)
            .iter()
            .any(|found| found.change == crate::schema::diff::Change::Breaking)
    }

    #[test]
    fn a_crosspond_and_a_role_program_built_of_two_shapes_are_told_apart() {
        let shape = BorshSchemaContainer::for_type::<Delivered>();
        let bare = BorshSchemaContainer::for_type::<before::Envelope>();
        assert!(breaks(&shape, &bare));
        assert!(breaks(&bare, &shape));
        assert!(crate::schema::diff::delivered(&shape, &shape).is_empty());
    }

    #[test]
    fn a_field_added_last_reads_in_a_build_before_it_and_the_other_way_round() {
        let shape = BorshSchemaContainer::for_type::<Delivered>();
        let grown = BorshSchemaContainer::for_type::<later::Delivered>();
        assert!(!breaks(&grown, &shape));
        assert!(!breaks(&shape, &grown));
        let cut = BorshSchemaContainer::for_type::<cut::Delivered>();
        assert!(breaks(&cut, &shape));
        assert!(breaks(&shape, &cut));

        let handed = abi::encode(&later::Delivered {
            via: Some("crosspond/door".to_owned()),
            op: vec![7],
            at: abi::open::Later(9),
        });
        let read = Delivered::read(&handed).unwrap();
        assert_eq!(read.via.as_deref(), Some("crosspond/door"));
        assert_eq!(read.op, [7]);
    }

    struct Door;

    fn ran(ctx: &ExecCtx, from: AccountNumber, bytes: &[u8]) -> Result<(), Error> {
        ctx.put("entry", &(from, bytes.to_vec()));
        Ok(())
    }

    fn recorded() -> Records {
        vec![(
            "crosspond/door".to_owned(),
            vec![b"first".to_vec(), b"second".to_vec()],
        )]
    }

    fn judged(_: &QueryCtx, from: AccountNumber, _: &[u8]) -> Result<Vec<Need>, Error> {
        Err(Error::new(
            code::UNAUTHORIZED,
            format!("entry judged {from}"),
        ))
    }

    impl Program for Door {
        const NAME: &'static str = "door";
        type Op = u64;
        type Query = ();
        type Reply = ();
        const CROSSPOND: Option<Entry> = Some(Entry {
            speaks: &[("crosspond/door", &[[1; 32], [2; 32]])],
            records: recorded,
            run: ran,
            needs: judged,
        });

        fn execute(ctx: &ExecCtx, op: u64) -> Result<(), Error> {
            ctx.put("op", &op);
            Ok(())
        }

        fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
            Ok(())
        }
    }

    const FOREIGN_SENDER: AccountNumber = abi::FOREIGN | 4;

    fn env(origin: &str, sender: AccountNumber) -> Env {
        Env {
            roles: MockHost::roles_with(abi::role::CROSSPOND, "crosspond"),
            ..MockHost::env("door").from_program(origin, Some(sender))
        }
    }

    #[test]
    fn a_protocol_role_is_one_name_under_crosspond() {
        assert!(is_protocol_role("crosspond/release"));
        let others = [
            "crosspond/",
            "crosspond",
            "release",
            "crosspond/a/b",
            "other/release",
            "crosspond/Release",
        ];
        for other in others {
            assert!(!is_protocol_role(other), "{other}");
        }
    }

    #[test]
    fn only_crosspond_running_a_foreign_account_reaches_the_entry() {
        let bytes = abi::encode(&7u64);
        let host = MockHost::default();
        let delivered = env("crosspond", FOREIGN_SENDER);
        execute::<Door>(&host.exec(delivered.clone()), &bytes).unwrap();
        let entry: Option<(AccountNumber, Vec<u8>)> =
            host.query(delivered.clone()).record("entry").unwrap();
        assert_eq!(entry, Some((FOREIGN_SENDER, bytes.clone())));
        let op: Option<u64> = host.query(delivered).record("op").unwrap();
        assert_eq!(op, None);

        for (origin, sender) in [("crosspond", 4), ("chat", FOREIGN_SENDER)] {
            let host = MockHost::default();
            let local = env(origin, sender);
            execute::<Door>(&host.exec(local.clone()), &bytes).unwrap();
            let op: Option<u64> = host.query(local.clone()).record("op").unwrap();
            assert_eq!(op, Some(7), "{origin} for {sender}");
            let entry: Option<(AccountNumber, Vec<u8>)> =
                host.query(local).record("entry").unwrap();
            assert_eq!(entry, None);
        }
    }

    #[test]
    fn a_delivery_is_judged_by_the_entry_and_any_other_frame_by_its_op() {
        let bytes = abi::encode(&7u64);
        let host = MockHost::default();
        let refused = access::<Door>(&host.query(env("crosspond", FOREIGN_SENDER)), &bytes);
        assert_eq!(
            refused.map_err(|error| error.message),
            Err(format!("entry judged {FOREIGN_SENDER}"))
        );
        access::<Door>(&host.query(env("chat", FOREIGN_SENDER)), &bytes).unwrap();
    }

    #[test]
    fn a_program_without_an_entry_takes_a_delivery_as_its_op() {
        struct Plain;
        impl Program for Plain {
            const NAME: &'static str = "plain";
            type Op = u64;
            type Query = ();
            type Reply = ();

            fn execute(ctx: &ExecCtx, op: u64) -> Result<(), Error> {
                ctx.put("op", &op);
                Ok(())
            }

            fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
                Ok(())
            }
        }
        let host = MockHost::default();
        let delivered = env("crosspond", FOREIGN_SENDER);
        execute::<Plain>(&host.exec(delivered.clone()), &abi::encode(&9u64)).unwrap();
        let op: Option<u64> = host.query(delivered).record("op").unwrap();
        assert_eq!(op, Some(9));
        assert!(spoken::<Plain>().is_empty());
        assert!(records::<Plain>().is_empty());
        assert_eq!(
            spoken::<Door>(),
            vec![("crosspond/door".to_owned(), vec![[1; 32], [2; 32]])]
        );
        assert_eq!(
            records_in(records::<Door>(), "crosspond/door"),
            vec![b"first".to_vec(), b"second".to_vec()]
        );
        assert!(records_in(records::<Door>(), "crosspond/other").is_empty());
    }
}
