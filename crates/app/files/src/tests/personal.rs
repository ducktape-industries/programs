use super::*;
use crate::delivery::{Envelope, FolderKey, Grant, Kem, Recipient, Rotation};
use identity_contract::mock::{Roster, identity_role};
use std::rc::Rc;

mod updates;

const PATH: &str = "/shared/ada/private";
const SIDEBAR: &str = "sidebar";
const ID: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const LAPTOP: &[u8] = b"laptop";
const PHONE: &[u8] = b"phone";

struct Devices {
    host: MockHost,
    phone: Rc<Cell<Option<u64>>>,
    departures: Rc<Cell<u64>>,
}

impl Devices {
    fn new() -> Self {
        let host = host();
        let phone = Rc::new(Cell::new(Some(1)));
        let registered = phone.clone();
        let departures = Rc::new(Cell::new(0));
        let count = departures.clone();
        let mut roster = Roster::default();
        roster.keys.insert(LAPTOP.into(), 1);
        roster.keys.insert(PHONE.into(), 1);
        let registry = MockHost::role(abi::role::IDENTITY);
        host.borrow_mut().siblings.insert(
            registry,
            Box::new(move |_, request| {
                use identity_contract::{Query, Reply};
                match abi::decode(request).unwrap() {
                    Query::Departed { account: 1 } => {
                        Ok(abi::encode(&Reply::Departed(count.get())))
                    }
                    Query::Generation { key } => {
                        let generation = if key == PHONE {
                            registered.get().unwrap_or(1)
                        } else {
                            1
                        };
                        Ok(abi::encode(&Reply::Generation(generation)))
                    }
                    Query::OfKey { key } if key == PHONE => {
                        Ok(abi::encode(&Reply::Number(registered.get().map(|_| 1))))
                    }
                    _ => identity_role(&roster, request),
                }
            }),
        );
        host.borrow_mut().verifier = Some(Box::new(|_, key, _, _, sig| key == sig));
        let devices = Self {
            host,
            phone,
            departures,
        };
        devices
            .run(
                LAPTOP,
                Op::SealProgramPersonal {
                    path: PATH.into(),
                    program: SIDEBAR.into(),
                    key: FolderKey {
                        verifier: vec![1],
                        proof: vec![1],
                    },
                },
            )
            .unwrap();
        devices
    }

    fn run(&self, key: &[u8], op: Op) -> Result<(), Error> {
        let env = MockHost::env(PROGRAM).signed(key.to_vec(), Some(1));
        self.host
            .attempt(|| Files::execute(&self.host.exec(env), op))
    }

    fn request(&self, kind: Kem) -> Op {
        let epoch = self.state().personal.epoch;
        self.run(
            PHONE,
            Op::RequestFolderKey {
                path: PATH.into(),
                epoch,
                recipient: Recipient {
                    kind: kind.name().into(),
                    public_key: vec![1; kind.key_length()],
                },
            },
        )
        .unwrap();
        let query = Query::FolderRequest {
            path: PATH.into(),
            epoch,
            signer: PHONE.into(),
        };
        let Reply::FolderRequest(Some(request)) = ask(&self.host, query).unwrap() else {
            panic!()
        };
        let envelope = Envelope {
            encapsulation: vec![1; kind.ciphertext_length()],
            wrapped: vec![1],
        };
        Op::DeliverFolderKeys {
            path: PATH.into(),
            epoch,
            answers: vec![Grant { request, envelope }],
        }
    }

    fn write(&self, epoch: u64) -> Op {
        Op::SealedCommit {
            folder: PATH.into(),
            epoch,
            base: None,
            message: String::new(),
            changes: vec![Change::Mkdir {
                path: format!("{PATH}/{ID}"),
            }],
        }
    }

    fn state(&self) -> delivery::State {
        let query = Query::PersonalFolder {
            path: format!("{PATH}/{ID}"),
        };
        let Reply::PersonalFolder(Some(state)) = ask(&self.host, query).unwrap() else {
            panic!()
        };
        state
    }
}

fn rotate(proof: u8) -> Op {
    Op::RotateFolderKey {
        path: PATH.into(),
        change: Rotation {
            verifier: vec![2],
            chain: vec![3],
            proof: vec![proof],
            next_proof: vec![2],
        },
    }
}

#[test]
fn a_departure_without_a_device_entry_closes_writes_deletes_and_pending_grants() {
    let devices = Devices::new();
    devices.run(LAPTOP, devices.write(0)).unwrap();
    let delete = Op::SealedCommit {
        folder: PATH.into(),
        epoch: 0,
        base: head(&devices.host),
        message: String::new(),
        changes: vec![Change::Remove {
            path: format!("{PATH}/{ID}"),
        }],
    };
    let answer = devices.request(Kem::MlKem768);
    devices.departures.set(1);
    assert!(devices.run(LAPTOP, delete).is_err());
    assert!(devices.run(LAPTOP, answer).is_err());
    let pending = Query::FolderRequests {
        path: PATH.into(),
        epoch: 0,
        page: PageRequest::default(),
    };
    assert!(ask(&devices.host, pending).is_err());
    devices.run(LAPTOP, rotate(1)).unwrap();
    assert!(!devices.state().rotation_needed);
    let fresh = devices.request(Kem::MlKem1024);
    devices.run(LAPTOP, fresh).unwrap();
    devices.departures.set(2);
    assert!(devices.state().rotation_needed);
}

