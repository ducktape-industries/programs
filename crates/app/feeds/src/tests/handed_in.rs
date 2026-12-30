//! A page that wants a key: whoever follows it hands it in, and what comes of it is kept, told and waited
//! for as if it had been looked at from here.
use super::*;

const PRIVATE: &str = "https://github.com/acme/shop/issues";
const OLD: &str = "2026-01-05T00:00:00Z";
const NEW: &str = "2027-01-15T07:55:00Z";
const ELSEWHERE: &str = "https://github.com/acme/till/issues";

fn open(how: Option<How>) -> Op {
    Op::Open {
        name: KIT.into(),
        url: PRIVATE.into(),
        every: 10,
        how,
    }
}

fn opened(how: Option<How>) -> World {
    let world = world();
    world.hears("/library-releases");
    world.submit(MINA, &open(how)).unwrap();
    world
}

fn issue(n: u64, title: &str, state: &str, made: &str) -> String {
    format!(
        r#"{{"number": {n}, "title": "{title}", "html_url": "{PRIVATE}/{n}", "user": {{"login": "mina"}},
            "body": null, "created_at": "{made}", "state": "{state}", "pull_request": null}}"#
    )
}

fn hand_in(issues: &[String]) -> Op {
    Op::HandIn {
        name: KIT.into(),
        page: format!("[{}]", issues.join(",")),
    }
}

fn by_a_list() -> How {
    How::List(Box::new(List {
        id: "{/number}".into(),
        title: "{/title}".into(),
        written: Some("{/created_at}".into()),
        state: Some("{/state}".into()),
        over: vec!["closed".into()],
        ..List::default()
    }))
}

/// By a list that says of no entry how it stands.
fn by_its_title() -> How {
    How::List(Box::new(List {
        id: "{/number}".into(),
        title: "{/title}".into(),
        ..List::default()
    }))
}

fn from(url: &str) -> Op {
    Op::Change {
        name: KIT.into(),
        url: Some(url.into()),
        every: None,
        how: None,
    }
}

fn confirm() -> Op {
    Op::Confirm { name: KIT.into() }
}

impl World {
    /// What came of a page Mina hands in.
    fn handed_in(&self, issues: &[String]) -> String {
        let said = self.submit(MINA, &hand_in(issues)).unwrap();
        self.settles();
        abi::decode(&said).unwrap()
    }
}

#[test]
fn a_page_that_is_handed_in_is_told_of_as_one_that_was_looked_at() {
    let world = opened(None);
    let kit = world.kit();
    let since = world.now();
    assert_eq!(kit.handed_in.0, Some(HandedIn { since, last: None }));
    assert_eq!((kit.next, kit.read), (None, None));
    let at = kit.found.0.unwrap().at;
    let known = "https://api.github.com/repos/acme/shop/issues?";
    assert!(at.starts_with(known), "whoever has the key asks {at}");

    let crash = |state: &str| issue(7, "It crashes", state, OLD);
    let said = world.handed_in(&[crash("open")]);
    assert_eq!(
        said,
        format!("{KIT} is followed: 1 entry stands there, and what comes after them is news")
    );
    assert_eq!(world.heard(), []);
    assert_eq!(world.ends_at(1), Some(WaitEnd::Comes));

    world.minutes_later(10);
    let said = world.handed_in(&[issue(8, "It is slow", "open", NEW), crash("closed")]);
    let told = [
        (CAME.to_owned(), format!("New at {KIT}: It is slow")),
        (
            MOVED.to_owned(),
            format!("Moved at {KIT}: It crashes: closed, was open"),
        ),
    ];
    assert_eq!(said, format!("{}. {}", told[0].1, told[1].1));
    assert_eq!(world.heard(), told);
    let text = "It crashes".to_owned();
    assert_eq!(world.ends_at(1), Some(WaitEnd::Came { text }));
    assert_eq!(world.kit().read, Some(world.now()));
    assert_eq!(
        world.asked(),
        [],
        "nothing is asked of its server from here"
    );
}

#[test]
fn a_feed_whose_page_is_not_handed_in_is_behind_whether_or_not_one_ever_was() {
    let world = opened(Some(by_a_list()));
    let falls_behind = || {
        assert_eq!(world.behind(), [""; 0]);
        world.minutes_later(19);
        assert_eq!(world.behind(), [""; 0]);
        world.minutes_later(1);
        assert_eq!(world.behind(), [KIT]);
        assert_eq!(world.kit().behind, 2);
    };
    let page = [issue(7, "It crashes", "open", OLD)];
    falls_behind();
    world.handed_in(&page);
    falls_behind();
    world.handed_in(&page);
    world.submit(OTHER, &confirm()).unwrap();
    falls_behind();
    world.handed_in(&page);
    falls_behind();
    world.submit(MINA, &from(ELSEWHERE)).unwrap();
    falls_behind();
    let hourly = Op::Change {
        name: KIT.into(),
        url: None,
        every: Some(60),
        how: None,
    };
    world.submit(MINA, &hourly).unwrap();
    assert_eq!(world.behind(), [""; 0]);
    world.submit(MINA, &unfollow(KIT)).unwrap();
    world.minutes_later(120);
    assert_eq!(world.behind(), [""; 0]);
}

