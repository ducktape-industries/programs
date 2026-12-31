//! Who can edit a room and a message (`policies.rs`): the row and sheets say what ownership
//! records, the owner relinks and transfers from them, and what the reader may do follows the
//! item's policy once read, the rule from before policies until then and for an item with none.
use super::*;
use identity::Reference;
use ownership_role::{Contract as Ownership, Letting, Op as Owned, Party, Writers};

fn details(cx: &mut TestAppContext, view: &Entity<Chat>) {
    cx.update(view, |chat, _, cx| chat.toggle_details(cx));
    cx.run_until_parked();
}

fn general() -> Vec<u8> {
    chat::owned_key("general")
}

#[test]
fn the_room_policy_opens_over_floating_details_and_stays_open_when_they_dock() {
    let (mut cx, _view) = opened();
    let only = a_policy(4, 7, "Close", Writers::Owner);
    owned(&cx, general(), 7, only.clone(), vec![only]);
    cx.simulate_resize(560., 800.);
    cx.simulate_click("chat-room-details");
    cx.run_until_parked();
    cx.simulate_click("chat-room-policy");
    cx.run_until_parked();
    assert_eq!(cx.node("chat-side-over").children().len(), 2);
    assert!(
        keys_in(&cx, "chat-side-over")
            .iter()
            .any(|key| key == "chat-room-policy/transfer")
    );
    cx.simulate_resize(900., 800.);
    assert_eq!(cx.node("chat-side-over").children().len(), 1);
    assert!(cx.find("chat-room-policy/transfer").is_some());
    cx.simulate_resize(560., 800.);
    cx.simulate_dismiss("chat-room-policy/sheet");
    assert!(cx.find("chat-room-policy/sheet").is_none());
    assert!(cx.find("chat-room-policy").is_some());
    cx.simulate_dismiss("chat-side-over");
    assert!(cx.find("chat-details-pane").is_none());
}

#[test]
fn the_details_say_who_can_edit_the_room_and_its_owner_relinks_it() {
    let (mut cx, view) = opened();
    let team = a_policy(3, 7, "Team", Writers::Listed(vec![Party::Account(10)]));
    let mine = vec![
        a_policy(1, 7, "Open", Writers::Anyone),
        team.clone(),
        a_policy(4, 7, "Close", Writers::Owner),
    ];
    owned(&cx, general(), 7, team, mine);
    details(&mut cx, &view);
    assert!(cx.has_text("You and ada"), "{:?}", cx.texts());
    cx.simulate_click("chat-room-policy");
    cx.run_until_parked();
    assert!(cx.find("chat-room-policy/sheet").is_some());
    cx.simulate_click("chat-room-policy/relink");
    cx.run_until_parked();
    assert!(cx.has_text("In use · You and ada"), "{:?}", cx.texts());
    cx.simulate_click("chat-room-policy/relink/4");
    cx.run_until_parked();
    let sent = cx.host().requests::<Submit<Ownership>>();
    assert!(
        matches!(sent.as_slice(), [Owned::LetWrite { program, key, to: Letting::Whole(Writers::Owner), like: Some(4), .. }] if program == chat::PROGRAM && *key == general()),
        "{sent:?}"
    );
    assert!(
        cx.find("chat-room-policy/sheet").is_none(),
        "the landed relink closes it"
    );
}

#[test]
fn the_owner_transfers_a_room_after_a_confirm_that_names_the_new_owner() {
    let (mut cx, view) = opened();
    let only = a_policy(4, 7, "Close", Writers::Owner);
    owned(&cx, general(), 7, only.clone(), vec![only]);
    details(&mut cx, &view);
    cx.simulate_click("chat-room-policy");
    cx.run_until_parked();
    cx.simulate_click("chat-room-policy/transfer");
    cx.run_until_parked();
    cx.simulate_input("chat-room-policy/transfer/person", "#10");
    cx.simulate_click("chat-room-policy/find/submit");
    cx.run_until_parked();
    let confirm = "ada becomes the owner of #General. You can't take it back: only ada can give it \
                   back to you.";
    assert!(cx.has_text(confirm), "{:?}", cx.texts());
    assert!(
        cx.host().requests::<Submit<Ownership>>().is_empty(),
        "nothing sent before the confirm"
    );
    cx.simulate_click("chat-room-policy/transfer/submit");
    cx.run_until_parked();
    let sent = cx.host().requests::<Submit<Ownership>>();
    assert!(
        matches!(
            sent.as_slice(),
            [Owned::Transfer {
                to: Party::Account(10),
                ..
            }]
        ),
        "{sent:?}"
    );
}

#[test]
fn a_revoked_writer_on_a_rooms_policy_reads_as_revoked() {
    let (mut cx, view) = opened();
    let team = a_policy(3, 7, "Team", Writers::Listed(vec![Party::Account(11)]));
    owned(&cx, general(), 7, team.clone(), vec![team]);
    details(&mut cx, &view);
    assert!(cx.has_text("You and gone (revoked)"), "{:?}", cx.texts());
    cx.simulate_click("chat-room-policy");
    cx.run_until_parked();
    cx.simulate_click("chat-room-policy/relink");
    cx.run_until_parked();
    assert!(
        cx.has_text("In use · You and gone (revoked)"),
        "{:?}",
        cx.texts()
    );
}

const REFUSED: &str = "That didn’t go through: not yours";

fn refuse_what_waits(cx: &mut TestAppContext) {
    let host = cx.host();
    host.refuse::<Submit<Ownership>>("refused", "not yours");
    host.answer_held::<Submit<Ownership>>();
    cx.run_until_parked();
}

