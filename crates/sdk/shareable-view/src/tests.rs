use super::*;
use crate::acts::{ending_note, leads_here, link, opening_note};
use crate::approval::{asked_for, asks, comes_of_it, waits_for_a_link};
use crate::ui::{opened_by, stands};
use identity_contract::Rights;
use vote_view::open::{Person, Request, Vote};
use vote_view::voters::Voices;

const NOW: u64 = 1_800_000_000_000;
const PAGE: &str = "https://link.example.org";

fn place(program: &str, id: &str) -> ResourceAddress {
    ResourceAddress {
        program: program.to_owned(),
        kind: "page".to_owned(),
        id: id.to_owned(),
    }
}

fn listed(key: u8, by: Option<u64>) -> ListedKey {
    let key = EphemeralKey {
        key: vec![key; 32],
        place: place("o/pages", "7"),
        rights: Rights::Read,
        until: NOW + DAY_MS,
        by,
        at: NOW,
    };
    ListedKey { key, opens: true }
}

fn holding(links: Vec<ListedKey>) -> OpenLinks {
    let listed = Listed {
        links,
        is_cut: false,
    };
    OpenLinks {
        thing: Some(Thing {
            place: place("o/pages", "7"),
            name: "Picnic".to_owned(),
        }),
        listed: Loadable::Ready(listed).into(),
        ..OpenLinks::default()
    }
}

fn ways() -> Ways {
    Ways {
        is_closed: false,
        page: Some(PAGE.to_owned()),
        operates: false,
        votes: votes::Open::default(),
        voters: Voters::default(),
        names: BTreeMap::from([(9, "Ada".to_owned())]),
        now: NOW,
        tells: true,
        leads_home: false,
    }
}

fn motion(role: &str, op: &Identity) -> Motion {
    Motion::Role {
        role: role.to_owned(),
        op: abi::encode(op),
    }
}

#[test]
fn a_link_names_the_network_the_program_and_the_thing_and_no_folder() {
    let chain = "tidepool#0a1b2c3d";
    let seventh = place("ducktape-industries/pages", "7");
    let page = link(PAGE, chain, &seventh, "word");
    let file = place("ducktape-industries/files", "/home/ada/plans/May trip.md");
    let file = link(PAGE, chain, &file, "word");
    let at = "https://link.example.org/#tidepool-0a1b2c3d";
    assert_eq!(page, Some(format!("{at}/pages/7?access=word")));
    let theirs = link("https://acme.example/open/", chain, &seventh, "word");
    let at_theirs = "https://acme.example/open/#tidepool-0a1b2c3d/pages/7?access=word";
    assert_eq!(theirs.as_deref(), Some(at_theirs));
    assert_eq!(file, Some(format!("{at}/files/May%20trip.md?access=word")));
}

#[test]
fn the_link_back_to_the_sheet_is_the_things_own_with_the_sheet_after_it() {
    let chain = "tidepool#0a1b2c3d";
    let page = leads_here(chain, &place("ducktape-industries/pages", "7"));
    let at = "duck://tidepool-0a1b2c3d/@ducktape-industries";
    assert_eq!(page, Some(format!("{at}/pages/7/public-link")));
    let file = place("ducktape-industries/files", "/home/ada/May trip.md");
    let file = leads_here(chain, &file);
    let trip = "files/home/ada/May%20trip.md/public-link";
    assert_eq!(file, Some(format!("{at}/{trip}")));
}

#[test]
fn a_vote_counts_where_it_opens_this_thing_or_ends_one_of_its_links() {
    let links = holding(vec![listed(1, None)]);
    let here = place("o/pages", "7");
    let opens = |place: ResourceAddress| Identity::AddEphemeralKey {
        key: vec![2; 32],
        place,
        rights: Rights::Read,
        until: NOW,
        proof: vec![0; 64],
    };
    let ends = |key: u8| Identity::RemoveEphemeralKey { key: vec![key; 32] };
    let asks = |role: &str, op: Identity| links.asks(&here, &motion(role, &op));
    let identity = abi::role::IDENTITY;
    let opened = asks(identity, opens(here.clone()));
    assert_eq!(opened, Some(Asks::Opens { until: NOW }));
    assert_eq!(asks(identity, ends(1)), Some(Asks::Ends(&[1; 32])));
    assert_eq!(asks(identity, ends(3)), None);
    assert_eq!(asks(identity, opens(place("o/pages", "8"))), None);
    assert_eq!(asks(abi::role::HALO, opens(here.clone())), None);
}

#[test]
fn who_opened_a_link_ends_it_and_an_operator_ends_any() {
    let (hers, his, voted) = (listed(1, Some(7)), listed(2, Some(9)), listed(3, None));
    let ends = |ways: &Ways, reader| {
        [&hers, &his, &voted].map(|link| {
            let link = &link.key;
            (ways.ends(link, reader), ways.gets_ended(link, reader))
        })
    };
    let nobody = [(false, false); 3];
    let her = [(true, true), (false, false), (false, true)];
    assert_eq!(ends(&ways(), Some(7)), her);
    assert_eq!(ends(&ways(), None), nobody);
    let operator = Ways {
        operates: true,
        ..ways()
    };
    assert_eq!(ends(&operator, Some(7)), [(true, true); 3]);
}

