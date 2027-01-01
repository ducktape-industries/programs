//! What happens once a trigger is met: who is woken and with what, that it is said once, how it is over,
//! and what the next one woken is told.
use messaging_trait::is_named_by;
use resource_trait::Posting;

use super::*;

fn found(what: &str) -> Op {
    Op::Found {
        trigger: 1,
        firing: 1,
        what: what.into(),
    }
}

/// Orders piled up at the Quay for three readings.
pub(super) fn piled_up() -> World {
    let world = world();
    world.sets(world.terms());
    world.shop("Quay", 23, 100);
    world.readings(3);
    world
}

fn posting(world: &World, step: &str) -> Posting {
    let ctx = world.chain.host(PROGRAM).exec(world.chain.env(PROGRAM));
    let access = talked::access(&ctx, FIRING, step).unwrap();
    access.expect("a firing is talked about").posting
}

#[test]
fn whoever_can_mend_it_is_woken_once_with_all_there_is_to_know() {
    let world = world();
    world.sets(world.terms());
    world.shop("Quay", 23, 100);
    world.readings(2);
    assert_eq!(world.posts(), [], "twice in a row is not three times");
    world.readings(1);
    let posts = world.posts();
    let [post] = posts.as_slice() else {
        panic!("one is told once: {posts:?}");
    };
    assert!(is_named_by(&post.message_id, PROGRAM));
    assert_eq!(post.at.resource.program, PROGRAM);
    assert_eq!(post.author, None);
    let (at, status, text) = world.said().remove(0);
    assert_eq!((at.as_str(), status), ("1-1", Status::Running));
    assert!(text.starts_with(&format!("<@{}> Orders pile up at a shop", world.ada)));
    assert!(!text.contains("Earlier alerts"));
    assert!(!text.contains("in common?"));
    for told in [
        "For 10 minutes now",
        "- Orders waiting of `Quay`: 23, over 20",
        "Mina set this trigger: People call theirs off after half an hour.",
        "How Orders waiting went, each reading up to now",
        " · 23 · 23 · 23\n",
        "by id: `1` (Orders waiting).",
        "The trigger was set just before that",
        "- 5 minutes before it crossed: `acme/orders`\n",
        r#"{"found": {"trigger": 1, "firing": 1, "what": "…"}}"#,
    ] {
        assert!(text.contains(told), "{told} is not in: {text}");
    }
    let firing = world.firing(1, 1).unwrap();
    assert_eq!((firing.crossed, firing.still), (1, 1));
    assert_eq!((firing.holder, firing.over), (world.ada, None));
    assert_eq!(world.stands_as("1-1"), Some(Stage::UnderWay));
    assert!(is("crossed")(world.stands_as("1")));
    world.answers(world.ada);
    world.readings(6);
    assert_eq!(world.posts().len(), 1, "it is still so, and that is known");
}

#[test]
fn what_went_live_before_it_is_told_and_where_that_is_not_all_so_is_that() {
    let went_live = |often, apart| {
        WENT_LIVE.set((often, apart));
        let (_, _, text) = piled_up().said().remove(0);
        let lines = text
            .lines()
            .filter(|line| line.contains("before it crossed: "));
        let lines: Vec<String> = lines.map(str::to_owned).collect();
        let is_cut = text.contains("- and more before that, which programs changes lists");
        (lines, is_cut)
    };
    let (each_minute, is_cut) = went_live(200, MINUTE);
    assert!(!is_cut, "three hours are all there");
    let last = each_minute.last().unwrap();
    assert_eq!(last, "- 3 hours before it crossed: `acme/orders`");
    let each_line_names_it_once = each_minute
        .iter()
        .all(|line| line.matches("`acme/orders`").count() == 1);
    assert!(each_line_names_it_once, "{each_minute:?}");
    let (more_than_it_reads, is_cut) = went_live(500, MINUTE / 6);
    assert!(is_cut, "it says that there is more");
    let last = more_than_it_reads.last().unwrap();
    assert_eq!(last, "- 38 minutes before it crossed: `acme/orders`");
}

#[test]
fn what_crosses_beside_it_is_said_in_the_same_conversation_and_one_back_is_not() {
    let world = piled_up();
    world.answers(world.ada);
    world.shop("Mill", 40, 100);
    world.readings(3);
    let (at, status, text) = world.said().pop().unwrap();
    assert_eq!((at.as_str(), status), ("1-1", Status::Note));
    assert!(text.contains("- Orders waiting of `Mill`: 40, over 20"));
    assert_eq!(world.posts().len(), 2);
    world.shop("Quay", 3, 100);
    world.readings(3);
    let crossed = world.crossed(1, 1);
    assert_eq!(crossed, [("Mill".into(), false), ("Quay".into(), true)]);
    assert_eq!(world.posts().len(), 2, "one of two is back");
    assert_eq!(world.firing(1, 1).unwrap().over, None);
    world.shop("Quay", 50, 100);
    world.readings(3);
    let firing = world.firing(1, 1).unwrap();
    assert_eq!(
        (firing.crossed, firing.still),
        (2, 2),
        "the Quay is counted once"
    );
}

