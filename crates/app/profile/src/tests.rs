//! profile over a MockHost with a fake ownership role: whose group owns the profile and who writes,
//! the names and kinds an entry takes, the line each blob entry holds its blob on, and the bytes
//! each shape encodes to, pinned so no live shape changes in place.
use ::program::{Blob, BlobId, Env, Error, MockHost, Program, ProgramId, code};

use crate::rules::blob_line;
use crate::*;

mod linked;
mod sentences;
mod words;

const ORTHORY: u64 = 15;
const EDDY: u64 = 18;
const TECH: u64 = 21;
const OWNERS_GROUP: u64 = 1;
const LOGO_BLOB: BlobId = BlobId::Sha256([1; 32]);
const OTHER_LOGO: BlobId = BlobId::Sha256([2; 32]);

fn env() -> Env {
    Env {
        height: 9,
        ..MockHost::env(PROGRAM)
    }
}

fn host() -> MockHost {
    host_of(None)
}

fn host_of(network_owners: Option<u64>) -> MockHost {
    let host = MockHost::default();
    host.borrow_mut().siblings.insert(
        MockHost::role(abi::role::OWNERSHIP),
        Box::new(move |_: Env, request: &[u8]| {
            let reply = match abi::decode::<ownership_contract::Query>(request).unwrap() {
                ownership_contract::Query::Owners => {
                    ownership_contract::Reply::Owners(network_owners)
                }
                ownership_contract::Query::InGroup { group, account } => {
                    let listed = [ORTHORY, EDDY].contains(&account);
                    ownership_contract::Reply::InGroup(group == OWNERS_GROUP && listed)
                }
                other => {
                    panic!("profile asks ownership only Owners and InGroup, not {other:?}")
                }
            };
            Ok(abi::encode(&reply))
        }),
    );
    for id in [LOGO_BLOB, OTHER_LOGO] {
        let blob = Blob {
            kind: "part".into(),
            body: vec![1],
        };
        host.borrow_mut().blobs.insert(id, blob);
    }
    host
}

fn send(host: &MockHost, account: u64, op: Op) -> Result<(), Error> {
    let env = env().signed(format!("key-{account}").into_bytes(), Some(account));
    host.attempt(|| Profile::execute(&host.exec(env), op))
}

fn set(host: &MockHost, account: u64, name: &str, value: Value) -> Result<(), Error> {
    let op = Op::Set {
        name: name.into(),
        value,
    };
    send(host, account, op)
}

fn clear(host: &MockHost, account: u64, name: &str) -> Result<(), Error> {
    send(host, account, Op::Clear { name: name.into() })
}

fn ask(host: &MockHost, query: Query) -> Reply {
    Profile::query(&host.query(env()), query).unwrap()
}

fn entries(host: &MockHost, names: &[&str]) -> Vec<(String, Option<Entry>)> {
    let names = names.iter().map(|name| name.to_string()).collect();
    match ask(host, Query::Entries { names }) {
        Reply::Entries(entries) => entries,
        other => panic!("Entries answered {other:?}"),
    }
}

fn names_page(host: &MockHost, after: Option<Vec<u8>>) -> PageResponse<String> {
    let page = PageRequest {
        after,
        limit: Some(1),
    };
    match ask(host, Query::Names { page }) {
        Reply::Names(page) => page,
        other => panic!("Names answered {other:?}"),
    }
}

fn text(text: &str) -> Value {
    Value::Text(text.into())
}

fn image(id: BlobId) -> Value {
    Value::Blob {
        id,
        media: "image/png".into(),
    }
}

fn line_key(name: &str) -> (ProgramId, Vec<u8>) {
    (PROGRAM.into(), blob_line(name))
}

fn line_holds(host: &MockHost, name: &str) -> Option<BlobId> {
    host.borrow().lines.get(&line_key(name)).copied()
}

fn string(text: &str) -> Vec<u8> {
    let len = u32::try_from(text.len()).unwrap().to_le_bytes();
    [&len[..], text.as_bytes()].concat()
}

#[test]
fn no_one_writes_the_profile_before_the_vote_names_its_owners() {
    let host = host();
    let refusal = set(&host, ORTHORY, "bio", text("A pond of ducks")).unwrap_err();
    assert_eq!(refusal.code, code::UNAUTHORIZED);
    assert!(
        refusal.message.contains("NameOwners"),
        "{}",
        refusal.message
    );
    assert_eq!(entries(&host, &["bio"]), [("bio".to_owned(), None)]);
}

