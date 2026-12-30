//! A page nobody here knows, read by where somebody says its parts stand: once as a sample, and from then
//! on once somebody said that it reads right.
use super::*;

const ORDERS: &str = "https://shop.example.org/orders.json";

fn orders() -> List {
    List {
        items: "/data/orders".into(),
        id: "{/number}".into(),
        title: "{/customer/name|/number}".into(),
        link: Some("https://shop.example.org/orders/{/number}".into()),
        at: Some("{/due}".into()),
        state: Some("{/paid}".into()),
        over: vec!["true".into()],
        ..List::default()
    }
}

fn follow_by(list: List) -> Op {
    Op::Follow {
        name: KIT.into(),
        url: ORDERS.into(),
        every: 10,
        how: Some(How::List(list.into())),
    }
}

fn confirm() -> Op {
    Op::Confirm { name: KIT.into() }
}

fn order(number: u64, paid: bool) -> String {
    format!(
        r#"{{"number": {number}, "customer": {{"name": null}}, "due": "2027-02-0{number}", "paid": {paid}}}"#
    )
}

fn body_of(orders: &[String]) -> String {
    let orders = orders.join(",");
    format!(r#"{{"data": {{"orders": [{orders}]}}}}"#)
}

fn page_of(orders: &[String]) -> Oldest {
    answer(200, &[], body_of(orders))
}

#[test]
fn a_sample_is_read_once_and_waits_for_somebody_to_say_that_it_is_right() {
    let world = world();
    world.hears("/library-releases");
    world.submit(MINA, &follow_by(orders())).unwrap();
    world.submit(OTHER, &confirm()).unwrap_err();
    world.web(page_of(&[order(2, false), order(1, true)]));
    let kit = world.kit();
    assert_eq!((kit.sample.0, kit.next, kit.read), (true, None, None));
    let entry = world.entry(2).unwrap().head;
    assert_eq!(
        (entry.title.as_str(), entry.link.as_str()),
        ("2", "https://shop.example.org/orders/2")
    );
    assert_eq!(entry.stands.0.unwrap().at.unwrap().clock, "2027-02-02");
    assert!(world.stands(1).over);
    assert_eq!(world.ends_at(2), None, "nothing more is read until then");
    world.minutes_later(60);
    assert_eq!(world.asked(), []);
    assert_eq!(world.behind(), [""; 0]);

    world.submit(OTHER, &confirm()).unwrap();
    world.web(page_of(&[order(3, false), order(2, true), order(1, true)]));
    assert_eq!(
        world.heard(),
        [],
        "what came before it was right is no news"
    );
    let kit = world.kit();
    assert_eq!((kit.sample.0, kit.newest, kit.moved.0), (false, Some(3), 0));
    assert!(world.stands(2).over);
    assert_eq!(world.ends_at(3), Some(WaitEnd::Comes));
    world.submit(OTHER, &confirm()).unwrap_err();

    world.minutes_later(10);
    world.web(page_of(&[order(3, true), order(2, true)]));
    assert_eq!(
        world.last_heard(),
        (MOVED.to_owned(), format!("Moved at {KIT}: 3: over"))
    );
}

#[test]
fn whoever_had_a_sample_read_hears_that_it_waits_and_then_how_many_stand_there() {
    let world = world();
    world.calls(follow_by(orders()));
    let tagged = answer(200, &[("ETag", "\"one\"")], body_of(&[order(1, false)]));
    world.web(tagged.clone());
    world.calls(confirm());
    let asked = world.asked().remove(0);
    let is_tagged = { asked.headers.iter() }.any(|(name, _)| name == "if-none-match");
    assert!(!is_tagged, "it is read whole, whatever the sample was");
    world.web(tagged);
    let said: Vec<String> = world.ends().into_iter().map(|end| end.said).collect();
    let sample = "was read once, as a sample: 1 entry stands there. Show whoever asked for it its \
                  `entries`: what comes after it is told to nobody until somebody sends `confirm`";
    let followed = "is followed: 1 entry stands there, and what comes after them is news";
    assert_eq!(
        said,
        [format!("{KIT} {sample}"), format!("{KIT} {followed}")]
    );
}

#[test]
fn read_another_way_a_feed_begins_anew_and_counts_on() {
    let world = world();
    world.submit(MINA, &follow_by(orders())).unwrap();
    world.web(page_of(&[order(1, false)]));
    let by_due = List {
        title: "{/due}".into(),
        ..orders()
    };
    let change = Op::Change {
        name: KIT.into(),
        url: None,
        every: None,
        how: Some(How::List(by_due.into())),
    };
    world.submit(MINA, &change).unwrap();
    world.web(page_of(&[order(1, false)]));
    assert_eq!(world.entries(), [(2, "2027-02-01".to_owned())]);
    assert!(world.kit().sample.0);
    let rows = world.rows();
    assert_eq!(state::STANDS.all(&rows).unwrap().len(), 1);
    assert_eq!(state::LATEST.all(&rows).unwrap().len(), 1);
}

#[test]
fn a_table_reads_by_the_names_of_its_columns() {
    let world = world();
    let list = List {
        id: "{/Order}".into(),
        title: "{/Order} for {/Whom}".into(),
        state: Some("{/How it stands}".into()),
        over: vec!["sent".into()],
        ..List::default()
    };
    world.submit(MINA, &follow_by(list)).unwrap();
    let table = "Order,Whom,How it stands\n7,Mina,Sent\n8,\"Kim, Ana\",packed\n";
    world.web(answer(200, &[], table));
    let entries = world.entries();
    let titles: Vec<&str> = entries.iter().map(|(_, title)| title.as_str()).collect();
    assert_eq!(titles, ["7 for Mina", "8 for Kim, Ana"]);
    assert_eq!((world.stands(2).over, world.stands(1).over), (true, false));
}

#[test]
fn a_description_that_points_nowhere_is_refused_before_anything_is_asked() {
    let world = world();
    let wrong = [
        List {
            title: "title".into(),
            ..orders()
        },
        List {
            id: "{number}".into(),
            ..orders()
        },
        List {
            link: Some("https://example.org/{/number".into()),
            ..orders()
        },
        List {
            items: "data/orders".into(),
            ..orders()
        },
        List {
            title: format!("{{/number}}{}", " of many".repeat(500)),
            ..orders()
        },
        List::default(),
    ];
    for list in wrong {
        let refused = world.submit(MINA, &follow_by(list.clone()));
        assert!(refused.is_err(), "{list:?}");
    }
    let elsewhere = List {
        items: "/orders".into(),
        ..orders()
    };
    world.submit(MINA, &follow_by(elsewhere)).unwrap();
    world.web(page_of(&[order(1, false)]));
    let said = "nothing stands at `/orders`".to_owned();
    let kit = world.kit();
    assert_eq!(
        (kit.trouble.unwrap().why, kit.next),
        (Why::NoFeed { said }, None)
    );
    world.submit(MINA, &confirm()).unwrap_err();
}
