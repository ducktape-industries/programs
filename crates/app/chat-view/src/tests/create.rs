//! What creating a channel tells its owner, and what reaches chat.
use super::*;

fn check_policy(cx: &TestAppContext, members_only: bool, korean: bool) {
    let (label, open, limited, readers) = match korean {
        false => (
            "Who may post",
            "Anyone",
            "Owner and members only",
            "New channels start unsealed. Everyone on this workspace, including nonmembers, can always read messages sent before sealing.",
        ),
        true => (
            "글을 쓸 수 있는 사람",
            "누구나",
            "소유자와 멤버만",
            "새 채널은 봉인되어 있지 않습니다. 봉인 전에 쓴 글은 채널 멤버가 아니어도 이 워크스페이스에서 누구나 계속 읽을 수 있습니다.",
        ),
    };
    for text in [label, open, limited, readers] {
        assert!(cx.has_text(text), "{text}");
    }
    let group = &cx.interactivity("chat-new-policy").aria;
    assert_eq!(group.label.as_deref(), Some(label));
    assert_eq!(group.description.as_deref(), Some(readers));
    let (pane, width, height) = match cx.find("chat-new-page") {
        Some(page) => (page, 320., 568.),
        None => (cx.node("chat-create-card"), 480., 640.),
    };
    let laid = view::testing::laid::laid_within(pane, cx.styles(), (width, height));
    let caption = laid
        .said()
        .into_iter()
        .find(|text| text.says == readers)
        .unwrap();
    assert!(caption.drawn.top >= laid.place("chat-new-policy").unwrap().bottom);
    assert!(caption.drawn.bottom <= laid.place("chat-create-invites").unwrap().top);
    assert!(caption.drawn.right <= width, "{width}: {caption:?}");
    assert!(
        caption.drawn.height() > view::testing::laid::LETTER,
        "{width}: {caption:?}"
    );
    for (id, picked) in [
        ("chat-new-anyone", !members_only),
        ("chat-new-members-only", members_only),
    ] {
        assert_eq!(cx.interactivity(id).aria.toggled, Some(picked.into()));
    }
}

#[test]
fn only_who_may_post_changes_with_the_choice_even_when_inviting_an_agent() {
    for touch in [false, true] {
        for invite in [false, true] {
            for members_only in [false, true] {
                create(touch, invite, members_only);
            }
        }
    }
}

fn create(touch: bool, invite: bool, members_only: bool) {
    let (mut cx, view) = match touch {
        true => phone::phone(),
        false => opened(),
    };
    let (name, submit) = match touch {
        true => {
            cx.simulate_resize(320., 568.);
            cx.simulate_click("chat-rooms-new-channel");
            ("chat-new-name", "create")
        }
        false => {
            home(&mut cx, &view);
            cx.simulate_resize(1280., 800.);
            cx.simulate_click("chat-sidebar-new-channel");
            ("chat-create-name", "chat-create-submit")
        }
    };
    cx.simulate_input(name, "planning");
    if invite {
        cx.simulate_input("chat-create-invite", "reviewer");
        cx.run_until_parked();
        cx.simulate_click("chat-create-invite-8");
    }
    check_policy(&cx, false, false);
    cx.simulate_click("chat-new-members-only");
    check_policy(&cx, true, false);
    korean::read_in(&mut cx, "ko-KR");
    check_policy(&cx, true, true);
    cx.simulate_click("chat-new-anyone");
    check_policy(&cx, false, true);
    let expected = match members_only {
        true => {
            cx.simulate_click("chat-new-members-only");
            PostPolicy::MembersOnly
        }
        false => PostPolicy::Open,
    };
    cx.simulate_click(submit);
    cx.run_until_parked();
    let sent = cx.host().requests::<Submit<::chat::Chat>>();
    let policy = match sent.as_slice() {
        [Op::CreateChannel { post_policy, .. }] if !invite => post_policy,
        [
            Op::CreateChannelInviting {
                post_policy,
                invited,
                ..
            },
        ] if invite => {
            assert_eq!(invited.as_slice(), &[Principal::Account(8)]);
            post_policy
        }
        _ => panic!("unexpected channel request: {sent:?}"),
    };
    assert_eq!(*policy, expected);
}
