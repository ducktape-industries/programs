//! Setting a trigger and ending one: what is refused, with what there is to do in its place, and who may.
use super::*;

fn refused(world: &World, terms: Terms) -> Error {
    let set = Op::Set {
        terms,
        in_place_of: None,
    };
    world.submit(MAKER, &set).unwrap_err()
}

#[test]
fn one_that_could_never_wake_anybody_is_refused() {
    let world = world();
    let terms = || world.terms();
    let says = |terms: Terms, said: &str| {
        let refused = refused(&world, terms);
        assert!(refused.message.contains(said), "{refused:?}");
    };
    says(
        Terms {
            words: " ".into(),
            ..terms()
        },
        "no words",
    );
    says(
        Terms {
            when: Vec::new(),
            ..terms()
        },
        "name a figure",
    );
    says(
        Terms {
            readings: 0,
            ..terms()
        },
        "readings",
    );
    says(
        Terms {
            wake: Vec::new(),
            ..terms()
        },
        "who can mend it",
    );
    says(
        Terms {
            wake: vec![999],
            ..terms()
        },
        "no account 999",
    );
    let mut unknown = terms();
    unknown.when[0].figure = "orders-lost".into();
    says(unknown, "define makes one");
    let mut single = terms();
    single.when[0].is = Is::Over(Than::WeekBefore(MILLION));
    says(single, "take span hour or day");
    let mut apart = terms();
    apart.when[0].is = Is::Over(Than::ShareOf {
        figure: "disk-free".into(),
        millionths: MILLION,
    });
    says(apart, "figures of different things");
}

#[test]
fn an_agent_is_woken_only_by_the_words_of_whom_it_hears() {
    let world = world();
    let set = Op::Set {
        terms: world.terms(),
        in_place_of: None,
    };
    world.narrows(world.ada, identity::Party::Account(world.bo));
    let program = world.submit(MAKER, &set).unwrap_err();
    assert!(
        program.message.contains("this program's"),
        "its manager is heard, and what wakes it for them is not: {program:?}"
    );
    world.narrows(world.ada, identity::Party::Program(PROGRAM.into()));
    let stranger = world.submit(OTHER, &set).unwrap_err();
    assert!(
        stranger.message.contains("yours, whose words wake it"),
        "{stranger:?}"
    );
    assert!(stranger.message.contains("set_account"), "{stranger:?}");
    world.submit(MAKER, &set).unwrap();
    world.identity(&identity::Op::Suspend { account: world.ada });
    let once_it_is_back = world.submit(MAKER, &set);
    assert!(once_it_is_back.is_ok(), "{once_it_is_back:?}");
}

#[test]
fn it_is_ended_by_who_set_it_who_it_wakes_or_an_owner() {
    let world = world();
    let end = |trigger| Op::End { trigger };
    world.sets(world.terms());
    let stranger = world.submit(OTHER, &end(1)).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    world.submit(OWNER, &end(1)).unwrap();
    let again = world.submit(OWNER, &end(1)).unwrap_err();
    assert_eq!(again.code, code::WRONG_STATE);
    assert!(is("ended")(world.stands_as("1")));
    world.shop("Quay", 23, 100);
    world.readings(4);
    assert_eq!(world.posts(), []);
    world.sets(world.terms());
    world.readings(4);
    assert_eq!(
        world.posts().len(),
        1,
        "one set anew hears the figure again"
    );
}

#[test]
fn ended_while_it_is_met_it_is_over_and_who_has_it_is_told_whoever_ended_it() {
    let world = world();
    world.shop("Quay", 23, 100);
    for (trigger, holder) in [(1, world.ada), (2, world.maker)] {
        world.sets(Terms {
            wake: vec![holder],
            ..world.terms()
        });
        world.readings(3);
        world.submit(MAKER, &Op::End { trigger }).unwrap();
        let firing = world.firing(trigger, 1).unwrap();
        assert_eq!(firing.holder, holder);
        assert!(matches!(firing.over, Some(Over::Ended { .. })));
        let (_, _, text) = world.said().pop().unwrap();
        assert!(text.contains("The trigger was ended"), "{text}");
    }
}

#[test]
fn one_set_in_place_of_another_goes_on_from_it() {
    let world = world();
    world.sets(world.terms());
    world.shop("Quay", 23, 100);
    world.readings(3);
    let found = Op::Found {
        trigger: 1,
        firing: 1,
        what: "A holiday.".into(),
    };
    world.submit(MAKER, &found).unwrap();
    let set = Op::Set {
        terms: Terms {
            when: vec![over(40)],
            readings: 1,
            ..world.terms()
        },
        in_place_of: Some(1),
    };
    let stranger = world.submit(OTHER, &set).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    world.submit(MAKER, &set).unwrap();
    let ended = world.trigger(1).ended.unwrap();
    assert_eq!(ended.replaced_by, Some(2));
    world.readings(2);
    assert_eq!(world.trigger(2).open, None);
    world.shop("Quay", 41, 100);
    world.readings(1);
    let (at, _, text) = world.said().pop().unwrap();
    assert_eq!(at, "2-1");
    assert!(text.contains("happened 2 times"));
    let last = ", Mina: A holiday.";
    assert!(text.contains(last), "{text}");
}