#[test]
fn it_is_over_as_the_last_is_back_and_closes_once_what_it_was_is_written_down() {
    let world = piled_up();
    world.shop("Quay", 3, 100);
    world.readings(2);
    assert_eq!(
        world.firing(1, 1).unwrap().over,
        None,
        "twice is not three times"
    );
    world.readings(1);
    let firing = world.firing(1, 1).unwrap();
    assert!(matches!(firing.over, Some(Over::Back { .. })));
    let (_, status, text) = world.said().pop().unwrap();
    assert_eq!(status, Status::Note);
    assert!(text.starts_with(&format!("<@{}> Everything is back", world.ada)));
    assert_eq!(
        posting(&world, "1-1"),
        Posting::Anyone,
        "Ada may still be at it"
    );
    assert!(matches!(
        world.stands_as("1-1"),
        Some(Stage::Waiting { .. })
    ));
    assert!(matches!(world.ends_with("1-1"), Some(WaitEnd::Came { .. })));
    world.submit(MAKER, &found("The courier was ill.")).unwrap();
    assert_eq!(posting(&world, "1-1"), Posting::Closed);
    assert!(is("back")(world.stands_as("1-1")));
    assert!(is("watching")(world.stands_as("1")));
    let told = other_messaging::took(&world.chain, ROOMS).pop();
    let is_told = matches!(told, Some(messaging_trait::Op::Changed { .. }));
    assert!(
        is_told,
        "whoever keeps the conversations hears that it closed: {told:?}"
    );
}

#[test]
fn what_it_was_may_be_known_before_it_is_back_and_then_nobody_is_asked() {
    let world = piled_up();
    world.submit(OTHER, &found("The courier was ill.")).unwrap();
    assert_eq!(posting(&world, "1-1"), Posting::Anyone);
    world.readings(6);
    world.shop("Quay", 3, 100);
    world.readings(3);
    assert_eq!(world.posts().len(), 1);
    assert_eq!(posting(&world, "1-1"), Posting::Closed);
}

#[test]
fn met_again_it_is_a_new_time_and_says_what_it_was_the_last() {
    let world = piled_up();
    let what = format!("The courier was ill, <@{}> called another.", world.maker);
    world.submit(MAKER, &found(&what)).unwrap();
    world.shop("Quay", 3, 100);
    world.readings(3);
    world.shop("Quay", 30, 100);
    world.readings(3);
    let (at, status, text) = world.said().pop().unwrap();
    assert_eq!((at.as_str(), status), ("1-2", Status::Running));
    assert!(text.contains("happened 2 times"));
    assert!(!text.contains("in common?"));
    assert!(text.contains("ago"));
    let last = ", Mina: The courier was ill, Mina called another.";
    assert!(text.contains(last), "nobody is called by it anew: {text}");
    assert!(!text.contains("set just before"), "it was within: {text}");
}

fn met_again(world: &World, firing: u64, what: String) -> String {
    let found = Op::Found {
        trigger: 1,
        firing,
        what,
    };
    world.submit(MAKER, &found).unwrap();
    world.shop("Quay", 3, 100);
    world.readings(3);
    world.shop("Quay", 30, 100);
    world.readings(3);
    let (at, _, text) = world.said().pop().unwrap();
    assert_eq!(at, format!("1-{}", firing + 1));
    text
}

