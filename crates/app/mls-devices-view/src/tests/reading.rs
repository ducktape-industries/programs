//! The device list can arrive before the app answers about this device.
use super::*;

#[test]
fn the_status_has_room_for_its_heading_and_detail_while_the_list_is_already_there() {
    for (width, height, ladder) in [(390., 844., design::TOUCH), (1440., 900., design::POINTER)] {
        let net = network();
        let key = net.key_of(net.me());
        let device = closed::Closed::started(&net, key.clone());
        let mut page = Screen::kept_by(&net, key, device.member.clone());
        page.cx.simulate_resize(width, height);
        page.cx.simulate_touch(ladder.touch);
        let host = page.cx.host();
        host.share_store(&device.notifier.host());
        host.never::<KeyMls>();
        page.opens(Some(net.me()));

        page.sees(say!(your_devices));
        assert_eq!(page.rows(), [row(FIRST, say!(has_the_key))]);
        page.sees_nothing_of(say!(reading));
        page.sees_nothing_of(say!(this_device_has_your_key));
        assert!(!page.draws(PRESS));
        let reading = page.cx.find("key-checking").unwrap();
        let held = reading.interactivity().unwrap();
        assert!(held.aria.busy);
        assert_eq!(held.aria.label.as_deref(), Some(say!(reading)));
        let shapes = &reading.children()[0];
        let styles = page.cx.styles();
        let gap = styles[shapes.style().unwrap()].gap.height;
        assert_eq!(gap, Some(design::space::XXS.into()));
        let roles = [design::text::BODY, ladder.secondary];
        assert_eq!(shapes.children().len(), roles.len());
        for (line, role) in shapes.children().iter().zip(roles) {
            let leading = (role.line_h() - role.size) / 2.;
            let slot = &styles[line.style().unwrap()];
            assert_eq!(slot.padding.top, Some(leading.into()));
            assert_eq!(slot.padding.bottom, Some(leading.into()));
            let bar = &styles[line.children()[0].style().unwrap()];
            assert_eq!(bar.size.height, Some(role.size.into()));
        }

        device.member.answers(&host);
        host.answer_held::<KeyMls>();
        page.runs();
        assert!(!page.draws("key-checking"));
        page.sees(say!(this_device_has_your_key));
        page.sees(say!(what_is_encrypted_for_you));
        assert_eq!(page.rows(), [row(FIRST, say!(has_the_key))]);
    }
}
