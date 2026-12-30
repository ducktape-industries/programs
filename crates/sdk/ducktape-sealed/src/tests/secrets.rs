//! A person's secrets by commands alone, an agent's on a key of its own, and a value an agent with no
//! key puts through the shell a workspace lent it.
use ::secrets::{COPY_KIND, CopyState, Op, Query, Reply, SecretRef};
use secrets_sealed::Shut;
use serde_json::{Value, json};
use zeroize::Zeroizing;

use super::paper::{makes_words, recovers};
use super::rooms::talking;
use super::*;
use crate::cli::secrets::{detailed, handing, listed};
use crate::lent::{Lent, as_borsh, as_json};
use crate::secrets::{Given, Shown, called, may_let_in, puts, refer};

const TOKEN: &str = "ghp_4f1d2c";

fn given(value: &str, readers: &[u64]) -> Given {
    Given {
        label: Some("GitHub".into()),
        readers: readers.to_vec(),
        value: Zeroizing::new(value.as_bytes().to_vec()),
    }
}

fn moves_on(chain: &MockChain) {
    let now = chain.env(::secrets::PROGRAM);
    chain.at(now.height + 1, now.time + 1000);
}

/// The copies of the value that `owner` keeps under a name, one a reader who has one.
fn copies(chain: &MockChain, owner: u64, name: &str, readers: &[u64]) -> Vec<BlobId> {
    let copy = |reader: &u64| {
        let asked = Query::Copy {
            owner,
            name: name.into(),
            reader: *reader,
        };
        match chain.query(::secrets::PROGRAM, &asked).unwrap() {
            Reply::Copy(copy) => copy.map(|copy| copy.blob),
            _ => panic!("Copy answers a copy"),
        }
    };
    readers.iter().filter_map(copy).collect()
}

/// How many sealed copies the network holds, whoever holds them there.
fn kept(chain: &MockChain) -> usize {
    let host = chain.host(::secrets::PROGRAM);
    let copies: Vec<BlobId> = (host.borrow().blobs.iter())
        .filter(|(_, blob)| blob.kind == COPY_KIND)
        .map(|(id, _)| *id)
        .collect();
    copies.iter().filter(|copy| chain.keeps_blob(copy)).count()
}

impl Computer {
    fn person_or_agent(&self) -> Result<Person<Near>, Stop> {
        let near = self.near(wallet(self.key));
        block_on(Person::or_agent(near, self.shelf(), self.takes_over()))
    }

    fn keeps(&self, name: &str, value: &str, readers: &[u64]) -> Result<Vec<u64>, Stop> {
        let person = self.person_or_agent()?;
        block_on(person.puts_secret(name, &given(value, readers)))
    }

    fn opens(&self, name: &str) -> Result<String, Stop> {
        let person = self.person_or_agent()?;
        let opened = block_on(person.opens_secret(name))?;
        Ok(String::from_utf8(opened.value.to_vec()).unwrap())
    }

    /// Opens Secrets and looks at the list, which is all it takes to be let in and to let others in.
    fn looks(&self) -> String {
        let person = self.person_or_agent().unwrap();
        let secrets = block_on(person.lists_secrets()).unwrap();
        listed(&secrets, person.account)
    }

    fn shows(&self, name: &str) -> Shown {
        let person = self.person_or_agent().unwrap();
        block_on(person.shows_secret(name)).unwrap()
    }

    fn lets_in(&self, name: &str, accounts: &[u64]) -> Result<Vec<u64>, Stop> {
        let person = self.person_or_agent()?;
        block_on(person.shares_secret(name, accounts))
    }

    fn takes_off(&self, name: &str, accounts: &[u64]) {
        let person = self.person_or_agent().unwrap();
        block_on(person.unshares_secret(name, accounts.to_vec())).unwrap();
    }

    fn drops(&self, name: &str) {
        let person = self.person_or_agent().unwrap();
        block_on(person.removes_secret(name)).unwrap();
    }

    fn starts_again(&self) {
        let person = self.person_or_agent().unwrap();
        block_on(person.enters_its_secrets(true)).unwrap();
    }
}

