//! A secret shown to somebody: its owner picks who may open it and takes them off, and whoever was
//! picked finds it under Shared with you and opens it on their own device.
use secrets::{CopyState, ReaderStanding};

use super::*;

const AFAR: u64 = identity::FOREIGN | 1;

impl Screen {
    fn opens_the_people(&mut self) {
        self.presses("secret-let-in");
        let (at, size) = ((24., 120.), (420., 28.));
        self.cx.simulate_bounds("secret-let-in-anchor", at, size);
        self.runs();
    }

    fn looks_for(&mut self, name: &str) {
        self.cx.simulate_input("secret-let-in-search", name);
        self.runs();
    }

    fn lets_in(&mut self, name: &str, account: u64) {
        self.opens_the_people();
        self.looks_for(name);
        self.presses(&format!("secret-let-in-{account}"));
    }

    fn draws_reader(&self, account: u64) -> bool {
        self.draws(&format!("reader-{account}"))
    }

    /// The owner's screen on the block after a reader came to keep a key, which tells of it.
    fn hears_that_a_key_came(&mut self, reader: u64) {
        let tell = Op::TellOwners {
            account: reader,
            after: None,
        };
        self.net.submit(reader, PROGRAM, &tell).unwrap();
        self.runs();
    }

    /// What `identity` answers, as `change` makes it.
    fn hears_of_people(
        &self,
        change: impl Fn(identity_role::Query, &Network) -> Result<identity_role::Reply, Error> + 'static,
    ) {
        let net = self.net.clone();
        let answers = move |query| change(query, &net);
        self.cx
            .host()
            .handle::<Asked<identity_role::Contract>>(answers);
    }
}

fn people(query: identity_role::Query, net: &Network) -> Result<identity_role::Reply, Error> {
    net.query(identity::PROGRAM, &query)
}

/// A value of the first person's that Kevin was let open: the owner's screen, and Kevin's at the list.
fn shared() -> (Screen, Screen) {
    let mut owner = Screen::at("github");
    owner.puts(TOKEN);
    let kevin = owner.net.person("Kevin");
    owner.lets_in("kevin", kevin);
    let reader = Screen::open(&owner.net, kevin, "");
    (owner, reader)
}

#[test]
fn a_person_picked_opens_the_value_on_their_device_until_they_are_taken_off() {
    let mut owner = Screen::at("github");
    owner.puts(TOKEN);
    let (net, of) = (owner.net.clone(), owner.who);
    let kevin = net.person("Kevin");
    owner.sees(&[say!(who_has_access), say!(only_you)]);
    owner.sees_none_of(&[say!(they_find_it_in_secrets)]);
    owner.opens_the_people();
    owner.looks_for("ke");
    owner.sees(&["Kevin"]);
    let own = format!("secret-let-in-{of}");
    assert!(!owner.draws(&own), "its owner may already");
    owner.presses(&format!("secret-let-in-{kevin}"));
    owner.sees(&[
        "Kevin",
        say!(has_to_open_secrets_once),
        say!(they_find_it_in_secrets),
    ]);
    owner.sees_none_of(&[say!(only_you)]);
    owner.opens_the_people();
    let again = format!("secret-let-in-{kevin}");
    assert!(!owner.draws(&again), "Kevin may already");
    owner
        .cx
        .simulate_field_key("secret-let-in-search", "escape");
    owner.runs();

    let mut reader = Screen::open(&net, kevin, "");
    reader.sees(&[
        words::SHARED.said(),
        "From dev. The github token",
        say!(select_a_secret),
    ]);
    reader.presses(&format!("shared-{of}-github"));
    reader.sees(&["From dev", &words::no_copy(Some("dev"))]);
    assert!(!reader.draws("secret-let-in"), "its owner alone picks");
    let put = reader.draws("secret-put-new");
    assert!(!put, "its owner alone puts one in");
    owner.hears_that_a_key_came(kevin);
    owner.sees_none_of(&[say!(has_to_open_secrets_once)]);
    reader.runs();
    reader.presses("here-show");
    assert_eq!(reader.value(), TOKEN);

    let off = format!("reader-{kevin}-off");
    owner.presses(&off);
    owner.sees(&["Remove Kevin's access?", &words::take_off_said("Kevin")]);
    owner.presses("reader-keep");
    assert!(!owner.draws("reader-off"));
    assert!(owner.draws_reader(kevin), "left as it was");
    owner.presses(&off);
    owner.presses("reader-take-off");
    assert!(!owner.draws("reader-off"));
    owner.sees(&[
        say!(only_you),
        "Consider rotating this key. Kevin no longer has access.",
    ]);
    reader.runs();
    reader.sees(&[
        "github isn't shared with you",
        "Ask dev to share it with you.",
    ]);
    reader.sees_none_of(&[TOKEN]);
    assert!(!reader.draws(&format!("shared-{of}-github")));
    let told = (Role::Status, words::not_shared("github"));
    assert_eq!(reader.heard("secrets-opened-told"), Some(told));

    owner.puts("ghp_new");
    assert!(!owner.draws("secret-to-rotate"));
}