#[test]
fn the_networks_owners_write_a_profile_no_one_was_named_for() {
    let host = host_of(Some(OWNERS_GROUP));
    assert_eq!(ask(&host, Query::Owners), Reply::Owners(Some(OWNERS_GROUP)));
    set(&host, EDDY, "bio", text("A pond of ducks")).unwrap();
    let refusal = set(&host, TECH, "bio", text("A pond")).unwrap_err();
    assert_eq!(refusal.code, code::UNAUTHORIZED);
}

#[test]
fn the_group_the_vote_named_here_before_writes_until_it_names_the_networks_owners() {
    let host = host();
    crate::state::OWNERS.put(&host.exec(env()), &OWNERS_GROUP);
    assert_eq!(ask(&host, Query::Owners), Reply::Owners(Some(OWNERS_GROUP)));
    set(&host, EDDY, "bio", text("A pond of ducks")).unwrap();
    let refusal = set(&host, TECH, "bio", text("A pond")).unwrap_err();
    assert_eq!(refusal.code, code::UNAUTHORIZED);

    let host = host_of(Some(OWNERS_GROUP));
    crate::state::OWNERS.put(&host.exec(env()), &(OWNERS_GROUP + 1));
    assert_eq!(ask(&host, Query::Owners), Reply::Owners(Some(OWNERS_GROUP)));
}

#[test]
fn a_member_of_the_owners_sets_and_clears_an_entry_and_no_one_else_does() {
    let host = host_of(Some(OWNERS_GROUP));
    let refusal = set(&host, TECH, "bio", text("A pond")).unwrap_err();
    assert_eq!(refusal.code, code::UNAUTHORIZED);
    set(&host, EDDY, "bio", text("A pond of ducks")).unwrap();
    let set_by_eddy = Entry {
        value: text("A pond of ducks"),
        set_by: EDDY,
        height: 9,
    };
    assert_eq!(
        entries(&host, &["bio"]),
        [("bio".to_owned(), Some(set_by_eddy))]
    );
    assert_eq!(
        clear(&host, TECH, "bio").unwrap_err().code,
        code::UNAUTHORIZED
    );
    clear(&host, ORTHORY, "bio").unwrap();
    assert_eq!(entries(&host, &["bio"]), [("bio".to_owned(), None)]);
    clear(&host, ORTHORY, "bio").unwrap();
}

#[test]
fn an_entry_set_to_what_already_stands_writes_nothing() {
    let host = host_of(Some(OWNERS_GROUP));
    set(&host, ORTHORY, "bio", text("A pond of ducks")).unwrap();
    set(&host, EDDY, "bio", text("A pond of ducks")).unwrap();
    let set_by_orthory = Entry {
        value: text("A pond of ducks"),
        set_by: ORTHORY,
        height: 9,
    };
    assert_eq!(
        entries(&host, &["bio"]),
        [("bio".to_owned(), Some(set_by_orthory))]
    );
}

#[test]
fn the_page_that_opens_links_is_an_https_address_a_link_can_go_on_from() {
    let host = host_of(Some(OWNERS_GROUP));
    for page in [
        "http://a.example",
        "https://",
        "https://a.example/#",
        "https://a.example/?at=1",
        "https://a. example",
        "a.example",
        "",
    ] {
        let refused = set(&host, EDDY, LINKS, text(page)).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT, "{page}");
    }
    set(&host, EDDY, LINKS, text("https://a.example/open")).unwrap();
    set(&host, EDDY, LINKS, text("https://link.example")).unwrap();
}

#[test]
fn an_owner_names_where_people_get_ducktape_and_nothing_a_shell_would_run_stands_there() {
    let host = host_of(Some(OWNERS_GROUP));
    for site in [
        "http://ducktape.example.org",
        "https://ducktape.example.org/",
        "https://ducktape.example.org; id",
        "",
    ] {
        let refused = set(&host, EDDY, PUBLISHER, text(site)).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT, "{site}");
    }
    let site = text("https://ducktape.example.org");
    let refused = set(&host, TECH, PUBLISHER, site.clone()).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    set(&host, EDDY, PUBLISHER, site.clone()).unwrap();
    let named = entries(&host, &[PUBLISHER]).remove(0).1;
    assert_eq!(named.map(|entry| entry.value), Some(site));
    clear(&host, EDDY, PUBLISHER).unwrap();
    assert_eq!(entries(&host, &[PUBLISHER]), [(PUBLISHER.to_owned(), None)]);
}