fn why<T>(opened: Result<T, Stop>) -> Shut {
    match opened {
        Err(Stop::SecretShut { why, .. }) => why,
        Err(stop) => panic!("{stop}"),
        Ok(_) => panic!("it opened"),
    }
}

#[test]
fn a_name_says_whose_secret_it_is() {
    let of = |owner, name: &str| SecretRef {
        owner,
        name: name.into(),
    };
    for (named, secret) in [
        ("github", of(ADA, "github")),
        ("2/github", of(BO, "github")),
        ("2/a/b", of(BO, "a/b")),
        ("work/github", of(ADA, "work/github")),
        ("2/", of(ADA, "2/")),
    ] {
        assert_eq!(refer(named, ADA), secret, "{named}");
        assert_eq!(called(&secret, ADA), named);
    }
    let own = of(ADA, "2/github");
    assert_eq!(called(&own, ADA), "1/2/github");
    assert_eq!(refer("1/2/github", ADA), own);
}

#[test]
fn a_value_opens_on_each_computer_of_its_person_and_lies_nowhere_readable() {
    let chain = network();
    let laptop = Computer::new(&chain, LAPTOP);
    assert!(laptop.keeps("github", TOKEN, &[]).unwrap().is_empty());
    assert_eq!(laptop.opens("github").unwrap(), TOKEN);
    assert_eq!(laptop.looks(), "github\tGitHub\tyou alone open it\n");

    joins(&chain, (ADA, LAPTOP), PHONE);
    let phone = Computer::new(&chain, PHONE);
    assert_eq!(why(phone.opens("github")), Shut::OnAnotherDevice);
    laptop.looks();
    assert_eq!(phone.opens("github").unwrap(), TOKEN);

    let host = chain.host(::secrets::PROGRAM).borrow();
    let mut bodies = host.blobs.values().map(|blob| &blob.body);
    let says = |body: &Vec<u8>| (body.windows(TOKEN.len())).any(|part| part == TOKEN.as_bytes());
    assert!(bodies.len() > 0);
    assert!(!bodies.any(says));
}

#[test]
fn a_reader_opens_it_until_taken_off_and_never_the_value_put_after() {
    let chain = network();
    let (ada, bo) = (Computer::new(&chain, LAPTOP), Computer::new(&chain, DESK));
    assert!(ada.keeps("github", TOKEN, &[]).unwrap().is_empty());
    assert_eq!(why(bo.opens("1/github")), Shut::NotOffered);
    let shared = ada.lets_in("github", &[BO]).unwrap();
    assert!(
        shared.is_empty(),
        "Bo opened Secrets, so his copy is sealed at once"
    );
    assert_eq!(bo.opens("1/github").unwrap(), TOKEN);
    assert_eq!(bo.looks(), "1/github\tGitHub\taccount 1 lets you read it\n");

    ada.takes_off("github", &[BO]);
    assert_eq!(why(bo.opens("1/github")), Shut::NotOffered);
    let to_change = ada.shows("github").stands.to_change();
    assert_eq!(to_change.taken_off, [BO]);
    ada.keeps("github", "ghp_the_next", &[]).unwrap();
    assert!(ada.shows("github").stands.to_change().is_nothing());
    assert_eq!(copies(&chain, ADA, "github", &[ADA, BO]).len(), 1);
    assert_eq!(why(bo.opens("1/github")), Shut::NotOffered);
    let theirs = ada.lets_in("2/github", &[BO]);
    assert!(matches!(theirs, Err(Stop::NotYourSecret(_))));
}

#[test]
fn whoever_opens_secrets_later_gets_a_copy_from_the_makers_next_look() {
    let chain = network();
    let (ada, bo) = (Computer::new(&chain, LAPTOP), Computer::new(&chain, DESK));
    assert_eq!(ada.keeps("github", TOKEN, &[BO]).unwrap(), [BO]);
    let states = |shown: Shown| {
        let readers = shown.stands.readers.into_iter();
        readers.map(|reader| reader.state).collect::<Vec<_>>()
    };
    assert_eq!(states(ada.shows("github")), [CopyState::NoKey]);
    assert_eq!(why(bo.opens("1/github")), Shut::NoCopy);
    assert_eq!(states(bo.shows("1/github")), [CopyState::NoCopy]);
    ada.looks();
    assert_eq!(bo.opens("1/github").unwrap(), TOKEN);
}

