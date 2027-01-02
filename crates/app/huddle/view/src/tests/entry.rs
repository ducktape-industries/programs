//! Discovery and explicit device ownership on both input designs.
use super::*;

fn no_capture(cx: &TestAppContext) {
    walk(cx.root(), &mut |node| {
        assert!(!matches!(
            node,
            Node::Camera { .. } | Node::Microphone { .. }
        ));
    });
}

fn browsing(touch: bool) -> TestAppContext {
    let (mut cx, _) = hosted();
    open(&mut cx);
    cx.simulate_touch(touch);
    cx.run_until_parked();
    cx
}

#[test]
fn no_huddles_to_browse_are_drawn_before_it_is_known_who_reads() {
    for touch in [false, true] {
        let (mut cx, _) = hosted();
        cx.host()
            .fills(voice_agents_trait::NAME, Some("acme/voices"));
        cx.open::<Huddle>();
        cx.simulate_touch(touch);
        cx.run_until_parked();
        assert!(cx.find("huddle-check-private").is_none());
        assert!(!cx.has_text("Connect to browse public huddles."));
        cx.host().stream::<HostSession>().send(Session::default());
        cx.run_until_parked();
        assert!(cx.has_text("Connect to browse public huddles."));
    }
}

#[test]
fn browsing_never_requests_devices_or_places_capture_pieces() {
    for touch in [false, true] {
        let cx = browsing(touch);
        assert!(cx.find("huddle-check-private").is_some());
        no_capture(&cx);
        assert!(cx.host().requests::<CameraDevices>().is_empty());
        assert!(cx.host().requests::<MicrophoneDevices>().is_empty());
    }
}

#[test]
fn explicit_check_and_leave_return_to_capture_free_browsing() {
    for touch in [false, true] {
        let mut cx = browsing(touch);
        no_capture(&cx);
        cx.simulate_click("huddle-check-private");
        cx.run_until_parked();
        assert!(camera_piece(&cx).is_some());
        assert_eq!(cx.host().requests::<CameraDevices>().len(), 1);
        cx.simulate_click(match touch {
            true => "huddle-check-back",
            false => "huddle-head-back",
        });
        cx.run_until_parked();
        no_capture(&cx);
        assert_eq!(cx.host().requests::<CameraDevices>().len(), 1);
        cx.simulate_click("huddle-check-private");
        cx.run_until_parked();
        cx.simulate_click("huddle-join");
        cx.run_until_parked();
        cx.simulate_click("huddle-leave");
        cx.run_until_parked();
        no_capture(&cx);
        assert_eq!(cx.host().requests::<CameraDevices>().len(), 2);
    }
}