#[test]
fn whoever_signs_reads_where_people_will_get_ducktape() {
    let set = describe(&Op::Set {
        name: PUBLISHER.into(),
        value: text("https://ducktape.example.org"),
    });
    assert_eq!(set.title, "Say where people here get Ducktape");
    let says = |label: &str, text: &str| describe::field(label, describe::Value::text(text));
    let site = says("site", "https://ducktape.example.org");
    let script = "the script at https://ducktape.example.org/join";
    let runs = says("what a computer added here runs", script);
    assert_eq!(set.fields, [site, runs]);
    let cleared = describe(&Op::Clear {
        name: PUBLISHER.into(),
    });
    let ours = "Have people here get Ducktape from https://ducktape.industries";
    assert_eq!(cleared.title, ours);
}

#[test]
fn a_name_the_profile_does_not_take_and_a_value_of_another_kind_are_refused() {
    let host = host_of(Some(OWNERS_GROUP));
    for name in ["Logo", "logo ", "banner", ""] {
        let set_refused = set(&host, EDDY, name, image(LOGO_BLOB)).unwrap_err();
        assert_eq!(set_refused.code, code::INVALID_INPUT);
        let clear_refused = clear(&host, EDDY, name).unwrap_err();
        assert_eq!(clear_refused.code, code::INVALID_INPUT);
    }
    let text_logo = set(&host, EDDY, "logo", text("a logo")).unwrap_err();
    assert_eq!(text_logo.code, code::INVALID_INPUT);
    let image_bio = set(&host, EDDY, "bio", image(LOGO_BLOB)).unwrap_err();
    assert_eq!(image_bio.code, code::INVALID_INPUT);
    let not_an_image = Value::Blob {
        id: LOGO_BLOB,
        media: "text/plain".into(),
    };
    let refused = set(&host, EDDY, "logo", not_an_image).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert_eq!(
        entries(&host, &["logo", "bio"]),
        [("logo".to_owned(), None), ("bio".to_owned(), None)]
    );
    assert!(host.borrow().lines.is_empty());
}

#[test]
fn a_logo_is_held_on_its_own_line_replaced_in_place_and_let_go_alone_when_cleared() {
    let host = host_of(Some(OWNERS_GROUP));
    set(&host, EDDY, "logo", image(LOGO_BLOB)).unwrap();
    assert_eq!(line_holds(&host, "logo"), Some(LOGO_BLOB));
    set(&host, EDDY, "logo", image(OTHER_LOGO)).unwrap();
    assert_eq!(line_holds(&host, "logo"), Some(OTHER_LOGO));
    host.borrow_mut()
        .lines
        .insert(line_key("logo-dark"), LOGO_BLOB);
    clear(&host, EDDY, "logo").unwrap();
    assert_eq!(line_holds(&host, "logo"), None);
    assert_eq!(line_holds(&host, "logo-dark"), Some(LOGO_BLOB));
    assert_eq!(entries(&host, &["logo"]), [("logo".to_owned(), None)]);
}

#[test]
fn a_logo_no_linked_network_could_ask_for_is_refused_and_writes_nothing() {
    let host = host_of(Some(OWNERS_GROUP));
    let sha1 = BlobId::Sha1([9; 20]);
    let blob = Blob {
        kind: "part".into(),
        body: vec![1],
    };
    host.borrow_mut().blobs.insert(sha1, blob);
    let refusal = set(&host, EDDY, "logo", image(sha1)).unwrap_err();
    assert_eq!(refusal.code, code::INVALID_INPUT);
    assert!(refusal.message.contains("sha256"), "{}", refusal.message);
    assert_eq!(entries(&host, &["logo"]), [("logo".to_owned(), None)]);
}

#[test]
fn a_logo_larger_than_linked_networks_keep_is_refused_and_writes_nothing() {
    let host = host_of(Some(OWNERS_GROUP));
    let largest = usize::try_from(LARGEST_LOGO).unwrap();
    let held = |byte: u8, len: usize| {
        let id = BlobId::Sha256([byte; 32]);
        let blob = Blob {
            kind: "part".into(),
            body: vec![1; len],
        };
        host.borrow_mut().blobs.insert(id, blob);
        id
    };
    let (fits, larger) = (held(8, largest), held(9, largest + 1));
    let refusal = set(&host, EDDY, "logo", image(larger)).unwrap_err();
    assert_eq!(refusal.code, code::INVALID_INPUT);
    assert_eq!(entries(&host, &["logo"]), [("logo".to_owned(), None)]);
    set(&host, EDDY, "logo", image(fits)).unwrap();
}