#[test]
fn deleting_a_shared_secret_says_that_the_others_lose_it_too() {
    let (mut owner, mut reader) = shared();
    let row = format!("shared-{}-github", owner.who);
    reader.presses(&row);
    assert!(!reader.draws("secret-delete"), "its owner alone deletes it");
    owner.presses("secret-delete");
    owner.sees(&["This can't be undone. Everyone you shared it with loses it too."]);
    owner.presses("secret-delete-yes");
    reader.runs();
    assert!(!reader.draws(&row));
    reader.sees(&["github isn't shared with you"]);
}

#[test]
fn before_an_agent_is_let_in_a_card_says_who_else_that_lets_in() {
    let mut owner = Screen::at("github");
    let keeper = owner.net.agent(owner.who, "keeper").unwrap();
    owner.lets_in("keeper", keeper);
    let alone = "keeper is an agent on keeper. Whoever runs that computer can see this too.";
    owner.sees(&["Share with keeper?", alone]);
    owner.presses("agent-leave");
    owner.sees(&[say!(only_you)]);
    owner.lets_in("keeper", keeper);
    owner.presses("agent-let-in");
    assert!(owner.draws_reader(keeper));
    owner.sees(&["keeper", say!(agent_and_who_else)]);
    owner.sees_none_of(&["Share with keeper?"]);

    let kevin = owner.net.person("Kevin");
    let theirs = owner.net.agent(kevin, "scout").unwrap();
    owner.lets_in("scout", theirs);
    let and_kevin = "scout is an agent on scout. \
        Whoever runs that computer can see this too. So can Kevin, who manages scout.";
    owner.sees(&[and_kevin]);
}

#[test]
fn an_agent_with_no_key_of_its_own_is_not_let_in() {
    let mut owner = Screen::at("github");
    let make = identity::Op::CreateAgent {
        name: "keeper".into(),
    };
    let made = owner.net.submit(owner.who, identity::PROGRAM, &make);
    let keeper: u64 = view::methods::decode(&made.unwrap()).unwrap();
    owner.lets_in("keeper", keeper);
    let why = words::not_let_in("keeper", say!(it_cant_open_secrets));
    owner.sees(&[&why, say!(only_you)]);
    assert!(!owner.draws_reader(keeper));
}

#[test]
fn a_search_that_was_refused_says_so_and_never_that_nobody_matches() {
    let mut owner = Screen::at("github");
    owner.net.person("Kevin");
    owner.opens_the_people();
    owner.looks_for("nobody");
    owner.sees(&["Nothing matches"]);
    let host = owner.cx.host();
    host.refuse::<Asked<identity_role::Contract>>("unavailable", "no answer");
    owner.looks_for("kevin");
    owner.sees(&["no answer"]);
    owner.sees_none_of(&["Nothing matches"]);
    owner.hears_of_people(people);
    owner.presses("secret-let-in-retry");
    owner.sees(&["Kevin"]);
}

#[test]
fn an_enter_lets_in_only_whom_the_text_typed_was_answered_with() {
    let mut owner = Screen::at("github");
    let kevin = owner.net.person("Kevin");
    let enter = |owner: &mut Screen| {
        owner.sits();
        owner.cx.simulate_submit("secret-let-in-search");
        owner.runs();
    };
    owner.hears_of_people(|query, net| {
        let mut found = people(query, net)?;
        if let identity_role::Reply::Listed(listed) = &mut found {
            listed.accounts.next = Some(vec![1]);
        }
        Ok(found)
    });
    owner.opens_the_people();
    enter(&mut owner);
    owner.cx.host().never::<Asked<identity_role::Contract>>();
    owner.looks_for("kevin");
    enter(&mut owner);
    owner.hears_of_people(people);
    owner
        .cx
        .host()
        .answer_held::<Asked<identity_role::Contract>>();
    owner.runs();
    owner.sees(&["Kevin", say!(only_you)]);
    assert!(!owner.draws_reader(kevin), "nobody was picked unseen");
    enter(&mut owner);
    assert!(owner.draws_reader(kevin));
}

