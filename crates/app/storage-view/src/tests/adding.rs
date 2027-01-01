//! Adding a storage in one press: its program is put on the reader's computer, its place is tried, and only then is it
//! asked for. Whatever nobody may come to list is taken back as the form is left.
use storage_words::Setting;
use view::methods::NamedChanges;

use super::*;

const SEND: &str = "storage-send";

#[test]
fn one_press_runs_it_tries_the_place_and_asks_for_it_once() {
    let (mut cx, world, votes) = shown(empty());
    add(&mut cx);
    assert_eq!(world.borrow().slots, BTreeSet::from([node_key()]));
    let said = said(&cx);
    let [Said::Set { node, settings }] = said.as_slice() else {
        panic!("one Set: {said:?}");
    };
    assert_eq!(*node, node_key());
    let address = Setting::Plain("https://r2.example.com".into());
    assert_eq!(settings[0], ("address".into(), address));
    let Setting::Sealed(sealed) = &settings[1].1 else {
        panic!("a secret goes sealed");
    };
    let sealed = delivery::open_as_node(&SEED, sealed).expect("sealed to that computer");
    let sealed: (String, String) = abi::decode(&sealed).expect("a program and its value");
    assert_eq!(sealed, (BUCKET.into(), "hunter2".into()));

    let both = vec![lists("r2", node_key()), BlobsOp::Copies { copies: 1 }];
    assert_eq!(asks(&cx), std::slice::from_ref(&both));
    let rule = words::becomes(1, 0);
    assert!(note(&cx).contains(&rule), "{}", note(&cx));
    assert!(note(&cx).contains(say!(with_one_storage_losing_it)));
    has_none(&cx, &[SEND]);
    assert_eq!(
        texts_of(&cx, "storage-asked-r2"),
        [say!(vote_gathering)],
        "it waits on the list"
    );

    let motion = motion_of(both);
    let held = world.clone();
    testing::passes(&mut cx, &votes, &motion, || {
        held.borrow_mut().takes(&motion);
    });
    assert!(cx.find("storage-row-r2").is_some(), "{:?}", cx.texts());
    has_none(&cx, &["storage-asked-r2"]);
}

#[test]
fn the_press_that_adds_a_storage_lets_it_do_what_it_asks_for_there() {
    let asks_for = "Running it on your computer lets it use the internet and keep files in a folder of \
                    its own there. You are asked first.";
    for stands_there in [false, true] {
        let (mut cx, world, _) = shown(World {
            asks: vec![Grant::Http, Grant::Workdir],
            slots: stands_there.then(node_key).into_iter().collect(),
            ..empty()
        });
        fill(&mut cx);
        reads(&cx, &[asks_for]);
        press(&mut cx, SEND);
        let puts = halo::Op::Place {
            node: node_key(),
            program: BUCKET.into(),
            does: vec![Grant::Http, Grant::Workdir],
            callers: halo::Callers::Named(Vec::new()),
        };
        let sent = cx.host().requests::<Submit<halo::Contract>>();
        assert_eq!(sent, [puts]);
        assert_eq!(world.borrow().slots, BTreeSet::from([node_key()]));
        assert_eq!(asks(&cx).len(), 1, "its place works and is asked for");
    }
}

#[test]
fn the_press_names_each_part_where_the_network_asks_an_owner_for_each() {
    let asks_for = "Running it on your computer lets it use the internet, keep files in a folder of its own and \
                    write to the workspace as that computer there. You are asked first.";
    let (mut cx, world, _) = shown(World {
        asks: vec![Grant::Http, Grant::Workdir],
        by_parts: true,
        ..empty()
    });
    fill(&mut cx);
    reads(&cx, &[asks_for]);
    press(&mut cx, SEND);
    let gives = halo::given::powers(&[Grant::Http, Grant::Workdir, Grant::Submit]);
    let puts = halo::Op::PlaceWithin {
        node: node_key(),
        program: BUCKET.into(),
        gives: Open::of(&gives),
        callers: halo::Callers::Named(Vec::new()),
    };
    let sent = cx.host().requests::<Submit<halo::Contract>>();
    assert_eq!(sent, [puts]);
    assert_eq!(world.borrow().slots, BTreeSet::from([node_key()]));
}