#[test]
fn a_blob_the_network_does_not_hold_is_refused_and_writes_nothing() {
    let host = host_of(Some(OWNERS_GROUP));
    let unheld = BlobId::Sha256([9; 32]);
    let refusal = set(&host, EDDY, "logo", image(unheld)).unwrap_err();
    assert_eq!(refusal.code, code::NOT_FOUND);
    assert_eq!(entries(&host, &["logo"]), [("logo".to_owned(), None)]);
}

#[test]
fn entries_answer_in_the_order_asked_with_null_for_unset_and_unknown_names() {
    let host = host_of(Some(OWNERS_GROUP));
    set(&host, ORTHORY, "logo", image(LOGO_BLOB)).unwrap();
    let answered = entries(&host, &["banner", "logo", "bio", "logo"]);
    let names: Vec<&str> = answered.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["banner", "logo", "bio", "logo"]);
    let held: Vec<bool> = answered.iter().map(|(_, entry)| entry.is_some()).collect();
    assert_eq!(held, [false, true, false, true]);
}

#[test]
fn names_page_the_entries_that_hold_a_value_in_name_order() {
    let host = host_of(Some(OWNERS_GROUP));
    set(&host, EDDY, "logo", image(LOGO_BLOB)).unwrap();
    set(&host, EDDY, "bio", text("A pond of ducks")).unwrap();
    let first = names_page(&host, None);
    assert_eq!(first.items, ["bio"]);
    let second = names_page(&host, first.next);
    assert_eq!(second.items, ["logo"]);
    assert_eq!(second.next, None);
}

#[test]
fn kinds_answer_the_name_table() {
    let host = host();
    let table = vec![
        (
            "logo".to_owned(),
            Kind::Blob {
                media: "image/".to_owned(),
            },
        ),
        ("bio".to_owned(), Kind::Text),
        ("reports".to_owned(), Kind::Text),
        ("links".to_owned(), Kind::Text),
        ("publisher".to_owned(), Kind::Text),
    ];
    assert_eq!(ask(&host, Query::Kinds), Reply::Kinds(table));
}

#[test]
fn no_blob_line_is_a_prefix_of_another() {
    let mut names: Vec<&str> = kinds().iter().map(|(name, _)| *name).collect();
    names.push("logo-dark");
    for one in &names {
        for other in &names {
            let distinct = one != other;
            let nested = blob_line(other).starts_with(&blob_line(one));
            assert!(
                !(distinct && nested),
                "{one}'s line is a prefix of {other}'s"
            );
        }
    }
}

