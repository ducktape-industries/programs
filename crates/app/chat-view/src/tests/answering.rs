//! Room presence comes from live announcements, separately from agent Activity.
use super::*;

fn announce(cx: &TestAppContext, by: u64, device: &str, root: Option<u64>, up: bool) {
    let root = root.map_or_else(|| "foot".into(), |root| root.to_string());
    cx.host()
        .stream::<LiveTracks>()
        .send(Watching::Announce(LiveAnnounce {
            name: format!("typing/{by}/{device}/{root}"),
            by,
            mode: LiveMode::Datagram,
            up,
        }));
}

#[test]
fn live_presence_deduplicates_devices_and_removes_only_the_departing_device() {
    let (mut cx, view) = opened();
    announce(&cx, 8, "desk", None, true);
    announce(&cx, 8, "phone", None, true);
    announce(&cx, 7, "mine", None, true);
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.answering(Pane::Timeline).len(), 1));
    assert!(cx.has_text("typing…"), "{:?}", cx.texts());
    announce(&cx, 8, "desk", None, false);
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.answering(Pane::Timeline).len(), 1));
    announce(&cx, 8, "phone", None, false);
    cx.run_until_parked();
    view.read(|chat| assert!(chat.answering(Pane::Timeline).is_empty()));
    assert!(!cx.has_text("typing…"));
}

#[test]
fn threaded_typing_stays_under_its_root_on_desktop_and_phone() {
    for touch in [false, true] {
        let (mut cx, view) = opened();
        cx.simulate_touch(touch);
        if touch {
            cx.simulate_resize(390., 844.);
        }
        announce(&cx, 8, "desk", Some(2), true);
        cx.run_until_parked();
        view.read(|chat| {
            assert!(chat.answering(Pane::Timeline).is_empty());
            assert_eq!(chat.answering_under(2), ["reviewer"]);
        });
        thread(&mut cx, &view, 2);
        assert!(cx.has_text("typing…"), "{:?}", cx.texts());
        announce(&cx, 8, "desk", Some(2), false);
        cx.run_until_parked();
        assert!(!cx.has_text("typing…"));
        view.read(|chat| assert!(chat.answering_under(2).is_empty()));
    }
}

#[test]
fn waiting_resets_presence_and_prepares_only_the_open_rooms_permissions() {
    let (mut cx, view) = opened();
    announce(&cx, 8, "desk", None, true);
    cx.run_until_parked();
    cx.host().stream::<LiveTracks>().send(Watching::Waiting);
    cx.run_until_parked();
    view.read(|chat| assert!(chat.typists().is_empty()));
    assert!(
        cx.host()
            .requests::<Submit<::chat::Chat>>()
            .contains(&Op::PrepareLive {
                channel_id: "general".into(),
            })
    );
    announce(&cx, 8, "desk", None, true);
    cx.run_until_parked();
    assert!(cx.has_text("typing…"));
    home(&mut cx, &view);
    cx.simulate_click("chat-sidebar-dm-8");
    cx.run_until_parked();
    view.read(|chat| assert!(chat.typists().is_empty()));
}

#[test]
fn an_announcement_cannot_claim_another_accounts_typing() {
    let (mut cx, view) = opened();
    cx.host()
        .stream::<LiveTracks>()
        .send(Watching::Announce(LiveAnnounce {
            name: "typing/8/desk/foot".into(),
            by: 9,
            mode: LiveMode::Datagram,
            up: true,
        }));
    cx.run_until_parked();
    view.read(|chat| assert!(chat.typists().is_empty()));
}

#[test]
fn an_answer_picked_on_the_asks_notice_posts_in_its_thread() {
    let (mut cx, _view) = opened();
    cx.host().handle::<HostId>(|kind| Ok(format!("{kind}-1")));
    cx.host()
        .stream::<view::methods::NotifyAnswered>()
        .send(view::methods::Answered {
            tag: "ask/general/3".into(),
            key: "pick/3/128 MB".into(),
            text: String::new(),
        });
    cx.run_until_parked();
    let posted = cx.host().requests::<Submit<::chat::Chat>>();
    let answers: Vec<String> = (posted.iter())
        .filter_map(|op| match op {
            Op::PostMessage {
                channel_id,
                thread: Some(3),
                blocks,
                ..
            } if channel_id == "general" => Some(chat::plain_text(blocks)),
            _ => None,
        })
        .collect();
    assert_eq!(answers, ["128 MB"]);
}
