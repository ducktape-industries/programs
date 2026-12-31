//! The one door a program opens to other networks: the entry crosspond's deliveries take in
//! place of the program's own `Op`, the protocol versions the program speaks there with the record
//! each version is the sha256 of, and the roles it takes from every linked network.
use borsh::schema::BorshSchemaContainer;

use crate::{AccountNumber, Env, Error, ExecCtx, Origin, Principal, Program};

pub const SECTION: &str = "ducktape.protocols";

pub const RECORDS_SECTION: &str = "ducktape.records";

pub const DELIVERED_SECTION: &str = "ducktape.delivered";

pub type Version = [u8; 32];

pub type Run = fn(&ExecCtx, AccountNumber, &[u8]) -> Result<(), Error>;

pub const PROTOCOL_ROLES: &str = "crosspond/";

pub fn is_protocol_role(role: &str) -> bool {
    role.strip_prefix(PROTOCOL_ROLES)
        .is_some_and(crate::is_name)
}

/// What a program takes from other networks: each protocol role with the versions it speaks,
/// oldest first, their records, the function a delivery's bytes run by, and the roles it takes from
/// every linked network, none for a program each network says itself whom to hear.
#[derive(Clone, Copy)]
pub struct Entry {
    pub speaks: &'static [(&'static str, &'static [Version])],
    pub records: fn() -> Records,
    pub run: Run,
    pub every_link: &'static [EveryLink],
}

/// A protocol role whose packets ask nothing of the network they reach, so its program takes them
/// from every linked network with no port. crosspond sends the program `told`, the bytes of its own op
/// up to a last field `Option<LinkId>`: a link once its other end is known, or none for every link once
/// the role comes to be open so.
#[derive(Clone, Copy)]
pub struct EveryLink {
    pub role: &'static str,
    pub told: fn() -> Vec<u8>,
}

/// A packet crosspond hands a protocol role: the role it came through there (none: a plain Send),
/// which a program asks crosspond for (`Delegated`), since a packet to any other port may hold these
/// bytes. It may only gain a field at its end, as an `abi::open::Later`: [`Delivered::read`] passes
/// over one.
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

/// Each protocol and trait a program implements with the record of each version, oldest first.
pub type Records = Vec<(String, Vec<Vec<u8>>)>;

pub fn versions_in(spoken: Spoken, role: &str) -> Vec<Version> {
    spoken
        .into_iter()
        .find(|(spoken_role, _)| spoken_role == role)
        .map(|(_, versions)| versions)
        .unwrap_or_default()
}

/// Every protocol and trait a program implements, with the versions of each.
pub fn spoken<P: Program>() -> Spoken {
    let between = P::CROSSPOND.map_or(&[][..], |entry| entry.speaks);
    let within = P::IMPLEMENTS.map_or(&[][..], |implements| implements.traits);
    between
        .iter()
        .chain(within)
        .map(|(role, versions)| ((*role).to_owned(), versions.to_vec()))
        .collect()
}

pub fn records<P: Program>() -> Records {
    let between = P::CROSSPOND.map(|entry| (entry.records)());
    let within = P::IMPLEMENTS.map(|implements| (implements.records)());
    between.into_iter().chain(within).flatten().collect()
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
    use crate::awaiting::{Awaiting, Ctx, Step, start};
    use crate::{MockHost, Need, QueryCtx, access, execute};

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
            .any(|found| found.change.is_refused())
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

    impl Program for Door {
        const NAME: &'static str = "door";
        const FILLS: &'static [&'static str] = &["door"];
        type Op = u64;
        type Query = ();
        type Reply = ();
        const CROSSPOND: Option<Entry> = Some(Entry {
            speaks: &[("crosspond/door", &[[1; 32], [2; 32]])],
            records: recorded,
            run: ran,
            every_link: &[EveryLink {
                role: "crosspond/door",
                told: || vec![7],
            }],
        });

        fn execute(ctx: &ExecCtx, op: u64) -> Result<(), Error> {
            ctx.put("op", &op);
            Ok(())
        }

        fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
            Ok(())
        }
    }

    impl Awaiting for Door {
        async fn execute(ctx: Ctx, op: u64) -> Result<(), Error> {
            ctx.put("op", &op);
            Ok(())
        }
    }

    fn at_once(ctx: ExecCtx, payload: &[u8]) -> Result<(), Error> {
        execute::<Door>(&ctx, payload)
    }

    fn awaiting(ctx: ExecCtx, payload: &[u8]) -> Result<(), Error> {
        match start::<Door>(ctx, payload) {
            Step::Done(done) => done,
            Step::Parked(_) => panic!("the door waits for nothing"),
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
    fn a_program_states_each_protocol_role_its_entry_speaks_and_takes_from_every_link() {
        let stated = crate::requires::of::<Door>();
        assert_eq!(stated.fills, ["door", "crosspond/door"]);
        let every_link = crate::requires::StatedEveryLink {
            role: "crosspond/door".to_owned(),
            told: vec![7],
        };
        assert_eq!(stated.every_link, [every_link]);
    }

    #[test]
    fn only_crosspond_running_a_foreign_account_reaches_the_entry() {
        for run in [at_once, awaiting] {
            let bytes = abi::encode(&7u64);
            let host = MockHost::default();
            let delivered = env("crosspond", FOREIGN_SENDER);
            run(host.exec(delivered.clone()), &bytes).unwrap();
            let entry: Option<(AccountNumber, Vec<u8>)> =
                host.query(delivered.clone()).record("entry").unwrap();
            assert_eq!(entry, Some((FOREIGN_SENDER, bytes.clone())));
            let op: Option<u64> = host.query(delivered).record("op").unwrap();
            assert_eq!(op, None);

            for (origin, sender) in [("crosspond", 4), ("chat", FOREIGN_SENDER)] {
                let host = MockHost::default();
                let local = env(origin, sender);
                run(host.exec(local.clone()), &bytes).unwrap();
                let op: Option<u64> = host.query(local.clone()).record("op").unwrap();
                assert_eq!(op, Some(7), "{origin} for {sender}");
                let entry: Option<(AccountNumber, Vec<u8>)> =
                    host.query(local).record("entry").unwrap();
                assert_eq!(entry, None);
            }
        }
    }

    #[test]
    fn a_delivery_is_judged_as_it_runs_and_any_other_frame_by_its_op() {
        let no_op = [7];
        let host = MockHost::default();
        let judged = |name| access::<Door>(&host.query(env(name, FOREIGN_SENDER)), &no_op);
        judged("crosspond").unwrap();
        let needs: Vec<Need> = abi::decode(&host.take_response()).unwrap();
        assert!(needs.is_empty());
        assert!(judged("chat").is_err());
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