#[test]
fn a_device_that_left_leaves_a_value_to_change_and_opens_no_later_one() {
    let chain = network();
    let laptop = Computer::new(&chain, LAPTOP);
    laptop.keeps("github", TOKEN, &[]).unwrap();
    joins(&chain, (ADA, LAPTOP), PHONE);
    let phone = Computer::new(&chain, PHONE);
    phone.looks();
    laptop.looks();
    assert_eq!(phone.opens("github").unwrap(), TOKEN);

    moves_on(&chain);
    leaves(&chain, PHONE);
    let shown = laptop.shows("github");
    assert_eq!(shown.stands.to_change().key_left, [ADA]);
    let said = detailed(&shown, ADA);
    assert!(said.contains("were removed from account 1\n"), "{said}");
    assert_eq!(laptop.opens("github").unwrap(), TOKEN);
    moves_on(&chain);
    laptop.keeps("github", "ghp_the_next", &[]).unwrap();
    assert!(laptop.shows("github").stands.to_change().is_nothing());
    assert_eq!(laptop.opens("github").unwrap(), "ghp_the_next");
    assert!(matches!(phone.opens("github"), Err(Stop::OnNoAccount)));
}

#[test]
fn no_copy_outlives_its_value_or_its_secret() {
    let chain = network();
    let (ada, bo) = (Computer::new(&chain, LAPTOP), Computer::new(&chain, DESK));
    bo.looks();
    ada.keeps("github", TOKEN, &[BO]).unwrap();
    assert_eq!(kept(&chain), 2);
    ada.keeps("github", "ghp_the_next", &[]).unwrap();
    moves_on(&chain);
    assert_eq!(kept(&chain), 2, "the ones of the value before are gone");
    ada.drops("github");
    moves_on(&chain);
    assert_eq!(kept(&chain), 0);
    assert_eq!(why(ada.opens("github")), Shut::NoSuchSecret);
}

#[test]
fn a_put_that_was_refused_leaves_no_copy_there() {
    let chain = network();
    let ada = Computer::new(&chain, LAPTOP);
    ada.keeps("github", TOKEN, &[]).unwrap();
    let person = ada.person_or_agent().unwrap();
    let as_if_new = secrets_sealed::New {
        over: None,
        label: None,
        readers: &[],
        value: b"ghp_the_next",
    };
    let github = refer("github", ADA);
    let put = secrets_sealed::put(&person.for_secrets, &github, as_if_new);
    assert!(block_on(put).is_err());
    drop(person);
    assert_eq!(kept(&chain), 1);
    assert_eq!(ada.opens("github").unwrap(), TOKEN);
}

#[test]
fn a_value_its_maker_could_not_open_is_not_put() {
    let chain = network();
    let (ada, bo) = (Computer::new(&chain, LAPTOP), Computer::new(&chain, DESK));
    bo.looks();
    let person = ada.person_or_agent().unwrap();
    let github = refer("github", ADA);
    let put = block_on(puts(&person.for_secrets, &github, &given(TOKEN, &[BO])));
    assert!(matches!(put, Err(Stop::MakerHasNoKey(of)) if of == github));
    assert_eq!(kept(&chain), 0);
}

#[test]
fn a_put_whose_answer_was_lost_is_looked_for() {
    let chain = network();
    let mut ada = Computer::new(&chain, LAPTOP);
    ada.loses = Loses::TheAnswerTo(Sends::Value);
    assert!(ada.keeps("github", TOKEN, &[]).unwrap().is_empty());
    ada.loses = Loses::TheOp(Sends::Value);
    let lost = ada.keeps("github", "ghp_the_next", &[]);
    assert!(matches!(lost, Err(Stop::Failed(_))));
    ada.loses = Loses::Nothing;
    assert_eq!(ada.opens("github").unwrap(), TOKEN);
}