#[test]
fn a_reader_with_no_device_here_says_so_beside_their_name() {
    let mut owner = Screen::at("github");
    owner.hears_of_people(|query, net| {
        let kelly = identity_role::Known::from(identity_role::Profile {
            number: AFAR,
            name: "kelly".into(),
            kind: identity_role::Kind::Foreign {
                link: 1,
                account: 18,
            },
        });
        let asks_of_kelly = match &query {
            identity_role::Query::Who { are } => {
                are.contains(&identity_role::Reference::Account(AFAR))
            }
            _ => false,
        };
        match asks_of_kelly {
            true => Ok(identity_role::mock::found(&[kelly], &query).unwrap()),
            false => people(query, net),
        }
    });
    owner.hears(|query, net| {
        let mut reply = answered(query, net)?;
        if let Reply::Standing(Some(standing)) = &mut reply {
            standing.readers.items.push(ReaderStanding {
                account: AFAR,
                state: CopyState::NoValue,
                key_left: false,
            });
        }
        Ok(reply)
    });
    assert!(owner.draws_reader(AFAR), "{:?}", owner.cx.texts());
    owner.sees(&["link 1/kelly", say!(from_another_network)]);
}

#[test]
fn a_pick_and_a_taking_off_are_done_with_the_keys_alone() {
    let mut owner = Screen::at("github");
    let kevin = owner.net.person("Kevin");
    owner.cx.simulate_focus("secret-let-in");
    owner.cx.simulate_key_down("secret-let-in", "down");
    owner.runs();
    let (at, size) = ((24., 120.), (420., 28.));
    owner.cx.simulate_bounds("secret-let-in-anchor", at, size);
    owner.runs();
    assert_eq!(owner.focused(), "secret-let-in-search");
    owner.looks_for("kevin");
    owner.sits();
    owner.cx.simulate_submit("secret-let-in-search");
    owner.runs();
    assert!(owner.draws_reader(kevin));
    assert_eq!(owner.focused(), "secret-let-in");
    let off = format!("reader-{kevin}-off");
    owner.by_key(&off);
    assert_eq!(owner.focused(), "reader-take-off");
    owner.by_key("reader-keep");
    assert_eq!(owner.focused(), off);
    owner.by_key(&off);
    owner.by_key("reader-take-off");
    assert!(!owner.draws_reader(kevin));
    assert_eq!(owner.focused(), "secret-let-in");
}

#[test]
fn a_pick_or_a_taking_off_that_is_refused_leaves_the_list_and_says_why_there() {
    let mut owner = Screen::at("github");
    let kevin = owner.net.person("Kevin");
    let mina = owner.net.person("Mina");
    let keeper = owner.net.agent(owner.who, "keeper").unwrap();
    owner.lets_in("kevin", kevin);
    owner.refuses("no answer");
    owner.lets_in("mina", mina);
    owner.says_here("Couldn't share with Mina: no answer");
    assert!(!owner.draws_reader(mina));
    owner.opens_the_people();
    owner.sees_none_of(&["Couldn't share with Mina: no answer"]);
    owner.looks_for("keeper");
    owner.presses(&format!("secret-let-in-{keeper}"));
    owner.presses("agent-let-in");
    owner.says_here("Couldn't share with keeper: no answer");
    owner.presses("agent-leave");
    owner.sees_none_of(&["Couldn't share with keeper: no answer"]);

    let off = format!("reader-{kevin}-off");
    owner.presses(&off);
    owner.presses("reader-take-off");
    let not_off = "Couldn't remove Kevin's access: no answer";
    owner.says_here(not_off);
    assert!(owner.draws_reader(kevin));
    owner.presses("reader-keep");
    owner.presses(&off);
    owner.sees_none_of(&[not_off]);
}

