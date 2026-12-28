//! A link that names an app, which opens that app's pane.
use view::methods::HostRoute;

use super::*;

fn led(touch: bool, route: &str) -> TestAppContext {
    let mut cx = network(Network {
        touch,
        ..Network::default()
    });
    let routes = cx.host().stream::<HostRoute>();
    routes.send(route.into());
    cx.run_until_parked();
    cx
}

#[test]
fn a_link_that_names_an_app_opens_its_pane() {
    for touch in [false, true] {
        let mut cx = led(touch, CROSSPOND);
        assert!(cx.find("apps-detail").is_some(), "{:?}", cx.texts());
        press(&mut cx, "apps-update");
        let asks = (vote(vec![to(CROSSPOND, NEW_CROSSPOND, 6)]), String::new());
        assert_eq!(started(&cx), [asks]);
    }
}

#[test]
fn on_a_phone_a_link_to_an_app_the_network_no_longer_has_stands_at_the_list() {
    for route in ["example/gone", ""] {
        let mut cx = led(true, route);
        has_none(&cx, &["apps-detail", "apps-app-page"]);
        press(&mut cx, "app-identity");
        assert!(cx.find("apps-detail").is_some(), "{:?}", cx.texts());
    }
}