/// Where no entry stands any way, what came before stays there with nothing of the new page.
#[test]
fn a_feed_that_is_read_from_elsewhere_is_said_to_read_right_only_by_a_page_from_there() {
    let world = opened(Some(by_its_title()));
    world.handed_in(&[issue(7, "It crashes", "open", OLD)]);
    world.minutes_later(5);
    world.submit(MINA, &from(ELSEWHERE)).unwrap();
    let since = world.now();
    let kit = world.kit();
    assert_eq!(kit.handed_in.0, Some(HandedIn { since, last: None }));
    assert_eq!((kit.sample.0, kit.newest), (true, Some(1)));
    let said = world.submit(OTHER, &confirm()).unwrap_err().message;
    assert!(said.contains("was not read yet"), "{said}");
    world.handed_in(&[issue(7, "It crashes", "open", OLD)]);
    world.submit(OTHER, &confirm()).unwrap();
}

#[test]
fn what_came_between_a_sample_and_the_word_that_it_reads_right_is_news() {
    let world = opened(Some(by_a_list()));
    world.handed_in(&[]);
    let last = Some(world.now());
    world.minutes_later(3 * 24 * 60);
    world.submit(OTHER, &confirm()).unwrap();
    let kit = world.kit();
    assert_eq!((kit.read, kit.sample.0), (last, false));
    world.handed_in(&[issue(8, "It is slow", "open", "2027-01-15T09:00:00Z")]);
    let told = (CAME.to_owned(), format!("New at {KIT}: It is slow"));
    assert_eq!(world.heard(), [told]);
}

#[test]
fn a_page_that_does_not_read_is_refused_and_leaves_the_feed_as_it_was() {
    let world = opened(None);
    let crash = [issue(7, "It crashes", "open", OLD)];
    world.handed_in(&crash);
    let before = world.kit();
    let refused = |page: String| {
        let name = KIT.to_owned();
        let refused = world.submit(MINA, &Op::HandIn { name, page });
        refused.unwrap_err().message
    };
    let without = r#"[{"number": 7, "title": "It crashes", "created_at": "2026-01-05T00:00:00Z"}]"#;
    let said = refused(without.to_owned());
    assert!(said.contains("no item has its state"), "{said}");
    let said = refused(" ".repeat(PAGE_AT_MOST + 1));
    assert!(said.contains("longer than"), "{said}");
    assert_eq!(world.kit(), before);
}

#[test]
fn only_whoever_opened_a_feed_hands_its_page_in_and_nobody_that_of_one_looked_at_from_here() {
    let world = opened(None);
    let page = hand_in(&[issue(7, "It crashes", "open", OLD)]);
    for other in [OTHER, OWNER] {
        world.submit(other, &page).unwrap_err();
    }
    world.submit(MINA, &unfollow(KIT)).unwrap();
    world.submit(MINA, &page).unwrap_err();
    world.submit(MINA, &follow(KIT)).unwrap();
    assert_eq!(world.kit().handed_in.0, None);
    let said = world.submit(MINA, &page).unwrap_err().message;
    assert!(said.contains("is looked at from here"), "{said}");
}

#[test]
fn a_page_read_by_a_description_is_a_sample_until_it_is_said_to_read_right() {
    let world = opened(Some(by_a_list()));
    world.submit(OTHER, &confirm()).unwrap_err();
    let crash = |state: &str| issue(7, "It crashes", state, OLD);
    world.handed_in(&[crash("open")]);
    assert_eq!((world.kit().sample.0, world.kit().read), (true, None));
    assert_eq!(world.ends_at(1), None);

    world.submit(OTHER, &confirm()).unwrap();
    assert_eq!(world.ends_at(1), Some(WaitEnd::Comes));
    world.minutes_later(10);
    world.handed_in(&[crash("closed")]);
    let told = format!("Moved at {KIT}: It crashes: closed, was open");
    assert_eq!(
        world.heard(),
        [(MOVED.to_owned(), told)],
        "what became of the sample is news"
    );

    let change = Op::Change {
        name: KIT.into(),
        url: None,
        every: None,
        how: Some(by_its_title()),
    };
    world.submit(MINA, &change).unwrap();
    let (kit, since) = (world.kit(), world.now());
    assert_eq!(kit.handed_in.0, Some(HandedIn { since, last: None }));
    assert!(kit.sample.0);
    world.submit(OTHER, &confirm()).unwrap_err();
    world.handed_in(&[crash("closed")]);
    world.submit(OTHER, &confirm()).unwrap();
    assert_eq!(world.entries(), [(2, "It crashes".to_owned())]);
    assert_eq!(world.asked(), []);
}