fn enter(cx: &mut TestAppContext, view: &Entity<Chat>, room: &str) {
    cx.update(view, |chat, _, cx| chat.open(room.into(), cx));
    cx.run_until_parked();
    details(cx, view);
}

fn transferring(cx: &mut TestAppContext) {
    for press in ["chat-room-policy", "chat-room-policy/transfer"] {
        cx.simulate_click(press);
        cx.run_until_parked();
    }
}

#[test]
fn a_relink_refused_after_the_reader_left_is_said_on_the_room_it_was_for() {
    let (mut cx, view) = opened();
    let team = a_policy(3, 7, "Team", Writers::Listed(vec![Party::Account(10)]));
    let close = a_policy(4, 7, "Close", Writers::Owner);
    owned(&cx, general(), 7, team.clone(), vec![team, close]);
    details(&mut cx, &view);
    cx.host().never::<Submit<Ownership>>();
    for press in [
        "chat-room-policy",
        "chat-room-policy/relink",
        "chat-room-policy/relink/4",
    ] {
        cx.simulate_click(press);
        cx.run_until_parked();
    }
    enter(&mut cx, &view, "forge:web:3");
    refuse_what_waits(&mut cx);
    assert!(cx.find("chat-room-policy").is_some(), "{:?}", cx.texts());
    assert!(!cx.has_text(REFUSED), "another room's refusal");
    enter(&mut cx, &view, "general");
    assert!(cx.has_text(REFUSED), "{:?}", cx.texts());
}

#[test]
fn a_transfer_refused_after_its_sheet_closed_is_said_on_the_row() {
    let (mut cx, view) = opened();
    let only = a_policy(4, 7, "Close", Writers::Owner);
    owned(&cx, general(), 7, only.clone(), vec![only]);
    details(&mut cx, &view);
    transferring(&mut cx);
    cx.simulate_input("chat-room-policy/transfer/person", "#10");
    cx.host().never::<Submit<Ownership>>();
    for press in [
        "chat-room-policy/find/submit",
        "chat-room-policy/transfer/submit",
        "chat-room-policy/transfer/cancel",
    ] {
        cx.simulate_click(press);
        cx.run_until_parked();
    }
    assert!(cx.find("chat-room-policy/sheet").is_none());
    refuse_what_waits(&mut cx);
    assert!(cx.has_text(REFUSED), "{:?}", cx.texts());
}

#[test]
fn a_person_looked_up_in_a_cancelled_transfer_fills_no_later_one() {
    let (mut cx, view) = opened();
    let only = a_policy(4, 7, "Close", Writers::Owner);
    owned(&cx, general(), 7, only.clone(), vec![only]);
    details(&mut cx, &view);
    transferring(&mut cx);
    cx.simulate_input("chat-room-policy/transfer/person", "#10");
    let accounts = roster();
    let lookups_wait = move |query: identity::Query| match query {
        identity::Query::Who { are } if are == [Reference::Account(10)] => None,
        query => Some(known(&accounts, query)),
    };
    cx.host()
        .handle_or_hold::<Ask<identity::Identity>>(lookups_wait);
    for press in [
        "chat-room-policy/find/submit",
        "chat-room-policy/find/cancel",
    ] {
        cx.simulate_click(press);
        cx.run_until_parked();
    }
    transferring(&mut cx);
    knowing(&cx, roster());
    cx.host().answer_held::<Ask<identity::Identity>>();
    cx.run_until_parked();
    assert!(
        cx.find("chat-room-policy/transfer/person").is_some(),
        "the new sheet still asks who: {:?}",
        cx.texts()
    );
}

#[test]
fn a_transfer_is_made_by_the_keys_and_by_ear() {
    let (mut cx, view) = opened();
    let only = a_policy(4, 7, "Close", Writers::Owner);
    owned(&cx, general(), 7, only.clone(), vec![only]);
    details(&mut cx, &view);
    let hears = |cx: &TestAppContext, words: &str| cx.heard().iter().any(|said| said == words);
    let now = "Only you";
    assert!(cx.has_text(now), "{:?}", cx.texts());
    assert!(!hears(&cx, now), "a row that is only read says nothing");
    transferring(&mut cx);
    let asks = "chat-room-policy/transfer/person";
    let held = cx.focused().and_then(view::wire::Node::identity);
    assert_eq!(held, cx.node(asks).identity());
    cx.simulate_input(asks, "#10");
    cx.simulate_submit(asks);
    cx.run_until_parked();
    let question = "ada becomes the owner of #General. You can't take it back: only ada can give \
                    it back to you.";
    assert!(hears(&cx, question), "{:?}", cx.heard());
    let submit = "chat-room-policy/transfer/submit";
    let named = cx.interactivity(submit).aria.label.clone();
    assert_eq!(named.as_deref(), Some("Transfer to ada"));
    cx.host()
        .refuse::<Submit<Ownership>>("refused", "not yours");
    cx.simulate_click(submit);
    cx.run_until_parked();
    assert!(hears(&cx, REFUSED), "{:?}", cx.heard());
    owned(
        &cx,
        general(),
        7,
        a_policy(4, 7, "Close", Writers::Owner),
        vec![],
    );
    cx.simulate_click(submit);
    cx.run_until_parked();
    assert!(cx.find("chat-room-policy/sheet").is_none());
    assert!(hears(&cx, now), "{:?}", cx.heard());
}
