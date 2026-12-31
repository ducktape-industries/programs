//! What a message links outside the network: told as the message is written, edited and deleted, in a
//! conversation that everyone reads.
use super::*;

pub(super) const KEEPS_OUTSIDE: &str = "keeps-outside";
const FILE: &str = "https://www.figma.com/design/AbC/Landing-page";
const SITE: &str = "https://example.org/bread";

fn talk() -> Talk {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.has_a_keeper = true;
    talk
}

fn said(talk: &Talk) -> Vec<outside_trait::Op> {
    let told = told_program(&talk.store, KEEPS_OUTSIDE).into_iter();
    told.map(|payload| outside_trait::mock::told(&payload))
        .collect()
}

/// What was told since the last look: the spot, who linked there, and what.
fn told(talk: &Talk) -> Vec<(Address, u64, Vec<String>)> {
    let said = said(talk).into_iter();
    said.map(|said| match said {
        outside_trait::Op::Links { at, by, links } => (at, by, links),
        other => panic!("conversations tells what a message links: {other:?}"),
    })
    .collect()
}

fn of(seq: u64, by: u64, links: &[&str]) -> (Address, u64, Vec<String>) {
    let links = links.iter().map(|link| (*link).to_owned()).collect();
    (at(GENERAL, Some(seq)), by, links)
}

#[test]
fn what_a_message_links_is_told_as_it_is_written_edited_and_deleted() {
    let mut talk = talk();
    talk.post(&ADA, "m1", &format!("{FILE} and {SITE} and {FILE}"), None);
    assert_eq!(told(&talk), [of(1, 1, &[FILE, SITE])]);
    talk.post(&BO, "m2", &format!("see {SITE}"), Some(1));
    assert_eq!(told(&talk), [of(2, 2, &[SITE])], "an answer is a spot too");

    talk.ok(&BO, react(1, "👍", true));
    assert_eq!(told(&talk), [], "it links what it linked");
    talk.ok(&ADA, edit(1, &format!("only {FILE}")));
    assert_eq!(told(&talk), [of(1, 1, &[FILE])]);
    talk.ok(&ADA, delete(1));
    assert_eq!(told(&talk), [of(1, 1, &[])]);
}

#[test]
fn an_address_behind_other_words_or_in_code_is_told_to_nobody() {
    let mut talk = talk();
    let written = format!("[the bread]({SITE}), `{SITE}`, http://example.org/bread");
    talk.post(&ADA, "m1", &written, None);
    talk.post(&ADA, "m2", &format!("```\n{SITE}\n```"), None);
    assert_eq!(told(&talk), []);
}

#[test]
fn what_two_people_link_between_themselves_is_told_to_nobody() {
    let mut talk = talk();
    let between = talk.open_dm(1, 2);
    talk.ok(&ADA, post(&between, "m1", SITE, None));
    let gone = Op::Delete {
        resource: room(&between),
        seq: 1,
    };
    talk.ok(&ADA, gone);
    assert_eq!(told(&talk), []);
}

fn shown(room_id: &str) -> Op {
    let page = crate::WebPage {
        title: "The bakery".into(),
        description: Some("Bread from six".into()),
        picture: None,
    };
    Op::ShowWebPage {
        resource: room(room_id),
        seq: 1,
        address: SITE.into(),
        page: Some(abi::open::Open::from(page)),
    }
}

fn kept_beside_messages(talk: &Talk) -> usize {
    let pages = &crate::web_pages::WEB_PAGES;
    pages.all(&talk.reads()).unwrap().len()
}

#[test]
fn what_a_page_says_goes_to_its_thing_where_everyone_reads_the_message() {
    let mut talk = talk();
    talk.post(&ADA, "m1", SITE, None);
    told(&talk);
    talk.ok(&ADA, shown(GENERAL));
    let page = outside_trait::Page {
        title: "The bakery".into(),
        about: Some("Bread from six".into()),
        picture: None,
    };
    let shows = outside_trait::Op::Shows {
        address: SITE.into(),
        page: abi::open::Open::from(page),
        by: Some(1),
    };
    assert_eq!(said(&talk), [shows]);
    assert_eq!(kept_beside_messages(&talk), 0);

    let between = talk.open_dm(1, 2);
    talk.ok(&ADA, post(&between, "m2", SITE, None));
    talk.ok(&ADA, shown(&between));
    assert_eq!(said(&talk), []);
    assert_eq!(kept_beside_messages(&talk), 1);
}

#[test]
fn a_message_stands_where_nobody_keeps_what_is_outside() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.post(&ADA, "m1", SITE, None);
    assert_eq!(talk.message(1).seq, 1);
    assert_eq!(told(&talk), []);
}