#[test]
fn an_app_that_the_network_has_yet_to_let_do_more_is_updated_first() {
    let (mut cx, _, _) = shown(World {
        waits: vec![Grant::Http],
        ..empty()
    });
    fill(&mut cx);
    let app = design::program_called(BUCKET);
    reads(&cx, &[&say!(network_has_yet_to_let_app, app)]);
    assert!(is_disabled(&cx, SEND));
    press(&mut cx, "to-software");
    assert!(
        followed(&cx).ends_with("storage-bucket"),
        "{}",
        followed(&cx)
    );
}

#[test]
fn what_its_reader_declines_leaves_the_form_as_it_stood() {
    type Declines = fn(&TestAppContext);
    let runs: Declines = |cx| {
        cx.host()
            .refuse::<Submit<halo::Contract>>(refusal::CONSENT_REFUSED, "no");
    };
    let votes: Declines = |cx| {
        cx.host()
            .refuse::<Submit<Validators>>(refusal::CONSENT_REFUSED, "no");
    };
    for reader in [shown, shown_to_an_asker] {
        for declines in [runs, votes] {
            let (mut cx, _, _) = reader(empty());
            fill(&mut cx);
            declines(&cx);
            press(&mut cx, SEND);
            has_none(&cx, &["setting-problem-0", "storage-trying"]);
            assert!(!is_disabled(&cx, SEND));
        }
    }
}

#[test]
fn a_place_that_fails_asks_nobody_and_leaving_takes_it_back() {
    let (mut cx, world, _) = shown(World {
        finds: State::Fails(REFUSED.into()),
        ..empty()
    });
    add(&mut cx);
    assert_eq!(texts_of(&cx, "setting-problem-0"), [REFUSED]);
    assert!(asked(&cx).is_empty());
    press(&mut cx, "storage-cancel");
    lands(&mut cx);
    let said = said(&cx);
    assert!(
        matches!(said.as_slice(), [Said::Set { .. }, Said::Drop { .. }]),
        "{said:?}"
    );
    assert!(world.borrow().places.is_empty());
    press(&mut cx, &format!("storage-idle-{BUCKET}"));
    let stops_it = format!("duck://wasabi-725bcad1/halo/run/{BUCKET}");
    assert_eq!(
        followed(&cx),
        stops_it,
        "its program stays until it is stopped"
    );
}

#[test]
fn an_ask_that_is_refused_stays_in_the_form_and_leaving_takes_the_place_back() {
    for reader in [shown, shown_to_an_asker] {
        let (mut cx, world, _) = reader(empty());
        cx.host()
            .handle::<Submit<Validators>>(|_| Ok(refused("wrong_state", "nobody is left to ask")));
        add(&mut cx);
        let [problem] = &texts_of(&cx, "setting-problem-0")[..] else {
            panic!("one problem");
        };
        assert!(problem.contains("nobody is left to ask"), "{problem}");
        press(&mut cx, "storage-cancel");
        assert!(world.borrow().places.is_empty());
    }
}

#[test]
fn an_ask_no_answer_came_for_takes_nothing_back() {
    for reader in [shown, shown_to_an_asker] {
        let (mut cx, world, _) = reader(empty());
        cx.host().handle::<Submit<Validators>>(|_| {
            Ok(Submitted::InDoubt {
                frame: [0; 32],
                until: 0,
            })
        });
        add(&mut cx);
        has_none(&cx, &[SEND]);
        assert!(cx.find("setting-problem-0").is_some(), "{:?}", cx.texts());
        let said = said(&cx);
        assert!(matches!(said.as_slice(), [Said::Set { .. }]), "{said:?}");
        let world = world.borrow();
        assert!(world.slots.contains(&node_key()) & world.places.contains_key(&node_key()));
    }
}