#[test]
fn a_question_goes_on_to_the_one_set_in_its_place_until_another_is_said() {
    let world = world();
    let question = |asks| Question {
        layer: Layer::Program,
        asks,
    };
    let set = |asks: Option<Asks>, in_place_of| {
        let terms = world.terms();
        world
            .submit(
                MAKER,
                &match asks {
                    Some(asks) => Op::SetFor {
                        question: question(asks),
                        terms,
                        in_place_of,
                    },
                    None => Op::Set { terms, in_place_of },
                },
            )
            .unwrap();
    };
    set(None, None);
    set(Some(Asks::InTime), Some(1));
    set(None, Some(2));
    set(Some(Asks::Room), Some(3));
    let answers = [1, 2, 3, 4].map(|trigger| world.card(trigger).question.0);
    let said = [
        None,
        Some(Asks::InTime),
        Some(Asks::InTime),
        Some(Asks::Room),
    ];
    assert_eq!(answers, said.map(|asks| asks.map(question)));
}

#[test]
fn changing_the_limit_midway_keeps_the_notes_but_is_no_new_occurrence() {
    let world = world();
    world.sets(world.terms());
    world.shop("Quay", 23, 100);
    world.readings(3);
    let found = Op::Found {
        trigger: 1,
        firing: 1,
        what: "A holiday.".into(),
    };
    world.submit(MAKER, &found).unwrap();
    for id in 1..=3 {
        let set = Op::Set {
            terms: world.terms(),
            in_place_of: Some(id),
        };
        world.submit(MAKER, &set).unwrap();
        if id != 1 {
            world.readings(3);
        }
    }
    let (at, _, text) = world.said().pop().unwrap();
    assert_eq!(at, "4-1");
    assert!(text.contains("one occurrence"), "{text}");
    assert!(!text.contains("in common?"));
    let (_, older) = text.split_once("nobody wrote down what it was.").unwrap();
    assert!(older.contains(", Mina: A holiday."));
    for n in 1..=2 {
        let found = Op::Found {
            trigger: 4,
            firing: n,
            what: format!("Report {n}."),
        };
        world.submit(MAKER, &found).unwrap();
        world.shop("Quay", 3, 100);
        world.readings(3);
        world.shop("Quay", 23, 100);
        world.readings(3);
        let (_, _, text) = world.said().pop().unwrap();
        assert!(
            text.contains(&format!("happened {} times", n + 1)),
            "{text}"
        );
        assert_eq!(text.contains("in common?"), n == 2);
        assert!(text.contains(", Mina: A holiday."));
    }
}

#[test]
fn an_alert_that_was_back_before_the_limit_moved_is_an_earlier_occurrence() {
    let world = world();
    world.sets(world.terms());
    for id in 1..=2 {
        world.shop("Quay", 23, 100);
        world.readings(3);
        world.shop("Quay", 3, 100);
        world.readings(3);
        let set = Op::Set {
            terms: world.terms(),
            in_place_of: Some(id),
        };
        world.submit(MAKER, &set).unwrap();
    }
    world.shop("Quay", 23, 100);
    world.readings(3);
    let (at, _, text) = world.said().pop().unwrap();
    assert_eq!(at, "3-1");
    assert!(text.contains("happened 3 times"), "{text}");
    assert!(text.contains("in common?"));
}

#[test]
fn one_that_names_a_program_goes_on_under_its_new_id() {
    let world = world();
    let refused = Part {
        figure: "ops-refused".into(),
        ..over(20)
    };
    world.sets(Terms {
        when: vec![refused],
        things: vec!["acme/orders place_order".into()],
        except: vec!["acme/orders-old place_order".into()],
        ..world.terms()
    });
    world.sets(Terms {
        things: vec!["acme/orders".into()],
        ..world.terms()
    });
    world.chain.rename(SHOP, "acme/shop").unwrap();
    let terms = world.trigger(1).terms;
    assert_eq!(terms.things, ["acme/shop place_order"]);
    assert_eq!(terms.except, ["acme/orders-old place_order"]);
    assert_eq!(
        world.trigger(2).terms.things,
        ["acme/orders"],
        "a shop that is called like a program is a shop"
    );
}

#[test]
fn a_link_that_names_nothing_has_no_words() {
    let world = world();
    world.sets(world.terms());
    for step in ["2", "1-1", "x", "01"] {
        assert_eq!(world.stands_as(step), None, "{step}");
        assert_eq!(world.ends_with(step), None, "{step}");
    }
    assert_eq!(world.ends_with("1"), Some(WaitEnd::Comes));
}