#[test]
fn publishing_not_opening_exposes_the_key_and_removing_a_device_closes_the_epoch() {
    let devices = Devices::new();
    let answer = devices.request(Kem::MlKem768);
    assert!(devices.run(PHONE, devices.write(0)).is_err());
    devices.run(LAPTOP, answer.clone()).unwrap();
    assert!(devices.run(LAPTOP, answer).is_err());
    assert!(!devices.state().rotation_needed);
    devices.phone.set(None);
    devices.departures.set(1);
    assert!(devices.state().rotation_needed);
    assert!(devices.run(LAPTOP, devices.write(0)).is_err());
    devices.phone.set(Some(2));
    assert!(devices.state().rotation_needed);
    assert!(devices.run(LAPTOP, devices.write(0)).is_err());
    let pending = devices.request(Kem::MlKem1024);
    assert!(devices.run(LAPTOP, pending).is_err());
    assert!(devices.run(PHONE, rotate(1)).is_err());
    assert!(devices.run(LAPTOP, rotate(2)).is_err());
    devices.run(LAPTOP, rotate(1)).unwrap();
    assert!(!devices.state().rotation_needed);
    assert!(devices.run(LAPTOP, devices.write(0)).is_err());
    assert!(devices.run(PHONE, devices.write(1)).is_err());
    devices.run(LAPTOP, devices.write(1)).unwrap();
}

#[test]
fn requests_are_bound_to_the_key_and_admission_and_old_lookups_never_report_plain() {
    let devices = Devices::new();
    let replaced = devices.request(Kem::MlKem768);
    let old = devices.request(Kem::MlKem1024);
    assert!(devices.run(LAPTOP, replaced).is_err());
    devices.phone.set(Some(2));
    devices.departures.set(1);
    assert!(devices.run(LAPTOP, old.clone()).is_err());
    devices.run(LAPTOP, rotate(1)).unwrap();
    assert!(devices.run(LAPTOP, old).is_err());
    let fresh = devices.request(Kem::MlKem768);
    devices.run(LAPTOP, fresh).unwrap();
    let query = Query::Sealed { path: PATH.into() };
    assert!(ask(&devices.host, query).is_err());
    assert!(
        devices
            .run(LAPTOP, Op::Unguard { path: PATH.into() })
            .is_err()
    );
    for path in ["/shared/ada", PATH, &format!("{PATH}/{ID}")] {
        let change = put(&devices.host, path, "not sealed");
        let plain = Op::Commit {
            base: head(&devices.host),
            message: String::new(),
            changes: vec![change],
        };
        assert!(devices.run(LAPTOP, plain).is_err());
    }
    devices.run(PHONE, devices.write(1)).unwrap();
}

#[test]
fn a_racing_device_finds_the_winner_and_its_own_pending_request() {
    let devices = Devices::new();
    let competing = Op::SealProgramPersonal {
        path: "/shared/other".into(),
        program: SIDEBAR.into(),
        key: FolderKey {
            verifier: vec![2],
            proof: vec![2],
        },
    };
    assert!(devices.run(PHONE, competing).is_err());
    let Reply::PersonalFolder(Some(state)) = ask(&devices.host, personal_of(SIDEBAR)).unwrap()
    else {
        panic!()
    };
    assert_eq!(state.folder, PATH);
    let delivery = devices.request(Kem::MlKem768);
    let pending = Query::FolderRequest {
        path: PATH.into(),
        epoch: 0,
        signer: PHONE.into(),
    };
    assert!(matches!(
        ask(&devices.host, pending.clone()),
        Ok(Reply::FolderRequest(Some(_)))
    ));
    devices.run(LAPTOP, delivery).unwrap();
    assert_eq!(
        ask(&devices.host, pending).unwrap(),
        Reply::FolderRequest(None)
    );
}

fn personal_of(program: &str) -> Query {
    Query::ProgramPersonalOf {
        account: 1,
        program: program.into(),
    }
}

#[test]
fn each_program_of_an_account_keeps_its_own_folder() {
    let devices = Devices::new();
    let chat = Op::SealProgramPersonal {
        path: "/shared/other".into(),
        program: "chat".into(),
        key: FolderKey {
            verifier: vec![2],
            proof: vec![2],
        },
    };
    devices.run(PHONE, chat).unwrap();
    for (program, folder) in [(SIDEBAR, PATH), ("chat", "/shared/other")] {
        let Reply::PersonalFolder(Some(state)) = ask(&devices.host, personal_of(program)).unwrap()
        else {
            panic!()
        };
        assert_eq!(state.folder, folder);
    }
    let pages = ask(&devices.host, personal_of("pages")).unwrap();
    assert!(matches!(pages, Reply::PersonalFolder(None)));
    let unnamed = Op::SealProgramPersonal {
        path: "/shared/third".into(),
        program: String::new(),
        key: FolderKey {
            verifier: vec![3],
            proof: vec![3],
        },
    };
    assert!(devices.run(PHONE, unnamed).is_err());
}

#[test]
fn the_accounts_own_folder_is_the_one_program_files_names() {
    let devices = Devices::new();
    let own = Op::SealPersonal {
        path: "/shared/own".into(),
        key: FolderKey {
            verifier: vec![2],
            proof: vec![2],
        },
    };
    devices.run(PHONE, own).unwrap();
    for asked in [
        Query::PersonalOf { account: 1 },
        personal_of(crate::OWN_FOLDER),
    ] {
        let Reply::PersonalFolder(Some(state)) = ask(&devices.host, asked).unwrap() else {
            panic!()
        };
        assert_eq!(state.folder, "/shared/own");
    }
    let again = Op::SealProgramPersonal {
        path: "/shared/again".into(),
        program: crate::OWN_FOLDER.into(),
        key: FolderKey {
            verifier: vec![3],
            proof: vec![3],
        },
    };
    assert!(devices.run(PHONE, again).is_err());
    let Reply::PersonalFolder(Some(state)) = ask(&devices.host, personal_of(SIDEBAR)).unwrap()
    else {
        panic!()
    };
    assert_eq!(state.folder, PATH);
}
