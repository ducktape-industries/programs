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

#[test]
fn browsing_never_requests_devices_or_places_capture_pieces() {
    for touch in [false, true] {
        let (mut cx, _) = hosted();
        cx.host().never::<CameraDevices>();
        cx.host().never::<MicrophoneDevices>();
        cx.host().runs(&[huddle_contract::VOICE]);
        cx.open::<Huddle>();
        cx.simulate_touch(touch);
        cx.run_until_parked();
        no_capture(&cx);
        assert!(cx.host().requests::<CameraDevices>().is_empty());
        assert!(cx.host().requests::<MicrophoneDevices>().is_empty());
    }
}

#[test]
fn explicit_check_and_leave_return_to_capture_free_browsing() {
    for touch in [false, true] {
        let (mut cx, _) = hosted();
        cx.host().runs(&[huddle_contract::VOICE]);
        cx.open::<Huddle>();
        cx.simulate_touch(touch);
        cx.run_until_parked();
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