#[test]
fn recovery_words_open_the_secrets_before_them_where_no_device_is_left() {
    let (chain, ada, _bo) = talking();
    ada.keeps("github", TOKEN, &[]).unwrap();
    ada.looks_at_its_key();
    joins(&chain, (ADA, LAPTOP), TABLET);
    let (_, opens) = makes_words(&Computer::new(&chain, TABLET)).unwrap();
    assert!(!opens, "that computer is not in her secrets yet");
    let (paper, opens) = makes_words(&ada).unwrap();
    assert!(opens, "her messages and her secrets");
    drop(ada);

    let phone = Computer::new(&chain, PHONE);
    recovers(&phone, &paper).unwrap();
    assert_eq!(phone.opens("github").unwrap(), TOKEN);
}

#[test]
fn a_computer_alone_starts_again_and_opens_what_is_put_from_then_on() {
    let chain = network();
    let lost = Computer::new(&chain, LAPTOP);
    lost.keeps("github", TOKEN, &[]).unwrap();
    joins(&chain, (ADA, LAPTOP), PHONE);
    drop(lost);
    let phone = Computer::new(&chain, PHONE);
    assert_eq!(why(phone.opens("github")), Shut::OnAnotherDevice);
    phone.starts_again();
    assert_eq!(why(phone.opens("github")), Shut::OnAnotherDevice);
    phone.keeps("github", "ghp_the_next", &[]).unwrap();
    assert_eq!(phone.opens("github").unwrap(), "ghp_the_next");
}

#[test]
fn a_computer_that_started_again_opens_what_was_put_before_once_an_older_one_looks() {
    let chain = network();
    let laptop = Computer::new(&chain, LAPTOP);
    laptop.keeps("github", TOKEN, &[]).unwrap();
    joins(&chain, (ADA, LAPTOP), PHONE);
    let phone = Computer::new(&chain, PHONE);
    phone.starts_again();
    assert_eq!(why(phone.opens("github")), Shut::OnAnotherDevice);
    laptop.looks();
    assert_eq!(phone.opens("github").unwrap(), TOKEN);
    assert_eq!(laptop.opens("github").unwrap(), TOKEN);
}

#[test]
fn a_command_is_handed_the_values_it_names_and_no_line_end_in_a_variable() {
    let chain = network();
    let ada = Computer::new(&chain, LAPTOP);
    ada.keeps("github", "ghp_4f1d2c\n", &[]).unwrap();
    ada.keeps("key", "-----BEGIN\n-----END\n", &[]).unwrap();
    let person = ada.person_or_agent().unwrap();
    let hands = |env: &str, stdin: &str| {
        let command = vec!["gh".into(), "release".into()];
        let env = [env.to_owned()];
        block_on(handing(&person, &env, Some(stdin.to_owned()), command))
    };
    let handed = hands("GITHUB_TOKEN=github", "key").unwrap();
    assert_eq!(handed.command, ["gh", "release"]);
    let env: Vec<(&str, &str)> = (handed.env.iter())
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    assert_eq!(env, [("GITHUB_TOKEN", "ghp_4f1d2c")]);
    let stdin = handed.stdin.unwrap();
    assert_eq!(stdin.as_slice(), b"-----BEGIN\n-----END\n");
    assert!(matches!(hands("GITHUB_TOKEN", "key"), Err(Stop::Here(_))));
    assert_eq!(why(hands("GITHUB_TOKEN=other", "key")), Shut::NoSuchSecret);
}

#[test]
fn an_agent_on_a_key_of_its_own_opens_what_it_was_let_read() {
    let chain = network();
    let helper = agent(&chain, Some(TABLET));
    let ada = Computer::new(&chain, LAPTOP);
    let lets_in = |agrees: bool| {
        let person = ada.person().unwrap();
        let both = [BO, helper];
        block_on(may_let_in(&person.for_secrets, &both, |_| agrees))
    };
    lets_in(true).unwrap();
    let Err(Stop::AgentNotLetIn(warning)) = lets_in(false) else {
        panic!("an agent is let in only once somebody agreed");
    };
    assert!(warning.contains("(workshop)"), "{warning}");
    assert!(warning.contains("account 1, which manages"), "{warning}");

    let agents = Computer::new(&chain, TABLET);
    agents.looks();
    assert!(ada.keeps("github", TOKEN, &[helper]).unwrap().is_empty());
    assert_eq!(agents.opens("1/github").unwrap(), TOKEN);
    let of_its_own = agents.person();
    assert!(matches!(of_its_own, Err(Stop::NotAPerson(account)) if account == helper));
}