#[test]
fn each_shape_encodes_to_its_pinned_bytes() {
    let hi = [&[0u8][..], &string("hi")[..]].concat();
    assert_eq!(abi::encode(&text("hi")), hi);
    let png = Value::Blob {
        id: BlobId::Sha256([7; 32]),
        media: "image/png".into(),
    };
    let png_bytes = [&[1u8, 0][..], &[7u8; 32][..], &string("image/png")[..]].concat();
    assert_eq!(abi::encode(&png), png_bytes);
    assert_eq!(abi::encode(&Kind::Text), [0u8]);
    let image_kind = Kind::Blob {
        media: "image/".into(),
    };
    let image_kind_bytes = [&[1u8][..], &string("image/")[..]].concat();
    assert_eq!(abi::encode(&image_kind), image_kind_bytes);
    let entry = Entry {
        value: text("hi"),
        set_by: EDDY,
        height: 9,
    };
    let entry_bytes = [&hi[..], &EDDY.to_le_bytes()[..], &9u64.to_le_bytes()[..]].concat();
    assert_eq!(abi::encode(&entry), entry_bytes);

    let set_bio = Op::Set {
        name: "bio".into(),
        value: text("hi"),
    };
    let set_bio_bytes = [&[1u8][..], &string("bio")[..], &hi[..]].concat();
    assert_eq!(abi::encode(&set_bio), set_bio_bytes);
    let clear_bio = Op::Clear { name: "bio".into() };
    let clear_bio_bytes = [&[2u8][..], &string("bio")[..]].concat();
    assert_eq!(abi::encode(&clear_bio), clear_bio_bytes);

    let asked = Query::Entries {
        names: vec!["bio".into()],
    };
    let asked_bytes = [&[0u8][..], &1u32.to_le_bytes()[..], &string("bio")[..]].concat();
    assert_eq!(abi::encode(&asked), asked_bytes);
    let page = || PageRequest {
        after: None,
        limit: Some(20),
    };
    let names_bytes = [&[1u8][..], &abi::encode(&page())[..]].concat();
    assert_eq!(abi::encode(&Query::Names { page: page() }), names_bytes);
    assert_eq!(abi::encode(&Query::Owners), [2u8]);
    assert_eq!(abi::encode(&Query::Kinds), [3u8]);

    let answered = Reply::Entries(vec![("bio".into(), Some(entry)), ("logo".into(), None)]);
    let answered_bytes = [
        &[0u8][..],
        &2u32.to_le_bytes()[..],
        &string("bio")[..],
        &[1u8][..],
        &entry_bytes[..],
        &string("logo")[..],
        &[0u8][..],
    ]
    .concat();
    assert_eq!(abi::encode(&answered), answered_bytes);
    let listed = || PageResponse {
        height: 9,
        items: vec!["bio".to_owned()],
        next: None,
    };
    let listed_bytes = [&[1u8][..], &abi::encode(&listed())[..]].concat();
    assert_eq!(abi::encode(&Reply::Names(listed())), listed_bytes);
    let owners_bytes = [&[2u8][..], &[1u8][..], &1u64.to_le_bytes()[..]].concat();
    assert_eq!(abi::encode(&Reply::Owners(Some(1))), owners_bytes);
    let kinds_answered = Reply::Kinds(vec![("bio".into(), Kind::Text)]);
    let kinds_bytes = [
        &[3u8][..],
        &1u32.to_le_bytes()[..],
        &string("bio")[..],
        &[0u8][..],
    ]
    .concat();
    assert_eq!(abi::encode(&kinds_answered), kinds_bytes);

    let link = 3u64.to_le_bytes();
    let exchange = Op::Exchange { after: Some(3) };
    let exchange_bytes = [&[3u8, 1][..], &link[..]].concat();
    assert_eq!(abi::encode(&exchange), exchange_bytes);
    let linked = Op::Linked { link: Some(3) };
    let linked_bytes = [&[6u8, 1][..], &link[..]].concat();
    assert_eq!(abi::encode(&linked), linked_bytes);
    let logos = Query::LinkedLogos { links: vec![3] };
    let logos_bytes = [&[4u8][..], &1u32.to_le_bytes()[..], &link[..]].concat();
    assert_eq!(abi::encode(&logos), logos_bytes);
    let picture = Picture {
        blob: BlobId::Sha256([7; 32]),
        len: 5,
        media: "image/png".into(),
    };
    let picture_bytes = [
        &[0u8][..],
        &[7u8; 32][..],
        &5u64.to_le_bytes()[..],
        &string("image/png")[..],
    ]
    .concat();
    let linked = LinkedLogo {
        revision: 2,
        told: Some(picture),
        bytes: Bytes::Failed { why: "hi".into() },
        shown: None,
    };
    let linked_bytes = [
        &2u64.to_le_bytes()[..],
        &[1u8][..],
        &picture_bytes[..],
        &[2u8][..],
        &string("hi")[..],
        &[0u8][..],
    ]
    .concat();
    assert_eq!(abi::encode(&linked), linked_bytes);
    let linked_answered = Reply::LinkedLogos(vec![(3, Some(linked))]);
    let linked_answered_bytes = [
        &[4u8][..],
        &1u32.to_le_bytes()[..],
        &link[..],
        &[1u8][..],
        &linked_bytes[..],
    ]
    .concat();
    assert_eq!(abi::encode(&linked_answered), linked_answered_bytes);

    let wording = Wording {
        of: "view".into(),
        name: "save".into(),
        english: "Save".into(),
        line: "保存".into(),
    };
    let wording_bytes = ["view", "save", "Save", "保存"].map(string).concat();
    assert_eq!(abi::encode(&wording), wording_bytes);
    let say = Op::Say {
        language: "ja".into(),
        lines: vec![wording],
    };
    let say_bytes = [
        &[7u8][..],
        &string("ja")[..],
        &1u32.to_le_bytes()[..],
        &wording_bytes[..],
    ]
    .concat();
    assert_eq!(abi::encode(&say), say_bytes);
    let one = |text: &str| [&1u32.to_le_bytes()[..], &string(text)[..]].concat();
    let asked = Query::Spoken {
        languages: vec!["ja".into()],
        own: vec!["ko".into()],
        of: vec!["view".into()],
    };
    let asked_bytes = [&[5u8][..], &one("ja")[..], &one("ko")[..], &one("view")[..]].concat();
    assert_eq!(abi::encode(&asked), asked_bytes);
    let numbers = Numbers {
        plurals: "".into(),
        between: ",".into(),
        zero: "0".into(),
        last: 3,
        others: 3,
        least: 1,
    };
    let spoken = Reply::Spoken(Spoken {
        language: "ja".into(),
        numbers: Some(numbers),
        worded: vec![("view".into(), 4)],
    });
    let spoken_bytes = [
        &[5u8][..],
        &string("ja")[..],
        &[1u8][..],
        &["", ",", "0"].map(string).concat()[..],
        &[3u8, 3, 1][..],
        &one("view")[..],
        &4u64.to_le_bytes()[..],
    ]
    .concat();
    assert_eq!(abi::encode(&spoken), spoken_bytes);
    let asked = Query::Sentences {
        program: "tally".into(),
        of: Some("view".into()),
        language: "ja".into(),
        page: page(),
    };
    let asked_bytes = [
        &[9u8][..],
        &string("tally")[..],
        &[1u8][..],
        &["view", "ja"].map(string).concat()[..],
        &abi::encode(&page())[..],
    ]
    .concat();
    assert_eq!(abi::encode(&asked), asked_bytes);
    let sentence = Sentence {
        of: "view".into(),
        name: "save".into(),
        english: "Save".into(),
        line: Some("保存".into()),
        brought: false,
        closed: true,
    };
    let sentence_bytes = [
        &["view", "save", "Save"].map(string).concat()[..],
        &[1u8][..],
        &string("保存")[..],
        &[0u8, 1][..],
    ]
    .concat();
    assert_eq!(abi::encode(&sentence), sentence_bytes);
}