#[test]
fn a_pick_that_may_have_landed_or_was_declined_is_not_said_to_have_failed() {
    let mut owner = Screen::at("github");
    let mina = owner.net.person("Mina");
    let host = owner.cx.host();
    host.handle::<Submit<secrets::Secrets>>(|_| {
        Ok(Submitted::InDoubt {
            frame: [0; 32],
            until: 0,
        })
    });
    owner.lets_in("mina", mina);
    let in_doubt = "This may have gone through: no answer came back. \
        What you see is read again from the computer.";
    owner.says_here(in_doubt);
    owner.presses("secret-delete");
    owner.presses("secret-delete-yes");
    owner.says_here(in_doubt);

    let declined = refusal::CONSENT_REFUSED;
    host.refuse::<Submit<secrets::Secrets>>(declined, "the person did not confirm");
    owner.lets_in("mina", mina);
    owner.says_here("Nothing was done: it wasn’t approved.");
}

#[test]
fn readers_that_do_not_read_say_so_and_never_only_you() {
    let mut owner = Screen::at_the_list();
    owner.hears(|query, net| match query {
        Query::Standing { .. } => Err(Error::new("unavailable", "no answer")),
        query => answered(query, net),
    });
    owner.presses("secret-github");
    owner.sees(&[
        &words::unread(say!(could_not_load_who_has_access), "no answer"),
        &words::unread(say!(could_not_load_value), "no answer"),
    ]);
    owner.sees_none_of(&[say!(only_you)]);
    let net = owner.net.clone();
    let answers = move |query| answered(query, &net);
    owner.cx.host().handle::<Asked<secrets::Secrets>>(answers);
    owner.presses("readers-retry");
    owner.sees(&[say!(only_you), say!(no_value_yet)]);
}

#[test]
fn a_secrets_name_stands_over_whose_it_is_so_neither_cuts_the_other() {
    use view::{Styled as _, div};

    let (owner, reader) = shared();
    let row = format!("shared-{}-github", owner.who);
    let [words] = reader.cx.node(&row).children() else {
        panic!("the row holds more than its words");
    };
    let style = words.style().expect("the words are laid out");
    let column = div().flex_col().style().flex_direction;
    assert_eq!(reader.cx.styles()[style].flex_direction, column);
    assert_eq!(words.children().len(), 2, "its name, then whose it is");
}

#[test]
fn whoever_is_let_in_before_there_is_a_value_is_told_whom_it_comes_from() {
    let mut owner = Screen::at("github");
    let kevin = owner.net.person("Kevin");
    owner.lets_in("kevin", kevin);
    let route = format!("secret/{}/github", owner.who);
    let mut reader = Screen::open(&owner.net, kevin, &route);
    reader.sees(&["No value yet. dev hasn't added one."]);
    owner.puts(TOKEN);
    reader.runs();
    let told = reader.heard("secret-here-told-github");
    let opens = (Role::Status, say!(value_is_ready).to_owned());
    assert_eq!(told, Some(opens));
    reader.presses("here-show");
    assert_eq!(reader.value(), TOKEN);
}

#[test]
fn a_notice_opens_the_secret_it_tells_of_and_back_lands_on_the_list_it_is_in() {
    let (owner, mut reader) = shared();
    reader.cx.simulate_resize(353., 600.);
    reader.runs();
    reader.presses(&format!("shared-{}-github", owner.who));
    assert!(reader.draws("shared-detail"), "{:?}", reader.cx.texts());
    reader.by_key("secrets-page-back");
    assert_eq!(reader.focused(), "shared-rows");
    reader.goes(&format!("secret/{}/github", owner.who));
    assert!(reader.draws("shared-detail"), "{:?}", reader.cx.texts());
}

#[test]
fn what_others_share_that_does_not_read_says_so_and_never_that_there_is_nothing() {
    let refused = |query: Query, net: &Network| match query {
        Query::Shared { .. } => Err(Error::new("unavailable", "no answer")),
        query => answered(query, net),
    };
    let said = words::unread(say!(could_not_load_shared), "no answer");
    let mut screen = Screen::at_the_list();
    screen.hears(refused);
    screen.opens("");
    screen.sees(&["github", &said]);

    let net = network();
    let mut screen = Screen::open(&net, net.me(), "");
    screen.hears(refused);
    screen.opens("");
    screen.sees(&[&said]);
    screen.sees_none_of(&[say!(no_secrets_yet)]);
    let answers = move |query| answered(query, &net);
    let host = screen.cx.host();
    host.handle::<Asked<secrets::Secrets>>(answers);
    screen.presses("shared-retry");
    screen.sees(&[say!(no_secrets_yet)]);
    screen.sees_none_of(&[words::SHARED.said()]);
}
