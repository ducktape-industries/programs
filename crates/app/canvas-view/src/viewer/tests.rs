//! The page a viewer runs: Grida's embed joined to its room's socket.
use base64::Engine as _;

use super::*;

#[test]
fn the_viewer_page_joins_its_rooms_socket() {
    let page = page("plan");
    let html = page.strip_prefix("data:text/html;base64,").unwrap();
    let html = String::from_utf8(
        base64::engine::general_purpose::STANDARD
            .decode(html)
            .unwrap(),
    )
    .unwrap();
    assert!(html.contains(&format!("\"{VIEWS}plan\"")));
}