#[test]
fn whoever_approves_nothing_has_the_others_asked_and_reads_the_rule() {
    let (mut cx, _, _) = shown_to_an_asker(empty());
    fill(&mut cx);
    let gets_it = format!("{APPROVER} gets a request in Approvals.");
    assert!(shows(&cx, &gets_it), "{:?}", cx.texts());
    has_none(&cx, &["storage-copies"]);
    reads(&cx, &["Validators keep every file."]);
    press(&mut cx, SEND);
    assert_eq!(
        asks(&cx),
        [vec![lists("r2", node_key())]],
        "the rule is not theirs"
    );
    let note = note(&cx);
    let headline = say!(adds_storage_name, name = "r2");
    assert_eq!(note.lines().next(), Some(headline.as_str()));
    assert!(note.contains(say!(deleting_stays_as_none_now)), "{note}");
}

#[test]
fn a_place_tried_on_one_node_before_another_was_asked_for_is_taken_back() {
    let (mut cx, world, _) = shown(World {
        nodes: vec![SEED, SECOND],
        finds: State::Fails(REFUSED.into()),
        ..empty()
    });
    add(&mut cx);
    world.borrow_mut().finds = State::Works;
    pick(&mut cx, "storage-node", 1);
    cx.simulate_input("storage-field-address", "https://r2.example.com");
    cx.simulate_input("storage-field-secret_key", "hunter2");
    press(&mut cx, SEND);
    let [asks] = &asks(&cx)[..] else {
        panic!("one vote");
    };
    assert_eq!(asks[0], lists("r2", key_of(&SECOND)));
    let places = world.borrow().places.keys().cloned().collect::<Vec<_>>();
    assert_eq!(places, [key_of(&SECOND)]);
}

#[test]
fn a_place_the_network_lists_by_now_stays_as_the_form_is_left() {
    let (mut cx, world, _) = shown(World {
        finds: State::Fails(REFUSED.into()),
        ..empty()
    });
    add(&mut cx);
    let by_another = (Open::of(&storage("r2", LABEL)), None);
    world.borrow_mut().network.storages.push(by_another);
    press(&mut cx, "storage-cancel");
    assert!(world.borrow().places.contains_key(&node_key()));
}

#[test]
fn a_key_put_right_is_tried_again_and_then_asked_for() {
    let (mut cx, world, _) = shown(World {
        finds: State::Fails(REFUSED.into()),
        ..empty()
    });
    add(&mut cx);
    world.borrow_mut().finds = State::Works;
    press(&mut cx, SEND);
    assert_eq!(asks(&cx).len(), 1);
    let places = world.borrow().places.len();
    assert_eq!(places, 1, "what is asked for is not taken back");
}

#[test]
fn nobody_is_asked_until_the_node_tried_the_place() {
    let (mut cx, world, _) = shown(World {
        finds: State::Untried,
        ..empty()
    });
    let moved = cx.host().stream::<NamedChanges>();
    add(&mut cx);
    reads(&cx, &[say!(node_is_trying_it_it)]);
    assert!(asked(&cx).is_empty());
    let works = Open::of(&State::Works);
    for place in world.borrow_mut().places.values_mut() {
        place.state = works.clone();
    }
    moved.send(None);
    cx.run_until_parked();
    assert_eq!(asks(&cx).len(), 1);
}

#[test]
fn what_is_not_filled_in_or_named_twice_sends_nothing() {
    let (mut cx, _, _) = shown(empty());
    press(&mut cx, "storage-add");
    press(&mut cx, SEND);
    assert_eq!(texts_of(&cx, "storage-name-problem"), [say!(give_it_name)]);
    cx.simulate_input("storage-name", "r2");
    press(&mut cx, SEND);
    let empty = say!(title_is_not_filled_in, title = "Address");
    assert_eq!(texts_of(&cx, "storage-field-address-problem"), [empty]);
    has_none(&cx, &["setting-problem-0", "storage-name-problem"]);
    assert!(said(&cx).is_empty());

    let elsewhere = Storage {
        node: THIS.to_vec(),
        ..storage("r2", LABEL)
    };
    let mut taken = listing(1, 10, 10);
    taken.network.storages[0].0 = Open::of(&elsewhere);
    taken.places.clear();
    let (mut cx, _, _) = shown(taken);
    add(&mut cx);
    let problem = say!(name_is_taken_by_another, name = "r2");
    assert_eq!(texts_of(&cx, "storage-name-problem"), [problem]);
    assert!(said(&cx).is_empty());
}
