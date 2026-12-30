use super::*;
use crate::delivery::{Envelope, FolderKey, Grant, Kem, Recipient, Rotation};
use crate::state::COMMITS;
use identity_role::mock::{Roster, identity_role};
use std::rc::Rc;

mod updates;

const PATH: &str = "/shared/ada/private";
const SIDEBAR: &str = "sidebar";
const ID: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const LAPTOP: &[u8] = b"laptop";
const PHONE: &[u8] = b"phone";
const MOVED: &[u8] = b"the phone's next key";

struct Devices {
    host: MockHost,
    laptop: Rc<Cell<bool>>,
    phone: Rc<Cell<Option<u64>>>,
    moved: Rc<Cell<bool>>,
    departures: Rc<Cell<u64>>,
}

impl Devices {
    fn new() -> Self {
        let host = host();
        let phone = Rc::new(Cell::new(Some(1)));
        let registered = phone.clone();
        let laptop = Rc::new(Cell::new(true));
        let stands = laptop.clone();
        let moved = Rc::new(Cell::new(false));
        let joined = moved.clone();
        let departures = Rc::new(Cell::new(0));
        let count = departures.clone();
        let mut roster = Roster::users([1]);
        roster.keys.insert(LAPTOP.into(), 1);
        roster.keys.insert(PHONE.into(), 1);
        let registry = MockHost::role(abi::role::IDENTITY);
        host.borrow_mut().siblings.insert(
            registry,
            Box::new(move |_, request| {
                use identity_role::{Known, Query, Reply};
                match abi::decode(request).unwrap() {
                    Query::Who { are } if are == [identity_role::Reference::Account(1)] => {
                        let known = Known {
                            departures: count.get(),
                            ..Known::from(roster.profiles[&1].clone())
                        };
                        Ok(abi::encode(&Reply::Known(vec![Some(known.into())])))
                    }
                    Query::Generation { key } => {
                        let generation = if key == PHONE {
                            registered.get().unwrap_or(1)
                        } else {
                            1
                        };
                        Ok(abi::encode(&Reply::Generation(generation)))
                    }
                    Query::OfKey { key } if key == LAPTOP && !stands.get() => {
                        Ok(abi::encode(&Reply::Number(None)))
                    }
                    Query::OfKey { key } if key == PHONE => {
                        Ok(abi::encode(&Reply::Number(registered.get().map(|_| 1))))
                    }
                    Query::OfKey { key } if key == MOVED => {
                        Ok(abi::encode(&Reply::Number(joined.get().then_some(1))))
                    }
                    _ => identity_role(&roster, request),
                }
            }),
        );
        host.borrow_mut().verifier = Some(Box::new(|_, key, _, _, sig| key == sig));
        let devices = Self {
            host,
            laptop,
            phone,
            moved,
            departures,
        };
        devices.run(LAPTOP, founding(1)).unwrap();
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

    fn holders(&self) -> Vec<(Vec<u8>, bool)> {
        let mut holders = Vec::new();
        let mut page = PageRequest::first(1);
        loop {
            let query = Query::FolderHolders {
                path: PATH.into(),
                page: page.clone(),
            };
            let Reply::FolderHolders(answered) = ask(&self.host, query).unwrap() else {
                panic!("FolderHolders answers a page")
            };
            let items = answered.items.iter().map(|holder| holder.read().unwrap());
            holders.extend(items.map(|holder| (holder.device.signer, holder.acts)));
            match answered.next {
                Some(after) => page.after = Some(after),
                None => return holders,
            }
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

fn founding(verifier: u8) -> Op {
    Op::SealProgramPersonal {
        path: PATH.into(),
        program: SIDEBAR.into(),
        key: FolderKey {
            verifier: vec![verifier],
            proof: vec![verifier],
        },
    }
}

fn close(verifier: u8) -> Op {
    Op::CloseSealed {
        path: PATH.into(),
        key: vec![verifier],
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
fn a_personal_folder_made_is_nobodys_newest_act_and_what_is_written_in_it_is_told_to_no_one() {
    let devices = Devices::new();
    devices.run(LAPTOP, close(1)).unwrap();
    devices.host.take_emissions();
    let announced = |op: Op| {
        let env = MockHost::env(PROGRAM).signed(LAPTOP.to_vec(), Some(1));
        let ctx = devices.host.exec(watchers::announcing_as(env));
        devices.host.attempt(|| Files::execute(&ctx, op)).unwrap();
        let told = watchers::announced_to(&devices.host).into_iter();
        told.map(|(_, readers)| readers).collect::<Vec<_>>()
    };
    assert_eq!(announced(founding(1)), [Some(vec![])]);
    assert!(announced(devices.write(0)).is_empty());
}

#[test]
fn the_commits_to_read_leave_out_those_that_make_write_or_close_a_personal_folder() {
    let devices = Devices::new();
    let work = |path: &str| Op::Commit {
        base: head(&devices.host),
        message: format!("Create {path}"),
        changes: vec![Change::Mkdir { path: path.into() }],
    };
    devices.run(LAPTOP, work("/shared/plan")).unwrap();
    devices.run(LAPTOP, devices.write(0)).unwrap();
    devices.run(LAPTOP, work("/shared/rates")).unwrap();
    let read = |query: Query| {
        let Reply::History(page) = ask(&devices.host, query).unwrap() else {
            panic!("a page of commits");
        };
        let messages = page.items.into_iter().map(|row| row.message);
        messages.collect::<Vec<_>>()
    };
    let page = PageRequest::default;
    let to_read = ["Create /shared/rates", "Create /shared/plan"];
    let holds = |every: usize, when: &str| {
        let history = read(Query::History { page: page() });
        assert_eq!(history.len(), every, "{when}: {history:?}");
        assert_eq!(read(Query::Commits { page: page() }), to_read, "{when}");
        swept(&devices.host);
        let ctx = devices.host.exec(ada());
        for at in COMMITS.all(&ctx).unwrap() {
            COMMITS.remove(&ctx, &at);
        }
        moves::walked(|| devices.host.exec(ada()), crate::upgrade::MOVES);
        let walked = read(Query::Commits { page: page() });
        assert_eq!(walked, to_read, "{when}, by the walk");
    };
    holds(4, "the folder made and written too");
    devices.run(LAPTOP, close(1)).unwrap();
    holds(5, "and closed");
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
    assert!(devices.run(PHONE, rotate(2)).is_err());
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

#[test]
fn a_folder_whose_every_key_holder_left_is_closed_by_the_account_and_founded_again() {
    let devices = Devices::new();
    devices.run(LAPTOP, devices.write(0)).unwrap();
    assert_eq!(devices.holders(), [(LAPTOP.to_vec(), true)]);
    devices.laptop.set(false);
    devices.departures.set(1);
    assert_eq!(devices.holders(), [(LAPTOP.to_vec(), false)]);
    assert!(devices.run(PHONE, rotate(9)).is_err(), "it holds no key");

    let stranger = MockHost::env(PROGRAM).signed(b"stranger".to_vec(), Some(2));
    let refused = refused(&devices.host, stranger, close(1));
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert!(devices.run(PHONE, close(9)).is_err(), "another folder key");
    devices.run(PHONE, close(1)).unwrap();
    assert!(devices.run(PHONE, close(1)).is_err(), "closed already");
    let none = Reply::PersonalFolder(None);
    assert_eq!(ask(&devices.host, personal_of(SIDEBAR)).unwrap(), none);
    let asked = Query::Stat {
        path: PATH.into(),
        at: None,
    };
    let Reply::Stat { entry, .. } = ask(&devices.host, asked).unwrap() else {
        panic!("Stat answers an entry");
    };
    assert_eq!(entry, None, "what no key opens is gone with it");

    devices.run(PHONE, founding(2)).unwrap();
    assert!(!devices.state().rotation_needed);
    devices.run(PHONE, devices.write(0)).unwrap();
}

#[test]
fn a_device_that_changed_its_signing_key_replaces_the_folder_key_it_still_holds() {
    let devices = Devices::new();
    let answer = devices.request(Kem::MlKem768);
    devices.run(LAPTOP, answer).unwrap();
    let given = [(LAPTOP.to_vec(), true), (PHONE.to_vec(), true)];
    assert_eq!(devices.holders(), given);

    devices.moved.set(true);
    devices.phone.set(None);
    devices.laptop.set(false);
    devices.departures.set(2);
    assert_eq!(devices.holders(), given.map(|(key, _)| (key, false)));
    assert!(
        devices.run(MOVED, devices.write(0)).is_err(),
        "a grant names the registration it was made to"
    );
    assert!(devices.run(MOVED, rotate(9)).is_err(), "proving no key");
    devices.run(MOVED, rotate(1)).unwrap();
    assert!(!devices.state().rotation_needed);
    assert_eq!(devices.holders(), [(MOVED.to_vec(), true)]);
    devices.run(MOVED, devices.write(1)).unwrap();
}

#[test]
fn a_device_that_asked_for_a_folders_key_hears_what_became_of_it() {
    use awaits_role::{Op as Told, WorkWent};
    let devices = Devices::new();
    let ends = || -> Vec<WorkWent> {
        let sent = devices.host.take_emissions().into_iter();
        let told = sent.filter(|message| message.target == MockHost::role(abi::role::AWAITS));
        let read = told.map(|message| match abi::decode(&message.payload).unwrap() {
            Told::End { outcome, .. } => outcome.went,
            other => panic!("{other:?}"),
        });
        read.collect()
    };
    devices.request(Kem::MlKem768);
    assert_eq!(ends(), []);
    let answer = devices.request(Kem::MlKem768);
    assert_eq!(ends(), [WorkWent::Withdrawn], "it asked again");
    devices.run(LAPTOP, answer).unwrap();
    assert_eq!(ends(), [WorkWent::Done]);
    devices.request(Kem::MlKem768);
    devices.run(LAPTOP, rotate(1)).unwrap();
    assert_eq!(ends(), [WorkWent::Withdrawn], "the folder has another key");
}

#[test]
fn a_key_delivered_before_a_folder_was_closed_admits_no_device_to_the_one_founded_after_it() {
    let devices = Devices::new();
    let answer = devices.request(Kem::MlKem768);
    devices.run(LAPTOP, answer).unwrap();
    devices.run(PHONE, devices.write(0)).unwrap();
    devices.run(LAPTOP, rotate(1)).unwrap();
    devices.run(LAPTOP, close(2)).unwrap();
    devices.run(LAPTOP, founding(3)).unwrap();
    let refused = devices.run(PHONE, devices.write(0)).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    let asked = Query::Chain {
        path: PATH.into(),
        from: 0,
        limit: 10,
    };
    let links = ask(&devices.host, asked).unwrap();
    assert_eq!(links, Reply::Chain(Vec::new()), "the old key opens nothing");
    devices.run(LAPTOP, devices.write(0)).unwrap();
}

fn beside(path: &str, verifier: u8, to: &str, next: u8) -> Op {
    Op::SealPersonalBeside {
        path: path.into(),
        key: vec![verifier],
        to: to.into(),
        first: FolderKey {
            verifier: vec![next],
            proof: vec![next],
        },
    }
}

impl Devices {
    fn before(&self) -> Vec<String> {
        let mut folders = Vec::new();
        let mut page = PageRequest::first(1);
        loop {
            let query = Query::PersonalBefore {
                account: 1,
                program: SIDEBAR.into(),
                page: page.clone(),
            };
            let Reply::PersonalFolders(answered) = ask(&self.host, query).unwrap() else {
                panic!("PersonalBefore answers a page")
            };
            folders.extend((answered.items.iter()).map(|state| state.read().unwrap().folder));
            match answered.next {
                Some(after) => page.after = Some(after),
                None => return folders,
            }
        }
    }

    fn kept(&self) -> String {
        match ask(&self.host, personal_of(SIDEBAR)).unwrap() {
            Reply::PersonalFolder(Some(state)) => state.folder,
            other => panic!("the account keeps a folder: {other:?}"),
        }
    }
}

#[test]
fn a_personal_folder_no_device_opens_stays_whole_beside_the_one_started_in_its_place() {
    const NEXT: &str = "/shared/ada/private-2";
    const THIRD: &str = "/shared/ada/private-3";
    let devices = Devices::new();
    devices.run(LAPTOP, devices.write(0)).unwrap();
    devices.laptop.set(false);
    devices.departures.set(1);

    let stranger = MockHost::env(PROGRAM).signed(b"stranger".to_vec(), Some(2));
    let refused = refused(&devices.host, stranger, beside(PATH, 1, NEXT, 2));
    assert_eq!(refused.code, code::UNAUTHORIZED);
    let another = devices.run(PHONE, beside(PATH, 9, NEXT, 2)).unwrap_err();
    assert_eq!(another.code, code::WRONG_STATE, "another folder key");
    devices.run(PHONE, beside(PATH, 1, NEXT, 2)).unwrap();
    assert_eq!(devices.kept(), NEXT);
    assert_eq!(devices.before(), [PATH]);
    let second = devices.run(PHONE, beside(PATH, 1, THIRD, 3)).unwrap_err();
    assert_eq!(
        second.code,
        code::WRONG_STATE,
        "one press starts one folder"
    );
    assert_eq!(devices.kept(), NEXT);

    devices.run(PHONE, beside(NEXT, 2, THIRD, 3)).unwrap();
    assert_eq!(devices.kept(), THIRD);
    assert_eq!(devices.before(), [PATH, NEXT]);

    devices.laptop.set(true);
    devices.run(LAPTOP, rotate(1)).unwrap();
    let delete = Op::SealedCommit {
        folder: PATH.into(),
        epoch: 1,
        base: head(&devices.host),
        message: String::new(),
        changes: vec![Change::Remove {
            path: format!("{PATH}/{ID}"),
        }],
    };
    devices
        .run(LAPTOP, delete)
        .expect("the file the lost device wrote is there as it comes back");
    assert_eq!(devices.kept(), THIRD, "coming back moves nothing");

    devices.run(LAPTOP, close(2)).unwrap();
    assert_eq!(devices.before(), [NEXT]);
}

#[test]
fn a_listing_learns_which_of_its_rows_are_sealed_and_to_whom() {
    let devices = Devices::new();
    let paths = [PATH, "/shared", "/shared/nothing-here"].map(str::to_owned);
    let below = format!("{PATH}/{ID}");
    let asked = Query::SealedTo {
        paths: paths.into_iter().chain([below]).collect(),
    };
    let Reply::SealedTo(sealed) = ask(&devices.host, asked).unwrap() else {
        panic!("SealedTo answers for each path")
    };
    let sealed: Vec<_> = (sealed.iter())
        .map(|to| to.as_ref().and_then(|to| to.read()))
        .collect();
    assert_eq!(sealed, [Some(SealedTo::Account(1)), None, None, None]);
}