#[test]
fn the_third_time_asks_what_the_last_two_had_in_common() {
    let world = piled_up();
    met_again(&world, 1, "The courier was ill.".into());
    let text = met_again(&world, 2, "No driver on Sunday.".into());
    let (before, after) = text
        .split_once("What do these cases have in common?")
        .unwrap();
    assert!(before.contains("happened 3 times"));
    let (_, older) = before.split_once(", Mina: No driver on Sunday.").unwrap();
    assert!(older.contains(", Mina: The courier was ill."));
    assert!(after.contains("open a separate task"));
    assert!(after.contains("Record the fix or the task"));
    assert!(after.contains(r#""found": {"trigger": 1, "firing": 3"#));
}

#[test]
fn only_the_last_five_notes_are_quoted_and_a_long_one_leaves_room_for_the_others() {
    let world = piled_up();
    for n in 1..=5 {
        met_again(&world, n, format!("Report {n}."));
    }
    let note = format!(
        "<@{}> 배달이 늦었습니다.\n{}End.",
        world.maker,
        "늦음".repeat(500)
    );
    let text = met_again(&world, 6, note.clone());
    assert_eq!(world.firing(1, 6).unwrap().found.unwrap().what, note);
    assert!(text.contains("happened 7 times"));
    assert!(text.contains("Mina: Mina 배달이 늦었습니다. 늦음"));
    assert!(!text.contains(&format!("<@{}>", world.maker)));
    assert!(text.contains('…'));
    assert!(!text.contains("End."));
    assert_eq!(text.matches("Report ").count(), 4);
    assert!(text.contains("Report 2."));
    assert!(!text.contains("Report 1."));
}

#[test]
fn what_crosses_before_anybody_wrote_what_it_was_is_the_same_time_still() {
    let world = piled_up();
    world.shop("Quay", 3, 100);
    world.readings(3);
    assert!(matches!(world.ends_with("1-1"), Some(WaitEnd::Came { .. })));
    world.shop("Mill", 30, 100);
    world.readings(3);
    let (at, status, text) = world.said().pop().unwrap();
    assert_eq!((at.as_str(), status), ("1-1", Status::Running));
    for told in [
        "For 10 minutes now:\n- Orders waiting of `Mill`: 30, over 20\n",
        "nobody had written down what it was, so this is the same time still",
    ] {
        assert!(text.contains(told), "{told} is not in: {text}");
    }
    assert!(!text.contains("Earlier alerts"));
    let firing = world.firing(1, 1).unwrap();
    assert_eq!(firing.over, None);
    assert_eq!(firing.holder, world.bo, "no one answered the first time");
    assert_eq!((firing.crossed, firing.still), (2, 1));
    assert!(matches!(world.ends_with("1-1"), Some(WaitEnd::Comes)));
    assert_eq!(world.firing(1, 2), None);
    world.submit(MAKER, &found("The courier was ill.")).unwrap();
    world.shop("Mill", 3, 100);
    world.readings(3);
    assert_eq!(posting(&world, "1-1"), Posting::Closed);
    world.shop("Quay", 30, 100);
    world.readings(3);
    let (at, _, _) = world.said().pop().unwrap();
    assert_eq!(at, "1-2", "what it was is known, so this is another");
}

#[test]
fn it_opens_again_with_the_next_who_acts_where_who_had_it_does_not() {
    let world = piled_up();
    world.shop("Quay", 3, 100);
    world.readings(3);
    world.identity(&identity::Op::Suspend { account: world.ada });
    world.shop("Quay", 30, 100);
    world.readings(3);
    assert_eq!(world.firing(1, 1).unwrap().holder, world.bo);
    let (at, _, text) = world.said().pop().unwrap();
    assert_eq!(at, "1-1");
    assert!(text.starts_with(&format!("<@{}> ", world.bo)), "{text}");
}

#[test]
fn it_goes_to_the_next_who_acts_as_who_has_it_stops() {
    let world = piled_up();
    world.identity(&identity::Op::Suspend { account: world.ada });
    world.readings(1);
    assert_eq!(world.firing(1, 1).unwrap().holder, world.bo);
    let (at, status, text) = world.said().pop().unwrap();
    assert_eq!((at.as_str(), status), ("1-1", Status::Running));
    assert!(text.starts_with(&format!("<@{}> ", world.bo)));
    assert!(text.contains("- Orders waiting of `Quay`: 23, over 20"));
    world.identity(&identity::Op::Resume { account: world.ada });
    world.readings(2);
    assert_eq!(world.firing(1, 1).unwrap().holder, world.bo);
    world.identity(&identity::Op::Suspend { account: world.ada });
    world.identity(&identity::Op::Suspend { account: world.bo });
    world.readings(1);
    let holder = world.firing(1, 1).unwrap().holder;
    assert_eq!(
        holder, world.maker,
        "nobody it names acts, so who set it is told"
    );
}

#[test]
fn one_that_no_longer_hears_who_set_it_is_passed_over_for_the_next() {
    let world = world();
    world.sets_as(OTHER, world.terms());
    world.narrows(world.ada, identity::Party::Program(PROGRAM.into()));
    world.shop("Quay", 23, 100);
    world.readings(3);
    assert_eq!(world.firing(1, 1).unwrap().holder, world.bo);
    world.narrows(world.bo, identity::Party::Program(PROGRAM.into()));
    world.identity(&identity::Op::SetOwnership {
        account: world.ada,
        ownership: identity::Ownership::Anyone,
    });
    world.readings(1);
    let holder = world.firing(1, 1).unwrap().holder;
    assert_eq!(holder, world.ada, "Bo hears it no more, and Ada does again");
}

#[test]
fn every_time_any_trigger_was_met_is_listed_the_last_first() {
    let world = piled_up();
    let mill = Terms {
        when: vec![over(3)],
        things: vec!["Mill".into()],
        readings: 1,
        ..world.terms()
    };
    world.sets(mill);
    world.readings(1);
    let asked = |trigger| Query::Firings {
        trigger,
        page: PageRequest::first(10),
    };
    let listed = |trigger| match world.ask(&asked(trigger)) {
        Reply::Firings(page) => {
            let firings = page.items.into_iter().map(|one| one.read().unwrap());
            firings.map(|one| (one.trigger, one.n)).collect::<Vec<_>>()
        }
        other => panic!("Firings answers firings: {other:?}"),
    };
    assert_eq!(listed(None), [(2, 1), (1, 1)]);
    assert_eq!(listed(Some(1)), [(1, 1)]);
    let (_, _, text) = world.said().pop().unwrap();
    assert!(text.contains("Met as well now"), "{text}");
    assert!(text.contains("a trigger Mina set"), "{text}");
}
