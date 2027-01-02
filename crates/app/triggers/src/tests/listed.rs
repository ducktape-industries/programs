//! Every trigger that stands in a line each, and the groups people put them in.
use super::judged::packing;
use super::*;

fn groups(world: &World, triggers: &[TriggerId], group: Option<&str>) -> Result<(), Error> {
    let group = Op::Group {
        triggers: triggers.to_vec(),
        group: group.map(str::to_owned),
    };
    world.submit(OTHER, &group).map(drop)
}

fn lines(world: &World) -> Vec<Line> {
    let page = PageRequest::every();
    let Reply::Listed(listed) = world.ask(&Query::Listed { page }) else {
        panic!("Listed answers a line each");
    };
    let lines = listed.items.iter();
    lines.map(|line| line.read().unwrap()).collect()
}

fn filed(world: &World, trigger: TriggerId) -> (Option<String>, Option<String>) {
    let filed = world.card(trigger).filed.0;
    filed
        .map(|filed| (filed.group, filed.before))
        .unwrap_or_default()
}

#[test]
fn a_line_says_what_its_card_does() {
    let world = world();
    let question = Question {
        layer: Layer::Program,
        asks: Asks::InTime,
    };
    let set = Op::SetFor {
        question,
        terms: world.terms(),
        in_place_of: None,
    };
    world.submit(MAKER, &set).unwrap();
    for figure in [TAKEN, WAITING] {
        let part = Part {
            figure: figure.into(),
            ..over(1_000)
        };
        world.sets(Terms {
            words: format!("Too many of {figure}"),
            when: vec![part],
            ..world.terms()
        });
    }
    groups(&world, &[1, 2], Some("Orders")).unwrap();
    world.shop("Quay", 23, 100);
    world.readings(3);
    world.figures(&Figures::End {
        figure: TAKEN.into(),
    });
    let lines = lines(&world);
    let triggers: Vec<TriggerId> = lines.iter().map(|line| line.trigger).collect();
    assert_eq!(triggers, [3, 2, 1], "the newest first");
    for line in &lines {
        let card = world.card(line.trigger);
        let met = card.last.filter(|last| last.over.is_none());
        let met = met.map(|last| Met {
            n: last.n,
            since: last.since,
            holder: last.holder,
        });
        let judged = card.trigger.judged;
        let stopped = card.silent.map(|why| Stopped { why, judged });
        let said = Line {
            trigger: card.trigger.id,
            words: card.trigger.terms.words,
            group: card.filed.0.and_then(|filed| filed.group),
            question: card.question.0,
            when: card.trigger.terms.when,
            wake: card.trigger.terms.wake,
            set: card.trigger.set.time,
            met,
            stopped,
        };
        assert_eq!(*line, said);
    }
    assert!(lines[1].stopped.is_some(), "its figure ended");
    assert!(lines[2].met.is_some(), "23 wait at the quay");
    world.submit(MAKER, &Op::End { trigger: 2 }).unwrap();
    assert_eq!(
        self::lines(&world).len(),
        2,
        "one that ended stands no more"
    );
}

#[test]
fn a_group_moves_a_trigger_and_nothing_else_of_it() {
    let world = world();
    world.sets(world.terms());
    world.sets(world.terms());
    world.shop("Quay", 23, 100);
    world.readings(2);
    let before = world.trigger(1);
    groups(&world, &[1, 2], Some("  Orders ")).unwrap();
    assert_eq!(world.trigger(1), before);
    assert_eq!(filed(&world, 2), (Some("Orders".into()), None));
    world.readings(1);
    assert!(
        world.trigger(1).open.is_some(),
        "the readings before it was moved count"
    );
}

#[test]
fn what_was_moved_says_by_whom_and_from_where() {
    let world = world();
    world.sets(world.terms());
    world.sets(world.terms());
    groups(&world, &[1, 2], Some("Orders")).unwrap();
    groups(&world, &[1], Some("Shops")).unwrap();
    groups(&world, &[2], None).unwrap();
    let was = Some("Orders".to_owned());
    assert_eq!(filed(&world, 1), (Some("Shops".into()), was.clone()));
    assert_eq!(filed(&world, 2), (None, was.clone()));
    groups(&world, &[1], Some("Shops")).unwrap();
    assert_eq!(
        filed(&world, 1),
        (Some("Shops".into()), was),
        "one that was there already goes on saying where it came from"
    );
    let back = Op::Group {
        triggers: vec![1],
        group: Some("Orders".into()),
    };
    world.submit(MAKER, &back).unwrap();
    let by = world.card(1).filed.0.map(|filed| filed.at.by);
    assert_eq!(by, Some(world.maker));
}

#[test]
fn a_name_that_is_not_one_line_or_a_number_nothing_has_moves_none() {
    let world = world();
    world.sets(world.terms());
    for name in [
        " ",
        "Orders\nShops",
        "Orders\u{2028}Shops",
        &"n".repeat(LONGEST_GROUP + 1),
    ] {
        let refused = groups(&world, &[1], Some(name)).unwrap_err();
        assert!(refused.message.contains("one line"), "{refused:?}");
    }
    let missing = groups(&world, &[1, 9], Some("Orders")).unwrap_err();
    assert_eq!(missing.code, code::NOT_FOUND, "{missing:?}");
    assert_eq!(filed(&world, 1), (None, None));
}

#[test]
fn one_that_ended_is_moved_and_stands_in_no_list() {
    let world = world();
    world.sets(world.terms());
    world.sets(world.terms());
    world.submit(MAKER, &Op::End { trigger: 1 }).unwrap();
    groups(&world, &[1, 2], Some("Orders")).unwrap();
    let listed: Vec<TriggerId> = lines(&world).iter().map(|line| line.trigger).collect();
    assert_eq!(listed, [2]);
}

#[test]
fn one_set_in_place_of_another_stays_in_its_group() {
    let world = world();
    world.sets(world.terms());
    groups(&world, &[1], Some("Orders")).unwrap();
    let set = Op::Set {
        terms: world.terms(),
        in_place_of: Some(1),
    };
    world.submit(MAKER, &set).unwrap();
    assert_eq!(filed(&world, 2).0.as_deref(), Some("Orders"));
}

#[test]
fn a_figure_metrics_lists_nowhere_has_not_ended_for_that() {
    let world = world();
    let percentile = metrics_contract::at_percentile(&packing(&world), 99);
    let still_to_come = metrics_contract::own_figure(PROGRAM, "unjudged-for");
    for figure in [percentile, still_to_come] {
        let part = Part {
            figure,
            ..over(1_000)
        };
        world.sets(Terms {
            when: vec![part],
            ..world.terms()
        });
    }
    let stopped = lines(&world).into_iter().map(|line| line.stopped);
    assert_eq!(stopped.collect::<Vec<_>>(), [None, None]);
}

#[test]
fn each_asked_for_says_when_it_was_judged_last() {
    let world = world();
    for _ in 0..3 {
        world.sets(world.terms());
    }
    world.readings(1);
    world.submit(MAKER, &Op::End { trigger: 2 }).unwrap();
    let triggers = vec![3, 2, 9];
    let Reply::Judged(judged) = world.ask(&Query::Judged { triggers }) else {
        panic!("Judged answers when each was");
    };
    let last = Some(world.trigger(3).judged);
    assert_eq!(judged, [(3, last), (2, None), (9, None)]);
}