#[test]
fn the_profile_states_it_fills_its_own_role_and_the_linked_networks_one_which_it_takes_from_all() {
    let linked = <profile_protocol::Op as protocol::Protocol>::ROLE;
    let stated = ::program::requires::of::<Profile>();
    assert_eq!(stated.fills, [linked, ROLE]);
    let every_link = ::program::requires::StatedEveryLink {
        role: linked.to_owned(),
        told: vec![6],
    };
    assert_eq!(stated.every_link, [every_link]);
}

#[test]
fn the_networks_screens_read_and_change_it_by_the_trait_as_its_own_ops_do() {
    use profile_trait::{Op as Asked, Query as Question, Reply as Answer};
    let host = host_of(Some(OWNERS_GROUP));
    let sends = |account: u64, op: Asked| {
        let env = env().signed(b"key".to_vec(), Some(account));
        host.attempt(|| profile_trait::take::<Profile>(&host.exec(env), op))
    };
    let answer = |question| {
        let ctx = host.query(env());
        profile_trait::answer::<Profile>(&ctx, question).unwrap()
    };
    let bio = || {
        let names = vec!["bio".to_owned(), "logo".to_owned()];
        answer(Question::Entries { names })
    };
    let set = || Asked::Set {
        name: "bio".into(),
        value: text("The boatyard"),
    };
    let refused = sends(TECH, set()).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    sends(ORTHORY, set()).unwrap();
    assert_eq!(
        bio(),
        Answer::Entries(vec![Some(text("The boatyard")), None])
    );
    assert_eq!(answer(Question::Owners), Answer::Owners(Some(OWNERS_GROUP)));
    let clear = Asked::Clear { name: "bio".into() };
    sends(ORTHORY, clear).unwrap();
    assert_eq!(bio(), Answer::Entries(vec![None, None]));

    let sealed = ::program::within::Sealed::of::<Asked>(&set()).bytes();
    let own = Op::Set {
        name: "bio".into(),
        value: text("The boatyard"),
    };
    assert_eq!(
        crate::describe_by_trait(&sealed),
        Some(crate::describe(&own))
    );
}
