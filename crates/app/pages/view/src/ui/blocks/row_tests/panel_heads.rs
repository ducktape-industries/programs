use super::*;
use crate::Side;

#[test]
fn side_panels_leave_close_to_the_sheet_only_on_a_phone() {
    for (side, name) in [(Side::History, "history"), (Side::Discussion, "discussion")] {
        let close = format!("pages-{name}-close");
        let phone = discussed_on(390., true, |view| view.side = side);
        assert!(phone.find(&format!("pages-{name}-sheet")).is_some());
        assert!(phone.find(&close).is_none());
        let mut desktop = discussed(2000., |view| view.side = side);
        assert!(desktop.find("pages-side").is_some());
        desktop.simulate_click(&close);
        desktop.run_until_parked();
        assert!(desktop.find("pages-side").is_none());
    }
}