/// The shell a workspace lends an agent, its `ducktape` over the test's own chain.
fn lent(chain: &Rc<MockChain>, agent: u64) -> Lent {
    let runs_it = conversations::PROGRAM;
    let script = identity::Op::SetScript {
        account: agent,
        script: Some(identity::Script {
            calls: runs_it.into(),
            config: "helper".into(),
        }),
    };
    (chain.submit(signed(LAPTOP), identity::PROGRAM, &script)).unwrap();
    let chain = chain.clone();
    let read = |said: &str| serde_json::from_str::<Value>(said).unwrap();
    let says = move |words: &[&str]| -> Result<String, Error> {
        let answer = match words {
            ["query", ::secrets::PROGRAM, query] => {
                let shape = borsh::schema_container_of::<Query>();
                let query = as_borsh(&shape, &read(query))?;
                let reply = chain.query_bytes(::secrets::PROGRAM, &query)?;
                let shape = borsh::schema_container_of::<Reply>();
                json!({ "reply": as_json(&shape, &reply)? })
            }
            ["query", identity::PROGRAM, query] => {
                let shape = borsh::schema_container_of::<identity::Query>();
                let query = as_borsh(&shape, &read(query))?;
                let reply = chain.query_bytes(identity::PROGRAM, &query)?;
                let shape = borsh::schema_container_of::<identity::Reply>();
                json!({ "reply": as_json(&shape, &reply)? })
            }
            ["call", ::secrets::PROGRAM, op] => {
                let shape = borsh::schema_container_of::<Op>();
                let op: Op = abi::decode(&as_borsh(&shape, &read(op))?).unwrap();
                chain.submit_acting(runs_it, agent, ::secrets::PROGRAM, &op)?;
                json!({ "ok": true })
            }
            ["call", "blobs", op] => {
                let shape = borsh::schema_container_of::<Vec<BlobId>>();
                let taken = as_borsh(&shape, &read(op)["taken"]["blobs"])?;
                let taken: Vec<BlobId> = abi::decode(&taken).unwrap();
                for id in &taken {
                    chain.end_custody_as_its_putter_does(id);
                }
                json!({ "ok": true, "returned": taken.len() })
            }
            ["blob", "put", kind, path] => {
                let id = chain.put_blob(kind, std::fs::read(path).unwrap())?;
                let shape = borsh::schema_container_of::<BlobId>();
                json!({ "in_network_call": as_json(&shape, &abi::encode(&id))? })
            }
            other => panic!("{other:?}"),
        };
        Ok(answer.to_string())
    };
    Lent::of(NETWORK.into(), Box::new(says)).unwrap()
}

#[test]
fn an_agent_with_no_key_puts_a_value_it_made_for_a_person_who_opened_secrets() {
    let chain = network();
    let helper = agent(&chain, None);
    let lent = lent(&chain, helper);
    let database = refer(&format!("{helper}/database"), 0);
    let ada = Computer::new(&chain, LAPTOP);
    let made = given("s3cret", &[ADA]);
    let early = block_on(puts(&lent, &database, &made));
    assert!(matches!(early, Err(Stop::NobodyToSealTo(_))));

    ada.looks();
    let waiting = block_on(puts(&lent, &database, &made)).unwrap();
    assert_eq!(waiting, [helper], "it has no key, so it opens none");
    assert_eq!(ada.opens(&format!("{helper}/database")).unwrap(), "s3cret");
    assert_eq!(kept(&chain), 1);
    let nobody = block_on(may_let_in(&lent, &[helper], |_| true));
    assert!(matches!(nobody, Err(Stop::NothingToSealTo(account)) if account == helper));
}

#[test]
fn a_network_that_runs_no_secrets_says_so() {
    let chain = network_founded(Founded::WithRoomsAndFoldersAlone);
    let ada = Computer::new(&chain, LAPTOP);
    let kept = ada.keeps("github", TOKEN, &[]);
    assert!(matches!(kept, Err(Stop::NoSecrets)));
}