#[test]
fn a_link_says_until_when_it_opens_and_who_opened_it() {
    let open = listed(1, Some(9));
    let ended = ListedKey {
        opens: false,
        ..listed(1, Some(9))
    };
    let later = Ways {
        now: NOW + 2 * DAY_MS,
        ..ways()
    };
    let day = design::day(NOW + DAY_MS);
    let last_day = design::moment(NOW + DAY_MS, NOW);
    let mut in_a_week = open.clone();
    in_a_week.key.until = NOW + 7 * DAY_MS;
    let week = design::day(NOW + 7 * DAY_MS);
    assert_eq!(
        stands(&open, Some(&ways())),
        format!("Open until {last_day}")
    );
    assert_eq!(
        stands(&in_a_week, Some(&ways())),
        format!("Open until {week}")
    );
    assert_eq!(stands(&ended, Some(&later)), format!("Ended {day}"));
    assert_eq!(stands(&ended, Some(&ways())), "Opens nothing now");
    let by = |by, reader, is_kept| opened_by(&listed(1, by).key, &ways(), reader, is_kept);
    assert_eq!(by(Some(9), Some(9), false), "Your link");
    assert_eq!(by(Some(9), Some(7), false), "Opened by Ada");
    assert_eq!(by(Some(12), None, false), "Opened by account 12");
    assert_eq!(by(None, Some(7), false), "Opened with approval");
    assert_eq!(by(None, Some(7), true), "Your link", "she asked for it");
}

#[test]
fn a_validator_reads_what_opens_to_whom_and_until_when() {
    let thing = holding(Vec::new()).thing.unwrap();
    let day = design::day(NOW);
    let note = opening_note(&thing, NOW, None);
    let opens = "Anyone who has the link can read Picnic, with no account.";
    let begins = format!("{opens}\nOpen until {day}\n");
    assert!(note.starts_with(&begins), "{note}");
    assert_eq!(note.lines().count(), 4);
    let leads_home = opening_note(&thing, NOW, Some("harbor"));
    let address = "Their browser connects to the computer harbor runs on, so they can see its internet address.";
    assert!(
        leads_home.lines().any(|line| line == address),
        "{leads_home}"
    );
    assert!(ending_note(&thing).starts_with("The link that shows Picnic to people outside"));
}

fn person(account: u64, name: &str) -> Person {
    Person {
        account,
        name: name.to_owned(),
    }
}

/// Account 7 asked for a link until `until`, and account 9, Ada, is the one who answers.
fn asked(until: u64, was_declined: bool) -> Vote {
    let opens = Identity::AddEphemeralKey {
        key: vec![2; 32],
        place: place("o/pages", "7"),
        rights: Rights::Read,
        until,
        proof: vec![0; 64],
    };
    let ada = vec![person(9, "Ada")];
    let (waits_on, declined) = match was_declined {
        true => (Vec::new(), ada),
        false => (ada, Vec::new()),
    };
    Vote {
        id: format!("{until}"),
        motion: abi::encode(&motion(abi::role::IDENTITY, &opens)),
        voters: Vec::new(),
        from: None,
        request: Some(Request {
            by: person(7, "eddy"),
            note: String::new(),
            waits_on,
            declined,
        }),
        unasked: Vec::new(),
        answered_at: None,
    }
}

fn with(votes: Vec<Vote>, declined: Vec<Vote>) -> Ways {
    Ways {
        votes: votes::Open {
            needed: 1,
            asks: true,
            votes,
            declined,
        },
        ..ways()
    }
}

#[test]
fn what_was_asked_for_shows_while_it_can_open_and_what_was_declined_until_something_follows() {
    let (ahead, gone) = (NOW + DAY_MS, NOW);
    let nothing = holding(Vec::new());
    let shown = |links: &OpenLinks, ways: &Ways| {
        let asks = asks(links, ways);
        let ids: Vec<String> = asks.iter().map(|(_, vote)| vote.id.clone()).collect();
        (ids, waits_for_a_link(&asks))
    };
    let of = |until: u64| vec![until.to_string()];
    let waiting = with(vec![asked(ahead, false), asked(gone, false)], Vec::new());
    assert_eq!(shown(&nothing, &waiting), (of(ahead), true));
    let turned_down = vec![asked(ahead, true), asked(gone, true)];
    let declined = with(Vec::new(), turned_down.clone());
    assert_eq!(shown(&nothing, &declined), (of(ahead), false));
    let opened = holding(vec![listed(1, None)]);
    assert_eq!(shown(&opened, &declined), (Vec::new(), false));
    let asked_again = with(vec![asked(ahead + 1, false)], turned_down);
    assert_eq!(shown(&nothing, &asked_again), (of(ahead + 1), true));
}

#[test]
fn an_ask_says_who_made_it_and_a_press_whom_it_asks_and_where_the_link_is_then() {
    let until = NOW + 7 * DAY_MS;
    let day = design::day(until);
    let vote = asked(until, false);
    let says = |asks: &Asks, reader| asked_for(asks, vote.request.as_ref(), Some(reader), NOW);
    let opens = Asks::Opens { until };
    assert_eq!(
        says(&opens, 7),
        format!("You asked for a link until {day}.")
    );
    assert_eq!(
        says(&opens, 9),
        format!("eddy asked for a link until {day}.")
    );
    assert_eq!(says(&Asks::Ends(&[1]), 9), "eddy asked to end a link.");
    let nobody_asked = asked_for(&opens, None, Some(7), NOW);
    assert_eq!(nobody_asked, format!("Open a link until {day}"));
    let ways = Ways {
        voters: Voters {
            asked: Voices {
                people: vec![person(9, "Ada")],
                votes: 1,
            },
            cast: Voices::default(),
        },
        ..ways()
    };
    assert_eq!(
        comes_of_it(&ways, Some(7)),
        "Ada gets a request in Approvals. You get a notice once it is approved. Open it to copy the link here. Nothing opens before that."
    );
    let tells_nobody = Ways {
        tells: false,
        ..ways
    };
    assert_eq!(
        comes_of_it(&tells_nobody, Some(7)),
        "Ada gets a request in Approvals. Once it is approved, open this window again and copy the link here. Nothing opens before that."
    );
}
