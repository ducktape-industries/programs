//! The page of one policy: its facts, whom it names and where each leads, and the items under it as the programs that
//! keep them call them.
use super::*;
use messaging_trait::{Block, Message};
use resource_trait::{Address, Described, Label, Resource, What};
use store::KeyCodec;
use view::accounts::Principal;

pub(super) const READ: &str = "m-read";
pub(super) const KEPT: &str = "m-kept";
pub(super) const ROTA: &str = "channel-18dfc9ee24ae12b0-1792373185647148";

/// The key a program keeps `id` under in the table of that name.
fn keyed(table: &str, id: &str) -> Vec<u8> {
    let mut key = table.as_bytes().to_vec();
    id.to_owned().encode_key(&mut key);
    key
}

pub(super) fn room_key(id: &str) -> Vec<u8> {
    keyed("channel/", id)
}

pub(super) fn message_key(id: &str) -> Vec<u8> {
    keyed("message-id/", id)
}

pub(super) fn conversations_key(agent: u64) -> Vec<u8> {
    [b"conversations/".as_slice(), &agent.to_be_bytes()].concat()
}

fn described(key: &[u8]) -> Result<Option<Described>, Error> {
    let at = Address::of(Resource::new(ROOMS, "room", ROTA));
    let label = |title: &str, path: &str| Label {
        title: title.into(),
        path: vec![path.into()],
    };
    let (seq, label) = match key {
        key if key == room_key(ROTA) => (None, Some(label("rota", ROTA))),
        key if key == conversations_key(9) => (None, Some(label("Ada's talks", "9"))),
        key if key == message_key(READ) => (Some(4), None),
        key if key == message_key(KEPT) => {
            let why = "dm-7-8 is kept to its readers: you are not one";
            return Err(Error::new("unauthorized", why));
        }
        _ => return Ok(None),
    };
    Ok(Some(Described { at, seq, label }))
}

pub(super) fn items_are_kept(cx: &TestAppContext) {
    cx.host()
        .handle::<Query<resource_trait::Asked>>(|asked| match asked {
            resource_trait::Query::Describe {
                what: What::Item { key },
            } => described(&key).map(resource_trait::Reply::Described),
            asked => panic!("{asked:?}"),
        });
    cx.host()
        .handle::<Query<messaging_trait::Asked>>(|asked| match asked {
            messaging_trait::Query::Messages {
                around: Some(seq), ..
            } => {
                let said = Message {
                    seq,
                    blocks: vec![Block::paragraph("The rota is up")],
                    ..Message::by(Principal::Account(7))
                };
                Ok(messaging_trait::Reply::Messages(page(vec![said])))
            }
            asked => panic!("{asked:?}"),
        });
}

fn shows(id: &str) -> TestAppContext {
    let mut cx = opened();
    goes(&mut cx, &format!("policy/{id}"));
    cx
}

#[test]
fn what_follows_an_editors_name_stands_inside_its_link() {
    let cx = shows("32");
    let editor = |key: &str| words(cx.node(&format!("policies/policy/editor/{key}")));
    assert_eq!(editor("account-7"), "Maya,");
    assert_eq!(editor("account-9"), "Ada and");
    assert_eq!(editor("group-4"), "deployers (group)");
}

#[test]
fn on_a_phone_the_editors_are_one_sentence_and_each_name_in_it_opens_its_page() {
    let mut cx = opened();
    on_a_phone(&mut cx);
    goes(&mut cx, "policy/32");
    let named = "policies/policy/editors/named";
    assert_eq!(words(cx.node(named)), "Maya, Ada and deployers (group)");
    for (at, page) in [
        (0, "@acme/people/7"),
        (1, "@acme/people/9"),
        (2, "ownership/group/4"),
    ] {
        cx.simulate_rich_click(named, at);
        let link = format!("duck://testnet-0a1b2c3d/{page}");
        assert_eq!(last_link(&cx), Some(link));
    }
}

#[test]
fn a_message_kept_from_the_reader_says_so_and_the_others_stand() {
    has(&shows("32"), &["The rota is up", "One you can't read"]);
}

#[test]
fn a_policy_that_was_refused_is_read_again_by_a_press() {
    let mut cx = opened();
    cx.host()
        .refuse::<Query<Ownership>>("unavailable", "ownership is restarting");
    goes(&mut cx, "policy/30");
    has(&cx, &["ownership is restarting"]);
    let texts = cx.texts();
    let says_which = texts.iter().filter(|text| *text == "Policy #30").count();
    assert_eq!(says_which, 1, "{texts:?}");
    respond(&cx);
    click(&mut cx, "policies/policy-retry");
    has(&cx, &["rota"]);
}

#[test]
fn a_number_no_policy_has_says_so() {
    has(&shows("99"), &["Policy #99", "No policy has this number."]);
}

#[test]
fn a_switched_policy_sends_its_items_to_the_policy_it_was_switched_to() {
    let mut cx = shows("31");
    has(
        &cx,
        &[
            "old deploy",
            "Retired",
            "Replaced by #30",
            "Its items follow #30 now.",
        ],
    );
    assert!(!cx.has_text("No longer there"), "{:?}", cx.texts());
    goes(&mut cx, "policy/30");
    has(&cx, &["rota"]);
    click(&mut cx, "policies/policy/more");
    has(
        &cx,
        &[
            "rota",
            "Chat channels",
            "No longer there",
            "Chat channels · from #31",
            "Ada's talks",
            "Agents' conversations · from #31",
        ],
    );
    let more = cx.find("policies/policy/more");
    assert!(more.is_none(), "every policy switched into it is read");
    let room = |id: &str| {
        let key = crate::called::hex(&room_key(id));
        format!("policies/policy/item/{ROOMS}/{key}")
    };
    click(&mut cx, &room(ROTA));
    let opened = last_link(&cx).expect("one press opens the room");
    assert!(opened.ends_with(&format!("/rooms/{ROTA}")), "{opened}");
    let gone = cx.interactivity(&room("old-rota"));
    assert_eq!(gone.role, None, "a room that is gone opens nothing");
}

#[test]
fn a_policy_that_names_many_teams_opens_as_soon_as_one_that_names_one() {
    let waited = |teams: u64| {
        let mut cx = opened();
        let named = Writers::Listed((1..=teams).map(Party::Group).collect());
        let shared = own(50, "shared", named);
        cx.host().handle::<Query<Ownership>>(move |asked| {
            Ok(match asked {
                Asks::Policy { id: 50 } => Reply::Policy(Some(shared.clone())),
                Asks::GroupWith {
                    of: WhichGroup::Number(id),
                    ..
                } => Reply::GroupWith(Some(abi::open::Open::of(&Grouped {
                    id,
                    name: format!("team {id}"),
                    manager: Party::Account(7),
                    members: rows(Vec::new()),
                }))),
                asked => answered(asked, "Team", &Writers::Owner),
            })
        });
        goes(&mut cx, "policy/50");
        let last = format!("team {teams} (group)");
        has(&cx, &[&last]);
        cx.reports().len()
    };
    let same = "each team is asked while the others answer";
    assert_eq!(waited(1), waited(8), "{same}");
}

#[test]
fn a_page_of_items_goes_on_where_the_one_before_it_ended() {
    use crate::policy::{cursor, split};
    assert_eq!(split(&cursor(2, b"after")), (2, Some(b"after".to_vec())));
    assert_eq!(split(&cursor(3, &[])), (3, None));
    assert_eq!(split(&[]), (0, None));
}
