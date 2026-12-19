use super::*;
use view::testing::TestAppContext;

#[test]
fn joining_is_explicit_and_recovery_replaces_the_entire_picture() {
    let mut cx = TestAppContext::new();
    let court = cx.host().stand::<Arena>();
    cx.host()
        .handle::<Query<Arena>>(|arena::Query::Court| Ok(Reply::Court(Court::Opening)));
    cx.host().handle::<SessionSendInput>(|_| {
        Ok(Queued {
            key: vec![8; 32],
            seq: 7,
        })
    });
    let pulse = cx.open::<Pulse>();
    cx.host().stream::<HostSession>().send(Session {
        connected: true,
        account: Some(23),
        ..Session::default()
    });
    cx.run_until_parked();
    assert_eq!(court.standing(), 1);
    assert!(cx.host().requests::<SessionWatch>().is_empty());
    cx.host()
        .handle::<Query<Arena>>(|arena::Query::Court| Ok(Reply::Court(Court::Ready)));
    court.moved();
    cx.run_until_parked();
    assert!(cx.host().requests::<SessionWatch>().is_empty());
    cx.update(&pulse, |v, w, cx| v.participate(w, cx));
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<SessionWatch>(), [ROOM]);
    let aim = cx.interactivity("court");
    assert_eq!(aim.role, Some(Role::Group));
    assert_eq!(
        aim.aria.label.as_deref(),
        Some("Court. Hold a point or an arrow key to fire. Release to reload.")
    );
    let mut game = Game::default();
    game.join(23);
    let reset = |tick| SessionItem::Reset {
        tick,
        at_micros: 0,
        state: vec![SessionEntry {
            key: COURT.to_vec(),
            value: abi::encode(&game),
        }],
    };
    cx.host().stream::<SessionWatch>().send(reset(10));
    cx.run_until_parked();
    cx.update(&pulse, |v, w, cx| {
        v.key("right", true, w, cx);
        v.key("right", true, w, cx);
        let play = v.ui.play.as_ref().unwrap();
        assert!(!play.picture.shots.is_empty());
        assert!(play.received.shots.is_empty());
    });
    cx.run_until_parked();
    cx.host()
        .stream::<SessionWatch>()
        .send(SessionItem::Reopening);
    cx.host().stream::<SessionWatch>().send(reset(0));
    cx.run_until_parked();
    cx.update(&pulse, |v, w, cx| {
        let play = v.ui.play.as_ref().unwrap();
        assert_eq!(play.picture, game);
        assert!(play.controls.is_empty());
        v.key("escape", true, w, cx);
        assert!(v.ui.watch.is_none());
    });
    assert_eq!(cx.host().requests::<SessionSendInput>().len(), 1);
}
