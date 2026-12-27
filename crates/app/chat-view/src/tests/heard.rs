//! What a person who does not see chat hears of it: a room's row as one line, what came of an act, a
//! search or a typed name, and where the keys go as a pane opens and closes.
use super::*;
use view::methods::Submitted;
use view::wire::Node;

pub(super) fn told(cx: &TestAppContext) -> Vec<String> {
    told_in(cx.root())
}

fn told_in(node: &Node) -> Vec<String> {
    fn collect(node: &Node, said: &mut Vec<String>) {
        let live = node.interactivity().filter(|node| node.aria.live.is_some());
        said.extend(live.and_then(|node| node.aria.label.as_ref().map(ToString::to_string)));
        for child in node.children() {
            collect(child, said);
        }
    }
    let mut said = Vec::new();
    collect(node, &mut said);
    said
}

fn label(cx: &TestAppContext, node: &str) -> String {
    let label = cx.interactivity(node).aria.label.as_ref();
    label.expect("the row has a name").to_string()
}

fn has_keys(cx: &TestAppContext, node: &str) -> bool {
    cx.focused().and_then(|node| node.key()) == Some(node)
}

#[test]
fn a_rooms_row_says_its_unread_and_who_may_write_beside_its_name() {
    let (mut cx, view) = opened();
    home(&mut cx, &view);
    cx.update(&view, |chat, _, cx| {
        let info = channel("general", "General", 3);
        assert_eq!(crate::heard::row(chat, &info, "General".into()), "General");
        let mut closed = channel("general", "General", 3);
        closed.channel.post_policy = PostPolicy::MembersOnly;
        chat.huddles.live.insert("general".into());
        let said = crate::heard::row(chat, &closed, "General".into());
        assert_eq!(said, "General, Members only, Huddle live");
        cx.notify();
    });
    cx.run_until_parked();
    let said = label(&cx, "chat-sidebar-channel-general");
    assert!(said.starts_with("General"), "{said}");
    assert!(said.ends_with("Huddle live"), "{said}");
}

#[test]
fn what_an_act_did_is_told_once_it_landed_and_a_refusal_over_everything() {
    let (mut cx, _) = opened();
    cx.simulate_click("chat-room-details");
    assert!(told(&cx).is_empty(), "{:?}", told(&cx));
    cx.simulate_input("chat-details-name-input", "lobby");
    cx.simulate_click("chat-details-rename-button");
    cx.run_until_parked();
    assert_eq!(told(&cx), ["Renamed to lobby"]);
    cx.host().handle::<Submit<::chat::Chat>>(|_| {
        Ok(Submitted::Refused {
            frame: [0; 32],
            until: 0,
            refusal: view::host::Error::new("unauthorized", "only its owner renames it"),
        })
    });
    cx.simulate_input("chat-details-name-input", "hall");
    cx.simulate_click("chat-details-rename-button");
    cx.run_until_parked();
    let said = told(&cx);
    assert!(
        said.iter().any(|said| said.contains("owner renames it")),
        "{said:?}"
    );
}

#[test]
fn what_an_act_did_in_a_pane_over_the_room_is_told_there_and_not_again_as_it_closes() {
    let (mut cx, _) = opened();
    cx.simulate_resize(560., 480.);
    cx.simulate_click("chat-room-details");
    cx.simulate_input("chat-details-name-input", "lobby");
    cx.simulate_click("chat-details-rename-button");
    cx.run_until_parked();
    let pane = cx.find("chat-details-pane").expect("the details stand");
    assert_eq!(told_in(pane), ["Renamed to lobby"]);
    assert_eq!(told(&cx), ["Renamed to lobby"], "and nowhere else");
    cx.simulate_click("chat-details-close");
    cx.run_until_parked();
    assert_eq!(told(&cx), [""; 0], "it was told before the pane went");
}

#[test]
fn a_search_tells_how_much_it_found() {
    let (mut cx, view) = opened();
    answer_both(&cx.host(), |query| {
        Ok(match query {
            Asked::Talk(conversations::Query::TextSearch { .. }) => {
                let hits = page(vec![row(3, 7, "hello again"), row(2, 8, "hello there")]);
                Answer::Talk(conversations::Reply::TextHits(hits))
            }
            query => chat_reply(query),
        })
    });
    home(&mut cx, &view);
    cx.simulate_input("chat-sidebar-search", "hello");
    cx.simulate_submit("chat-sidebar-search");
    cx.run_until_parked();
    assert_eq!(told(&cx), ["2 messages for “hello”"]);
}

#[test]
fn a_typed_name_tells_whom_enter_opens() {
    let (mut cx, view) = opened();
    home(&mut cx, &view);
    cx.simulate_click("chat-sidebar-new-dm");
    cx.run_until_parked();
    assert!(told(&cx).is_empty(), "{:?}", told(&cx));
    cx.simulate_input("chat-dm-pick-search", "review");
    cx.run_until_parked();
    assert_eq!(told(&cx), ["reviewer, 1 of 1"]);
    cx.simulate_input("chat-dm-pick-search", "nobody of that name");
    cx.run_until_parked();
    assert_eq!(told(&cx), [words::NO_ONE_MATCHES.said()]);
}

#[test]
fn details_take_the_keys_as_they_open_and_give_them_back_as_they_close() {
    let (mut cx, _) = opened();
    cx.simulate_resize(1280., 800.);
    cx.simulate_click("chat-room-details");
    assert!(has_keys(&cx, "chat-details-close"));
    cx.simulate_click("chat-details-close");
    assert!(has_keys(&cx, "chat-room-details"));
    cx.simulate_click("chat-room-details");
    cx.simulate_key_down("chat-details-close", "escape");
    assert!(cx.find("chat-details-pane").is_none());
    assert!(has_keys(&cx, "chat-room-details"));
}

#[test]
fn a_new_channel_starts_at_its_name() {
    let (mut cx, view) = opened();
    home(&mut cx, &view);
    cx.simulate_click("chat-sidebar-new-channel");
    assert!(has_keys(&cx, "chat-create-name"));
}
